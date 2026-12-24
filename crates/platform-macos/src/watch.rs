//! Notices what the user does, through an event tap that only listens.

use std::{
    cell::OnceCell,
    ffi::c_void,
    ptr::NonNull,
    sync::mpsc,
    thread::{self, JoinHandle},
    time::Instant,
};

use objc2_app_kit::NSWorkspace;
use objc2_core_foundation::{CFMachPort, CFRetained, CFRunLoop, kCFRunLoopCommonModes};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventMask, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
    CGEventTapProxy, CGEventType,
};
use sky_platform::{
    INPUT_TAG, PlatformError, Point, Result, UserEvent, UserInput, Watch, Watching,
};

const ACTION: &str = "Listening for the Esc key";
const ESCAPE: i64 = 53;

const LISTENED_TO: [CGEventType; 9] = [
    CGEventType::KeyDown,
    CGEventType::KeyUp,
    CGEventType::MouseMoved,
    CGEventType::LeftMouseDragged,
    CGEventType::RightMouseDragged,
    CGEventType::LeftMouseDown,
    CGEventType::RightMouseDown,
    CGEventType::OtherMouseDown,
    CGEventType::ScrollWheel,
];

type OnEvent = Box<dyn Fn(UserEvent) + Send>;

pub struct InputWatch;

/// What the callback needs. Lives as long as the thread listens.
struct Context {
    on_event: OnEvent,
    tap: OnceCell<CFRetained<CFMachPort>>,
}

impl Watch for InputWatch {
    fn start(&self, on_event: OnEvent) -> Result<Box<dyn Watching>> {
        let (ready, started) = mpsc::channel();
        let thread = thread::spawn(move || {
            let context = Context {
                on_event,
                tap: OnceCell::new(),
            };
            match listen(&context) {
                Ok(run_loop) => {
                    let _ = ready.send(Ok(run_loop));
                    // Returns once `Running` stops it.
                    CFRunLoop::run();
                    if let Some(tap) = context.tap.get() {
                        // Nothing may call back after `context` is gone.
                        tap.invalidate();
                    }
                }
                Err(error) => {
                    let _ = ready.send(Err(error));
                }
            }
        });
        let run_loop = started
            .recv()
            .map_err(|_| PlatformError::system(ACTION, "it stopped unexpectedly"))??;
        Ok(Box::new(Running {
            run_loop,
            thread: Some(thread),
        }))
    }
}

fn listen(context: &Context) -> Result<RunLoop> {
    let mask = LISTENED_TO
        .iter()
        .fold(0, |mask: CGEventMask, kind| mask | 1 << kind.0);
    // SAFETY: the callback has the right signature, and `context` outlives
    // the tap, which is invalidated before the thread ends.
    let tap = unsafe {
        CGEvent::tap_create(
            CGEventTapLocation::SessionEventTap,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::ListenOnly,
            mask,
            Some(on_event),
            std::ptr::from_ref(context).cast_mut().cast(),
        )
    }
    // macOS gives no reason, but this is the only common one.
    .ok_or(PlatformError::NotAllowed("notice the Esc key"))?;
    let failed = || PlatformError::system(ACTION, "macOS refused");
    let source = CFMachPort::new_run_loop_source(None, Some(&tap), 0).ok_or_else(failed)?;
    let run_loop = CFRunLoop::current().ok_or_else(failed)?;
    // SAFETY: a constant macOS sets before the app starts.
    run_loop.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
    CGEvent::tap_enable(&tap, true);
    // Only set here, so it is always empty.
    let _ = context.tap.set(tap);
    Ok(RunLoop(run_loop))
}

/// Lets another thread stop the one that listens.
struct RunLoop(CFRetained<CFRunLoop>);

// SAFETY: Apple documents that a run loop may be stopped from any thread, and
// nothing else is done with it.
unsafe impl Send for RunLoop {}
// SAFETY: as above.
unsafe impl Sync for RunLoop {}

struct Running {
    run_loop: RunLoop,
    thread: Option<JoinHandle<()>>,
}

impl Watching for Running {}

impl Drop for Running {
    fn drop(&mut self) {
        self.run_loop.0.stop();
        if self
            .thread
            .take()
            .is_some_and(|thread| thread.join().is_err())
        {
            tracing::error!("listening to the keyboard ended with a crash");
        }
    }
}

unsafe extern "C-unwind" fn on_event(
    _proxy: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    context: *mut c_void,
) -> *mut CGEvent {
    // SAFETY: this is the context given to `tap_create`, which is still there.
    let context = unsafe { &*context.cast::<Context>() };
    // macOS switches off taps that were slow once.
    if [
        CGEventType::TapDisabledByTimeout,
        CGEventType::TapDisabledByUserInput,
    ]
    .contains(&kind)
    {
        if let Some(tap) = context.tap.get() {
            CGEvent::tap_enable(tap, true);
        }
        return event.as_ptr();
    }

    // SAFETY: macOS passes a valid event for every other kind.
    let current = Some(unsafe { event.as_ref() });
    let field = |field| CGEvent::integer_value_field(current, field);
    if field(CGEventField::EventSourceUserData) == INPUT_TAG {
        return event.as_ptr();
    }
    let escape = field(CGEventField::KeyboardEventKeycode) == ESCAPE;
    let input = match kind {
        CGEventType::KeyDown => UserInput::KeyDown { escape },
        CGEventType::KeyUp => UserInput::KeyUp { escape },
        CGEventType::MouseMoved
        | CGEventType::LeftMouseDragged
        | CGEventType::RightMouseDragged => {
            let position = CGEvent::location(current);
            UserInput::PointerMoved(Point::new(position.x, position.y))
        }
        _ => UserInput::PointerUsed,
    };
    let in_our_window = NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .is_some_and(|app| u32::try_from(app.processIdentifier()) == Ok(std::process::id()));
    (context.on_event)(UserEvent {
        input,
        in_our_window,
        at: Instant::now(),
    });
    event.as_ptr()
}
