//! The launch agent of this user, written and removed only by the settings switch. Unlike a
//! login item it carries arguments, so the window stays closed at sign-in.

use std::path::{Path, PathBuf};

use crate::{config, instance};

fn path() -> PathBuf {
    config::home()
        .join("Library/LaunchAgents")
        .join(format!("{}.plist", instance::app_id()))
}

fn escaped(text: &str) -> String {
    (text.replace('&', "&amp;"))
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn entry(label: &str, program: &str, config: Option<&Path>) -> String {
    let config = config.map(|path| path.to_string_lossy().into_owned());
    let arguments: String = [program]
        .into_iter()
        .chain(config.iter().flat_map(|path| ["--config", path]))
        .chain(["--background"])
        .map(|argument| format!("\t\t<string>{}</string>\n", escaped(argument)))
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n\
         \t<key>Label</key>\n\t<string>{label}</string>\n\
         \t<key>ProgramArguments</key>\n\t<array>\n{arguments}\t</array>\n\
         \t<key>RunAtLoad</key>\n\t<true/>\n\
         \t<key>ProcessType</key>\n\t<string>Interactive</string>\n\
         </dict>\n</plist>\n"
    )
}

fn write(path: &Path, text: Option<String>) -> std::io::Result<()> {
    match text {
        Some(text) => {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(path, text)
        }
        None => match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    }
}

pub fn enabled() -> bool {
    path().is_file()
}

/// `config` is passed on only when it is not the default file. macOS reads the file at the next
/// sign-in.
pub fn set(on: bool, config: &Path) -> Result<(), String> {
    let text = if on {
        let program = std::env::current_exe().map_err(|e| e.to_string())?;
        let config = (config != config::Config::default_path()).then_some(config);
        Some(entry(
            &instance::app_id(),
            &program.to_string_lossy(),
            config,
        ))
    } else {
        None
    };
    write(&path(), text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_is_a_valid_property_list_with_every_argument() {
        let dir = std::env::temp_dir().join(format!("kwisprx-agent-{}", std::process::id()));
        let path = dir.join("agents/x.plist");
        let text = entry("x", "/a b/k&k", Some(Path::new("/c/<t>.toml")));
        write(&path, Some(text)).unwrap();
        let read = std::process::Command::new("/usr/bin/plutil")
            .args(["-extract", "ProgramArguments", "json", "-o", "-"])
            .arg(&path)
            .output()
            .unwrap();
        let arguments: Vec<String> = serde_json::from_slice(&read.stdout).unwrap();
        assert_eq!(
            arguments,
            ["/a b/k&k", "--config", "/c/<t>.toml", "--background"]
        );
        write(&path, None).unwrap();
        write(&path, None).unwrap();
        assert!(!path.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
