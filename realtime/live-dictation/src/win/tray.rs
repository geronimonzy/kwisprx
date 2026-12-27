//! The notification area icon; it has a thread of its own with a message loop.

use std::sync::mpsc;

use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW,
        TranslateMessage, WM_APP,
    },
};

pub use crate::tray_menu::{Icon, View};
use crate::{
    app::{Event, Sender},
    instance,
    tray_menu::{Actions, listen, menu},
};

const SIZE: u32 = 32;

pub struct Handle {
    views: mpsc::Sender<View>,
    thread: u32,
}

/// The icon while it is there.
pub type Shown = Handle;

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
        listen(&actions, sender);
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
