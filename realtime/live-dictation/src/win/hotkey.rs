//! A global hotkey with press and release through a low-level keyboard hook: `RegisterHotKey`
//! tells nothing about the release. The key itself never reaches other programs.

use crate::trf;
use std::{
    sync::{Mutex, mpsc},
    time::Instant,
};

use windows::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    UI::{
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::{
            CallNextHookEx, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, MSG, SetWindowsHookExW,
            WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
        },
    },
};

use crate::{
    app::{Event, Sender},
    keys::Hotkey,
    state::Input,
};

/// Marks the keys this app presses, which the hook lets through.
pub const OURS: usize = 0x6b77_6973;
/// Belongs to no key. Pressed while Alt or Win is held, it keeps their release from opening
/// a menu.
const NOTHING: VIRTUAL_KEY = VIRTUAL_KEY(0xe8);

pub enum Command {
    /// Use this key from now on; the old one stays if it cannot be had.
    Set(String),
    /// Give the key up while a new one is being captured, so that the press
    /// reaches the settings window and starts nothing.
    Suspend,
    Resume,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Combination {
    key: u16,
    ctrl: bool,
    shift: bool,
    alt: bool,
    win: bool,
}

struct State {
    wanted: Option<Combination>,
    suspended: bool,
    /// Held now: its repeats and its release are ours too.
    down: bool,
    origin: Instant,
    sender: Sender,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// The Windows key for a Qt code.
fn combination(hotkey: Hotkey) -> Option<Combination> {
    let code = hotkey.code;
    let has = |bit: i32| code & bit != 0;
    let key = match code & 0x01ff_ffff {
        // Letters and digits are their own virtual keys.
        c @ (0x30..=0x39 | 0x41..=0x5a) => c as u16,
        f @ 0x0100_0030..=0x0100_0047 => VK_F1.0 + (f - 0x0100_0030) as u16,
        0x20 => VK_SPACE.0,
        0x0100_0008 => VK_PAUSE.0,
        0x0100_0026 => VK_SCROLL.0,
        0x0100_0006 => VK_INSERT.0,
        0x0100_0010 => VK_HOME.0,
        0x0100_0011 => VK_END.0,
        0x0100_0016 => VK_PRIOR.0,
        0x0100_0017 => VK_NEXT.0,
        0x0100_0055 => VK_APPS.0,
        0x0100_0009 => VK_SNAPSHOT.0,
        c => match u8::try_from(c).ok()? {
            b'+' | b'=' => VK_OEM_PLUS.0,
            b'-' => VK_OEM_MINUS.0,
            b',' => VK_OEM_COMMA.0,
            b'.' => VK_OEM_PERIOD.0,
            b'/' => VK_OEM_2.0,
            b'\\' => VK_OEM_5.0,
            b';' => VK_OEM_1.0,
            b'\'' => VK_OEM_7.0,
            b'`' => VK_OEM_3.0,
            b'[' => VK_OEM_4.0,
            b']' => VK_OEM_6.0,
            _ => return None,
        },
    };
    Some(Combination {
        key,
        shift: has(0x0200_0000),
        ctrl: has(0x0400_0000),
        alt: has(0x0800_0000),
        win: has(0x1000_0000),
    })
}

pub fn held(key: VIRTUAL_KEY) -> bool {
    // SAFETY: takes a number and returns one.
    unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
}

/// Presses and releases of `keys`, marked as ours.
pub fn send(keys: &[(VIRTUAL_KEY, bool)]) -> bool {
    let inputs: Vec<INPUT> = keys
        .iter()
        .map(|&(key, down)| {
            // Without this the arrow block and Insert become keys of the number pad.
            let extended = key == VK_INSERT;
            let mut flags = KEYBD_EVENT_FLAGS(0);
            if extended {
                flags |= KEYEVENTF_EXTENDEDKEY;
            }
            if !down {
                flags |= KEYEVENTF_KEYUP;
            }
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: key,
                        // SAFETY: takes numbers and returns one.
                        wScan: unsafe { MapVirtualKeyW(key.0.into(), MAPVK_VK_TO_VSC) } as u16,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: OURS,
                    },
                },
            }
        })
        .collect();
    // SAFETY: a slice of initialized structures and their size.
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) as usize == inputs.len() }
}

/// Whether the key event is ours and goes no further.
fn takes(state: &mut State, key: u16, down: bool, now: impl Fn() -> Combination) -> Option<Input> {
    let wanted = state.wanted.filter(|w| w.key == key)?;
    let at = state.origin.elapsed();
    if down {
        if state.suspended || state.down || now() != wanted {
            return None;
        }
        state.down = true;
        Some(Input::KeyDown { at })
    } else if std::mem::take(&mut state.down) {
        Some(Input::KeyUp { at })
    } else {
        None
    }
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for this code Windows passes a valid structure.
        let event = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        if event.dwExtraInfo != OURS
            && let Ok(mut state) = STATE.lock()
            && let Some(state) = state.as_mut()
        {
            let key = event.vkCode as u16;
            let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let repeated = down && state.down && state.wanted.is_some_and(|w| w.key == key);
            let input = takes(state, key, down, || Combination {
                key,
                ctrl: held(VK_CONTROL),
                shift: held(VK_SHIFT),
                alt: held(VK_MENU),
                win: held(VK_LWIN) || held(VK_RWIN),
            });
            if let Some(input) = input {
                if down && state.wanted.is_some_and(|w| w.alt || w.win) {
                    send(&[(NOTHING, true), (NOTHING, false)]);
                }
                let _ = state.sender.unbounded_send(Event::Input(input));
                return LRESULT(1);
            }
            if repeated {
                return LRESULT(1);
            }
        }
    }
    // SAFETY: passes on what was received.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn set(spec: String, sender: &Sender) {
    let found = (spec.parse::<Hotkey>().ok()).and_then(combination);
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(state) = state.as_mut() else { return };
    let result = match found {
        Some(found) => {
            state.wanted = Some(found);
            state.suspended = false;
            log::info!("hotkey {spec} set");
            Ok(())
        }
        None => Err(trf!(
            "The hotkey {spec} is not available",
            "Горячая клавиша {spec} недоступна"
        )),
    };
    let _ = sender.unbounded_send(Event::Hotkey {
        spec,
        result,
        registered: state.wanted.is_some(),
    });
}

/// Reports presses of `spec` until the process ends. Every `Set` is answered with
/// `Event::Hotkey`.
pub fn spawn(spec: String, origin: Instant, sender: Sender) -> mpsc::Sender<Command> {
    let (commands, receiver) = mpsc::channel();
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(State {
        wanted: None,
        suspended: false,
        down: false,
        origin,
        sender: sender.clone(),
    });
    let (hooked, result) = mpsc::channel();
    std::thread::spawn(move || {
        // SAFETY: the hook runs on this thread, which pumps messages for as long as it lives.
        unsafe {
            let installed = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0);
            let _ = hooked.send(installed.is_ok());
            if installed.is_err() {
                return;
            }
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {}
        }
    });
    std::thread::spawn(move || {
        if !result.recv().unwrap_or(false) {
            log::error!("the keyboard hook was refused");
            let _ = sender.unbounded_send(Event::Hotkey {
                result: Err(trf!(
                    "The hotkey {spec} is not available",
                    "Горячая клавиша {spec} недоступна"
                )),
                spec,
                registered: false,
            });
            return;
        }
        set(spec, &sender);
        for command in receiver {
            match command {
                Command::Set(spec) => set(spec, &sender),
                Command::Suspend | Command::Resume => {
                    if let Some(state) = STATE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                        state.suspended = matches!(command, Command::Suspend);
                    }
                }
            }
        }
    });
    commands
}

/// The hook ends with the process.
pub fn unregister() {}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(spec: &str) -> Combination {
        combination(spec.parse().unwrap()).unwrap()
    }

    #[test]
    fn specs_become_virtual_keys() {
        assert_eq!(of("F9").key, 0x78);
        assert_eq!(of("F24").key, 0x87);
        assert_eq!(of("Ctrl+D").key, u16::from(b'D'));
        assert_eq!(of("Alt+Space").key, 0x20);
        let all = of("Ctrl+Alt+Shift+Meta+Pause");
        assert!(all.ctrl && all.alt && all.shift && all.win && all.key == 0x13);
        assert!(combination("F35".parse().unwrap()).is_none());
    }

    #[test]
    fn a_hold_is_one_press_and_one_release_whatever_happens_to_the_modifiers() {
        let (sender, _events) = futures::channel::mpsc::unbounded();
        let wanted = of("Alt+Space");
        let mut state = State {
            wanted: Some(wanted),
            suspended: false,
            down: false,
            origin: Instant::now(),
            sender,
        };
        let bare = Combination {
            alt: false,
            ..wanted
        };
        assert!(takes(&mut state, 0x20, true, || bare).is_none());
        assert!(takes(&mut state, 0x20, false, || bare).is_none());
        let down = takes(&mut state, 0x20, true, || wanted);
        assert!(matches!(down, Some(Input::KeyDown { .. })));
        assert!(takes(&mut state, 0x20, true, || wanted).is_none());
        let up = takes(&mut state, 0x20, false, || bare);
        assert!(matches!(up, Some(Input::KeyUp { .. })));
        state.suspended = true;
        assert!(takes(&mut state, 0x20, true, || wanted).is_none());
    }
}
