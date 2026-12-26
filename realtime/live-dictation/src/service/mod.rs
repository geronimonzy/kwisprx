//! Speech recognition for other programs, apart from how they ask for it: the HTTP server
//! is one caller. It has its own thread and model, so it never waits in the way of a
//! dictation; while one runs, it stands aside between pieces of a recording.

use crate::lang::tr;
pub mod audio;
#[cfg(test)]
pub mod tests;

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use speech_core::{Event, StreamingSession, Transcript, Word, pieces, remote::LoadError};

use crate::{
    config::Config,
    models::{
        self, Source, Spec,
        catalog::{Catalog, Kind, Model, REFINER},
        store::{Presence, Store},
    },
    recognizer::{Loader, release_memory},
    remote,
    words::Vocabulary,
};

/// Requests being uploaded, waiting or recognized at once.
pub const PLACES: usize = 4;
/// A model nobody has asked for this long leaves memory.
const IDLE: Duration = Duration::from_secs(5 * 60);
/// Longer recordings are cut at quiet places into pieces of at most this, in samples. Every
/// model takes as much, and a dictation waits no longer than one piece takes.
pub const PIECE: usize = 20 * speech_core::SAMPLE_RATE as usize;
/// A live dictation that says nothing for this long is over.
const SILENT: Duration = Duration::from_secs(15);
/// The longest live dictation, as long as a recording may be.
const LONGEST: usize = 30 * 60 * speech_core::SAMPLE_RATE as usize;
/// What a live model is fed at once, as in dictation.
const PACKET: usize = 2560;
/// How often the worker looks around while it waits.
const TICK: Duration = Duration::from_millis(20);
/// Names clients send by habit; they mean the default model.
const ANY: [&str; 4] = [
    "default",
    "whisper-1",
    "gpt-4o-transcribe",
    "gpt-4o-mini-transcribe",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Every place is taken.
    Busy,
    UnknownModel(String),
    NotInstalled(String),
    /// Neither the full GigaAM-v4 nor the model of the app is installed.
    NoModel,
    /// The model does not speak the asked language.
    Language(String),
    /// The model recognizes only whole recordings.
    NotLive(String),
    /// The model did not load.
    Load(String),
    Recognition,
    /// The API did not give a text.
    Api(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Busy => write!(f, "too many requests are waiting; try again later"),
            Self::UnknownModel(id) => write!(f, "unknown model {id:?}; see GET /v1/models"),
            Self::NotInstalled(id) => write!(
                f,
                "model {id:?} is not installed; download it in the settings of Kwispr Live"
            ),
            Self::NoModel => write!(f, "no speech model is installed"),
            Self::Language(model) => write!(f, "model {model:?} does not recognize this language"),
            Self::NotLive(model) => write!(f, "model {model:?} gives no text during speech"),
            Self::Load(why) => write!(f, "the model did not load: {why}"),
            Self::Recognition => write!(f, "recognition failed"),
            Self::Api(why) => write!(f, "the API failed: {why}"),
        }
    }
}

impl std::error::Error for Error {}

pub struct Request {
    /// Mono at [`speech_core::SAMPLE_RATE`].
    pub samples: Vec<f32>,
    /// `None` is the default.
    pub model: Option<String>,
    pub language: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transcription {
    /// Cleaned and with the user's words, as dictation pastes it.
    pub text: String,
    pub model: String,
}

/// GigaAM knows Russian; since v4 English as well.
fn gigaam_speaks(id: &str, language: &str) -> bool {
    let language = language.split('-').next().unwrap_or_default();
    language == "ru" || language == "en" && id.starts_with("gigaam-v4")
}

struct Job {
    spec: Spec,
    samples: Vec<f32>,
    reply: mpsc::Sender<Result<Vec<Timed>, Error>>,
}

enum Work {
    Whole(Job),
    Live {
        spec: Spec,
        /// The model is loaded and listens to this caller alone.
        ready: mpsc::Sender<Result<(), Error>>,
        turns: mpsc::Receiver<Turn>,
    },
}

/// A piece of sound, or `None` for its end, and where what was heard goes.
type Turn = (Option<Vec<f32>>, mpsc::Sender<Result<Vec<Event>, Error>>);

/// A dictation of another computer, recognized while it goes on. Dropped, it is over.
pub struct Live {
    turns: mpsc::Sender<Turn>,
    left: usize,
    _place: Place,
}

impl Live {
    fn turn(&self, samples: Option<Vec<f32>>) -> Result<Vec<Event>, Error> {
        let (reply, answer) = mpsc::channel();
        self.turns
            .send((samples, reply))
            .map_err(|_| Error::Recognition)?;
        answer.recv().map_err(|_| Error::Recognition)?
    }

    pub fn push(&mut self, samples: Vec<f32>) -> Result<Vec<Event>, Error> {
        self.left = (self.left.checked_sub(samples.len())).ok_or(Error::Recognition)?;
        self.turn(Some(samples))
    }

    pub fn finish(self) -> Result<Vec<Event>, Error> {
        self.turn(None)
    }
}

/// A final caption and where in the recording its own clock starts, in milliseconds.
type Timed = (u64, Transcript);

struct Shared {
    /// The settings dictation works with now.
    config: Mutex<Config>,
    catalog: Catalog,
    dictating: AtomicBool,
    /// The model is to leave memory.
    release: AtomicBool,
    places: AtomicUsize,
}

#[derive(Clone)]
pub struct Service {
    shared: Arc<Shared>,
    jobs: mpsc::Sender<Work>,
}

/// One of the [`PLACES`]; freed when dropped.
pub struct Place {
    service: Service,
}

impl Drop for Place {
    fn drop(&mut self) {
        let shared = &self.service.shared;
        shared.places.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Service {
    pub fn new(config: Config, catalog: Catalog, load: Loader) -> Self {
        Self::with_idle(config, catalog, load, IDLE)
    }

    /// For a computer that does nothing else: the model stays in memory.
    pub fn resident(config: Config, catalog: Catalog, load: Loader) -> Self {
        Self::with_idle(config, catalog, load, Duration::MAX)
    }

    fn with_idle(config: Config, catalog: Catalog, load: Loader, idle: Duration) -> Self {
        let shared = Arc::new(Shared {
            config: Mutex::new(config),
            catalog,
            dictating: AtomicBool::new(false),
            release: AtomicBool::new(false),
            places: AtomicUsize::new(0),
        });
        let (jobs, queue) = mpsc::channel();
        let seen = shared.clone();
        std::thread::Builder::new()
            .name("service".into())
            .spawn(move || work(&seen, &queue, &load, idle))
            .expect("the service thread starts");
        Self { shared, jobs }
    }

    /// Follows the app: its settings and whether something is being dictated.
    pub fn follow(&self, config: &Config, dictating: bool) {
        self.shared.dictating.store(dictating, Ordering::SeqCst);
        let mut held = self
            .shared
            .config
            .lock()
            .expect("no panic while holding it");
        if *held != *config {
            held.clone_from(config);
        }
    }

    /// Returns once nothing is being dictated: dictation comes first.
    pub fn wait_for_dictation(&self) {
        stand_aside(&self.shared);
    }

    /// Frees the model's memory; the next request loads it again.
    pub fn release(&self) {
        self.shared.release.store(true, Ordering::SeqCst);
    }

    /// The settings in use now.
    pub fn config(&self) -> Config {
        self.settings().0
    }

    fn settings(&self) -> (Config, Store) {
        let config = self
            .shared
            .config
            .lock()
            .expect("no panic while holding it");
        (config.clone(), models::store_of(&config))
    }

    /// The installed models, the default one first.
    pub fn models(&self) -> Vec<Model> {
        let (config, store) = self.settings();
        let default = self.default_id(&config, &store);
        let mut models: Vec<Model> = (self.shared.catalog.models.iter())
            .filter(|m| store.presence(m) == Presence::Installed)
            .cloned()
            .collect();
        models.sort_by_key(|m| Some(&m.id) != default.as_ref());
        models
    }

    /// The ids a request may name, the default one first. The API is among them while it
    /// is the user's choice.
    pub fn ids(&self) -> Vec<String> {
        let api = self
            .settings()
            .0
            .remote
            .enabled
            .then(|| remote::ID.to_owned());
        api.into_iter()
            .chain(self.models().into_iter().map(|m| m.id))
            .collect()
    }

    /// The name of the model that answers a request now.
    pub fn answers(&self) -> Option<String> {
        if self.settings().0.remote.enabled {
            return Some(tr("through an API", "через API").into());
        }
        self.local()
    }

    /// The name of the default model on this computer, which files go to.
    pub fn local(&self) -> Option<String> {
        let (config, store) = self.settings();
        let id = self.default_id(&config, &store)?;
        self.shared
            .catalog
            .get(&id)
            .map(|m| m.name.get().to_owned())
    }

    fn default_id(&self, config: &Config, store: &Store) -> Option<String> {
        let catalog = &self.shared.catalog;
        let installed = |m: &Model| store.presence(m) == Presence::Installed;
        catalog
            .get(REFINER)
            .filter(|m| m.knows(&config.language) && installed(m))
            .or_else(|| catalog.best(&config.model, &config.language, installed))
            .map(|m| m.id.clone())
    }

    /// Takes a place in the queue, before the work of receiving a recording.
    pub fn admit(&self) -> Result<Place, Error> {
        self.shared
            .places
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| {
                (n < PLACES).then_some(n + 1)
            })
            .map_err(|_| Error::Busy)?;
        Ok(Place {
            service: self.clone(),
        })
    }
}

/// The model chosen for a request and how to load it.
#[derive(Clone)]
pub struct Chosen {
    pub id: String,
    spec: Spec,
}

/// The model a request names; the habitual names mean the default.
fn named(name: Option<&str>) -> Option<&str> {
    name.map(str::trim)
        .filter(|name| !name.is_empty() && !ANY.contains(name))
}

impl Service {
    /// Settles which installed model answers, never the API; `None` and the habitual names are the default.
    pub fn choose(&self, name: Option<&str>, language: Option<&str>) -> Result<Chosen, Error> {
        let (config, store) = self.settings();
        let catalog = &self.shared.catalog;
        let id = named(name);
        let model = match id {
            Some(id) => {
                let model = catalog
                    .get(id)
                    .ok_or_else(|| Error::UnknownModel(id.into()))?;
                if store.presence(model) != Presence::Installed {
                    return Err(Error::NotInstalled(id.into()));
                }
                model
            }
            None => self
                .default_id(&config, &store)
                .and_then(|id| catalog.get(&id))
                .ok_or(Error::NoModel)?,
        };
        let mut spec = models::spec(&config, &store, model);
        // As the server of whisper.cpp calls it.
        let language = language.filter(|l| !l.is_empty() && *l != "auto");
        if let Some(language) = language
            && model.id.starts_with("gigaam")
            && !gigaam_speaks(&model.id, language)
        {
            return Err(Error::Language(model.id.clone()));
        }
        if let Source::Gguf(load) = &mut spec.source {
            // The whole recording is there, so no model has to guess from a part of it.
            load.live = false;
            if let Some(language) = language
                && model.kind == Kind::Gguf
            {
                load.language = language.to_owned();
            }
        }
        Ok(Chosen {
            id: model.id.clone(),
            spec,
        })
    }

    /// Starts a live dictation; returns once the model listens. The model is the named one,
    /// else that of the app, else the best live one there is.
    pub fn live(&self, name: Option<&str>, language: Option<&str>) -> Result<Live, Error> {
        let place = self.admit()?;
        let (config, store) = self.settings();
        let live = |m: &Model| m.live && store.presence(m) == Presence::Installed;
        let id = match named(name) {
            Some(id) => id.to_owned(),
            None => (self.shared.catalog)
                .best(&config.model, &config.language, live)
                .map(|m| m.id.clone())
                .ok_or(Error::NoModel)?,
        };
        let mut spec = self.choose(Some(&id), language)?.spec;
        if !self.shared.catalog.get(&id).is_some_and(|m| m.live) {
            return Err(Error::NotLive(id));
        }
        if let Source::Gguf(load) = &mut spec.source {
            load.live = true;
        }
        let (ready, answer) = mpsc::channel();
        let (turns, queue) = mpsc::channel();
        self.jobs
            .send(Work::Live {
                spec,
                ready,
                turns: queue,
            })
            .map_err(|_| Error::Recognition)?;
        answer.recv().map_err(|_| Error::Recognition)??;
        Ok(Live {
            turns,
            left: LONGEST,
            _place: place,
        })
    }

    /// Waits for the model's turn and recognizes.
    fn send(&self, chosen: &Chosen, samples: Vec<f32>) -> Result<Vec<Timed>, Error> {
        let (reply, answer) = mpsc::channel();
        self.jobs
            .send(Work::Whole(Job {
                spec: chosen.spec.clone(),
                samples,
                reply,
            }))
            .map_err(|_| Error::Recognition)?;
        answer.recv().map_err(|_| Error::Recognition)?
    }

    /// The raw words of one stretch of a long file, timed from its start. Requests of
    /// other programs take their turns between stretches.
    pub fn words(&self, chosen: &Chosen, samples: Vec<f32>) -> Result<Vec<Word>, Error> {
        let whole = samples.len() as u64 * 1000 / u64::from(speech_core::SAMPLE_RATE);
        let mut words = Vec::new();
        for (offset, caption) in self.send(chosen, samples)? {
            if caption.words.is_empty() {
                // Only the bounds of what was recognized are known.
                let end = caption.end_ms.min(whole.saturating_sub(offset));
                words.push(Word {
                    start_ms: offset + caption.start_ms.min(end),
                    end_ms: offset + end,
                    text: caption.text,
                });
            } else {
                words.extend(caption.words.into_iter().map(|w| Word {
                    start_ms: offset + w.start_ms,
                    end_ms: offset + w.end_ms,
                    text: w.text,
                }));
            }
        }
        Ok(words)
    }
}

impl Place {
    /// Waits for its turn and recognizes. Never downloads anything.
    pub fn transcribe(self, request: Request) -> Result<Transcription, Error> {
        let service = &self.service;
        let config = service.settings().0;
        // The API hears a recording only if the user chose it, or the request names it.
        let api = match named(request.model.as_deref()) {
            None => config.remote.enabled,
            Some(id) => id == remote::ID && config.remote.configured(),
        };
        if api {
            return through_api(&config, request);
        }
        let chosen = service.choose(request.model.as_deref(), request.language.as_deref())?;
        let vocabulary = Vocabulary::new(&config);
        let raw: Vec<String> = (service.send(&chosen, request.samples)?)
            .into_iter()
            .map(|(_, caption)| caption.text)
            .collect();
        Ok(Transcription {
            text: vocabulary.apply(&raw.join(" ")).trim().to_owned(),
            model: chosen.id,
        })
    }
}

/// On the caller's own thread: a slow server holds up no local recognition.
fn through_api(config: &Config, request: Request) -> Result<Transcription, Error> {
    let mut settings = config.remote.clone();
    if let Some(language) = request.language.filter(|l| !l.is_empty()) {
        settings.language = language;
    }
    let started = Instant::now();
    let raw = settings
        .transcribe(&request.samples, None, &AtomicBool::new(false))
        .map_err(|e| {
            log::warn!("request through the API: {e}");
            Error::Api(e.to_string())
        })?;
    log::info!(
        "request: {} ms through the API",
        started.elapsed().as_millis()
    );
    Ok(Transcription {
        text: Vocabulary::new(config).apply(&raw).trim().to_owned(),
        model: remote::ID.into(),
    })
}

type Held = Option<(Spec, Box<dyn StreamingSession>)>;

fn unload(held: &mut Held) {
    if let Some((spec, session)) = held.take() {
        drop(session);
        release_memory();
        log::info!("model {} for requests unloaded", spec.id);
    }
}

/// Dictation comes first.
fn stand_aside(shared: &Shared) {
    while shared.dictating.load(Ordering::SeqCst) {
        std::thread::sleep(TICK);
    }
}

fn work(shared: &Shared, queue: &mpsc::Receiver<Work>, load: &Loader, idle: Duration) {
    let mut held: Held = None;
    let mut used = Instant::now();
    loop {
        let job = queue.recv_timeout(TICK.max(idle.min(Duration::from_millis(200))));
        if shared.release.swap(false, Ordering::SeqCst) {
            unload(&mut held);
        }
        match job {
            Ok(Work::Live { spec, ready, turns }) => {
                listen(shared, load, &mut held, &spec, &ready, &turns);
                used = Instant::now();
            }
            Ok(Work::Whole(job)) => {
                let started = Instant::now();
                let seconds = job.samples.len() as f32 / speech_core::SAMPLE_RATE as f32;
                let result = recognize(shared, load, &mut held, &job);
                match &result {
                    Ok(_) => log::info!(
                        "request: {seconds:.1} s of audio, {} ms with {}",
                        started.elapsed().as_millis(),
                        job.spec.id
                    ),
                    Err(error) => log::warn!("request: {error}"),
                }
                let _ = job.reply.send(result);
                used = Instant::now();
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if used.elapsed() >= idle {
                    unload(&mut held);
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}

fn recognize(
    shared: &Shared,
    load: &Loader,
    held: &mut Held,
    job: &Job,
) -> Result<Vec<Timed>, Error> {
    stand_aside(shared);
    let session = hold(load, held, &job.spec)?;
    run(shared, session, &job.samples).map_err(|error| {
        log::error!("{error}");
        // Loaded afresh for the next request.
        unload(held);
        Error::Recognition
    })
}

/// Whether the model in memory does for a request: one loaded for live text also takes
/// whole recordings.
fn does(held: &Spec, wanted: &Spec) -> bool {
    let mut wanted = wanted.clone();
    if let (Source::Gguf(held), Source::Gguf(wanted)) = (&held.source, &mut wanted.source) {
        wanted.live |= held.live;
    }
    *held == wanted
}

/// The model of `spec`, loaded if another one was there.
fn hold<'a>(
    load: &Loader,
    held: &'a mut Held,
    spec: &Spec,
) -> Result<&'a mut dyn StreamingSession, Error> {
    if held.as_ref().is_none_or(|(there, _)| !does(there, spec)) {
        unload(held);
        let session = load(spec).map_err(|e| {
            Error::Load(match e {
                LoadError::NoEngine(_) => "the recognition engine is not installed".into(),
                LoadError::NoMemory(_) => "not enough memory".into(),
                LoadError::Failed(_) => "see the log of Kwispr Live".into(),
            })
        })?;
        *held = Some((spec.clone(), session));
    }
    Ok(held.as_mut().expect("loaded above").1.as_mut())
}

/// One live dictation, from the loading of its model to its end. Others wait meanwhile.
fn listen(
    shared: &Shared,
    load: &Loader,
    held: &mut Held,
    spec: &Spec,
    ready: &mpsc::Sender<Result<(), Error>>,
    turns: &mpsc::Receiver<Turn>,
) {
    stand_aside(shared);
    let session = match hold(load, held, spec) {
        Ok(session) => session,
        Err(error) => {
            log::warn!("live request: {error}");
            let _ = ready.send(Err(error));
            return;
        }
    };
    session.reset();
    if ready.send(Ok(())).is_err() {
        return;
    }
    let started = Instant::now();
    let mut heard = 0;
    // Ends also when the caller is gone.
    while let Ok((samples, reply)) = turns.recv_timeout(SILENT) {
        let last = samples.is_none();
        heard += samples.as_ref().map_or(0, Vec::len);
        let events = match samples {
            Some(samples) => session.push(&samples),
            None => session.finish(),
        };
        let failed = events.as_ref().err().map(ToString::to_string);
        let _ = reply.send(events.map_err(|_| Error::Recognition));
        if let Some(why) = failed {
            log::error!("{why}");
            unload(held);
            return;
        }
        if last {
            break;
        }
    }
    log::info!(
        "live request: {:.1} s of audio in {:.1} s with {}",
        heard as f32 / speech_core::SAMPLE_RATE as f32,
        started.elapsed().as_secs_f32(),
        spec.id
    );
}

fn finals(captions: &mut Vec<Timed>, offset: u64, events: Vec<Event>) {
    captions.extend(events.into_iter().filter_map(|event| match event {
        Event::Final(t) if !t.text.is_empty() => Some((offset, t)),
        _ => None,
    }));
}

/// The captions of a recording of any length: nothing of it is left out.
fn run(
    shared: &Shared,
    session: &mut dyn StreamingSession,
    samples: &[f32],
) -> speech_core::Result<Vec<Timed>> {
    let mut captions = Vec::new();
    session.reset();
    if session.live() {
        for packet in samples.chunks(PACKET) {
            stand_aside(shared);
            finals(&mut captions, 0, session.push(packet)?);
        }
        stand_aside(shared);
        finals(&mut captions, 0, session.finish()?);
    } else {
        let mut before = 0;
        for piece in pieces(samples, PIECE) {
            stand_aside(shared);
            session.reset();
            let offset = before as u64 * 1000 / u64::from(speech_core::SAMPLE_RATE);
            before += piece.len();
            finals(&mut captions, offset, session.push(piece)?);
            finals(&mut captions, offset, session.finish()?);
        }
    }
    Ok(captions)
}
