//! Live text from a Kwispr Live server on another machine. `GET /v1/live` with
//! `Upgrade: kwispr-live` turns the connection into the frames of [`speech_core::wire`]:
//! `PUSH` with samples and `FINISH`, each answered by `OK` with events or `FAILED`.
//! One connection serves one dictation.
//!
//! The network must never hold a dictation up or lose it: the session here only hands audio
//! to a thread, and says in [`Server::whole`] whether the text is complete. If it is not,
//! the caller still has the recording and sends it the usual way.

use std::{
    io::{self, Read as _, Write as _},
    net::{SocketAddr, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use speech_core::{Event, StreamingSession, wire};

use crate::remote::{Kind, Remote};

pub const PROTOCOL: &str = "kwispr-live";
/// The largest frame of sound: 4 s, more than a client sends at once.
pub const FRAME: usize = 4 * 4 * speech_core::SAMPLE_RATE as usize;
const CONNECT: Duration = Duration::from_secs(4);
/// The server may have to load its model first.
const READY: Duration = Duration::from_secs(60);
const REPLY: Duration = Duration::from_secs(30);
/// How long the end of the text is waited for after the key is released.
const TAIL: Duration = Duration::from_secs(10);
/// The answer to the upgrade.
const HEAD: usize = 4 << 10;

/// Where live text comes from.
#[derive(Clone)]
pub struct Server {
    url: String,
    key: String,
    model: String,
    language: String,
    /// The last dictation came back complete.
    pub whole: Arc<AtomicBool>,
}

/// Never the key.
impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Server")
            .field("model", &self.model)
            .finish_non_exhaustive()
    }
}

impl PartialEq for Server {
    fn eq(&self, other: &Self) -> bool {
        (&self.url, &self.key, &self.model, &self.language)
            == (&other.url, &other.key, &other.model, &other.language)
    }
}

impl Server {
    /// The server of these settings, if the user wants live text from it. Over `http` only,
    /// so in effect over a private network such as Tailscale, which encrypts by itself.
    pub fn of(remote: &Remote) -> Option<Self> {
        let target = crate::remote::target(&remote.url).ok()?;
        (remote.enabled
            && remote.live
            && remote.kind == Kind::OpenaiTranscriptions
            && !target.secure)
            .then(|| Self {
                url: remote.url.clone(),
                key: remote.api_key.clone(),
                model: remote.model.clone(),
                language: remote.language.clone(),
                whole: Arc::default(),
            })
    }

    fn connect(&self) -> Result<TcpStream, String> {
        let text = |e: io::Error| e.to_string();
        let address = crate::remote::address(&self.url).map_err(|e| e.to_string())?;
        let mut stream = TcpStream::connect_timeout(&address, CONNECT).map_err(text)?;
        let _ = stream.set_nodelay(true);
        stream.set_read_timeout(Some(READY)).map_err(text)?;
        stream.set_write_timeout(Some(REPLY)).map_err(text)?;
        stream
            .write_all(self.request(address)?.as_bytes())
            .map_err(text)?;
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            if head.len() >= HEAD || stream.read(&mut byte).map_err(text)? == 0 {
                return Err("not an answer of Kwispr Live".into());
            }
            head.push(byte[0]);
        }
        if !head.starts_with(b"HTTP/1.1 101 ") {
            let line = head.split(|b| *b == b'\r').next().unwrap_or_default();
            return Err(String::from_utf8_lossy(line).into_owned());
        }
        stream.set_read_timeout(Some(REPLY)).map_err(text)?;
        Ok(stream)
    }

    fn request(&self, address: SocketAddr) -> Result<String, String> {
        let mut request = format!(
            "GET /v1/live HTTP/1.1\r\nHost: {address}\r\nConnection: Upgrade\r\nUpgrade: {PROTOCOL}\r\n"
        );
        let bearer = (!self.key.is_empty()).then(|| format!("Bearer {}", self.key));
        for (name, value) in [
            ("Authorization", bearer.as_deref().unwrap_or_default()),
            ("X-Kwispr-Model", &self.model),
            ("X-Kwispr-Language", &self.language),
        ] {
            if value.chars().any(char::is_control) {
                return Err(format!("{name} cannot be sent"));
            }
            if !value.is_empty() {
                request += &format!("{name}: {value}\r\n");
            }
        }
        Ok(request + "\r\n")
    }
}

enum Sound {
    Samples(Vec<f32>),
    End,
}

enum Heard {
    Events(Vec<Event>),
    Complete,
}

struct Link {
    sound: mpsc::Sender<Sound>,
    heard: mpsc::Receiver<Heard>,
}

/// A dictation that is recognized elsewhere while it goes on.
pub struct LiveSession {
    server: Server,
    link: Option<Link>,
}

impl LiveSession {
    pub fn new(server: Server) -> Self {
        Self { server, link: None }
    }

    fn link(&mut self) -> &Link {
        self.link.get_or_insert_with(|| {
            self.server.whole.store(false, Ordering::SeqCst);
            let (sound, queue) = mpsc::channel();
            let (events, heard) = mpsc::channel();
            let server = self.server.clone();
            std::thread::spawn(move || {
                if let Err(why) = talk(&server, &queue, &events) {
                    log::warn!("no live text from the server: {why}");
                }
            });
            Link { sound, heard }
        })
    }
}

/// Dropped channels mean that the dictation was cancelled: the connection just closes.
fn talk(
    server: &Server,
    queue: &mpsc::Receiver<Sound>,
    events: &mpsc::Sender<Heard>,
) -> Result<(), String> {
    let mut stream = server.connect()?;
    let mut ask = |kind, payload: &[u8]| {
        wire::write(&mut stream, kind, payload).map_err(|e| e.to_string())?;
        match wire::read(&mut stream).map_err(|e| e.to_string())? {
            (wire::OK, payload) => wire::decode_events(&payload).ok_or("a strange answer".into()),
            (_, why) => Err(String::from_utf8_lossy(&why).into_owned()),
        }
    };
    while let Ok(mut next) = queue.recv() {
        // Whatever has gathered while the server was busy goes at once.
        let mut samples = Vec::new();
        let end = loop {
            match next {
                Sound::Samples(more) => samples.extend(more),
                Sound::End => break true,
            }
            match queue.try_recv() {
                Ok(more) => next = more,
                Err(_) => break false,
            }
        };
        for part in samples.chunks(FRAME / 4) {
            let found = ask(wire::PUSH, &wire::encode_samples(part))?;
            if events.send(Heard::Events(found)).is_err() {
                return Ok(());
            }
        }
        if end {
            let found = ask(wire::FINISH, &[])?;
            let _ = events.send(Heard::Events(found));
            let _ = events.send(Heard::Complete);
            break;
        }
    }
    Ok(())
}

impl StreamingSession for LiveSession {
    fn push(&mut self, samples: &[f32]) -> speech_core::Result<Vec<Event>> {
        let link = self.link();
        let _ = link.sound.send(Sound::Samples(samples.to_vec()));
        Ok((link.heard.try_iter())
            .filter_map(|heard| match heard {
                Heard::Events(events) => Some(events),
                Heard::Complete => None,
            })
            .flatten()
            .collect())
    }

    fn finish(&mut self) -> speech_core::Result<Vec<Event>> {
        let link = self.link();
        let _ = link.sound.send(Sound::End);
        let deadline = Instant::now() + TAIL;
        let mut events = Vec::new();
        let whole = loop {
            match (link.heard).recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(Heard::Events(more)) => events.extend(more),
                Ok(Heard::Complete) => break true,
                Err(_) => break false,
            }
        };
        self.server.whole.store(whole, Ordering::SeqCst);
        self.link = None;
        Ok(events)
    }

    fn reset(&mut self) {
        self.link = None;
    }
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, TcpListener};

    use super::*;
    use crate::{
        http,
        service::tests::{Rig, rig},
    };

    fn serving(name: &str) -> (http::Server, Rig, Remote) {
        let rig = rig(name, Duration::from_secs(60));
        let server = http::Server::start(0, None, rig.service.clone()).unwrap();
        let remote = Remote {
            enabled: true,
            live: true,
            url: format!("127.0.0.1:{}", server.port),
            ..Remote::default()
        };
        (server, rig, remote)
    }

    fn text(events: &[Event]) -> String {
        (events.iter())
            .filter_map(|event| match event {
                Event::Final(t) => Some(t.text.as_str()),
                Event::Partial(_) => None,
            })
            .collect()
    }

    #[test]
    fn a_server_recognizes_dictations_as_they_are_spoken() {
        let (_server, rig, remote) = serving("live-ok");
        let source = Server::of(&remote).unwrap();
        let mut session = LiveSession::new(source.clone());
        for _ in 0..2 {
            session.reset();
            for _ in 0..5 {
                session.push(&[0.0; 2560]).unwrap();
            }
            // More at once than fits one frame.
            session.push(&vec![0.0; FRAME]).unwrap();
            let events = session.finish().unwrap();
            assert_eq!(text(&events), (5 * 2560 + FRAME).to_string());
            assert!(source.whole.swap(false, Ordering::SeqCst));
        }
        // A cancelled one lets the next begin.
        session.push(&[0.0; 2560]).unwrap();
        session.reset();
        session.push(&[0.0; 7]).unwrap();
        assert_eq!(text(&session.finish().unwrap()), "7");
        assert_eq!(rig.loads.try_iter().count(), 1);
    }

    #[test]
    fn a_lost_server_neither_fails_nor_holds_up_a_dictation() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let other = std::thread::spawn(move || {
            // Accepts, begins and breaks off after the first sound.
            let mut stream = listener.accept().unwrap().0;
            let mut read = [0; 4096];
            let _ = stream.read(&mut read).unwrap();
            stream.write_all(b"HTTP/1.1 101 x\r\n\r\n").unwrap();
            let _ = stream.read(&mut read).unwrap();
        });
        let remote = Remote {
            enabled: true,
            live: true,
            url,
            ..Remote::default()
        };
        let source = Server::of(&remote).unwrap();
        let mut session = LiveSession::new(source.clone());
        let started = Instant::now();
        session.push(&[0.0; 2560]).unwrap();
        other.join().unwrap();
        // Then nobody listens at all.
        for _ in 0..2 {
            session.push(&[0.0; 2560]).unwrap();
            assert!(session.finish().unwrap().is_empty());
            assert!(!source.whole.load(Ordering::SeqCst));
        }
        assert!(started.elapsed() < TAIL);
    }

    #[test]
    fn live_text_is_asked_for_only_where_it_can_come_from() {
        let good = Remote {
            enabled: true,
            live: true,
            url: "http://100.64.1.2:19660/v1/audio/transcriptions".into(),
            ..Remote::default()
        };
        assert!(Server::of(&good).is_some());
        for change in [
            |r: &mut Remote| r.enabled = false,
            |r: &mut Remote| r.live = false,
            |r: &mut Remote| r.kind = Kind::OpenrouterChat,
            |r: &mut Remote| r.url = crate::remote::DEFAULT_URL.into(),
        ] {
            let mut other = good.clone();
            change(&mut other);
            assert!(Server::of(&other).is_none());
        }
        let secret = Remote {
            api_key: "kw-secret\r\nX: y".into(),
            ..good
        };
        let server = Server::of(&secret).unwrap();
        assert!(!format!("{server:?}").contains("secret"));
        assert!(server.request(([127, 0, 0, 1], 1).into()).is_err());
    }

    /// `KWISPR_TEST_URL`, `KWISPR_TEST_KEY` and `KWISPR_TEST_WAV` (16 kHz mono PCM16).
    #[test]
    #[ignore = "needs a running `kwispr-live serve`"]
    fn a_real_server_gives_text_during_speech() {
        let get = |name: &str| std::env::var(name).unwrap();
        let remote = Remote {
            enabled: true,
            live: true,
            url: get("KWISPR_TEST_URL"),
            api_key: get("KWISPR_TEST_KEY"),
            ..Remote::default()
        };
        let wav = std::fs::read(get("KWISPR_TEST_WAV")).unwrap();
        let samples: Vec<f32> = (wav[44..].as_chunks().0.iter())
            .map(|s| f32::from(i16::from_le_bytes(*s)) / 32768.0)
            .collect();
        let source = Server::of(&remote).unwrap();
        let mut session = LiveSession::new(source.clone());
        for run in 0..2 {
            session.reset();
            let (started, mut first, mut slowest) = (Instant::now(), None, Duration::ZERO);
            for packet in samples.chunks(2560) {
                let asked = Instant::now();
                let events = session.push(packet).unwrap();
                slowest = slowest.max(asked.elapsed());
                if !events.is_empty() {
                    first.get_or_insert(started.elapsed());
                }
                std::thread::sleep(Duration::from_millis(160).saturating_sub(asked.elapsed()));
            }
            let released = Instant::now();
            let events = session.finish().unwrap();
            println!(
                "run {run}: first text after {first:?}, slowest push {slowest:?}, end {:?}: {}",
                released.elapsed(),
                text(&events)
            );
            assert!(source.whole.load(Ordering::SeqCst));
            assert!(first.is_some());
        }
        let whole = remote.transcribe(&samples, None, &AtomicBool::new(false));
        println!("whole recording: {whole:?}");
        assert!(whole.is_ok());
        let stranger = Remote {
            api_key: "kw-wrong".into(),
            ..remote
        };
        println!(
            "wrong key: {:?}",
            Server::of(&stranger).unwrap().connect().err()
        );
    }
}
