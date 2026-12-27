//! The app was called Kwispr Live until 1.5.1 and kept its things in other folders. At the
//! first start under the new name they are brought over. The old files stay as they are:
//! small ones are copied, models are hard links, which take no space.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::config::{self, Config};

struct Places {
    settings: PathBuf,
    history: PathBuf,
    voices: PathBuf,
    gigaam: PathBuf,
    models: PathBuf,
}

/// Does nothing once there are settings, so that a model removed later stays removed.
pub fn bring() {
    let (settings, data) = (config::config_home(), config::data_home());
    let state = if cfg!(windows) {
        data.join(r"kwispr-live\state")
    } else {
        // Beside the new one.
        config::state_dir().with_file_name("kwispr-live")
    };
    let old = Places {
        settings: settings.join("kwispr/live.toml"),
        history: state.join("history.jsonl"),
        voices: data.join("kwispr-live/voices.json"),
        gigaam: data.join("kwispr-live/model"),
        models: data.join("kwispr/models"),
    };
    let new = Places {
        settings: Config::default_path(),
        history: config::state_dir().join("history.jsonl"),
        voices: data.join("kwisprx/voices.json"),
        gigaam: Config::default().model_directory,
        models: crate::models::store::default_models_directory(),
    };
    if let Err(error) = carry(&old, &new) {
        eprintln!("cannot bring over the files of Kwispr Live: {error}");
    }
}

fn carry(old: &Places, new: &Places) -> io::Result<()> {
    if new.settings.exists() || !old.settings.is_file() {
        return Ok(());
    }
    // Whatever cannot be linked is downloaded again from the settings.
    link(&old.gigaam, &new.gigaam)?;
    link(&old.models, &new.models)?;
    copy(&old.history, &new.history)?;
    copy(&old.voices, &new.voices)?;
    // Last: with them the work is done.
    copy(&old.settings, &new.settings)
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    if !from.is_file() || to.exists() {
        return Ok(());
    }
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    // Under another name first, so that half a file is never taken for a whole one.
    let part = to.with_extension("part");
    // The permissions are copied too.
    fs::copy(from, &part)?;
    fs::rename(part, to)
}

/// The files of a folder, not those of folders in it: there are unfinished downloads.
fn link(from: &Path, to: &Path) -> io::Result<()> {
    let Ok(files) = fs::read_dir(from) else {
        return Ok(());
    };
    fs::create_dir_all(to)?;
    for file in files.flatten().map(|entry| entry.path()) {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let target = to.join(name.replace(".kwispr-model.json", ".kwisprx-model.json"));
        if file.is_file() && !target.exists() {
            let _ = fs::hard_link(&file, target);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(root: &Path) -> Places {
        Places {
            settings: root.join("config/settings.toml"),
            history: root.join("state/history.jsonl"),
            voices: root.join("data/voices.json"),
            gigaam: root.join("data/model"),
            models: root.join("data/models"),
        }
    }

    #[test]
    fn the_old_files_come_over_once_and_stay() {
        let root = std::env::temp_dir().join(format!("kwisprx-moved-{}", std::process::id()));
        let (old, new) = (places(&root.join("old")), places(&root.join("new")));
        // Nothing to bring.
        carry(&old, &new).unwrap();
        assert!(!root.exists());

        fs::create_dir_all(old.models.join(".partial")).unwrap();
        for dir in [&old.settings, &old.history, &old.voices] {
            fs::create_dir_all(dir.parent().unwrap()).unwrap();
        }
        fs::write(&old.settings, "hotkey = \"F8\"").unwrap();
        fs::write(&old.history, "said").unwrap();
        fs::write(old.models.join("m.gguf"), "weights").unwrap();
        fs::write(old.models.join("m.gguf.kwispr-model.json"), "{}").unwrap();
        fs::write(old.models.join(".partial/n.gguf"), "half").unwrap();
        // An installer makes this folder before the first start.
        fs::create_dir_all(&new.gigaam).unwrap();

        carry(&old, &new).unwrap();
        let read = |path: &Path| fs::read_to_string(path).unwrap();
        assert_eq!(read(&new.settings), "hotkey = \"F8\"");
        assert_eq!(read(&new.history), "said");
        assert_eq!(read(&new.models.join("m.gguf")), "weights");
        assert!(new.models.join("m.gguf.kwisprx-model.json").exists());
        assert!(!new.models.join(".partial").exists() && !new.voices.exists());
        assert!(old.settings.exists() && old.models.join("m.gguf").exists());

        // Later changes under the new name are left alone.
        fs::write(&new.settings, "hotkey = \"F9\"").unwrap();
        fs::remove_file(new.models.join("m.gguf")).unwrap();
        carry(&old, &new).unwrap();
        assert_eq!(read(&new.settings), "hotkey = \"F9\"");
        assert!(!new.models.join("m.gguf").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
