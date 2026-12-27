//! What the icon shows and its menu, which Windows and macOS draw in the same way.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use tray_icon::menu::{
    CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
};

use crate::{
    app::{Event, ModelAction, Sender},
    config::Profanity,
    lang::tr,
    options::Change,
    state::{Activity, Input},
};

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

/// What the items of the current menu do.
pub type Actions = Arc<Mutex<HashMap<String, Box<dyn Fn() -> Event + Send>>>>;

/// From now on a chosen item sends what `menu` has noted for it.
pub fn listen(actions: &Actions, sender: Sender) {
    let chosen = actions.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        let actions = chosen.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(action) = actions.get(event.id().0.as_str()) {
            let _ = sender.unbounded_send(action());
        }
    })));
}

pub fn menu(view: &View, actions: &Actions) -> Result<Menu, tray_icon::menu::Error> {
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
