//! File: crates/cue-features/src/settings.rs
//! Purpose: The settings as the resident app reads and writes them: every write goes through Cue's own settings door (`cue_lib::host::save_setting`: its allow-list, ranges, snippet clash check, atomic save and effects table), and what a saved key changes in this executable is carried out here. The window process never writes: it has no owner, and its copy of the settings is the one read at its start.
//! Contents: Owner / OWNER — where the data is and what a saved setting reaches; install — set them, once; get — one saved value; save — write one; Owner::apply — carry out an effect.

use std::path::PathBuf;
use std::sync::OnceLock;

use cue_lib::host::{save_setting, Effect};
use serde_json::Value;

pub use cue_lib::host::setting as get;

/// The data folder, what has the shortcut engine re-read its switches, and what tells the windows that the theme may have changed.
struct Owner {
    data: PathBuf,
    shortcuts: Box<dyn Fn() + Send + Sync>,
    theme: fn(),
}

/// Set once, by the resident app.
static OWNER: OnceLock<Owner> = OnceLock::new();

/// Lets this process write settings, once its input runs. Inputs: the data folder (`Dirs::data`), what has the shortcut engine re-read its switches, and what tells the windows that the theme may have changed (it compares, as every save calls it).
pub fn install(data: PathBuf, shortcuts: impl Fn() + Send + Sync + 'static, theme: fn()) {
    let _ = OWNER.set(Owner { data, shortcuts: Box::new(shortcuts), theme });
}

/// Writes one setting the user chose, with Tauri's checks and effects, then has the windows follow the theme. Inputs: the key and the value. Return: Err with a message for the user when it is refused or not saved; nothing is changed then. It waits on the disk, so not on the GPUI thread.
pub fn save(key: &str, value: &Value) -> Result<(), String> {
    let owner = OWNER.get().ok_or("The settings are not ready yet.")?;
    save_setting(&owner.data, key, value, |effect| owner.apply(effect))?;
    (owner.theme)();
    Ok(())
}

impl Owner {
    /// Carries out one effect of a saved key in this executable. Input: the effect.
    /// shortcut: the snippet expander, the text model and the notes window do not run in cue-gpui yet, so their effects have nothing to reach; each is wired here by the ticket that ports its feature.
    fn apply(&self, effect: Effect) {
        match effect {
            Effect::Shortcuts => (self.shortcuts)(),
            Effect::Expansion | Effect::TextIdle | Effect::NotesWindow => {}
        }
    }
}
