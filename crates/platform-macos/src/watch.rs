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
    CGEvent, CGEventField, CGEventFlags, CGEventMask, CGEventTapLocation, CGEventTapOptions,
    CGEventTapPlacement, CGEventTapProxy, CGEventType,
};
use sky_platform::{
    INPUT_TAG, MouseButton, PlatformError, Point, Result, UserEvent, UserInput, Watch, Watching,
};

const ACTION: &str = "Listening for the Esc key";
const ESCAPE: i64 = 53;
const TAB: i64 = 48;
const SPACE: i64 = 49;
const ARROWS: [i64; 4] = [123, 124, 125, 126];
/// From 1 to 9, as they lie side by side.
const DIGITS: [i64; 9] = [18, 19, 20, 21, 23, 22, 26, 28, 25];

const LISTENED_TO: [CGEventType; 13] = [
    CGEventType::KeyDown,
    CGEventType::KeyUp,
    CGEventType::MouseMoved,
    CGEventType::LeftMouseDragged,
    CGEventType::RightMouseDragged,
    CGEventType::OtherMouseDragged,
    CGEventType::LeftMouseDown,
    CGEventType::RightMouseDown,
    CGEventType::OtherMouseDown,
    CGEventType::LeftMouseUp,
    CGEventType::RightMouseUp,
    CGEventType::OtherMouseUp,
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

/// Whether a key is one of those that bring another app to the front: Tab with
/// Command, the ones for Spotlight and programs like it, and those that go to
/// another space.
fn switches_apps(key: i64, flags: CGEventFlags) -> bool {
    let command = flags.contains(CGEventFlags::MaskCommand);
    let option = flags.contains(CGEventFlags::MaskAlternate);
    let control = flags.contains(CGEventFlags::MaskControl);
    command && [TAB, SPACE].contains(&key)
        || option && key == SPACE
        || control && (ARROWS.contains(&key) || DIGITS.contains(&key))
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
    let key = field(CGEventField::KeyboardEventKeycode);
    let flags = CGEvent::flags(current);
    let escape = key == ESCAPE;
    let switches = switches_apps(key, flags);
    let position = CGEvent::location(current);
    let at = Point::new(position.x, position.y);
    // With Control held, the left button is the right one.
    let left = if flags.contains(CGEventFlags::MaskControl) {
        MouseButton::Right
    } else {
        MouseButton::Left
    };
    let down = |button| UserInput::ButtonDown { button, at };
    let up = |button| UserInput::ButtonUp { button, at };
    let input = match kind {
        CGEventType::KeyDown => UserInput::KeyDown { escape, switches },
        CGEventType::KeyUp => UserInput::KeyUp { escape },
        CGEventType::LeftMouseDown => down(Some(left)),
        CGEventType::RightMouseDown => down(Some(MouseButton::Right)),
        CGEventType::OtherMouseDown => down(None),
        CGEventType::LeftMouseUp => up(Some(left)),
        CGEventType::RightMouseUp => up(Some(MouseButton::Right)),
        CGEventType::OtherMouseUp => up(None),
        CGEventType::ScrollWheel => UserInput::Wheel,
        _ => UserInput::PointerMoved(at),
    };
    // For a click that is the app that had the keyboard before it.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_that_lead_away_are_told_from_others() {
        let (command, option, control) = (
            CGEventFlags::MaskCommand,
            CGEventFlags::MaskAlternate,
            CGEventFlags::MaskControl,
        );
        const S: i64 = 1;
        for (key, flags, leads_away) in [
            (TAB, command, true),
            (SPACE, command, true),
            (SPACE, option, true),
            (ARROWS[1], control, true),
            (DIGITS[0], control, true),
            (TAB, CGEventFlags::empty(), false),
            (SPACE, CGEventFlags::empty(), false),
            (ARROWS[1], command, false),
            (S, command, false),
            (S, control, false),
        ] {
            assert_eq!(switches_apps(key, flags), leads_away, "{key} {flags:?}");
        }
    }
}
