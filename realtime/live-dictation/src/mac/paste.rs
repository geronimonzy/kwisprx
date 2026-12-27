//! Clipboard, a synthetic Cmd+V, clipboard restore. Runs on its own thread.

use std::time::{Duration, Instant};

use dispatch2::DispatchQueue;
use objc2::{
    msg_send,
    rc::{Retained, autoreleasepool},
    runtime::ProtocolObject,
    sel,
};
use objc2_app_kit::{
    NSPasteboard, NSPasteboardContentsOptions, NSPasteboardItem, NSPasteboardTypeString,
    NSPasteboardWriting,
};
use objc2_core_graphics::{
    CGEvent, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation,
};
use objc2_foundation::{NSArray, NSData, NSString};

use crate::{config::PasteMethod, lang::tr, layout, permissions};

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
/// Clipboard managers leave alone what carries these; see nspasteboard.org.
const HINTS: [&str; 2] = [
    "org.nspasteboard.TransientType",
    "org.nspasteboard.ConcealedType",
];
/// The key of V in the usual layouts.
const V: u16 = 9;

/// For each item its types with their data.
type Contents = Vec<Vec<(String, Vec<u8>)>>;

/// What the paste thread is asked for.
pub enum Job {
    /// Into the window with the focus, for dictation so-and-so.
    Paste(u64, String, PasteMethod),
    /// To the clipboard only, at the user's wish.
    Copy(String),
}

/// Whether macOS would show its question, or refuse, when a program reads what another copied.
fn guarded(board: &NSPasteboard) -> bool {
    const ASK: isize = 1;
    const DENY: isize = 3;
    // SAFETY: the property is an integer, and exists since macOS 15.4.
    unsafe {
        let known: bool = msg_send![board, respondsToSelector: sel!(accessBehavior)];
        known && matches!(msg_send![board, accessBehavior], ASK | DENY)
    }
}

/// Everything on the clipboard, in every form it is offered in.
fn read(board: &NSPasteboard) -> Result<Contents, String> {
    if guarded(board) {
        return Err("macOS guards the clipboard".into());
    }
    let (mut contents, mut total, mut offered) = (Contents::new(), 0, false);
    for item in board.pasteboardItems().iter().flatten() {
        let mut kept = Vec::new();
        for kind in item.types() {
            offered = true;
            let Some(data) = item.dataForType(&kind) else {
                continue;
            };
            total += data.len();
            if total > LARGEST {
                return Err("the clipboard holds too much to be kept".into());
            }
            kept.push((kind.to_string(), data.to_vec()));
        }
        if !kept.is_empty() {
            contents.push(kept);
        }
    }
    if offered && contents.is_empty() {
        return Err("the clipboard cannot be read".into());
    }
    Ok(contents)
}

/// Replaces the clipboard for a while: `hidden` from the clipboard history, and kept off the
/// user's other devices.
fn write_hidden(board: &NSPasteboard, contents: &Contents) -> Result<(), String> {
    board.prepareForNewContentsWithOptions(NSPasteboardContentsOptions::CurrentHostOnly);
    let items: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = (contents.iter())
        .map(|kinds| {
            let item = NSPasteboardItem::new();
            for (kind, data) in kinds {
                item.setData_forType(&NSData::with_bytes(data), &NSString::from_str(kind));
            }
            for hint in HINTS {
                item.setData_forType(&NSData::new(), &NSString::from_str(hint));
            }
            ProtocolObject::from_retained(item)
        })
        .collect();
    if items.is_empty() || board.writeObjects(&NSArray::from_retained_slice(&items)) {
        Ok(())
    } else {
        Err("the clipboard was refused".into())
    }
}

/// An ordinary entry, as if the user had copied it.
fn write_text(board: &NSPasteboard, text: &str) -> Result<(), String> {
    board.clearContents();
    // SAFETY: a constant.
    if board.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString }) {
        Ok(())
    } else {
        Err("the clipboard was refused".into())
    }
}

fn hidden_text(text: &str) -> Contents {
    vec![vec![(
        "public.utf8-plain-text".into(),
        text.as_bytes().to_vec(),
    )]]
}

fn modifiers_released() -> bool {
    let deadline = Instant::now() + MODIFIER_LIMIT;
    let held = CGEventFlags::MaskCommand
        | CGEventFlags::MaskShift
        | CGEventFlags::MaskControl
        | CGEventFlags::MaskAlternate;
    while CGEventSource::flags_state(CGEventSourceStateID::CombinedSessionState).intersects(held) {
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    true
}

/// The key that pastes in the layout of the moment.
fn paste_key() -> u16 {
    let mut key = None;
    DispatchQueue::main().exec_sync(|| key = layout::key_with_command('v'));
    key.unwrap_or(V)
}

fn press_paste() -> bool {
    // Its own state: what the user holds does not mix in.
    let source = CGEventSource::new(CGEventSourceStateID::Private);
    let key = paste_key();
    let events: Option<Vec<_>> = [true, false]
        .map(|down| CGEvent::new_keyboard_event(source.as_deref(), key, down))
        .into_iter()
        .collect();
    let Some(events) = events else { return false };
    for event in &events {
        CGEvent::set_flags(Some(event), CGEventFlags::MaskCommand);
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(event));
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
        autoreleasepool(|_| paste(&NSPasteboard::generalPasteboard(), text, method))
    }
}

fn paste(board: &NSPasteboard, text: &str, method: PasteMethod) -> Result<(), String> {
    let report = |e: String| {
        log::error!("{e}");
        no_clipboard().to_string()
    };
    if method == PasteMethod::None {
        return write_text(board, text).map_err(report);
    }
    if !permissions::may_paste() {
        write_text(board, text).map_err(report)?;
        return Err(tr(
            "The text is on the clipboard: macOS does not let kwisprx paste it yet. Open the settings of kwisprx to allow it",
            "Текст в буфере обмена: macOS пока не даёт kwisprx вставлять его. Откройте настройки kwisprx, чтобы разрешить",
        )
        .into());
    }
    let saved = read(board);
    write_hidden(board, &hidden_text(text)).map_err(report)?;
    let ours = board.changeCount();
    // The text stays for a manual paste, this time as an ordinary entry.
    let keep = |message: &str| {
        let _ = write_text(board, text);
        Err(message.to_string())
    };
    if !modifiers_released() {
        return keep(tr(
            "Keys are still held: the text is on the clipboard",
            "Клавиши не отпущены: текст в буфере обмена",
        ));
    }
    if !press_paste() {
        log::error!("the paste keys were refused");
        return keep(in_clipboard());
    }
    std::thread::sleep(READ);
    match saved {
        // Something else was copied meanwhile: leave it alone.
        _ if board.changeCount() != ours => {}
        Ok(saved) => {
            if let Err(error) = write_hidden(board, &saved) {
                log::warn!("not restored: {error}");
            }
        }
        Err(error) => {
            log::warn!("not restored: {error}");
            let _ = write_text(board, text);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One of our own, so that the user's clipboard is left alone.
    struct Board(Retained<NSPasteboard>);

    impl Drop for Board {
        fn drop(&mut self) {
            // SAFETY: takes nothing and returns nothing; nobody uses the board any more.
            unsafe { msg_send![&self.0, releaseGlobally] }
        }
    }

    #[test]
    fn every_form_of_the_old_contents_comes_back() {
        let board = Board(NSPasteboard::pasteboardWithUniqueName());
        let board = &*board.0;
        let old = vec![
            vec![
                ("public.utf8-plain-text".to_owned(), b"old".to_vec()),
                ("public.html".to_owned(), b"<b>old</b>".to_vec()),
            ],
            vec![("public.png".to_owned(), vec![0, 1, 2])],
        ];
        write_hidden(board, &old).unwrap();
        let saved = read(board).unwrap();
        write_hidden(board, &hidden_text("Да\nнет")).unwrap();
        let shown = read(board).unwrap();
        let has = |kinds: &[(String, Vec<u8>)], kind: &str| kinds.iter().any(|(k, _)| k == kind);
        assert!(HINTS.iter().all(|hint| has(&shown[0], hint)));
        // SAFETY: a constant.
        let text = board.stringForType(unsafe { NSPasteboardTypeString });
        assert_eq!(text.unwrap().to_string(), "Да\nнет");
        write_hidden(board, &saved).unwrap();
        let back = read(board).unwrap();
        assert_eq!(back.len(), 2);
        for (item, was) in back.iter().zip(&old) {
            assert!(was.iter().all(|kind| item.contains(kind)), "{item:?}");
        }
    }

    #[test]
    fn a_text_of_the_user_is_an_ordinary_entry() {
        let board = Board(NSPasteboard::pasteboardWithUniqueName());
        paste(&board.0, "x", PasteMethod::None).unwrap();
        let entry = read(&board.0).unwrap();
        let hinted = (entry[0].iter()).any(|(kind, _)| HINTS.contains(&kind.as_str()));
        assert!(!hinted);
    }
}
