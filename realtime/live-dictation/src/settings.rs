//! The settings window. The main view has the key and the three choices a dictation
//! needs; everything else is behind “More settings”. It shows `State`, which the app pushes into it, and reports
//! every choice back as an event; it keeps no settings of its own.

use crate::lang::tr;
use crate::trf;
mod access;
mod api;
mod code;
mod controls;
mod dictionary;
mod field;
mod files;
mod history;
mod models;
mod more;
mod stage;

use std::{
    cell::Cell,
    collections::{HashMap, VecDeque},
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    AnyElement, App, AppContext as _, Bounds, BoxShadow, Context, CursorStyle, Decorations, Entity,
    FocusHandle, FontFeatures, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent,
    KeyUpEvent, ModifiersChangedEvent, MouseButton, ParentElement as _, Pixels, Render, ResizeEdge,
    ScrollHandle, SharedString, Size, StatefulInteractiveElement as _, Styled as _, Subscription,
    TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds, WindowControlArea,
    WindowDecorations, WindowOptions, div, point, prelude::FluentBuilder as _, px, rgb,
};

use speech_core::device::{self, Choice};

use crate::{
    app::Notice,
    app::{Event, Sender},
    compute,
    config::{Config, Mode, PasteMethod, Profanity},
    devices::Device,
    http::Refused,
    instance,
    keys::{Press, printed, spec_of},
    models::Row,
    options::Change,
    refine,
    theme::{self, FONT, Palette, faded},
    words::Vocabulary,
};
use dictionary::Editor;
use field::Field;
pub use files::{FileAction, summary as files_summary};
use models::{Look, faded_end, page_header};

fn title() -> &'static str {
    tr("Dictation settings", "Настройки диктовки")
}
/// The visible panel.
const WIDTH: f32 = 760.;
const HEIGHT: f32 = 500.;
const MIN_WIDTH: f32 = 700.;
const MIN_HEIGHT: f32 = 480.;
/// What a screen keeps free above and below the panel, for a taskbar and the like.
const SCREEN_MARGIN: f32 = 80.;
/// How long after opening the window still grows to show all of the main view: the lines
/// about devices and models arrive a moment later.
const FITTING: Duration = Duration::from_secs(5);
/// The invisible margin around it that holds the shadow and the resize edges.
/// Windows and macOS draw the shadow themselves, outside the window.
const SHADOW: f32 = if cfg!(any(windows, target_os = "macos")) {
    0.
} else {
    24.
};
const RADIUS: f32 = 16.;
const EDGE: f32 = 8.;
// The grid every page keeps to. The main view has two columns: `SIDE` from the edges,
// `GAP` apart, with `CARD_PADDING` inside a card.
const SIDE: f32 = 16.;
const GAP: f32 = 12.;
const CARD_PADDING: f32 = 14.;
/// The pitch of the rows in a card; a control is centred in its row.
const ROW: f32 = 40.;
/// The width of the control that a value is chosen with.
const VALUE: f32 = 260.;
/// How far the box of a text-only button hangs past an edge, so that its words end on it.
const QUIET_INSET: f32 = 12.;
/// The room of the three round buttons that macOS puts on the strip.
const LIGHTS: f32 = 76.;
/// Between the title of a card and its first row.
const TITLE_GAP: f32 = 6.;
/// The height of a button, a dropdown, a pill, a slider.
const BUTTON_HEIGHT: f32 = 36.;
/// Bars of the microphone check.
const BARS: usize = 40;
/// The stage stops this long after the window loses focus.
const IDLE_AFTER: Duration = Duration::from_secs(3);
const STAGE_FRAME: Duration = Duration::from_millis(33);
/// How long a dictation tried in the window stays on the stage.
const TRIED_SHOWN: Duration = Duration::from_secs(6);
/// Base duration of a transition, before the system's speed setting.
const TRANSITION: f32 = 0.18;

/// Everything the window shows.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub config: Config,
    /// `None` until the sound server has answered.
    pub devices: Option<Result<Vec<Device>, String>>,
    pub autostart: bool,
    /// A dictation is running.
    pub busy: bool,
    /// Some choices wait for its end.
    pub pending: bool,
    /// The real hotkey is held.
    pub key_down: bool,
    pub hotkey_error: Option<String>,
    /// The config file cannot be read; it is left alone.
    pub file_error: Option<String>,
    pub save_error: Option<String>,
    /// What macOS does not let the app do yet.
    #[cfg(target_os = "macos")]
    pub missing: Vec<crate::permissions::Missing>,
    /// Level of the microphone check while it runs.
    pub level: Option<f32>,
    /// Counts the levels, so that equal ones are told apart.
    pub meter_frame: u64,
    /// Share of the check's time still to run.
    pub meter_left: f32,
    pub meter_error: Option<String>,
    /// The text of the last dictation made into this window, and its number.
    pub tried: Option<(u64, String)>,
    /// The catalogue with what is on disk.
    pub models: Vec<Row>,
    /// The model that tells speakers apart.
    pub diarizer: Option<Row>,
    pub voice_model: Option<Row>,
    /// Whose voices are remembered.
    pub voices: Vec<String>,
    /// The model that recognizes now.
    pub model: Option<String>,
    /// A model being loaded into memory.
    pub loading: Option<String>,
    pub notice: Option<Notice>,
    /// Grows when the app wants the models page shown.
    pub show_models: u64,
    /// The model of the second pass in memory.
    pub refine: refine::State,
    /// What GGUF models can run on; `None` until the engine has said, `Some(None)` if it
    /// could not.
    pub compute: Option<Option<Vec<device::Info>>>,
    /// Where the GGUF model in use runs.
    pub runs_on: Option<device::Info>,
    /// Why other programs cannot connect although the switch is on.
    pub api_error: Option<String>,
    /// Why AI agents cannot, although their switch is on.
    pub mcp_error: Option<String>,
    /// A typed port that could not be had.
    pub port_refused: Option<Refused>,
    /// A free port to offer when the chosen one is busy.
    pub port_instead: Option<u16>,
    /// The name of the model that answers requests from other programs.
    pub answers: Option<String>,
    /// The name of the model that files go to unless another is chosen.
    pub files_default: Option<String>,
    /// Where other devices find the URL; empty unless the network is chosen.
    pub lan_addresses: Vec<std::net::Ipv4Addr>,
    /// The files to transcribe, the oldest first.
    pub files: Vec<crate::files::Item>,
    /// Grows when the app wants the page of files shown.
    pub show_files: u64,
    /// The recognized texts that are kept, the oldest first.
    pub history: std::sync::Arc<Vec<crate::history::Entry>>,
    /// They could not be written to the disk.
    pub history_failed: bool,
    /// Why the live model is not on the chosen card.
    pub note: Option<String>,
    /// Newer versions of the program.
    /// Kwispr has API settings to take over; whether its server is on this computer.
    pub kwispr: Option<bool>,
    pub imports: u64,
    /// “Test”: under way, or its outcome.
    pub check: Option<Option<Result<(), String>>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Menu {
    Device,
    Paste,
    Compute,
    /// The spoken language, on the main view and on the models page.
    Spoken,
    SpokenOfModels,
    FileModel,
    FilePeople,
}

/// The page that slides over the main view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sub {
    Models,
    /// The settings that are seldom changed.
    More,
    Words,
    Access,
    Api,
    Files,
    /// The remembered voices, reached from the files page.
    Voices,
    History,
}

impl Sub {
    /// The page that «back» leads to; `None` is the main view.
    fn parent(self) -> Option<Self> {
        match self {
            Self::Api => Some(Self::Models),
            Self::Words | Self::Access => Some(Self::More),
            Self::Voices => Some(Self::Files),
            _ => None,
        }
    }
}

struct Tween {
    from: f32,
    to: f32,
    at: Instant,
}

pub struct Settings {
    state: State,
    sender: Sender,
    focus: HashMap<SharedString, FocusHandle>,
    root: FocusHandle,
    scroll: ScrollHandle,
    more_scroll: ScrollHandle,
    opened: Instant,
    /// A sub page is shown.
    page: bool,
    /// Which one is shown or sliding away.
    sub: Sub,
    words_scroll: ScrollHandle,
    /// The fields of the word editor and of the check line.
    written: Entity<Field>,
    heard: Entity<Field>,
    probe: Entity<Field>,
    editor: Option<Editor>,
    access_scroll: ScrollHandle,
    api: api::Fields,
    files: files::FilesView,
    history: history::HistoryView,
    /// The port of the local URL, as it is being typed.
    port: Entity<Field>,
    port_problem: Option<&'static str>,
    clients: access::Clients,
    /// The copy button pressed last.
    copied: Option<SharedString>,
    /// The word whose removal waits for a yes.
    removing: Option<usize>,
    /// What dictation would do with the settings as chosen.
    vocabulary: Vocabulary,
    /// Text dictated into the words page, to be put at the caret.
    dictated: Option<String>,
    list_scroll: ScrollHandle,
    /// Child of the models list by id, to bring a focused row into view.
    row_at: Vec<(String, usize)>,
    /// «Ещё модели» is unfolded.
    more: bool,
    /// The model whose removal waits for a yes.
    deleting: Option<String>,
    open: Option<Menu>,
    /// Items of the open menu, for the arrow keys.
    items: Vec<SharedString>,
    /// A long menu scrolls.
    menu_scroll: ScrollHandle,
    capturing: bool,
    /// The captured spec, sent when the key comes up again.
    captured: Option<String>,
    refusal: Option<&'static str>,
    /// Speed of motion; 0 when the system asks for none.
    motion: f32,
    tweens: HashMap<SharedString, Tween>,
    /// A transition is under way in the frame being built.
    moving: bool,
    /// Time of the stage, seconds; it stands still while nothing is animated.
    clock: f32,
    ticking: bool,
    blurred: Option<Instant>,
    levels: VecDeque<f32>,
    tried_since: Option<Instant>,
    /// Where the track of each slider is, and the one being dragged with its value.
    sliders: [Rc<Cell<Bounds<Pixels>>>; 2],
    dragging: Option<(controls::Slide, u64)>,
    _subscriptions: Vec<Subscription>,
}

impl Drop for Settings {
    fn drop(&mut self) {
        let _ = self.sender.unbounded_send(Event::SettingsClosed);
    }
}

impl Settings {
    fn new(state: State, sender: Sender, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let page = state.show_models > 0 || state.show_files > 0;
        let sub = if state.show_files > 0 {
            Sub::Files
        } else {
            Sub::Models
        };
        let root = cx.focus_handle();
        window.focus(&root, cx);
        let appearance = cx.observe_window_appearance(window, |_, _, cx| cx.notify());
        let visibility = cx.observe_window_visibility(window, |_, _, _, cx| cx.notify());
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.blurred = None;
                this.send(Event::SettingsActivated);
            } else {
                this.blurred = Some(Instant::now());
                this.open = None;
                this.dragging = None;
                if this.capturing {
                    this.end_capture(None, cx);
                }
            }
            cx.notify();
        });
        let written = cx.new(|cx| Field::new("For example, Vercel", "Например, Vercel", cx));
        let heard = cx.new(|cx| Field::new("versel, ver cell", "версель, весел", cx));
        let probe = cx.new(|cx| {
            Field::new(
                "open a pull request on git hub",
                "открой пул реквест на гитхабе",
                cx,
            )
        });
        let mut subscriptions = vec![appearance, visibility, activation];
        for field in [&written, &heard] {
            subscriptions.push(cx.observe(field, |this, _, cx| {
                this.retype();
                cx.notify();
            }));
        }
        let port = cx.new(|cx| Field::new("19660", "19660", cx).digits(5));
        subscriptions.push(cx.observe(&port, |this, _, cx| {
            this.port_problem = None;
            cx.notify();
        }));
        subscriptions.push(cx.observe(&probe, |_, _, cx| cx.notify()));
        let vocabulary = Vocabulary::new(&state.config);
        Self {
            state,
            sender,
            sub,
            words_scroll: ScrollHandle::new(),
            written,
            heard,
            probe,
            editor: None,
            access_scroll: ScrollHandle::new(),
            api: api::Fields::new(&mut subscriptions, cx),
            files: Default::default(),
            history: Default::default(),
            port,
            port_problem: None,
            clients: Default::default(),
            copied: None,
            removing: None,
            vocabulary,
            dictated: None,
            focus: HashMap::new(),
            root,
            scroll: ScrollHandle::new(),
            more_scroll: ScrollHandle::new(),
            opened: Instant::now(),
            page,
            list_scroll: ScrollHandle::new(),
            row_at: Vec::new(),
            more: false,
            deleting: None,
            open: None,
            items: Vec::new(),
            menu_scroll: ScrollHandle::new(),
            capturing: false,
            captured: None,
            refusal: None,
            motion: theme::motion(),
            tweens: HashMap::new(),
            moving: false,
            clock: 0.,
            ticking: false,
            // Until the compositor says it is active.
            blurred: Some(Instant::now()),
            levels: std::iter::repeat_n(0., BARS).collect(),
            tried_since: None,
            sliders: Default::default(),
            dragging: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn set(&mut self, state: State, window: &mut Window, cx: &mut Context<Self>) {
        if self.state == state {
            return;
        }
        if state.config.interface != self.state.config.interface {
            window.set_window_title(title());
        }
        if state.level.is_none() {
            self.levels.iter_mut().for_each(|l| *l = 0.);
        } else if state.meter_frame != self.state.meter_frame {
            let last = self.levels.back().copied().unwrap_or(0.);
            let level = state.level.unwrap_or(0.).max(last * 0.6);
            self.levels.pop_front();
            self.levels.push_back(level);
        }
        if state.tried != self.state.tried && state.tried.is_some() {
            self.tried_since = Some(Instant::now());
            if self.page && self.sub == Sub::Words {
                self.dictated = state.tried.as_ref().map(|(_, text)| text.clone());
            }
        }
        if state.show_models != self.state.show_models {
            self.page = true;
            self.sub = Sub::Models;
        }
        if state.show_files != self.state.show_files {
            self.page = true;
            self.sub = Sub::Files;
            self.files.reading = None;
        }
        if state.config.words != self.state.config.words {
            self.removing = None;
        }
        if state.config.api_port != self.state.config.api_port {
            let port = state.config.api_port.to_string();
            self.port.update(cx, |field, cx| field.set_text(&port, cx));
        }
        if !self.vocabulary.built_from(&state.config) {
            self.vocabulary = Vocabulary::new(&state.config);
        }
        let imported = state.imports != self.state.imports
            || state.config.remote.kind != self.state.config.remote.kind;
        self.state = state;
        if imported {
            self.fill_api(cx);
        }
        cx.notify();
    }

    fn send(&self, event: Event) {
        let _ = self.sender.unbounded_send(event);
    }

    /// Eases towards `target` whenever it changes.
    fn tween(&mut self, key: impl Into<SharedString>, target: f32) -> f32 {
        let duration = TRANSITION * self.motion;
        let tween = self.tweens.entry(key.into()).or_insert(Tween {
            from: target,
            to: target,
            at: Instant::now(),
        });
        let value = |tween: &Tween| {
            let done = (tween.at.elapsed().as_secs_f32() / duration.max(1e-3)).min(1.);
            let eased = 1. - (1. - done).powi(3);
            (tween.from + (tween.to - tween.from) * eased, done)
        };
        if tween.to != target {
            *tween = Tween {
                from: value(tween).0,
                to: target,
                at: Instant::now(),
            };
        }
        let (now, done) = value(tween);
        if duration <= 0. {
            return target;
        }
        self.moving |= done < 1.;
        now
    }

    /// Whether the stage should run: the window is seen and was used lately.
    fn animating(&self, window: &Window) -> bool {
        // The models page has nothing that runs by itself.
        !self.page
            && self.motion > 0.
            && window.is_visible()
            && (window.is_window_active()
                || self.blurred.is_some_and(|at| at.elapsed() < IDLE_AFTER))
    }

    fn start_ticker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.ticking || !self.animating(window) {
            return;
        }
        self.ticking = true;
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(STAGE_FRAME).await;
                let going = this.update_in(cx, |this, window, cx| {
                    this.ticking = this.animating(window);
                    if this.ticking {
                        this.clock += STAGE_FRAME.as_secs_f32();
                        cx.notify();
                    }
                    this.ticking
                });
                if !going.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }

    fn handle(&mut self, id: &SharedString, cx: &mut Context<Self>) -> FocusHandle {
        self.focus
            .entry(id.clone())
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone()
    }

    fn focus_on(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(handle) = self.focus.get(id) {
            window.focus(&handle.clone(), cx);
        }
    }

    /// A short window scrolls; what the keyboard reaches must be in view. The
    /// main content is little more than a window high, so its two ends are
    /// enough; the other pages are scrolled to the card or the row.
    fn scroll_to_focused(&self, window: &Window, cx: &App) {
        let focused = self.focus.iter().find(|(_, h)| h.is_focused(window));
        if self.page && self.sub == Sub::Words {
            self.scroll_words(focused.map(|(id, _)| id), window, cx);
            return;
        }
        if self.page && self.sub == Sub::Access {
            self.scroll_access(focused.map(|(id, _)| id), window, cx);
            return;
        }
        let Some((id, _)) = focused else { return };
        if self.page && self.sub == Sub::History {
            self.scroll_history(id);
            return;
        }
        if self.page && self.sub == Sub::More {
            self.more_scroll.scroll_to_item(more::card_of(id));
            return;
        }
        if self.page && self.sub == Sub::Api {
            return;
        }
        if self.page {
            if let Some((_, child)) = self
                .row_at
                .iter()
                .find(|(row, _)| id.ends_with(row.as_str()))
            {
                self.list_scroll.scroll_to_item(*child);
            }
            return;
        }
        let upper = ["hotkey", "mode"].iter().any(|name| id.starts_with(name));
        let y = if !upper {
            -self.scroll.max_offset().y
        } else {
            px(0.)
        };
        self.scroll.set_offset(point(px(0.), y));
    }

    /// A sub page, or back to the main view.
    fn show_page(&mut self, page: Option<Sub>, window: &mut Window, cx: &mut Context<Self>) {
        let left = self.sub;
        if page == Some(Sub::More) && !self.page {
            self.more_scroll.set_offset(point(px(0.), px(0.)));
        }
        self.page = page.is_some();
        self.sub = page.unwrap_or(left);
        self.editor = None;
        self.removing = None;
        self.dictated = None;
        self.open = None;
        self.deleting = None;
        self.history = Default::default();
        if self.capturing {
            self.end_capture(None, cx);
        }
        if page == Some(Sub::Access) {
            self.reset_access(cx);
        }
        if page == Some(Sub::Api) {
            self.fill_api(cx);
        }
        // The control exists from the next frame on; its handle now.
        let id: SharedString = match (page, left) {
            (Some(Sub::More), Sub::Words) => "words-open",
            (Some(Sub::More), Sub::Access) => "access-open",
            (Some(_), _) => "back",
            (None, Sub::Models) => "change-model",
            (None, Sub::More | Sub::Words | Sub::Access) => "more-open",
            (None, Sub::Api) => "change-model",
            (None, Sub::Files) => "files-open",
            (None, Sub::Voices) => "files-open",
            (None, Sub::History) => "history-open",
        }
        .into();
        let handle = self.handle(&id, cx);
        window.focus(&handle, cx);
        cx.notify();
    }

    fn start_capture(&mut self) {
        if self.capturing {
            return;
        }
        if self.state.busy {
            self.refusal = Some(tr(
                "Finish the dictation first",
                "Сначала закончите диктовку",
            ));
            return;
        }
        self.capturing = true;
        self.captured = None;
        self.refusal = None;
        self.open = None;
        self.send(Event::CaptureStarted);
    }

    fn end_capture(&mut self, spec: Option<String>, cx: &mut Context<Self>) {
        self.capturing = false;
        self.captured = None;
        self.refusal = None;
        self.send(Event::CaptureEnded(spec));
        cx.notify();
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(menu) = self.open.take() else {
            return false;
        };
        self.focus_on(menu.id(), window, cx);
        cx.notify();
        true
    }

    /// Up and down within the open menu.
    fn step_menu(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let focused = self.items.iter().position(|id| {
            self.focus
                .get(id)
                .is_some_and(|handle| handle.is_focused(window))
        });
        let count = self.items.len() as isize;
        if count == 0 {
            return;
        }
        let next = focused.map_or(0, |i| (i as isize + by).rem_euclid(count));
        let id = self.items[next as usize].clone();
        self.menu_scroll.scroll_to_item(next as usize);
        self.focus_on(&id, window, cx);
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let held = window.modifiers();
        let commanding = held.control || held.alt || held.platform;
        if self.capturing {
            if key == "tab" && !commanding {
                // Leaves the field, and Tab goes on to do its job.
                self.end_capture(None, cx);
            } else {
                cx.stop_propagation();
                if event.is_held {
                    return;
                }
                if key == "escape" && !commanding && !held.shift {
                    self.end_capture(None, cx);
                    return;
                }
                let press = Press {
                    key,
                    ctrl: held.control,
                    shift: held.shift,
                    alt: held.alt,
                    meta: held.platform,
                };
                match spec_of(&press) {
                    Ok(spec) => {
                        self.captured = Some(spec);
                        self.refusal = None;
                    }
                    Err(refusal) => {
                        self.captured = None;
                        self.refusal = Some(refusal.message());
                    }
                }
                cx.notify();
                return;
            }
        }
        match key {
            "w" if cfg!(target_os = "macos") && held.platform => {
                window.remove_window();
                cx.stop_propagation();
            }
            "tab" if !commanding => {
                self.close_menu(window, cx);
                if held.shift {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
                self.scroll_to_focused(window, cx);
                cx.stop_propagation();
                cx.notify();
            }
            "up" | "down" if self.open.is_some() => {
                self.step_menu(if key == "up" { -1 } else { 1 }, window, cx);
                cx.stop_propagation();
            }
            "enter" if !commanding && !held.shift && self.editing_field(window, cx) => {
                if !event.is_held {
                    self.save_word(window, cx);
                }
                cx.stop_propagation();
            }
            "enter" if !commanding && !held.shift && self.port_focused(window, cx) => {
                if !event.is_held {
                    self.apply_port(cx);
                }
                cx.stop_propagation();
            }
            "escape" => {
                if self.editor.is_some() {
                    self.close_editor(window, cx);
                } else if self.removing.is_some() {
                    self.stop_removing(window, cx);
                } else if self.deleting.is_some() {
                    self.stop_deleting(window, cx);
                } else if self.history.clearing {
                    self.keep_history(window, cx);
                } else if self.clients.confirm.is_some() {
                    self.keep_client(window, cx);
                } else if self.close_menu(window, cx) || self.stop_reading(window, cx) {
                } else if self.page {
                    let to = self.sub.parent();
                    self.show_page(to, window, cx);
                } else {
                    window.remove_window();
                }
                cx.stop_propagation();
            }
            _ => {}
        }
    }

    /// macOS does not tell of a release while Cmd is held, so that of Cmd counts too.
    fn modifiers(&mut self, event: &ModifiersChangedEvent, _: &mut Window, cx: &mut Context<Self>) {
        if cfg!(target_os = "macos")
            && !event.modifiers.platform
            && self.capturing
            && let Some(spec) = self.captured.take()
        {
            self.end_capture(Some(spec), cx);
        }
    }

    fn key_up(&mut self, _: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.capturing {
            return;
        }
        cx.stop_propagation();
        if let Some(spec) = self.captured.take() {
            self.end_capture(Some(spec), cx);
        }
    }

    fn banner(&mut self, colors: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let errors: Vec<String> = [&self.state.file_error, &self.state.save_error]
            .into_iter()
            .flatten()
            .cloned()
            .collect();
        if errors.is_empty() {
            return None;
        }
        let reset = self.state.file_error.is_some().then(|| {
            let label = tr("Reset settings", "Сбросить настройки");
            self.coral_button("reset", label, colors, cx, |this, _, _| {
                this.send(Event::ResetSettings)
            })
            .into_any_element()
        });
        Some(notice(colors, errors, reset))
    }

    /// The button of a banner.
    fn coral_button(
        &mut self,
        id: &'static str,
        label: &'static str,
        colors: Palette,
        cx: &mut Context<Self>,
        press: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> gpui::Stateful<gpui::Div> {
        self.pressable(id, colors, cx, press)
            .flex_shrink_0()
            .h(px(36.))
            .px(px(14.))
            .rounded(px(18.))
            .flex()
            .items_center()
            .bg(colors.coral)
            .text_color(colors.on_coral)
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .focus_visible(move |style| style.border_color(colors.text))
            .child(label)
    }

    /// What macOS has to be told to allow, with the way there.
    #[cfg(target_os = "macos")]
    fn permissions(&mut self, colors: Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        use crate::permissions::{self, Missing};

        let missing = self.state.missing.clone();
        (missing.into_iter())
            .map(|missing| {
                let (id, text) = match missing {
                    Missing::Microphone => ("allow-microphone", tr(
                        "macOS does not let kwisprx use the microphone. Turn kwisprx on in System Settings → Privacy & Security → Microphone.",
                        "macOS не даёт kwisprx микрофон. Включите kwisprx в Системных настройках → Конфиденциальность и безопасность → Микрофон.",
                    )),
                    Missing::Paste => ("allow-paste", tr(
                        "To paste the text for you, kwisprx has to press Cmd+V. Turn it on in System Settings → Privacy & Security → Accessibility. Until then the text stays on the clipboard.",
                        "Чтобы вставлять текст, kwisprx должен нажимать Cmd+V. Включите его в Системных настройках → Конфиденциальность и безопасность → Универсальный доступ. До этого текст остаётся в буфере обмена.",
                    )),
                };
                let open = self
                    .coral_button(id, tr("Open settings", "Открыть настройки"), colors, cx, move |_, _, _| {
                        permissions::open(missing)
                    })
                    .into_any_element();
                notice(colors, vec![text.into()], Some(open))
            })
            .collect()
    }

    /// The draggable strip that replaces the title bar.
    fn strip(&mut self, colors: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let close = self
            .pressable("close", colors, cx, |_, window, _| window.remove_window())
            .size(px(28.))
            .rounded(px(14.))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(24.))
            .line_height(px(24.))
            .text_color(colors.muted)
            .hover(move |style| style.bg(colors.raised).text_color(colors.text))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .occlude()
            .child("×");
        div()
            .h(px(42.))
            .flex_shrink_0()
            .pl(px(if cfg!(target_os = "macos") {
                LIGHTS
            } else {
                SIDE + CARD_PADDING
            }))
            .pr(px(SIDE))
            .flex()
            .items_center()
            .justify_between()
            // Windows moves the window by the area, Wayland by the call.
            .window_control_area(WindowControlArea::Drag)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
            .child(
                div()
                    .text_color(colors.muted)
                    .font_weight(FontWeight::MEDIUM)
                    .child(title()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .whitespace_nowrap()
                            .text_color(colors.muted)
                            .child(trf!("Version {}", "Версия {}", crate::VERSION)),
                    )
                    // macOS has its own button for it, on the other side.
                    .children((!cfg!(target_os = "macos")).then_some(close)),
            )
    }

    /// The panel with its shadow and the invisible resize edges around it.
    fn frame(&self, panel: gpui::Div, colors: Palette, window: &mut Window) -> gpui::Div {
        let floating = matches!(
            window.window_decorations(),
            Decorations::Client { tiling } if !tiling.is_tiled()
        );
        let inset = if floating { SHADOW } else { 0. };
        window.set_client_inset(px(inset));
        let size = window.viewport_size();
        if floating {
            // Clicks into the far shadow go to whatever is below.
            let reach = px(SHADOW - EDGE);
            window.set_input_region(Some(&[Bounds {
                origin: point(reach, reach),
                size: Size::new(size.width - reach * 2., size.height - reach * 2.),
            }]));
        } else {
            window.set_input_region(None);
        }
        let shadow = |alpha: f32, blur: f32, down: f32| BoxShadow {
            color: faded(rgb(0x000000), alpha).into(),
            offset: point(px(0.), px(down)),
            blur_radius: px(blur),
            spread_radius: px(0.),
            inset: false,
        };
        let mut frame = div().size_full().p(px(inset)).child(
            panel
                .size_full()
                .overflow_hidden()
                .bg(colors.base)
                .when(floating, |panel| {
                    panel.rounded(px(RADIUS)).shadow(vec![
                        shadow(if colors.dark { 0.55 } else { 0.22 }, 18., 6.),
                        shadow(0.18, 2., 0.),
                    ])
                }),
        );
        if !floating {
            return frame;
        }
        let at = px(SHADOW - EDGE);
        let corner = px(EDGE * 2.);
        let width = px(EDGE);
        type Place = fn(gpui::Div, Pixels, Pixels, Pixels) -> gpui::Div;
        let edges: [(ResizeEdge, CursorStyle, Place); 8] = [
            (ResizeEdge::Top, CursorStyle::ResizeUpDown, |d, at, w, c| {
                d.top(at).left(at + c).right(at + c).h(w)
            }),
            (
                ResizeEdge::Bottom,
                CursorStyle::ResizeUpDown,
                |d, at, w, c| d.bottom(at).left(at + c).right(at + c).h(w),
            ),
            (
                ResizeEdge::Left,
                CursorStyle::ResizeLeftRight,
                |d, at, w, c| d.left(at).top(at + c).bottom(at + c).w(w),
            ),
            (
                ResizeEdge::Right,
                CursorStyle::ResizeLeftRight,
                |d, at, w, c| d.right(at).top(at + c).bottom(at + c).w(w),
            ),
            (
                ResizeEdge::TopLeft,
                CursorStyle::ResizeUpLeftDownRight,
                |d, at, _, c| d.top(at).left(at).size(c),
            ),
            (
                ResizeEdge::BottomRight,
                CursorStyle::ResizeUpLeftDownRight,
                |d, at, _, c| d.bottom(at).right(at).size(c),
            ),
            (
                ResizeEdge::TopRight,
                CursorStyle::ResizeUpRightDownLeft,
                |d, at, _, c| d.top(at).right(at).size(c),
            ),
            (
                ResizeEdge::BottomLeft,
                CursorStyle::ResizeUpRightDownLeft,
                |d, at, _, c| d.bottom(at).left(at).size(c),
            ),
        ];
        for (edge, cursor, place) in edges {
            frame = frame.child(
                place(div().absolute(), at, width, corner)
                    .cursor(cursor)
                    .on_mouse_down(MouseButton::Left, move |_, window, _| {
                        window.start_window_resize(edge)
                    }),
            );
        }
        frame
    }
}

/// The banner over the main view, with a button if something can be done.
fn notice(colors: Palette, lines: Vec<String>, button: Option<AnyElement>) -> AnyElement {
    div()
        .mx(px(SIDE))
        .mb(px(8.))
        .px(px(14.))
        .py(px(10.))
        .rounded(px(12.))
        .bg(faded(colors.coral, 0.16))
        .text_color(colors.text)
        .flex()
        .items_center()
        .gap(px(12.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(4.))
                .children(lines.into_iter().map(|line| div().child(line))),
        )
        .children(button)
        .into_any_element()
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::palette(theme::is_dark(window.appearance()));
        self.moving = false;
        self.take_dictated(window, cx);
        self.start_ticker(window, cx);
        if self
            .tried_since
            .is_some_and(|at| at.elapsed() > TRIED_SHOWN)
        {
            self.tried_since = None;
        }
        let width = f32::from(window.viewport_size().width);
        let inset = f32::from(window.client_inset().unwrap_or(px(SHADOW)));
        let inner = (width - inset * 2.).max(MIN_WIDTH);
        let column = (inner - SIDE * 2. - GAP) / 2.;

        // 0 is the main view, 1 a sub page; between them both slide.
        let slide = self.tween("page", if self.page { 1. } else { 0. });
        let main = (slide < 1.).then(|| self.main_page(inner, column, colors, window, cx));
        let sub = (slide > 0.).then(|| match self.sub {
            Sub::Models => self.models_page(colors, cx),
            Sub::More => self.more_page(colors, cx),
            Sub::Words => self.words_page(colors, cx),
            Sub::Access => self.access_page(colors, cx),
            Sub::Api => self.api_page(colors, cx),
            Sub::Files => self.files_page(colors, cx),
            Sub::Voices => self.voices_page(colors, cx),
            Sub::History => self.history_page(colors, cx),
        });
        let at = |offset: f32| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(offset * inner))
                .w(px(inner))
                .flex()
                .flex_col()
        };
        let body = div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .children(main.map(|page| at(-slide).child(page)))
            .children(sub.map(|page| at(1. - slide).child(page)));
        let panel = div()
            .relative()
            .flex()
            .flex_col()
            .child(self.strip(colors, cx))
            .child(body);
        let frame = self
            .frame(panel, colors, window)
            .text_color(colors.text)
            .font_family(FONT)
            .font_features(FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])))
            .text_size(px(14.))
            .line_height(px(20.))
            .track_focus(&self.root)
            .capture_key_down(cx.listener(Self::key_down))
            .capture_key_up(cx.listener(Self::key_up))
            .on_modifiers_changed(cx.listener(Self::modifiers))
            .on_mouse_move(cx.listener(Self::drag))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::drop_slider))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::drop_slider));
        if self.moving {
            window.request_animation_frame();
        }
        if self.opened.elapsed() < FITTING {
            cx.on_next_frame(window, Self::fit);
        }
        frame
    }
}

impl Settings {
    /// A main view that is only just too high makes the window higher, not scroll.
    fn fit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hidden = f32::from(self.scroll.max_offset().y);
        if self.page || hidden < 1. || window.is_maximized() || window.is_fullscreen() {
            return;
        }
        let size = window.viewport_size();
        let most = window
            .display(cx)
            .map(|d| f32::from(d.bounds().size.height) - SCREEN_MARGIN + SHADOW * 2.)
            .unwrap_or_default();
        let height = (f32::from(size.height) + hidden.ceil()).min(most);
        if height > f32::from(size.height) {
            window.resize(Size::new(size.width, px(height)));
        }
    }

    fn main_page(
        &mut self,
        inner: f32,
        column: f32,
        colors: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let mut rows: Vec<AnyElement> = Vec::new();
        rows.extend(self.banner(colors, cx));
        #[cfg(target_os = "macos")]
        rows.extend(self.permissions(colors, cx));
        let warned = !rows.is_empty();
        rows.push(self.stage(warned, inner, column, colors, window, cx));
        rows.push(self.essentials(colors, cx));
        rows.push(self.ways_on(colors, cx));

        // A soft light behind the key: the shadow of a small disc.
        let glow = div()
            .absolute()
            .left(px(SIDE + column / 2. - 30.))
            .top(px(52.))
            .size(px(60.))
            .rounded(px(30.))
            .shadow(vec![BoxShadow {
                color: faded(colors.coral, if colors.dark { 0.55 } else { 0.45 }).into(),
                offset: point(px(0.), px(0.)),
                blur_radius: px(90.),
                spread_radius: px(34.),
                inset: false,
            }]);
        let page = div().relative().size_full().child(glow).child(
            div()
                .id("scroll")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .flex()
                .flex_col()
                .children(rows.into_iter().map(|row| div().flex_shrink_0().child(row))),
        );
        self.takes_files(page, colors, cx)
    }
}

/// An app without a Dock icon is not brought to the front by its window alone.
#[cfg(target_os = "macos")]
pub fn come_forward(cx: &App) {
    crate::front::remember();
    cx.activate(true);
}

/// Opens the window; the handle arrives through `done`.
pub fn open(
    state: State,
    sender: Sender,
    cx: &mut App,
    done: impl FnOnce(Option<gpui::WindowHandle<Settings>>) + 'static,
) {
    let height = cx
        .primary_display()
        .map(|d| f32::from(d.bounds().size.height) - SCREEN_MARGIN)
        .filter(|&h| h > MIN_HEIGHT)
        .map_or(HEIGHT, |screen| screen.min(HEIGHT));
    let size = Size::new(px(WIDTH + SHADOW * 2.), px(height + SHADOW * 2.));
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(title().into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(14.), px(14.))),
        }),
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size, cx))),
        window_min_size: Some(Size::new(
            px(MIN_WIDTH + SHADOW * 2.),
            px(MIN_HEIGHT + SHADOW * 2.),
        )),
        window_decorations: Some(WindowDecorations::Client),
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some(instance::app_id()),
        ..Default::default()
    };
    #[cfg(target_os = "macos")]
    come_forward(cx);
    let opened = cx.open_window(options, move |window, cx| {
        window.set_window_title(title());
        cx.new(|cx| Settings::new(state, sender, window, cx))
    });
    cx.spawn(async move |_| match opened.await {
        Ok(window) => done(Some(window)),
        Err(error) => {
            log::error!("cannot open the settings window: {error:#}");
            done(None);
        }
    })
    .detach();
}
