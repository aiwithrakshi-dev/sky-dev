//! Finds the key for a character on the user's keyboard layout.

use std::{
    collections::HashMap,
    ffi::c_void,
    ptr::{self, NonNull},
};

use dispatch2::DispatchQueue;
use objc2_core_foundation::{CFData, CFRetained, CFString, CFType};
use objc2_core_graphics::CGKeyCode;

/// Keys above this are the number pad and others that shortcuts do not use.
const LAST_KEY: CGKeyCode = 50;
/// "What would this key type?", from Apple's Unicode Utilities.
const DISPLAY: u16 = 3;
const NO_DEAD_KEYS: u32 = 1;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C-unwind" {
    static kTISPropertyUnicodeKeyLayoutData: &'static CFString;

    fn TISCopyCurrentASCIICapableKeyboardLayoutInputSource() -> Option<NonNull<CFType>>;
    fn TISGetInputSourceProperty(source: &CFType, name: &CFString) -> Option<NonNull<CFData>>;
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(
        layout: *const c_void,
        key: u16,
        action: u16,
        modifiers: u32,
        keyboard: u32,
        options: u32,
        dead_keys: *mut u32,
        most: usize,
        length: *mut usize,
        text: *mut u16,
    ) -> i32;
}

/// The keys that type a character by themselves. For layouts without Latin
/// letters this is the Latin one macOS also uses for shortcuts. Empty if macOS
/// does not say.
pub fn keys() -> HashMap<char, CGKeyCode> {
    let mut keys = HashMap::new();
    // These functions end the app if they are called anywhere else.
    DispatchQueue::main().exec_sync(|| keys = read());
    keys
}

fn read() -> HashMap<char, CGKeyCode> {
    let mut keys = HashMap::new();
    // SAFETY: this is the main thread. The source is ours to release, and its
    // layout lives as long as it does.
    unsafe {
        let Some(source) = TISCopyCurrentASCIICapableKeyboardLayoutInputSource() else {
            return keys;
        };
        let source = CFRetained::from_raw(source);
        let Some(layout) = TISGetInputSourceProperty(&source, kTISPropertyUnicodeKeyLayoutData)
        else {
            return keys;
        };
        let layout = layout.as_ref().byte_ptr().cast::<c_void>();
        let keyboard = u32::from(LMGetKbdType());
        for key in 0..=LAST_KEY {
            let (mut dead_keys, mut length, mut text) = (0, 0, [0; 4]);
            let status = UCKeyTranslate(
                layout,
                key,
                DISPLAY,
                0,
                keyboard,
                NO_DEAD_KEYS,
                ptr::from_mut(&mut dead_keys),
                text.len(),
                ptr::from_mut(&mut length),
                text.as_mut_ptr(),
            );
            let typed = String::from_utf16_lossy(text.get(..length).unwrap_or_default());
            let mut characters = typed.chars();
            if let (0, Some(character), None) = (status, characters.next(), characters.next())
                && !character.is_control()
            {
                keys.entry(character).or_insert(key);
            }
        }
    }
    keys
}
