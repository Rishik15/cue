//! File: host.rs
//! Purpose: The narrow, Tauri-free face of cue_lib for another executable on Cue's own data (the GPUI experiment `cue-gpui`, which runs instead of Cue): start (data folders, log, settings), the keyboard input with the Dictionary shortcut, the recorder's combination rules (`Chord`, `Key`, `admissible`), the reads a press needs (the window it was pressed in, its selection, where that is on the screen, the pointer), the message pill, the settings (read, and written through the settings window's own door), Launch at Login and the saved theme. It holds no feature: the dictionary is `cue_features::dictionary`. No Tauri type crosses it.
//! Contents: IDENTIFIER — Cue's app id, which names its data folders; Dirs — the data folders; start — set up the log, the panic guard and the settings, and name the folders; setting / save_setting / Effect — read a setting, and write one with Tauri's checks and effects; autostart / set_autostart_on — Launch at Login; UNLOAD_DEFAULT_SECS; theme — the saved Appearance mode and family with Windows' dark setting; the re-exports (input, the press's reads, the pill, `focus_window`, `raise_window` and what `cue_domain`'s `hands_back` is asked with, `foreground_window` and `window_owner`; placement, the front watch and the log are called from `cue_domain`, `cue_platform` and `cue_runtime` directly).

use std::path::{Path, PathBuf};

use serde_json::Value;

pub use crate::anchor::{start as ask_anchor, Pending};
pub use crate::input::{admissible, start_headless as start_input, wake_waiters, Chord, Hooks, Input, Key, Mods, Part, Press, Stop};
pub use crate::platform::{
    focus_window, foreground_window, menu_open_at_press, pointer_geometry, press_target, raise_window, read, window_owner,
};
pub use crate::settings::{autostart, get as setting, set_autostart_on, UNLOAD_DEFAULT_SECS};
pub use crate::settings_door::Effect;
pub use crate::status::{headline, show_pill};

/// Cue's app id (`tauri.conf.json`): its data folders are named after it, so this executable reads the same settings, packs and Looked Up.
const IDENTIFIER: &str = "dev.cue.app";

/// Cue's data folders: `data` holds the settings, the log and Looked Up (the roaming app data folder), `local` the packs and models (the local one).
pub struct Dirs {
    pub data: PathBuf,
    pub local: PathBuf,
}

/// Sets up what Cue needs before input starts: Cue's data folders (`%APPDATA%` and `%LOCALAPPDATA%`, each with `IDENTIFIER`), the log `log_name` in the roaming one, the panic guard (as Tauri's `setup`: right after the log, before any thread of Cue's own; `crash.log` in the roaming folder, Tauri's `app_data_dir`; a caught panic is only logged, as this executable has no notification path yet), and the settings read once. Input: the log's file name. Return: the data folders, for the features that read them; Err when Windows names none; a settings problem is only logged.
pub fn start(log_name: &str) -> Result<Dirs, String> {
    let folder = |var: &str| {
        std::env::var_os(var).map(|d| PathBuf::from(d).join(IDENTIFIER)).ok_or_else(|| format!("Windows names no {var} folder."))
    };
    let (data, local) = (folder("APPDATA")?, folder("LOCALAPPDATA")?);
    crate::log::init_in(Some(data.clone()), log_name);
    cue_runtime::guard::install(Some(data.clone()), crate::log::note);
    if let Some(notice) = crate::settings::open_in(Ok(data.clone())) {
        crate::log::note(&format!("settings: {notice}"));
    }
    Ok(Dirs { data, local })
}

/// Writes one setting the user chose through the settings window's door (`settings_door::save`): the same allow-list, ranges, snippet clash check and effects as Tauri's `set_setting`. Inputs: the data folder (`Dirs::data`), the key, the value and what carries out an effect in this executable. Return: Err with a message for the user when it is refused or not saved; nothing is changed then. Blocking: it waits on the disk.
pub fn save_setting(data: &Path, key: &str, value: &Value, apply: impl Fn(Effect)) -> Result<(), String> {
    crate::settings_door::save(|| crate::snippets::db_in(data), key, value, apply)
}

/// The saved theme: the Appearance mode ("System", "Light" or "Dark"), the family id (`src/themes.json`) and whether Windows is set to dark apps (what "System" follows). Return: the three.
pub fn theme() -> (String, String, bool) {
    let mode = crate::settings::get_str("theme_mode").unwrap_or_else(|| "System".into());
    let family = crate::settings::get_str("theme_family").unwrap_or_else(|| "default".into());
    (mode, family, crate::platform::system_uses_dark_theme())
}
