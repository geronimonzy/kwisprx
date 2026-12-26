//! Dictation through the API. The local model, if there is one, listens as usual: its text
//! is shown while the key is held and is what gets pasted when the API fails.

use crate::lang::tr;
use std::{
    sync::{Arc, atomic::AtomicBool},
    time::Instant,
};

use super::*;
use crate::{
    live::Server,
    remote::{self, ID, Remote, flow::Requests},
};

#[derive(Default)]
pub(super) struct State {
    /// Set while the API is in use: whether the local model was loaded as a fallback.
    pub on: Option<bool>,
    pub requests: Requests,
    /// Where live text comes from, instead of a model on this computer.
    pub server: Option<Server>,
    /// Said once the text is pasted.
    pub aside: Option<String>,
    /// Kwispr has settings to take over, and whether its server is on this computer.
    pub kwispr: Option<bool>,
    /// Grows when settings were taken over, so that the window fills its fields anew.
    pub imports: u64,
    /// “Test”: under way, or its outcome.
    pub check: Option<Option<Result<(), String>>>,
}

/// The server that gives live text. A model that is to stand in for the server has to hear
/// the dictation itself, so it comes first.
fn live_server(library: &Library, config: &Config) -> Option<Server> {
    let stands_in =
        config.remote.fallback && library.startup(&config.model, &config.language).is_some();
    Server::of(&config.remote).filter(|_| !stands_in)
}

/// What the recognizer holds while the API is in use: the live GigaAM-v4, for the text
/// while the key is held, or another live model that was chosen; else, as a fallback only,
/// the chosen model; else nothing but the recording.
pub(super) fn local_id(library: &Library, config: &Config) -> String {
    if live_server(library, config).is_some() {
        return ID.to_owned();
    }
    [config.model.as_str(), GIGAAM]
        .into_iter()
        .filter_map(|id| library.startup(id, &config.language).filter(|m| m.id == id))
        .find(|model| model.live && model.knows(&config.language))
        .or_else(|| {
            (config.remote.fallback)
                .then(|| library.startup(&config.model, &config.language))
                .flatten()
        })
        .map_or_else(|| ID.to_owned(), |m| m.id.clone())
}

pub(super) fn spec_of(config: &Config, library: &Library, id: &str) -> Option<models::Spec> {
    if id == ID {
        return Some(models::Spec {
            id: ID.into(),
            source: live_server(library, config)
                .map_or(models::Source::Silent, models::Source::Live),
        });
    }
    let model = library.catalog.get(id)?;
    Some(models::spec(config, &library.store, model))
}

impl State {
    pub fn new(config: &Config, spec: Option<&models::Spec>) -> Self {
        let server = spec.and_then(|spec| match &spec.source {
            models::Source::Live(server) => Some(server.clone()),
            _ => None,
        });
        Self {
            server,
            on: config.remote.enabled.then_some(config.remote.fallback),
            ..Default::default()
        }
    }
}

impl Dictation {
    /// Remembers the server a description leads to: it tells whether its text is complete.
    pub(super) fn follow_server(&mut self, spec: &models::Spec) {
        self.remote.server = match &spec.source {
            models::Source::Live(server) => Some(server.clone()),
            _ => None,
        };
    }

    /// Loads what the newly switched way of recognizing needs.
    pub(super) fn follow_remote(&mut self) {
        let remote = &self.options.active.remote;
        let on = remote.enabled.then_some(remote.fallback);
        let server = live_server(&self.library, &self.options.active);
        if on == self.remote.on && server == self.remote.server {
            return;
        }
        self.remote.on = on;
        // A model the user has just chosen is on its way already.
        if on.is_none() && self.picked.is_some() {
            return;
        }
        let id = if on.is_some() {
            local_id(&self.library, &self.options.active)
        } else {
            let chosen = &self.options.active.model;
            match self.library.startup(chosen, &self.options.active.language) {
                Some(model) => model.id.clone(),
                None => return,
            }
        };
        self.notice = None;
        self.picked = None;
        self.loading = Some(id.clone());
        self.load(&id);
    }

    pub(super) fn set_remote(&mut self, remote: Remote) {
        self.change(Change::Remote(Box::new(remote)));
    }

    pub(super) fn use_api(&mut self) {
        let mut remote = self.options.wanted.remote.clone();
        if remote::target(&remote.url).is_ok() {
            remote.enabled = true;
            self.set_remote(remote);
        }
    }

    pub(super) fn leave_api(&mut self) {
        if self.options.wanted.remote.enabled {
            let mut remote = self.options.wanted.remote.clone();
            remote.enabled = false;
            // A dictation under way keeps the settings it began with.
            self.set_remote(remote);
        }
    }

    pub(super) fn look_for_kwispr(&mut self) {
        self.remote.kwispr = remote::import::read()
            .map(|found| remote::target(&found.url).is_ok_and(|target| target.this_computer));
    }

    /// The user asked to take the settings over. The choice of the API stays theirs.
    pub(super) fn import_kwispr(&mut self) {
        let Some(mut found) = remote::import::read() else {
            self.remote.kwispr = None;
            return;
        };
        found.enabled = self.options.wanted.remote.enabled;
        self.set_remote(found);
        self.remote.imports += 1;
    }

    pub(super) fn check_remote(&mut self) {
        self.remote.check = Some(None);
        let settings = self.options.wanted.remote.clone();
        let sender = self.sender.clone();
        std::thread::spawn(move || {
            let outcome = settings.check().map_err(|e| e.to_string());
            let _ = sender.unbounded_send(Event::RemoteChecked(settings, outcome));
        });
    }

    pub(super) fn checked(&mut self, settings: &Remote, outcome: Result<(), String>) {
        // An answer about settings that have been edited since says nothing.
        if *settings == self.options.wanted.remote {
            self.remote.check = Some(Some(outcome));
        }
    }

    /// The local recognizer is done: ask the API about the same recording. The machine
    /// stays where a model that works after the release leaves it.
    pub(super) fn ask_api(&mut self, id: u64, raw: &str, audio: Vec<f32>, cx: &mut AsyncApp) {
        // Without the switch the local text is only for the eyes.
        let fallback = self.options.active.remote.fallback;
        let shown = self.vocabulary.apply(raw);
        if let Some(server) = &self.remote.server {
            if server
                .whole
                .swap(false, std::sync::atomic::Ordering::SeqCst)
            {
                self.input(Input::Transcribed { id, text: shown }, cx);
                return;
            }
            log::info!("the live text is not complete: sending the recording");
        }
        // What came from the server before it fell silent is only a part.
        let local = if fallback && self.remote.server.is_none() {
            shown.clone()
        } else {
            String::new()
        };
        if audio.len() < remote::MIN_SAMPLES {
            let short = local.trim().is_empty();
            self.input(Input::Transcribed { id, text: local }, cx);
            if short {
                self.error(tr("Too short", "Слишком коротко").into(), cx);
            }
            return;
        }
        if self.live {
            let view = View::text(&shown, shown.clone(), Status::Finishing);
            self.show(view, cx);
        }
        let audio = Arc::new(audio);
        let cancelled = self.remote.requests.start(id, local.clone(), audio.clone());
        self.request(id, &local, audio, cancelled);
    }

    fn request(&mut self, id: u64, local: &str, audio: Arc<Vec<f32>>, cancelled: Arc<AtomicBool>) {
        let settings = self.options.active.remote.clone();
        let deadline =
            (!local.trim().is_empty()).then(|| Instant::now() + remote::patience(audio.len()));
        let sender = self.sender.clone();
        std::thread::spawn(move || {
            let started = Instant::now();
            let result = settings.transcribe(&audio, deadline, &cancelled);
            log::info!(
                "API took {} ms: {}",
                started.elapsed().as_millis(),
                result
                    .as_ref()
                    .map_or_else(ToString::to_string, |_| "ok".into())
            );
            let _ = sender.unbounded_send(Event::Remote(id, result));
        });
    }

    pub(super) fn answered(
        &mut self,
        id: u64,
        result: Result<String, remote::Error>,
        cx: &mut AsyncApp,
    ) {
        if !self.machine.finalizing(id) {
            return;
        }
        let fallback = self.options.active.remote.fallback;
        let no_model = self.model.as_deref() == Some(ID);
        let result = result.map(|text| self.vocabulary.apply(&text));
        let Some(outcome) = self.remote.requests.answer(id, result, fallback, no_model) else {
            return;
        };
        if let Some(aside) = &outcome.aside {
            log::warn!("pasting the local text: {aside}");
        }
        self.remote.aside = outcome.aside;
        let text = outcome.text;
        self.input(Input::Transcribed { id, text }, cx);
        if let Some(error) = outcome.error {
            self.error(error, cx);
        }
    }

    pub(super) fn retry(&mut self, cx: &mut AsyncApp) {
        if !self.options.active.remote.enabled {
            return;
        }
        if !self.remote.requests.can_retry() {
            return;
        }
        let Some(id) = self.machine.retry() else {
            return;
        };
        let Some((audio, cancelled)) = self.remote.requests.retry(id) else {
            return;
        };
        self.failing = false;
        self.text = Text::default();
        self.show(View::text("", String::new(), Status::Finishing), cx);
        self.request(id, "", audio, cancelled);
    }

    pub(super) fn drop_request(&mut self, id: u64) {
        self.remote.requests.cancel(id);
    }
}
