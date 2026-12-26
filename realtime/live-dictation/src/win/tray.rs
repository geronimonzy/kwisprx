//! The notification area icon; it has a thread of its own with a message loop.

use crate::lang::tr;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, mpsc},
};

use tray_icon::{
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu},
};
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW,
        TranslateMessage, WM_APP,
    },
};

use crate::{
    app::{Event, ModelAction, Sender},
    config::Profanity,
    instance,
    options::Change,
    state::{Activity, Input},
};

const SIZE: u32 = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Ready,
    Recording,
    Busy,
    Error,
}

/// What the tray shows; the app pushes a new one whenever it differs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    /// The language of the menu, so that a new one makes a new menu.
    pub russian: bool,
    pub icon: Icon,
    pub status: String,
    pub activity: Activity,
    pub fillers: bool,
    pub profanity: Profanity,
    /// Installed models: id and name.
    pub models: Vec<(String, String)>,
    /// The one in use or on its way.
    pub model: Option<String>,
    /// A recording without text can be sent again.
    pub retry: bool,
    /// There is a text to copy.
    pub last: bool,
}

fn modes() -> [(Profanity, &'static str); 3] {
    [
        (Profanity::Off, tr("Keep", "Оставлять")),
        (Profanity::Remove, tr("Remove", "Убирать")),
        (
            Profanity::Mask,
            tr("Mask with asterisks", "Закрывать звёздочками"),
        ),
    ]
}

pub struct Handle {
    views: mpsc::Sender<View>,
    thread: u32,
}

/// The icon while it is there.
pub type Shown = Handle;

/// What the items of the current menu do.
type Actions = Arc<Mutex<HashMap<String, Box<dyn Fn() -> Event + Send>>>>;

/// Bars of a sound wave, or three dots, on a round badge that reads on any taskbar.
fn picture(icon: Icon) -> Vec<u8> {
    let (badge, bars): ([u8; 3], [f32; 4]) = match icon {
        Icon::Ready => ([0x2b, 0x2f, 0x36], [5., 11., 8., 4.]),
        Icon::Recording => ([0xff, 0x6b, 0x57], [5., 11., 8., 4.]),
        Icon::Busy => ([0x2b, 0x2f, 0x36], [1.5, 1.5, 1.5, 0.]),
        Icon::Error => ([0xf6, 0x74, 0x00], [1.5, 0., 0., 0.]),
    };
    let centre = SIZE as f32 / 2. - 0.5;
    let shown = bars.iter().filter(|&&b| b > 0.).count() as f32;
    let mut pixels = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (dx, dy) = (x as f32 - centre, y as f32 - centre);
            let inside = (centre + 0.5 - dx.hypot(dy)).clamp(0., 1.);
            let mut ink = 0f32;
            for (i, half) in bars.iter().enumerate().filter(|(_, b)| **b > 0.) {
                let from_bar = dx - (i as f32 - (shown - 1.) / 2.) * 6.;
                let beyond = (dy.abs() - half).max(0.);
                ink = ink.max((2.2 - from_bar.hypot(beyond)).clamp(0., 1.));
            }
            // The error is a mark: a stroke over the dot.
            if icon == Icon::Error {
                let beyond = (dy + 5.).abs() - 5.;
                let stroke = (2.2 - dx.hypot(beyond.max(0.))).clamp(0., 1.);
                let dot = (2.4 - dx.hypot(dy - 8.)).clamp(0., 1.);
                ink = stroke.max(dot);
            }
            pixels.extend(badge.map(|c| (f32::from(c) + (255. - f32::from(c)) * ink) as u8));
            pixels.push((inside * 255.) as u8);
        }
    }
    pixels
}

fn icon(icon: Icon) -> Option<tray_icon::Icon> {
    tray_icon::Icon::from_rgba(picture(icon), SIZE, SIZE)
        .inspect_err(|e| log::warn!("tray icon: {e}"))
        .ok()
}

fn menu(view: &View, actions: &Actions) -> Result<Menu, tray_icon::menu::Error> {
    let mut kept = actions.lock().unwrap_or_else(|e| e.into_inner());
    kept.clear();
    let mut does = |id: &str, event: Box<dyn Fn() -> Event + Send>| {
        kept.insert(id.to_owned(), event);
    };
    // An ampersand would mark a mnemonic.
    let label = |text: &str| text.replace('&', "&&");
    let menu = Menu::new();
    let separator = || menu.append(&PredefinedMenuItem::separator());
    let mut item = |id: &str, text: &str, enabled, event: Box<dyn Fn() -> Event + Send>| {
        does(id, event);
        menu.append(&MenuItem::with_id(id, label(text), enabled, None))
    };

    menu.append(&MenuItem::new(label(&view.status), false, None))?;
    separator()?;
    let toggle = if view.activity == Activity::Recording {
        tr("Finish dictation", "Закончить диктовку")
    } else {
        tr("Start dictation", "Начать диктовку")
    };
    item(
        "toggle",
        toggle,
        view.activity != Activity::Finishing,
        Box::new(|| Event::Input(Input::Toggle)),
    )?;
    if view.activity != Activity::Idle {
        item(
            "cancel",
            tr("Cancel", "Отменить"),
            true,
            Box::new(|| Event::Input(Input::Cancel)),
        )?;
    }
    item(
        "copy",
        tr(
            "Copy the last transcript",
            "Скопировать последнюю расшифровку",
        ),
        view.last,
        Box::new(|| Event::CopyLast),
    )?;
    if view.retry && view.activity == Activity::Idle {
        item(
            "retry",
            tr("Retry the last recording", "Повторить последнюю запись"),
            true,
            Box::new(|| Event::Retry),
        )?;
    }
    separator()?;
    drop(item);

    let mut choice = |id: String, text: &str, on, event: Box<dyn Fn() -> Event + Send>| {
        let item = CheckMenuItem::with_id(id.as_str(), label(text), true, on, None);
        does(&id, event);
        item
    };
    if !view.models.is_empty() {
        let models = Submenu::new(tr("Model", "Модель"), true);
        for (id, name) in &view.models {
            let chosen = id.clone();
            models.append(&choice(
                format!("model:{id}"),
                name,
                view.model.as_ref() == Some(id),
                Box::new(move || Event::Model(ModelAction::Choose(chosen.clone()))),
            ))?;
        }
        menu.append(&models)?;
    }
    let fillers = view.fillers;
    menu.append(&choice(
        "fillers".into(),
        tr("Remove filler words", "Убирать слова-паразиты"),
        fillers,
        Box::new(move || Event::Change(Change::Fillers(!fillers))),
    ))?;
    let profanity = Submenu::new(tr("Swearing", "Мат"), true);
    for (index, (mode, text)) in modes().iter().enumerate() {
        profanity.append(&choice(
            format!("profanity:{index}"),
            text,
            view.profanity == *mode,
            Box::new(move || Event::Change(Change::Profanity(modes()[index].0))),
        ))?;
    }
    menu.append(&profanity)?;
    separator()?;
    drop(choice);

    type Entry<'a> = (&'a str, &'a str, Box<dyn Fn() -> Event + Send>);
    let last: [Entry; 3] = [
        (
            "files",
            tr("Transcribe a file…", "Расшифровать файл…"),
            Box::new(|| Event::ShowFiles),
        ),
        (
            "settings",
            tr("Settings…", "Настройки…"),
            Box::new(|| Event::ShowSettings),
        ),
        ("quit", tr("Quit", "Выход"), Box::new(|| Event::Quit)),
    ];
    for (id, text, event) in last {
        does(id, event);
        let item = MenuItem::with_id(id, label(text), true, None);
        menu.append(&item as &dyn IsMenuItem)?;
    }
    Ok(menu)
}

fn show(tray: &TrayIcon, view: &View, actions: &Actions) {
    match menu(view, actions) {
        Ok(menu) => tray.set_menu(Some(Box::new(menu))),
        Err(error) => log::warn!("tray menu: {error}"),
    }
    let _ = tray.set_icon(icon(view.icon));
    let _ = tray.set_tooltip(Some(format!("{}: {}", instance::title(), view.status)));
}

pub fn spawn(sender: Sender, view: View) -> Option<Handle> {
    let (views, receiver) = mpsc::channel();
    let (started, thread) = mpsc::channel();
    std::thread::spawn(move || {
        let actions = Actions::default();
        let clicks = sender.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = clicks.unbounded_send(Event::ShowSettings);
            }
        }));
        let chosen = actions.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let actions = chosen.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(action) = actions.get(event.id().0.as_str()) {
                let _ = sender.unbounded_send(action());
            }
        })));
        let tray = match TrayIconBuilder::new()
            .with_menu_on_left_click(false)
            .build()
        {
            Ok(tray) => tray,
            Err(error) => {
                log::error!("no tray icon: {error}");
                return;
            }
        };
        show(&tray, &view, &actions);
        let mut message = MSG::default();
        // SAFETY: this thread's own message loop; looking once makes its queue, so that
        // `update` can post to it.
        unsafe {
            let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
            let _ = started.send(GetCurrentThreadId());
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                if message.hwnd.0.is_null() && message.message == WM_APP {
                    if let Some(view) = receiver.try_iter().last() {
                        show(&tray, &view, &actions);
                    }
                    continue;
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    });
    let thread = thread.recv().ok()?;
    Some(Handle { views, thread })
}

pub fn update(handle: &Handle, view: View) {
    let _ = handle.views.send(view);
    // SAFETY: only wakes the loop of `spawn`.
    let _ = unsafe { PostThreadMessageW(handle.thread, WM_APP, WPARAM(0), LPARAM(0)) };
}
