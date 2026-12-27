//! A global hotkey with press and release through Carbon, which needs no permission. The key
//! itself never reaches other programs.

use std::{cell::RefCell, ffi::c_void, sync::mpsc, time::Instant};

use dispatch2::DispatchQueue;

use crate::{
    app::{Event, Sender},
    keys::Hotkey,
    layout,
    state::Input,
    trf,
};

pub enum Command {
    /// Use this key from now on; the old one stays if it cannot be had.
    Set(String),
    /// Give the key up while a new one is being captured, so that the press
    /// reaches the settings window and starts nothing.
    Suspend,
    Resume,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct EventHotKeyID {
    signature: u32,
    id: u32,
}

#[repr(C)]
struct EventTypeSpec {
    class: u32,
    kind: u32,
}

type Handler = unsafe extern "C" fn(*const c_void, *const c_void, *mut c_void) -> i32;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> *const c_void;
    fn GetEventKind(event: *const c_void) -> u32;
    fn InstallEventHandler(
        target: *const c_void,
        handler: Handler,
        count: usize,
        events: *const EventTypeSpec,
        data: *mut c_void,
        installed: *mut *const c_void,
    ) -> i32;
    fn RegisterEventHotKey(
        key: u32,
        modifiers: u32,
        id: EventHotKeyID,
        target: *const c_void,
        options: u32,
        registered: *mut *const c_void,
    ) -> i32;
    fn UnregisterEventHotKey(registered: *const c_void) -> i32;
}

const KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
const PRESSED: u32 = 5;
const RELEASED: u32 = 6;

const COMMAND_KEY: u32 = 1 << 8;
const SHIFT_KEY: u32 = 1 << 9;
const OPTION_KEY: u32 = 1 << 11;
const CONTROL_KEY: u32 = 1 << 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Combination {
    key: u32,
    modifiers: u32,
}

/// Lives on the main thread, where Carbon reports.
struct State {
    wanted: Option<Combination>,
    /// Null while the key is given up.
    registered: *const c_void,
    origin: Instant,
    sender: Sender,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// The keys that are in the same place in every layout.
fn fixed(code: i32) -> Option<u32> {
    const FUNCTION: [u32; 20] = [
        0x7a, 0x78, 0x63, 0x76, 0x60, 0x61, 0x62, 0x64, 0x65, 0x6d, 0x67, 0x6f, 0x69, 0x6b, 0x71,
        0x6a, 0x40, 0x4f, 0x50, 0x5a,
    ];
    Some(match code {
        f @ 0x0100_0030..=0x0100_0043 => FUNCTION[(f - 0x0100_0030) as usize],
        0x20 => 0x31,
        // Where a PC keyboard has Insert, Apple's has Help.
        0x0100_0006 => 0x72,
        0x0100_0010 => 0x73,
        0x0100_0011 => 0x77,
        0x0100_0016 => 0x74,
        0x0100_0017 => 0x79,
        0x0100_0055 => 0x6e,
        _ => return None,
    })
}

/// The Mac key for a Qt code.
fn combination(hotkey: Hotkey) -> Option<Combination> {
    let code = hotkey.code & 0x01ff_ffff;
    let character = || {
        // Plus is the key of the equals sign.
        let c = match u8::try_from(code).ok()? {
            b'+' => '=',
            c => c.into(),
        };
        layout::key_of(c).map(u32::from)
    };
    let modifiers = [
        (0x0200_0000, SHIFT_KEY),
        (0x0400_0000, CONTROL_KEY),
        (0x0800_0000, OPTION_KEY),
        (0x1000_0000, COMMAND_KEY),
    ];
    Some(Combination {
        key: fixed(code).or_else(character)?,
        modifiers: (modifiers.iter())
            .filter(|(bit, _)| hotkey.code & bit != 0)
            .map(|(_, key)| key)
            .sum(),
    })
}

fn register(combination: Combination) -> Option<*const c_void> {
    let id = EventHotKeyID {
        signature: u32::from_be_bytes(*b"kwis"),
        id: 1,
    };
    let mut registered = std::ptr::null();
    // SAFETY: numbers and a pointer that lives through the call.
    let status = unsafe {
        RegisterEventHotKey(
            combination.key,
            combination.modifiers,
            id,
            GetApplicationEventTarget(),
            0,
            &mut registered,
        )
    };
    if status != 0 {
        log::warn!("the hotkey was refused: {status}");
    }
    (status == 0).then_some(registered)
}

impl State {
    fn give_up(&mut self) {
        let registered = std::mem::replace(&mut self.registered, std::ptr::null());
        if !registered.is_null() {
            // SAFETY: made by `register` and used no more.
            unsafe { UnregisterEventHotKey(registered) };
        }
    }

    fn resume(&mut self) {
        if self.registered.is_null()
            && let Some(registered) = self.wanted.and_then(register)
        {
            self.registered = registered;
        }
    }

    fn set(&mut self, spec: String) {
        let found = spec.parse::<Hotkey>().ok().and_then(combination);
        // One program cannot have a key twice.
        self.give_up();
        let result = match found.and_then(|f| Some((f, register(f)?))) {
            Some((found, registered)) => {
                self.wanted = Some(found);
                self.registered = registered;
                log::info!("hotkey {spec} set");
                Ok(())
            }
            None => {
                self.resume();
                Err(trf!(
                    "The hotkey {spec} is not available",
                    "Горячая клавиша {spec} недоступна"
                ))
            }
        };
        let _ = self.sender.unbounded_send(Event::Hotkey {
            spec,
            result,
            registered: !self.registered.is_null(),
        });
    }
}

unsafe extern "C" fn on_key(_: *const c_void, event: *const c_void, _: *mut c_void) -> i32 {
    // SAFETY: Carbon passes a valid event.
    let kind = unsafe { GetEventKind(event) };
    STATE.with_borrow(|state| {
        if let Some(state) = state {
            let at = state.origin.elapsed();
            let input = if kind == PRESSED {
                Input::KeyDown { at }
            } else {
                Input::KeyUp { at }
            };
            let _ = state.sender.unbounded_send(Event::Input(input));
        }
    });
    0
}

fn on_main(change: impl FnOnce(&mut State) + Send + 'static) {
    DispatchQueue::main().exec_async(move || {
        STATE.with_borrow_mut(|state| {
            if let Some(state) = state {
                change(state);
            }
        });
    });
}

/// Reports presses of `spec` until the process ends. Every `Set` is answered with
/// `Event::Hotkey`.
pub fn spawn(spec: String, origin: Instant, sender: Sender) -> mpsc::Sender<Command> {
    // Runs with the app's loop, which is not there yet.
    DispatchQueue::main().exec_async(move || {
        let events = [PRESSED, RELEASED].map(|kind| EventTypeSpec {
            class: KEYBOARD,
            kind,
        });
        // SAFETY: the handler is a function and stays for the life of the process.
        let status = unsafe {
            InstallEventHandler(
                GetApplicationEventTarget(),
                on_key,
                events.len(),
                events.as_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if status != 0 {
            log::error!("no hotkeys: {status}");
        }
        let mut state = State {
            wanted: None,
            registered: std::ptr::null(),
            origin,
            sender,
        };
        state.set(spec);
        STATE.set(Some(state));
    });
    let (commands, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        for command in receiver {
            on_main(move |state| match command {
                Command::Set(spec) => state.set(spec),
                Command::Suspend => state.give_up(),
                Command::Resume => state.resume(),
            });
        }
    });
    commands
}

/// The key ends with the process.
pub fn unregister() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_become_mac_keys() {
        let of = |spec: &str| combination(spec.parse().unwrap());
        assert_eq!(of("F9").unwrap().key, 0x65);
        assert_eq!(of("F20").unwrap().key, 0x5a);
        assert_eq!(of("Alt+Space").unwrap().key, 0x31);
        let all = of("Ctrl+Alt+Shift+Meta+Home").unwrap();
        assert_eq!((all.key, all.modifiers), (0x73, 0x1b00));
        // Apple's keyboards have no such keys.
        for spec in ["F21", "F35", "Pause", "ScrollLock", "Print"] {
            assert!(of(spec).is_none(), "{spec}");
        }
    }
}
