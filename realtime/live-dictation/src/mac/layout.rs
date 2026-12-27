//! Which key gives which character: key codes are places on the keyboard, and layouts differ.

use std::ffi::c_void;

use objc2_core_foundation::{CFData, CFString};

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: &'static CFString;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> *const c_void;
    fn TISCopyCurrentASCIICapableKeyboardLayoutInputSource() -> *const c_void;
    fn TISGetInputSourceProperty(source: *const c_void, key: *const CFString) -> *const c_void;
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(
        layout: *const u8,
        key: u16,
        action: u16,
        modifiers: u32,
        keyboard: u32,
        options: u32,
        dead: *mut u32,
        room: usize,
        length: *mut usize,
        text: *mut u16,
    ) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(object: *const c_void);
}

const DISPLAY: u16 = 3;
const NO_DEAD_KEYS: u32 = 1;
/// `cmdKey` as `UCKeyTranslate` wants it.
const COMMAND: u32 = 1;
/// Character keys are below this.
const KEYS: u16 = 0x33;

/// The key for `wanted` in the layout of `source`, which is released.
fn search(source: *const c_void, wanted: char, modifiers: u32) -> Option<u16> {
    if source.is_null() {
        return None;
    }
    // SAFETY: the source is ours to release, and its layout lives until then.
    unsafe {
        let data: *const CFData =
            TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData).cast();
        let found = data.as_ref().and_then(|layout| {
            (0..KEYS).find(|&key| {
                let (mut dead, mut length, mut text) = (0, 0, [0u16; 4]);
                let status = UCKeyTranslate(
                    layout.byte_ptr(),
                    key,
                    DISPLAY,
                    modifiers,
                    LMGetKbdType().into(),
                    NO_DEAD_KEYS,
                    &mut dead,
                    text.len(),
                    &mut length,
                    text.as_mut_ptr(),
                );
                let mut one = [0; 2];
                status == 0 && text.get(..length) == Some(&*wanted.encode_utf16(&mut one))
            })
        });
        CFRelease(source);
        found
    }
}

/// The key with this Latin letter, digit or sign. Only for the main thread.
pub fn key_of(wanted: char) -> Option<u16> {
    // SAFETY: no arguments; the source goes to `search`.
    let source = unsafe { TISCopyCurrentASCIICapableKeyboardLayoutInputSource() };
    search(source, wanted.to_ascii_lowercase(), 0)
}

/// The key that is `wanted` while Cmd is held: a Russian layout turns Latin then, and some turn
/// QWERTY. Only for the main thread.
pub fn key_with_command(wanted: char) -> Option<u16> {
    // SAFETY: as above.
    let source = unsafe { TISCopyCurrentKeyboardLayoutInputSource() };
    search(source, wanted, COMMAND).or_else(|| key_of(wanted))
}
