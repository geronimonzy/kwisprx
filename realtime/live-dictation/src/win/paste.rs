//! Clipboard, synthetic paste keys, clipboard restore. Runs on its own thread.

use crate::lang::tr;
use std::time::{Duration, Instant};

use windows::{
    Win32::{
        Foundation::{GlobalFree, HANDLE, HGLOBAL},
        System::{
            DataExchange::{
                CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
                GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW,
                SetClipboardData,
            },
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
        },
        UI::Input::KeyboardAndMouse::*,
    },
    core::w,
};

use crate::{
    config::PasteMethod,
    hotkey::{held, send},
};

fn in_clipboard() -> &'static str {
    tr(
        "Could not paste: the text is on the clipboard",
        "Не вставилось: текст в буфере обмена",
    )
}
fn no_clipboard() -> &'static str {
    tr("The clipboard is not available", "Буфер обмена недоступен")
}

/// How long held modifiers are waited out before giving up.
const MODIFIER_LIMIT: Duration = Duration::from_secs(5);
/// The target reads the clipboard some time after the keys, and nothing tells when.
const READ: Duration = Duration::from_millis(600);
/// More than this is not kept.
const LARGEST: usize = 64 << 20;
const TEXT: u32 = 13;

type Contents = Vec<(u32, Vec<u8>)>;

/// What the paste thread is asked for.
pub enum Job {
    /// Into the window with the focus, for dictation so-and-so.
    Paste(u64, String, PasteMethod),
    /// To the clipboard only, at the user's wish.
    Copy(String),
}

/// The clipboard, closed when dropped.
struct Open;

impl Open {
    /// Another program may hold it for a moment.
    fn new() -> Result<Self, String> {
        let deadline = Instant::now() + Duration::from_secs(1);
        loop {
            // SAFETY: no window; paired with the close in `drop`.
            match unsafe { OpenClipboard(None) } {
                Ok(()) => return Ok(Self),
                Err(error) if Instant::now() > deadline => {
                    return Err(format!("clipboard: {}", error.message()));
                }
                Err(_) => std::thread::sleep(Duration::from_millis(10)),
            }
        }
    }

    /// Everything that is kept as plain memory. Bitmaps are there as DIB too, and Windows
    /// makes the other handles from those by itself.
    fn read(&self) -> Result<Contents, String> {
        let mut contents = Vec::new();
        let (mut format, mut total) = (0, 0);
        loop {
            // SAFETY: the clipboard is open; a locked block is valid for its size.
            unsafe {
                format = EnumClipboardFormats(format);
                if format == 0 {
                    return Ok(contents);
                }
                // Bitmap, metafiles, palette, owner display and private handles.
                if matches!(format, 2 | 3 | 9 | 14 | 0x80..=0x8e | 0x200..=0x3ff) {
                    continue;
                }
                let Ok(data) = GetClipboardData(format) else {
                    continue;
                };
                let block = HGLOBAL(data.0);
                let size = GlobalSize(block);
                total += size;
                if total > LARGEST {
                    return Err("the clipboard holds too much to be kept".into());
                }
                let start = GlobalLock(block);
                if start.is_null() {
                    continue;
                }
                contents.push((
                    format,
                    std::slice::from_raw_parts(start.cast::<u8>(), size).to_vec(),
                ));
                let _ = GlobalUnlock(block);
            }
        }
    }

    fn write(&self, contents: &Contents) -> Result<(), String> {
        let text = |e: windows::core::Error| format!("clipboard: {}", e.message());
        // SAFETY: the clipboard is open; a block belongs to Windows once it is set, and to
        // us if setting it fails.
        unsafe {
            EmptyClipboard().map_err(text)?;
            for (format, bytes) in contents {
                let block = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)).map_err(text)?;
                let start = GlobalLock(block);
                if start.is_null() {
                    let _ = GlobalFree(Some(block));
                    return Err("clipboard: no memory".into());
                }
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), start.cast(), bytes.len());
                let _ = GlobalUnlock(block);
                if let Err(error) = SetClipboardData(*format, Some(HANDLE(block.0))) {
                    let _ = GlobalFree(Some(block));
                    return Err(text(error));
                }
            }
        }
        Ok(())
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: opened by `new`.
        let _ = unsafe { CloseClipboard() };
    }
}

/// `hidden` text stays out of the clipboard history and other devices.
fn text_contents(text: &str, hidden: bool) -> Contents {
    let wide = text.replace("\r\n", "\n").replace('\n', "\r\n");
    let bytes = |wide: &str| {
        (wide.encode_utf16().chain([0]))
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<u8>>()
    };
    let mut contents = vec![(TEXT, bytes(&wide))];
    if hidden {
        contents.extend(hints());
    }
    contents
}

fn hints() -> Contents {
    // SAFETY: constant names; the same name always gives the same number.
    let formats = unsafe {
        [
            RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")),
            RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")),
            RegisterClipboardFormatW(w!("CanUploadToCloudClipboard")),
        ]
    };
    (formats.into_iter().filter(|&f| f != 0))
        .map(|format| (format, vec![0; 4]))
        .collect()
}

fn sequence() -> u32 {
    // SAFETY: no arguments.
    unsafe { GetClipboardSequenceNumber() }
}

/// Down and up.
fn keys(method: PasteMethod) -> Vec<(VIRTUAL_KEY, bool)> {
    let chord: &[VIRTUAL_KEY] = match method {
        PasteMethod::ShiftInsert => &[VK_SHIFT, VK_INSERT],
        PasteMethod::CtrlV => &[VK_CONTROL, VK_V],
        PasteMethod::CtrlShiftV => &[VK_CONTROL, VK_SHIFT, VK_V],
        // Cmd+V is for macOS: the settings of this system never hold it.
        PasteMethod::CmdV | PasteMethod::None => &[],
    };
    (chord.iter().map(|&k| (k, true)))
        .chain(chord.iter().rev().map(|&k| (k, false)))
        .collect()
}

fn modifiers_released() -> bool {
    let deadline = Instant::now() + MODIFIER_LIMIT;
    while [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
        .into_iter()
        .any(held)
    {
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    true
}

pub struct Paster;

impl Paster {
    pub fn new() -> Self {
        Self
    }

    /// The error is the short message for the overlay.
    pub fn paste(&mut self, text: &str, method: PasteMethod) -> Result<(), String> {
        let report = |e: String| {
            log::error!("{e}");
            no_clipboard().to_string()
        };
        let put = |contents: &Contents| Open::new()?.write(contents);
        if method == PasteMethod::None {
            return put(&text_contents(text, false)).map_err(report);
        }
        let saved = {
            let open = Open::new().map_err(report)?;
            let saved = open.read();
            open.write(&text_contents(text, true)).map_err(report)?;
            saved
        };
        let ours = sequence();
        // The text stays for a manual paste, this time as an ordinary entry.
        let keep = |message: &str| {
            let _ = put(&text_contents(text, false));
            Err(message.to_string())
        };
        if !modifiers_released() {
            return keep(tr(
                "Keys are still held: the text is on the clipboard",
                "Клавиши не отпущены: текст в буфере обмена",
            ));
        }
        if !send(&keys(method)) {
            log::error!("the paste keys were refused");
            return keep(in_clipboard());
        }
        std::thread::sleep(READ);
        match saved {
            // Something else was copied meanwhile: leave it alone.
            _ if sequence() != ours => {}
            Ok(mut saved) => {
                saved.extend(hints());
                if let Err(error) = put(&saved) {
                    log::warn!("not restored: {error}");
                }
            }
            Err(error) => {
                log::warn!("not restored: {error}");
                let _ = put(&text_contents(text, false));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pressed_key_is_released() {
        for method in [
            PasteMethod::ShiftInsert,
            PasteMethod::CtrlV,
            PasteMethod::CtrlShiftV,
        ] {
            let mut down = Vec::new();
            for (key, pressed) in keys(method) {
                if pressed {
                    down.push(key);
                } else {
                    assert_eq!(down.pop(), Some(key));
                }
            }
            assert!(down.is_empty(), "{method:?}");
        }
    }

    #[test]
    fn text_is_utf16_with_windows_line_ends() {
        let contents = text_contents("Да\nнет", false);
        let wide: Vec<u16> = contents[0]
            .1
            .as_chunks()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b))
            .collect();
        assert_eq!(String::from_utf16(&wide).unwrap(), "Да\r\nнет\0");
    }
}
