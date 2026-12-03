//! File: host.rs
//! Purpose: The narrow, Tauri-free face of cue_lib for another executable on Cue's own data (the GPUI experiment `cue-gpui`, which runs instead of Cue): start (data folders, log, settings), the keyboard input with the Dictionary shortcut, the recorder's combination rules (`Chord`, `Key`, `admissible`), the dictionary Lookup and the Search window's questions, the placement of a window beside its anchor, the Card's click-away watch, and the saved theme. No Tauri type crosses it.
//! Contents: IDENTIFIER — Cue's app id, which names its data folders; start — set up the folders, the log, the panic guard and the settings; theme — the saved Appearance mode and family with Windows' dark setting; the re-exports (input, the headless dictionary and `focus_window`; placement, the front watch and the log are called from `cue_domain`, `cue_platform` and `cue_runtime` directly).

use std::path::PathBuf;

pub use crate::dictionary::headless as dictionary;
pub use crate::input::{admissible, start_headless as start_input, wake_waiters, Chord, Hooks, Input, Key, Mods, Part, Press, Stop};
pub use crate::platform::focus_window;

/// Cue's app id (`tauri.conf.json`): its data folders are named after it, so this executable reads the same settings, packs and Looked Up.
const IDENTIFIER: &str = "dev.cue.app";

/// Sets up what the Lookup needs before input starts: Cue's data folders (`%APPDATA%` and `%LOCALAPPDATA%`, each with `IDENTIFIER`), the log `log_name` in the roaming one, the panic guard (as Tauri's `setup`: right after the log, before any thread of Cue's own; `crash.log` in the roaming folder, Tauri's `app_data_dir`; a caught panic is only logged, as this executable has no notification path yet), and the settings read once. Input: the log's file name. Return: Err when Windows names no data folder; a settings problem is only logged.
pub fn start(log_name: &str) -> Result<(), String> {
    let folder = |var: &str| {
        std::env::var_os(var).map(|d| PathBuf::from(d).join(IDENTIFIER)).ok_or_else(|| format!("Windows names no {var} folder."))
    };
    let (data, local) = (folder("APPDATA")?, folder("LOCALAPPDATA")?);
    crate::log::init_in(Some(data.clone()), log_name);
    cue_runtime::guard::install(Some(data.clone()), crate::log::note);
    if let Some(notice) = crate::settings::open_in(Ok(data.clone())) {
        crate::log::note(&format!("settings: {notice}"));
    }
    dictionary::set_dirs(dictionary::Dirs { data, local });
    Ok(())
}

/// The saved theme: the Appearance mode ("System", "Light" or "Dark"), the family id (`src/themes.json`) and whether Windows is set to dark apps (what "System" follows). Return: the three.
pub fn theme() -> (String, String, bool) {
    let mode = crate::settings::get_str("theme_mode").unwrap_or_else(|| "System".into());
    let family = crate::settings::get_str("theme_family").unwrap_or_else(|| "default".into());
    (mode, family, crate::platform::system_uses_dark_theme())
}
