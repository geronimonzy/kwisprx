//! The `Run` entry of the registry, written and removed only by the settings switch.

use std::path::Path;

use windows::{
    Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
    },
    core::{HSTRING, PCWSTR, w},
};

use crate::{config, instance};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");

fn name() -> HSTRING {
    HSTRING::from(instance::title())
}

fn command(program: &str, config: Option<&Path>) -> String {
    let mut line = format!("\"{program}\"");
    if let Some(config) = config {
        line.push_str(&format!(" --config \"{}\"", config.display()));
    }
    line + " --background"
}

pub fn enabled() -> bool {
    // SAFETY: only asks whether the value is there.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            &name(),
            RRF_RT_REG_SZ,
            None,
            None,
            None,
        )
    }
    .is_ok()
}

/// `config` is passed on only when it is not the default file.
pub fn set(on: bool, config: &Path) -> Result<(), String> {
    if !on {
        if !enabled() {
            return Ok(());
        }
        // SAFETY: constant key and a string that lives through the call.
        return unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, &name()) }
            .ok()
            .map_err(|e| e.message());
    }
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let config = (config != config::Config::default_path()).then_some(config);
    let line: Vec<u16> = command(&program.to_string_lossy(), config)
        .encode_utf16()
        .chain([0])
        .collect();
    // SAFETY: the pointer and the length in bytes are those of `line`.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN,
            &name(),
            REG_SZ.0,
            Some(line.as_ptr().cast()),
            size_of_val(line.as_slice()) as u32,
        )
    }
    .ok()
    .map_err(|e| e.message())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_is_quoted() {
        assert_eq!(
            command(r"C:\a b\k.exe", None),
            r#""C:\a b\k.exe" --background"#
        );
        let line = command("k", Some(Path::new(r"C:\c d\t.toml")));
        assert_eq!(line, r#""k" --config "C:\c d\t.toml" --background"#);
    }
}
