//! Notices what the user does, through low-level keyboard and mouse hooks.

use std::{
    cell::RefCell,
    sync::mpsc,
    thread::{self, JoinHandle},
    time::Instant,
};

use sky_platform::{
    INPUT_TAG, MouseButton, PlatformError, Point, Result, UserEvent, UserInput, Watch, Watching,
};
use windows::Win32::{
    Foundation::{LPARAM, LRESULT, POINT, WPARAM},
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::{
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, VIRTUAL_KEY, VK_ESCAPE, VK_LCONTROL, VK_LMENU, VK_LWIN, VK_MENU,
            VK_RMENU, VK_RWIN, VK_TAB,
        },
        WindowsAndMessaging::{
            CallNextHookEx, GetForegroundWindow, GetMessageW, HHOOK, HOOKPROC, KBDLLHOOKSTRUCT,
            LLKHF_ALTDOWN, LLKHF_INJECTED, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE,
            PeekMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx,
            WH_KEYBOARD_LL, WH_MOUSE_LL, WINDOWS_HOOK_ID, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN,
            WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE,
            WM_MOUSEWHEEL, WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
            WM_XBUTTONDOWN, WM_XBUTTONUP, WindowFromPoint,
        },
    },
};

use crate::{failed, open_windows::is_ours};

const ACTION: &str = "Listening for the Esc key";

type OnEvent = Box<dyn Fn(UserEvent) + Send>;

thread_local! {
    /// Windows calls the hooks on the thread that set them, so each thread
    /// keeps its own.
    static ON_EVENT: RefCell<Option<OnEvent>> = const { RefCell::new(None) };
}

pub struct InputWatch;

impl Watch for InputWatch {
    fn start(&self, on_event: OnEvent) -> Result<Box<dyn Watching>> {
        let (ready, started) = mpsc::channel();
        let thread = thread::spawn(move || {
            ON_EVENT.set(Some(on_event));
            let mut message = MSG::default();
            // SAFETY: takes no arguments we could get wrong. Peeking gives
            // the thread a queue, so that it can be told to stop.
            let id = unsafe {
                let _ = PeekMessageW(&raw mut message, None, 0, 0, PM_NOREMOVE);
                GetCurrentThreadId()
            };
            let hooks = Hook::new(WH_KEYBOARD_LL, Some(on_key))
                .and_then(|keys| Ok((keys, Hook::new(WH_MOUSE_LL, Some(on_mouse))?)));
            let running = hooks.is_ok();
            let _ = ready.send(hooks.as_ref().map(|_| id).map_err(Clone::clone));
            if running {
                // Windows runs the hooks while this waits. Ends with WM_QUIT.
                //
                // SAFETY: `message` outlives the loop.
                while unsafe { GetMessageW(&raw mut message, None, 0, 0) }.0 > 0 {}
            }
        });
        let thread_id = started
            .recv()
            .map_err(|_| PlatformError::system(ACTION, "it stopped unexpectedly"))??;
        Ok(Box::new(Running {
            thread_id,
            thread: Some(thread),
        }))
    }
}

struct Running {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl Watching for Running {}

impl Drop for Running {
    fn drop(&mut self) {
        // SAFETY: takes no pointers.
        let told =
            unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM::default(), LPARAM(0)) };
        if let Err(error) = told {
            tracing::error!(%error, "could not stop listening to the keyboard");
            return;
        }
        if self
            .thread
            .take()
            .is_some_and(|thread| thread.join().is_err())
        {
            tracing::error!("listening to the keyboard ended with a crash");
        }
    }
}

struct Hook(HHOOK);

impl Hook {
    fn new(kind: WINDOWS_HOOK_ID, procedure: HOOKPROC) -> Result<Self> {
        // SAFETY: the procedures below have the right signature and live as
        // long as the program.
        unsafe {
            let module = GetModuleHandleW(None).map_err(failed(ACTION))?;
            SetWindowsHookExW(kind, procedure, Some(module.into()), 0)
        }
        .map(Self)
        .map_err(failed(ACTION))
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        // SAFETY: this type is the only owner of the hook.
        if let Err(error) = unsafe { UnhookWindowsHookEx(self.0) } {
            tracing::error!(%error, "could not remove a hook");
        }
    }
}

fn report(input: UserInput, in_our_window: bool) {
    ON_EVENT.with_borrow(|on_event| {
        if let Some(on_event) = on_event {
            on_event(UserEvent {
                input,
                in_our_window,
                at: Instant::now(),
            });
        }
    });
}

/// Whether a key is one of those that bring another app to the front: Alt, and
/// Tab while it is held, or anything together with the Windows key. AltGr is
/// none: it is for writing, and arrives as a left Ctrl and a right Alt.
fn switches_apps(key: &KBDLLHOOKSTRUCT) -> bool {
    const ALT: [VIRTUAL_KEY; 3] = [VK_MENU, VK_LMENU, VK_RMENU];
    const WINDOWS: [VIRTUAL_KEY; 2] = [VK_LWIN, VK_RWIN];
    let is = |wanted: VIRTUAL_KEY| key.vkCode == u32::from(wanted.0);
    // SAFETY: takes no pointers.
    let is_held = |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(key.0.into()) } < 0;
    let is_alt_gr = is(VK_RMENU) && is_held(VK_LCONTROL);
    ALT.into_iter().any(is) && !is_alt_gr
        || is(VK_TAB) && key.flags.contains(LLKHF_ALTDOWN)
        || WINDOWS.into_iter().any(|key| is(key) || is_held(key))
}

/// Other programs, such as an on-screen keyboard or remote control, act for
/// the user. Only our own input is left out.
fn is_our_input(injected: bool, tag: usize) -> bool {
    injected && tag == INPUT_TAG as usize
}

unsafe extern "system" fn on_key(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: Windows passes this structure for keyboard events.
        let key = unsafe { &*(data.0 as *const KBDLLHOOKSTRUCT) };
        if !is_our_input(key.flags.contains(LLKHF_INJECTED), key.dwExtraInfo) {
            let escape = key.vkCode == u32::from(VK_ESCAPE.0);
            let input = match message.0 as u32 {
                WM_KEYDOWN | WM_SYSKEYDOWN => Some(UserInput::KeyDown {
                    escape,
                    switches: switches_apps(key),
                }),
                WM_KEYUP | WM_SYSKEYUP => Some(UserInput::KeyUp { escape }),
                _ => None,
            };
            if let Some(input) = input {
                // SAFETY: takes no arguments.
                report(input, is_ours(unsafe { GetForegroundWindow() }));
            }
        }
    }
    // SAFETY: passes on exactly what Windows gave us.
    unsafe { CallNextHookEx(None, code, message, data) }
}

fn pointer_input(message: u32, at: POINT) -> Option<UserInput> {
    let at = Point::new(at.x.into(), at.y.into());
    let down = |button| Some(UserInput::ButtonDown { button, at });
    let up = |button| Some(UserInput::ButtonUp { button, at });
    match message {
        WM_MOUSEMOVE => Some(UserInput::PointerMoved(at)),
        WM_LBUTTONDOWN => down(Some(MouseButton::Left)),
        WM_RBUTTONDOWN => down(Some(MouseButton::Right)),
        WM_MBUTTONDOWN | WM_XBUTTONDOWN => down(None),
        WM_LBUTTONUP => up(Some(MouseButton::Left)),
        WM_RBUTTONUP => up(Some(MouseButton::Right)),
        WM_MBUTTONUP | WM_XBUTTONUP => up(None),
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => Some(UserInput::Wheel),
        _ => None,
    }
}

unsafe extern "system" fn on_mouse(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: Windows passes this structure for mouse events.
        let mouse = unsafe { &*(data.0 as *const MSLLHOOKSTRUCT) };
        if !is_our_input(mouse.flags & LLMHF_INJECTED != 0, mouse.dwExtraInfo)
            && let Some(input) = pointer_input(message.0 as u32, mouse.pt)
        {
            // SAFETY: takes no pointers.
            report(input, is_ours(unsafe { WindowFromPoint(mouse.pt) }));
        }
    }
    // SAFETY: passes on exactly what Windows gave us.
    unsafe { CallNextHookEx(None, code, message, data) }
}
