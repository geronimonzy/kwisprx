//! `kwispr-live serve`: recognition for other computers, on one that needs no screen. It has
//! the same doors as the “Local URL” of the app and shares its settings and models.

use std::{path::Path, sync::mpsc, time::Duration};

use crate::{
    config::{self, Config},
    http::{Reach, Server},
    lan,
    models::{Library, Report, Status, catalog::Catalog, download, store_of},
    recognizer::loader,
    service::Service,
};

#[derive(Debug, Default, PartialEq)]
pub struct Options {
    pub model: Option<String>,
    pub port: Option<u16>,
    /// The local network too, not only Tailscale.
    pub lan: bool,
    pub show_key: bool,
}

impl Options {
    pub fn parse(mut args: impl Iterator<Item = String>) -> Option<Self> {
        let mut options = Self::default();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--model" => options.model = Some(args.next()?),
                "--port" => options.port = Some(args.next()?.parse().ok().filter(|p| *p != 0)?),
                "--lan" => options.lan = true,
                "--show-key" => options.show_key = true,
                _ => return None,
            }
        }
        Some(options)
    }
}

/// Runs until the process is ended.
pub fn run(mut config: Config, path: &Path, options: Options) -> Result<(), String> {
    if config.api_key.is_empty() {
        let before = config.clone();
        config.api_key = lan::new_key().map_err(|e| format!("cannot make a key: {e}"))?;
        config::persist(path, &before, &config)?;
    }
    // What this computer is asked, it answers itself.
    config.remote.enabled = false;
    if let Some(model) = options.model {
        config.model = model;
    }
    prepare(&config)?;
    let service = Service::resident(
        config.clone(),
        Catalog::load(),
        loader(config.engine(), config.ort_library.clone()),
    );
    // The first dictation should not wait for the model, nor find out that it does not load.
    let live = match service.live(Some(&config.model), None) {
        Ok(_) => true,
        Err(crate::service::Error::NotLive(_)) => false,
        Err(error) => return Err(error.to_string()),
    };
    let port = options.port.unwrap_or(config.api_port);
    let reach = if options.lan {
        Reach::Network
    } else {
        Reach::Tailscale
    };
    let _server = Server::reaching(port, Some(&config.api_key), reach, service)
        .map_err(|e| format!("cannot listen on port {port}: {e}"))?;
    println!("kwispr-live serves {} on:", config.model);
    let addresses = lan::addresses();
    for ip in (addresses.iter()).filter(|ip| options.lan || lan::in_tailscale((**ip).into())) {
        println!("  http://{ip}:{port}/v1/audio/transcriptions");
    }
    if !options.lan && !addresses.iter().any(|ip| lan::in_tailscale((*ip).into())) {
        println!("  (Tailscale is not up: only this computer can connect until it is)");
    }
    if !live {
        println!("This model gives its text after the release, not during speech.");
    }
    if options.show_key {
        println!("Key: {}", config.api_key);
    } else {
        println!("The key is api_key in {}", path.display());
    }
    loop {
        std::thread::park();
    }
}

/// Downloads the model if it is not there.
fn prepare(config: &Config) -> Result<(), String> {
    let (sender, reports) = mpsc::channel();
    let mut library = Library::new(
        Catalog::load(),
        store_of(config),
        download::Settings::default(),
        move |report: Report| {
            let _ = sender.send(report);
        },
    );
    let id = &config.model;
    let known = &library.catalog.models;
    if !known.iter().any(|m| m.id == *id) {
        let ids: Vec<_> = known.iter().map(|m| m.id.as_str()).collect();
        return Err(format!(
            "unknown model {id:?}; there are:\n  {}",
            ids.join("\n  ")
        ));
    }
    let mut asked = false;
    let mut told = 0;
    loop {
        match library.status(id) {
            Some(Status::Installed) => return Ok(()),
            Some(Status::Foreign) => {
                return Err(format!(
                    "the files of {id} are there and are not the known ones"
                ));
            }
            Some(Status::Failed { message, .. }) => {
                return Err(format!("cannot download {id}: {message}"));
            }
            Some(Status::Loading { done, total, .. }) => {
                let tenth = done * 10 / (*total).max(1);
                if tenth > told {
                    told = tenth;
                    println!("  {}0 %", tenth);
                }
            }
            Some(Status::Absent | Status::Paused { .. }) if !asked => {
                asked = true;
                println!("downloading {id}");
                library.download(id);
                continue;
            }
            _ => {}
        }
        match reports.recv_timeout(Duration::from_secs(600)) {
            Ok(report) => library.apply(report),
            Err(_) => return Err(format!("nothing is heard of {id}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_are_read_and_wrong_ones_refused() {
        let parse = |line: &str| Options::parse(line.split_whitespace().map(str::to_owned));
        assert_eq!(parse(""), Some(Options::default()));
        assert_eq!(
            parse("--model x --port 9 --lan --show-key"),
            Some(Options {
                model: Some("x".into()),
                port: Some(9),
                lan: true,
                show_key: true
            })
        );
        for wrong in [
            "--port 0",
            "--port x",
            "--port",
            "--model",
            "--host 0.0.0.0",
        ] {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
    }
}
