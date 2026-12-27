//! Who has the keyboard. An app without a Dock icon must take it for its window, and give it
//! back when the window closes: macOS would leave it with nobody.

use std::cell::RefCell;

use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSRunningApplication, NSWorkspace,
};

thread_local! {
    static BEFORE: RefCell<Option<Retained<NSRunningApplication>>> = const { RefCell::new(None) };
}

/// Notes the program in front, which is about to be covered by our window.
pub fn remember() {
    let ours = NSRunningApplication::currentApplication();
    let front = NSWorkspace::sharedWorkspace().frontmostApplication();
    if let Some(front) = front.filter(|front| *front != ours) {
        BEFORE.set(Some(front));
    }
}

/// Brings that program back, unless the user has gone elsewhere meanwhile.
pub fn give_back() {
    let (Some(before), Some(main)) = (BEFORE.take(), MainThreadMarker::new()) else {
        return;
    };
    let ours = NSApplication::sharedApplication(main);
    if ours.isActive() {
        // macOS lets a program come forward only if the one in front agrees.
        ours.yieldActivationToApplication(&before);
        before.activateWithOptions(NSApplicationActivationOptions::empty());
    }
}
