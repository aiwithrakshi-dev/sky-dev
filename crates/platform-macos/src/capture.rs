//! Screen capture through ScreenCaptureKit.
//!
//! Its one-call screenshot needs macOS 14, so this starts a stream and stops
//! it after the first picture, which also works on macOS 13.

use std::{
    ptr::NonNull,
    sync::mpsc::{self, Receiver, SyncSender},
    time::Duration,
};

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchQueueAttr};
use objc2::{
    AllocAnyThread, DefinedClass, define_class, msg_send, rc::Retained, runtime::ProtocolObject,
};
use objc2_core_graphics::{
    CGDirectDisplayID, CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayMode, CGError,
    CGGetActiveDisplayList, CGMainDisplayID, CGPreflightScreenCaptureAccess,
};
use objc2_core_media::CMSampleBuffer;
use objc2_core_video::{
    CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow, CVPixelBufferGetHeight,
    CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags,
    CVPixelBufferUnlockBaseAddress, kCVPixelFormatType_32BGRA,
};
use objc2_foundation::{NSArray, NSError, NSObject, NSObjectProtocol};
use objc2_screen_capture_kit::{
    SCContentFilter, SCShareableContent, SCStream, SCStreamConfiguration, SCStreamOutput,
    SCStreamOutputType, SCWindow,
};
use sky_platform::{
    Capture, Display, Frame, OVERLAY_TITLE, PANEL_TITLE, PlatformError, Rect, Result,
    is_password_manager,
};

const ACTION: &str = "Screen capture";
const TIMEOUT: Duration = Duration::from_secs(3);
const MOST_DISPLAYS: usize = 16;

pub struct ScreenCapture;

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
        // Without permission macOS delivers the wallpaper alone, which would
        // look like success.
        if !CGPreflightScreenCaptureAccess() {
            return Err(PlatformError::NotAllowed("see the screen"));
        }
        let content = shareable_content()?;
        let filter = filter(&content, display)?;
        let picture = first_picture(&filter, display)?;
        Frame::from_bgra(
            display.clone(),
            picture.width as u32,
            picture.height as u32,
            picture.stride,
            &picture.bytes,
        )
    }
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

/// The whole display, without Sky-Dev's overlay and panel, and without
/// password managers.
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
                let Some(app) = window.owningApplication() else {
                    return false;
                };
                let ours = u32::try_from(app.processID()) == Ok(own_id)
                    && window.title().is_some_and(|title| {
                        [OVERLAY_TITLE, PANEL_TITLE].contains(&title.to_string().as_str())
                    });
                ours || is_password_manager(&app.applicationName().to_string())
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
