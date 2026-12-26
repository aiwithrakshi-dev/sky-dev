//! Screen capture through ScreenCaptureKit.
//!
//! Its one-call screenshot needs macOS 14, so this starts a stream and stops
//! it after the first picture, which also works on macOS 13.

use std::{
    collections::HashMap,
    ptr::NonNull,
    sync::{
        Arc,
        mpsc::{self, Receiver, SyncSender},
    },
    time::Duration,
};

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchQueueAttr};
use objc2::{
    AllocAnyThread, DefinedClass, define_class, msg_send, rc::Retained, runtime::ProtocolObject,
};
use objc2_core_graphics::{
    CGDirectDisplayID, CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayMode, CGError,
    CGGetActiveDisplayList, CGMainDisplayID, CGPreflightScreenCaptureAccess, CGWindowID,
};
use objc2_core_media::CMSampleBuffer;
use objc2_core_video::{
    CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow, CVPixelBufferGetHeight,
    CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags,
    CVPixelBufferUnlockBaseAddress, kCVPixelFormatType_32BGRA,
};
use objc2_foundation::{NSArray, NSError, NSObject, NSObjectProtocol};
use objc2_screen_capture_kit::{
    SCContentFilter, SCRunningApplication, SCShareableContent, SCStream, SCStreamConfiguration,
    SCStreamOutput, SCStreamOutputType, SCWindow,
};
use sky_platform::{
    Capture, Display, Frame, Layer, MARKS_TITLE, OVERLAY_TITLE, PANEL_TITLE, Part, PlatformError,
    Rect, Result, Scene, WindowId, is_hidden_by_names, sees_one_app,
};

use crate::{
    apps,
    ax::{self, KnownWindow, KnownWindows, attribute},
};

const ACTION: &str = "Screen capture";
const TIMEOUT: Duration = Duration::from_secs(3);
const MOST_DISPLAYS: usize = 16;

pub struct ScreenCapture {
    pub known: Arc<KnownWindows>,
}

impl Capture for ScreenCapture {
    fn displays(&self) -> Result<Vec<Display>> {
        let mut ids: [CGDirectDisplayID; MOST_DISPLAYS] = [0; MOST_DISPLAYS];
        let mut count = 0;
        // SAFETY: the size passed is the size of `ids`.
        let status = unsafe {
            CGGetActiveDisplayList(MOST_DISPLAYS as u32, ids.as_mut_ptr(), &raw mut count)
        };
        if status != CGError::Success {
            return Err(PlatformError::system(
                "Listing the displays",
                format!("error {}", status.0),
            ));
        }
        Ok(ids
            .iter()
            .take(count as usize)
            .zip(1..)
            .map(|(id, number)| describe(*id, number))
            .collect())
    }

    fn capture(&self, display: &Display) -> Result<Frame> {
        require_permission()?;
        let content = shareable_content()?;
        let filter = filter(&content, display)?;
        let mut frame = frame(first_picture(&filter, display)?, display)?;
        // Nothing of a window that was left out is in the picture. Without this,
        // it would show what is behind, as if nothing were in the way.
        let scene = Scene::new(display.bounds, Part::Screen, &layers(&content));
        frame.show_only(&scene.parts, &HashMap::new());
        Ok(frame)
    }

    fn capture_window(&self, window: WindowId) -> Result<Frame> {
        require_permission()?;
        let known = self.known.find(window).ok_or(PlatformError::NoWindow)?;
        let content = shareable_content()?;
        let (shared, bounds) = find(&content, &known).ok_or(PlatformError::NoWindow)?;
        let middle = bounds.center();
        let display = Display {
            id: window.0,
            name: String::new(),
            bounds,
            scale: self
                .displays()?
                .iter()
                .find(|display| display.bounds.contains(middle))
                .map_or(1.0, |display| display.scale),
            primary: false,
        };
        // SAFETY: the window is valid.
        let filter = unsafe {
            SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), &shared)
        };
        frame(first_picture(&filter, &display)?, &display)
    }
}

/// Without permission macOS delivers the wallpaper alone, which would look like
/// success.
fn require_permission() -> Result<()> {
    if CGPreflightScreenCaptureAccess() {
        Ok(())
    } else {
        Err(PlatformError::NotAllowed("see the screen"))
    }
}

fn frame(picture: Picture, display: &Display) -> Result<Frame> {
    Frame::from_bgra(
        display.clone(),
        picture.width as u32,
        picture.height as u32,
        picture.stride,
        &picture.bytes,
    )
}

/// Screen capture and accessibility number windows differently, so the same
/// window is found by its app and its place.
fn find(content: &SCShareableContent, known: &KnownWindow) -> Option<(Retained<SCWindow>, Rect)> {
    let bounds = ax::bounds(
        attribute(&known.element.0, "AXPosition"),
        attribute(&known.element.0, "AXSize"),
    )?;
    // SAFETY: plain reads of objects macOS just gave us.
    unsafe { content.windows() }
        .iter()
        .find(|window| {
            // SAFETY: as above.
            let (app, frame) = unsafe { (window.owningApplication(), window.frame()) };
            let close = |a: f64, b: f64| (a - b).abs() < 2.0;
            app.is_some_and(|app| {
                // SAFETY: as above.
                unsafe { app.processID() == known.process && !is_hidden(&app) }
            }) && close(frame.origin.x, bounds.x)
                && close(frame.origin.y, bounds.y)
                && close(frame.size.width, bounds.width)
                && close(frame.size.height, bounds.height)
        })
        .map(|window| (window, bounds))
}

/// Whether an app must not be seen. The name that macOS gives here depends on the
/// user's language, so the one on the disk counts as well.
///
/// # Safety
///
/// `app` has to be an object that macOS gave us.
unsafe fn is_hidden(app: &SCRunningApplication) -> bool {
    // SAFETY: plain reads.
    let (shown, process) = unsafe { (app.applicationName().to_string(), app.processID()) };
    let on_disk = apps::name_of(process).unwrap_or_default();
    is_hidden_by_names(&[shown.as_str(), on_disk.as_str()])
}

/// The windows of ordinary apps, from back to front.
fn layers(content: &SCShareableContent) -> Vec<Layer> {
    // SAFETY: plain reads of objects macOS just gave us.
    let windows = unsafe { content.windows() };
    let layer = |number: CGWindowID| {
        // SAFETY: as above.
        let (frame, app) = unsafe {
            let window = windows.iter().find(|window| window.windowID() == number)?;
            (window.frame(), window.owningApplication()?)
        };
        // SAFETY: macOS gave us this object.
        let may_be_seen = !unsafe { is_hidden(&app) };
        Some(Layer {
            window: u64::from(number),
            area: Rect::new(
                frame.origin.x,
                frame.origin.y,
                frame.size.width,
                frame.size.height,
            ),
            may_be_seen,
            is_for_people: true,
            is_solid: true,
            fades_for: Duration::ZERO,
        })
    };
    apps::back_to_front()
        .into_iter()
        .filter_map(layer)
        .collect()
}

fn describe(id: CGDirectDisplayID, number: usize) -> Display {
    let bounds = CGDisplayBounds(id);
    let mode = CGDisplayCopyDisplayMode(id);
    let points = CGDisplayMode::width(mode.as_deref());
    let pixels = CGDisplayMode::pixel_width(mode.as_deref());
    Display {
        id: id.into(),
        name: format!("Display {number}"),
        bounds: Rect::new(
            bounds.origin.x,
            bounds.origin.y,
            bounds.size.width,
            bounds.size.height,
        ),
        scale: if points == 0 {
            1.0
        } else {
            pixels as f64 / points as f64
        },
        primary: id == CGMainDisplayID(),
    }
}

fn shareable_content() -> Result<Retained<SCShareableContent>> {
    let (reply, answer) = mpsc::channel();
    let handler = RcBlock::new(
        move |content: *mut SCShareableContent, error: *mut NSError| {
            // SAFETY: macOS passes valid objects or null.
            let result = unsafe { Retained::retain(content) }.ok_or_else(|| describe_error(error));
            // Nobody listens any more after a timeout.
            let _ = reply.send(result);
        },
    );
    // SAFETY: the block takes exactly these arguments and may run on any
    // thread.
    unsafe { SCShareableContent::getShareableContentWithCompletionHandler(&handler) };
    receive(&answer)?
}

/// The whole display, without Sky-Dev's overlay, panel and the button that
/// clears the overlay, and without the apps that must not be seen.
fn filter(content: &SCShareableContent, display: &Display) -> Result<Retained<SCContentFilter>> {
    let own_id = std::process::id();
    // SAFETY: plain reads of objects macOS just gave us.
    unsafe {
        let display = content
            .displays()
            .iter()
            .find(|candidate| u64::from(candidate.displayID()) == display.id)
            .ok_or(PlatformError::DisplayGone)?;
        let hidden: Vec<Retained<SCWindow>> = content
            .windows()
            .iter()
            .filter(|window| {
                // Such as the picture on the desktop.
                let Some(app) = window.owningApplication() else {
                    return sees_one_app();
                };
                let ours = u32::try_from(app.processID()) == Ok(own_id)
                    && window.title().is_some_and(|title| {
                        [OVERLAY_TITLE, PANEL_TITLE, MARKS_TITLE]
                            .contains(&title.to_string().as_str())
                    });
                ours || is_hidden(&app)
            })
            .collect();
        Ok(SCContentFilter::initWithDisplay_excludingWindows(
            SCContentFilter::alloc(),
            &display,
            &NSArray::from_retained_slice(&hidden),
        ))
    }
}

struct Picture {
    width: usize,
    height: usize,
    stride: usize,
    bytes: Vec<u8>,
}

fn first_picture(filter: &SCContentFilter, display: &Display) -> Result<Picture> {
    let (send, pictures) = mpsc::sync_channel(1);
    let receiver = PictureReceiver::new(send);
    let queue = DispatchQueue::new(
        "com.aiwithrakshi.sky-dev.capture",
        DispatchQueueAttr::SERIAL,
    );

    // SAFETY: every object is valid, and the stream keeps its output and
    // queue alive while it runs.
    let stream = unsafe {
        let settings = SCStreamConfiguration::new();
        settings.setWidth((display.bounds.width * display.scale).round() as usize);
        settings.setHeight((display.bounds.height * display.scale).round() as usize);
        settings.setPixelFormat(kCVPixelFormatType_32BGRA);
        settings.setShowsCursor(false);
        let stream = SCStream::initWithFilter_configuration_delegate(
            SCStream::alloc(),
            filter,
            &settings,
            None,
        );
        stream
            .addStreamOutput_type_sampleHandlerQueue_error(
                ProtocolObject::from_ref(&*receiver),
                SCStreamOutputType::Screen,
                Some(&queue),
            )
            .map_err(|error| PlatformError::system(ACTION, error.localizedDescription()))?;
        stream
    };

    let (reply, started) = mpsc::channel();
    let handler = RcBlock::new(move |error: *mut NSError| {
        let result = if error.is_null() {
            Ok(())
        } else {
            Err(describe_error(error))
        };
        let _ = reply.send(result);
    });
    // SAFETY: the block takes exactly this argument and may run on any thread.
    unsafe { stream.startCaptureWithCompletionHandler(Some(&handler)) };

    let picture = receive(&started)
        .and_then(|started| started)
        .and_then(|()| receive(&pictures));
    // SAFETY: stopping a stream that did not start is allowed.
    unsafe { stream.stopCaptureWithCompletionHandler(None) };
    picture
}

struct ReceiverState {
    pictures: SyncSender<Picture>,
}

define_class!(
    // SAFETY: NSObject has no rules for its subclasses, and this class has no
    // Drop implementation.
    #[unsafe(super(NSObject))]
    #[name = "SkyDevPictureReceiver"]
    #[ivars = ReceiverState]
    struct PictureReceiver;

    unsafe impl NSObjectProtocol for PictureReceiver {}

    unsafe impl SCStreamOutput for PictureReceiver {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        unsafe fn received(
            &self,
            _stream: &SCStream,
            sample: &CMSampleBuffer,
            kind: SCStreamOutputType,
        ) {
            if kind == SCStreamOutputType::Screen
                && let Some(picture) = copy_picture(sample)
            {
                // Only the first one is wanted.
                let _ = self.ivars().pictures.try_send(picture);
            }
        }
    }
);

impl PictureReceiver {
    fn new(pictures: SyncSender<Picture>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(ReceiverState { pictures });
        // SAFETY: NSObject's `init` takes no arguments.
        unsafe { msg_send![super(this), init] }
    }
}

/// `None` for messages that only say nothing changed.
fn copy_picture(sample: &CMSampleBuffer) -> Option<Picture> {
    // SAFETY: the sample is valid for the whole call.
    let buffer = unsafe { sample.image_buffer() }?;
    // SAFETY: unlocked again below, with the same flags.
    let locked = unsafe { CVPixelBufferLockBaseAddress(&buffer, CVPixelBufferLockFlags::ReadOnly) };
    if locked != 0 {
        return None;
    }
    let (width, height) = (
        CVPixelBufferGetWidth(&buffer),
        CVPixelBufferGetHeight(&buffer),
    );
    let stride = CVPixelBufferGetBytesPerRow(&buffer);
    let start = NonNull::new(CVPixelBufferGetBaseAddress(&buffer).cast::<u8>());
    let picture = start.map(|start| Picture {
        width,
        height,
        stride,
        // SAFETY: a locked buffer holds `height` rows of `stride` bytes.
        bytes: unsafe { std::slice::from_raw_parts(start.as_ptr(), stride * height) }.to_vec(),
    });
    // SAFETY: locked above.
    unsafe { CVPixelBufferUnlockBaseAddress(&buffer, CVPixelBufferLockFlags::ReadOnly) };
    picture
}

fn receive<T>(answer: &Receiver<T>) -> Result<T> {
    answer
        .recv_timeout(TIMEOUT)
        .map_err(|_| PlatformError::TimedOut(ACTION))
}

fn describe_error(error: *mut NSError) -> PlatformError {
    // SAFETY: macOS passes a valid object or null.
    let reason = unsafe { error.as_ref() }.map_or_else(
        || "macOS gave no reason".to_owned(),
        |error| error.localizedDescription().to_string(),
    );
    PlatformError::system(ACTION, reason)
}
