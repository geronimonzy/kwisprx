//! The menu bar icon. AppKit wants it on the main thread, and only once the app runs.

use std::cell::RefCell;

use dispatch2::DispatchQueue;
use tray_icon::{TrayIcon, TrayIconBuilder};

pub use crate::tray_menu::{Icon, View};
use crate::{
    app::Sender,
    instance,
    tray_menu::{Actions, listen, menu},
};

/// Of the picture; the menu bar shows it at half of that in points.
const SIZE: u32 = 36;

pub struct Handle;

/// The icon while it is there.
pub type Shown = Handle;

thread_local! {
    static TRAY: RefCell<Option<(TrayIcon, Actions)>> = const { RefCell::new(None) };
}

/// The mark of the app, sound-wave bars before a text cursor, or three dots, or a warning.
fn picture(icon: Icon) -> Vec<u8> {
    let bars = [(-14., 5.), (-8., 10.), (-2., 7.), (4., 4.)];
    // How far a point is from a line with round ends.
    let line = |x: f32, y: f32, from: (f32, f32), to: (f32, f32)| {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let at =
            (((x - from.0) * dx + (y - from.1) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0., 1.);
        (x - from.0 - dx * at).hypot(y - from.1 - dy * at)
    };
    let ink = |x: f32, y: f32| -> f32 {
        let near = |reach: f32, from, to| (reach + 0.5 - line(x, y, from, to)).clamp(0., 1.);
        match icon {
            Icon::Ready | Icon::Recording => (bars.iter())
                .map(|&(at, half)| near(1.6, (at, -half), (at, half)))
                .chain([
                    near(1., (12., -11.), (12., 11.)),
                    near(1., (9., -12.), (15., -12.)),
                    near(1., (9., 12.), (15., 12.)),
                ])
                .fold(0., f32::max),
            Icon::Busy => [-9., 0., 9.]
                .map(|at| near(2.6, (at, 0.), (at, 0.)))
                .into_iter()
                .fold(0., f32::max),
            Icon::Error => near(2.4, (0., -12.), (0., 3.)).max(near(2.8, (0., 11.), (0., 11.))),
        }
    };
    let [red, green, blue] = match icon {
        Icon::Recording => [0xff, 0x6b, 0x57],
        Icon::Error => [0xf6, 0x74, 0x00],
        // macOS colours these for the bar.
        Icon::Ready | Icon::Busy => [0; 3],
    };
    let centre = SIZE as f32 / 2. - 0.5;
    (0..SIZE)
        .flat_map(|y| (0..SIZE).map(move |x| (x as f32 - centre, y as f32 - centre)))
        .flat_map(|(x, y)| [red, green, blue, (ink(x, y) * 255.) as u8])
        .collect()
}

fn show(tray: &TrayIcon, view: &View, actions: &Actions) {
    match menu(view, actions) {
        Ok(menu) => tray.set_menu(Some(Box::new(menu))),
        Err(error) => log::warn!("tray menu: {error}"),
    }
    let plain = matches!(view.icon, Icon::Ready | Icon::Busy);
    let drawn = tray_icon::Icon::from_rgba(picture(view.icon), SIZE, SIZE)
        .map_err(|e| e.to_string())
        .and_then(|icon| {
            let shown = if plain {
                tray.set_icon_templated(Some(icon))
            } else {
                tray.set_icon(Some(icon))
            };
            shown.map_err(|e| e.to_string())
        });
    if let Err(error) = drawn {
        log::warn!("tray icon: {error}");
    }
    let _ = tray.set_tooltip(Some(format!("{}: {}", instance::title(), view.status)));
}

pub fn spawn(sender: Sender, view: View) -> Option<Handle> {
    DispatchQueue::main().exec_async(move || {
        let actions = Actions::default();
        listen(&actions, sender);
        // A click opens the menu, as everywhere in the menu bar.
        match TrayIconBuilder::new().build() {
            Ok(tray) => {
                show(&tray, &view, &actions);
                TRAY.set(Some((tray, actions)));
            }
            Err(error) => log::error!("no tray icon: {error}"),
        }
    });
    Some(Handle)
}

pub fn update(_: &Handle, view: View) {
    DispatchQueue::main().exec_async(move || {
        TRAY.with_borrow(|tray| {
            if let Some((tray, actions)) = tray {
                show(tray, &view, actions);
            }
        });
    });
}
