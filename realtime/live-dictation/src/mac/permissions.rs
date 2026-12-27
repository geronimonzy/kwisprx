//! What the user has to allow in System Settings: the microphone, and pressing Cmd+V in other
//! programs, which macOS counts as accessibility.

use std::process::Command;

use block2::RcBlock;
use objc2::{class, msg_send, runtime::Bool};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFString, kCFBooleanTrue};
use objc2_foundation::NSString;

use crate::config::PasteMethod;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    static kAXTrustedCheckOptionPrompt: &'static CFString;
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: *const CFDictionary) -> u8;
}

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVMediaTypeAudio: &'static NSString;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Microphone {
    Allowed,
    /// macOS asks at the first dictation.
    NotAsked,
    Refused,
}

pub fn microphone() -> Microphone {
    // SAFETY: a class method that takes a constant string and returns an integer.
    let status: isize = unsafe {
        msg_send![class!(AVCaptureDevice), authorizationStatusForMediaType: AVMediaTypeAudio]
    };
    match status {
        0 => Microphone::NotAsked,
        3 => Microphone::Allowed,
        _ => Microphone::Refused,
    }
}

/// Shows the question of macOS; the answer is looked up at the next dictation.
pub fn ask_for_microphone() {
    let answered =
        RcBlock::new(|allowed: Bool| log::info!("microphone allowed: {}", allowed.as_bool()));
    // SAFETY: the method copies the block and calls it once.
    unsafe {
        msg_send![
            class!(AVCaptureDevice),
            requestAccessForMediaType: AVMediaTypeAudio,
            completionHandler: &*answered
        ]
    }
}

/// Whether the app may press keys for the user.
pub fn may_paste() -> bool {
    // SAFETY: no arguments.
    unsafe { AXIsProcessTrusted() != 0 }
}

/// Something to allow, or the app cannot do its work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    Microphone,
    Paste,
}

pub fn missing(paste: PasteMethod) -> Vec<Missing> {
    let mut missing = Vec::new();
    if microphone() == Microphone::Refused {
        missing.push(Missing::Microphone);
    }
    if paste != PasteMethod::None && !may_paste() {
        missing.push(Missing::Paste);
    }
    missing
}

/// Opens the page of System Settings where the switch is.
pub fn open(missing: Missing) {
    let page = match missing {
        Missing::Microphone => "Privacy_Microphone",
        Missing::Paste => {
            // The question is what puts the app into the list there.
            // SAFETY: a constant key; the dictionary lives through the call.
            unsafe {
                let yes = kCFBooleanTrue.expect("a constant");
                let options = CFDictionary::<CFString, CFBoolean>::from_slices(
                    &[kAXTrustedCheckOptionPrompt],
                    &[yes],
                );
                AXIsProcessTrustedWithOptions(options.as_opaque());
            }
            "Privacy_Accessibility"
        }
    };
    let page = format!("x-apple.systempreferences:com.apple.preference.security?{page}");
    match Command::new("open").arg(page).spawn() {
        // Waited for, so that it does not stay behind as a zombie.
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(error) => log::error!("cannot open System Settings: {error}"),
    }
}
