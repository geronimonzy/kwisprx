//! Live dictation: hold a key, watch the text grow, release, paste. For KDE on Wayland, and
//! for Windows and macOS, whose own modules are in `win/` and `mac/`.

// Started from the menu or at login, it has no console window; `main` borrows the one of a
// terminal.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
#[cfg_attr(windows, path = "win/audio.rs")]
#[cfg_attr(target_os = "macos", path = "mac/audio.rs")]
mod audio;
#[cfg_attr(windows, path = "win/autostart.rs")]
#[cfg_attr(target_os = "macos", path = "mac/autostart.rs")]
mod autostart;
mod clients;
#[cfg(target_os = "linux")]
mod clipboard;
mod compute;
mod config;
mod control;
#[cfg(target_os = "macos")]
#[path = "mac/coreaudio.rs"]
mod coreaudio;
mod cuda;
#[cfg_attr(windows, path = "win/devices.rs")]
#[cfg_attr(target_os = "macos", path = "mac/devices.rs")]
mod devices;
mod files;
#[cfg(target_os = "macos")]
#[path = "mac/front.rs"]
mod front;
mod history;
#[cfg_attr(windows, path = "win/hotkey.rs")]
#[cfg_attr(target_os = "macos", path = "mac/hotkey.rs")]
mod hotkey;
mod http;
mod instance;
mod keys;
#[cfg(target_os = "linux")]
mod keystate;
mod lan;
mod lang;
#[cfg(target_os = "macos")]
#[path = "mac/layout.rs"]
mod layout;
mod live;
mod mcp;
mod models;
mod moved;
mod options;
mod overlay;
#[cfg_attr(windows, path = "win/paste.rs")]
#[cfg_attr(target_os = "macos", path = "mac/paste.rs")]
mod paste;
#[cfg(target_os = "macos")]
#[path = "mac/permissions.rs"]
mod permissions;
mod quiet;
mod recognizer;
mod refine;
mod remote;
mod sample;
mod serve;
mod service;
mod settings;
mod spoken;
mod state;
mod theme;
#[cfg_attr(windows, path = "win/tray.rs")]
#[cfg_attr(target_os = "macos", path = "mac/tray.rs")]
mod tray;
#[cfg(any(windows, target_os = "macos"))]
mod tray_menu;
mod wav;
mod words;

/// The version of the whole repository, which `build.rs` reads from its `VERSION` file.
pub const VERSION: &str = env!("KWISPRX_VERSION");

use std::{io::Write as _, path::PathBuf, time::SystemTime};

use config::Config;

const USAGE: &str = "usage:
  kwisprx [--config FILE]                 run the app (tray icon and hotkey);
                                              opens the settings if it already runs
  kwisprx [--config FILE] --transcribe FILE... | --settings      run it and show the settings window
  kwisprx [--config FILE] --background    run it; do nothing if it already runs
  kwisprx [--config FILE] --print-config  show the effective configuration
  kwisprx [--config FILE] [--full-speed] [--model ID] --wav FILE...
                                              recognize files instead of the microphone
  kwisprx [--config FILE] mcp             serve AI agents over stdin and stdout (MCP)
  kwisprx [--config FILE] serve [--model ID] [--port N] [--lan] [--show-key]
                                              recognize for other computers, without a window;
                                              for Tailscale only, unless --lan opens it wider
  kwisprx ctl start|stop|toggle|cancel|settings|quit";

fn logger() {
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("warn,kwisprx=info"),
    )
    .format(|out, record| {
        // Unix time, so that the log lines up with injected keys.
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default();
        writeln!(
            out,
            "{:.3} {} {}",
            now.as_secs_f64(),
            record.level(),
            record.args()
        )
    })
    .init();
}

/// An app opened from Finder has only the system's own folders in its `PATH`; ffmpeg and the
/// AI agents are where the package managers put them.
#[cfg(target_os = "macos")]
fn path_with_packages() -> std::ffi::OsString {
    let mut path = std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into());
    for folder in ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"] {
        if !std::env::split_paths(&path).any(|known| known == *folder) {
            path.push(":");
            path.push(folder);
        }
    }
    path
}

fn run(mut args: Vec<String>) -> Result<(), String> {
    if args.first().is_some_and(|a| a == "ctl") {
        return match args.get(1) {
            Some(command) if args.len() == 2 && control::COMMANDS.contains(&command.as_str()) => {
                control::send(command)
            }
            _ => Err(USAGE.into()),
        };
    }
    let (mut path, mut print, mut full_speed, mut files) = (None, false, false, None);
    let mut model = None;
    let mut serving = None;
    let mut launch = app::Launch::Plain;
    let mut rest = args.drain(..);
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--config" => {
                let value = rest.next().ok_or(USAGE)?;
                if !PathBuf::from(&value).is_file() {
                    return Err(format!("no config file {value}"));
                }
                path = Some(PathBuf::from(value));
            }
            // Before the config is loaded and anything may print: stdout is the protocol.
            "mcp" => {
                if rest.next().is_some() {
                    return Err(USAGE.into());
                }
                return mcp::run();
            }
            "serve" => serving = Some(serve::Options::parse(rest.by_ref()).ok_or(USAGE)?),
            "--print-config" => print = true,
            "--settings" => launch = app::Launch::Settings,
            // Queued in the running copy, or in this one once it is up.
            "--transcribe" => {
                let paths = rest.by_ref().map(std::path::absolute);
                let paths = paths
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| e.to_string())?;
                if paths.is_empty() {
                    return Err(USAGE.into());
                }
                launch = app::Launch::Transcribe(paths);
            }
            "--background" => launch = app::Launch::Background,
            "--full-speed" => full_speed = true,
            "--model" => model = Some(rest.next().ok_or(USAGE)?),
            "--wav" => files = Some(rest.by_ref().collect::<Vec<_>>()),
            "--version" => {
                println!("kwisprx {VERSION}");
                return Ok(());
            }
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(());
            }
            _ => return Err(format!("unknown argument {arg}\n{USAGE}")),
        }
    }
    drop(rest);
    // Absolute, since the autostart entry may carry it.
    let path = match path {
        Some(path) => std::path::absolute(path).map_err(|e| e.to_string())?,
        None => Config::default_path(),
    };
    // The old name never ran on a Mac.
    if path == Config::default_path() && !cfg!(target_os = "macos") {
        moved::bring();
    }
    let loaded = Config::load(&path);
    if print {
        let config = loaded?;
        print!("{}", config.print());
        return Ok(());
    }
    // The app itself starts on a broken file and says so in its window.
    let (config, file_error) = match loaded {
        Ok(config) => (config, None),
        Err(error) if files.is_none() && serving.is_none() => (Config::default(), Some(error)),
        Err(error) => return Err(error),
    };
    // SAFETY: no other thread exists yet.
    unsafe {
        #[cfg(target_os = "macos")]
        std::env::set_var("PATH", path_with_packages());
        std::env::set_var("ORT_DYLIB_PATH", &config.ort_library);
        if !config.gpu_id.is_empty() {
            std::env::set_var("GPUI_DEVICE_ID", &config.gpu_id);
        }
    }
    logger();
    if let Some(options) = serving {
        return serve::run(config, &path, options);
    }
    match files {
        Some(files) if !files.is_empty() => {
            let model = model.unwrap_or_else(|| config.model.clone());
            wav::run(&config, &model, &files, full_speed)
        }
        Some(_) => Err(USAGE.into()),
        None => app::run(config, path, launch, file_error),
    }
}

fn main() {
    // SAFETY: takes a constant; without a parent console it fails, which is fine.
    #[cfg(windows)]
    let _ = unsafe {
        windows::Win32::System::Console::AttachConsole(
            windows::Win32::System::Console::ATTACH_PARENT_PROCESS,
        )
    };
    if let Err(error) = run(std::env::args().skip(1).collect()) {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
