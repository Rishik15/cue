//! File: crates/cue-features/src/settings/mod.rs
//! Purpose: The settings as the resident app reads and writes them: every write goes through Cue's own settings door (`cue_lib::host::save_setting`: its allow-list, ranges, snippet clash check, atomic save and effects table), and what a saved key changes in this executable is carried out here. The window process never writes: its Settings window shows a choice at once (`Shown`) and asks the resident, which saves on one thread in the order asked and answers with the value it has now. Launch at Login is the Run entry, as in Tauri. The search over the settings (`index`, `find`), the page history (`nav`) and the General page's choices (`general`) are ported from the Tauri window.
//! Contents: Owner / OWNER — where the data is and what a saved setting reaches; install — set them, once; get — one saved value; save — write one; Owner::apply — carry out an effect; values — what a Settings window opens on; now — a key's value as Cue has it; store — save a choice and report a failure; SAVES / save_in_order — the one thread that saves.

mod find;
mod general;
mod index;
mod nav;
mod shown;

use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};

use cue_lib::host::{self, save_setting, Effect};
use cue_process::surface::Values;
use cue_runtime::lock::lock;
use cue_runtime::log::note;
use serde_json::Value;

pub use find::{Find, Key, Outcome, Pick};
pub use general::{unload_label, FAMILY, KEYS, LOGIN, MODE, MODES, OPEN_ON_LAUNCH, UNLOAD, UNLOAD_SECS};
pub use index::{parts, picks, search, Entry, Group, Page, PAGES, SETTINGS};
pub use nav::History;
pub use shown::Shown;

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

/// A key's value as Cue has it now: Launch at Login read from the Run entry (`Null` when it cannot be read), any other from the settings (`Null` when unset). Input: the key. Return: the value.
pub fn now(key: &str) -> Value {
    if key == LOGIN {
        return host::autostart().map_or(Value::Null, Value::Bool);
    }
    get(key).unwrap_or(Value::Null)
}

/// What a Settings window opens on: every key its pages show, as Cue has it now; a Launch at Login that cannot be read is told on the message pill (as the Tauri page does) and shown off. Return: the values.
pub fn values() -> Values {
    if let Err(e) = host::autostart() {
        host::show_pill(&format!("Cue could not read whether it starts with Windows: {e}"));
    }
    KEYS.iter().map(|key| ((*key).to_owned(), now(key))).collect()
}

/// Saves one choice of the Settings window: Launch at Login to the Run entry, any other key through `save`; a refusal or failure is shown on the message pill, as the Tauri window shows it on its toast. It waits on the disk. Inputs: the key and the value. Return: the value Cue has now.
pub fn store(key: &str, value: &Value) -> Value {
    let saved = if key == LOGIN {
        value.as_bool().ok_or_else(|| "Launch at Login takes on or off.".to_owned()).and_then(host::set_autostart_on)
    } else {
        save(key, value)
    };
    if let Err(e) = saved {
        host::show_pill(&e);
    }
    now(key)
}

/// A save and what to do with its outcome.
type Job = Box<dyn FnOnce() + Send>;

/// The way to the one thread that saves, started with the first save; it sleeps on its queue.
static SAVES: Mutex<Option<Sender<Job>>> = Mutex::new(None);

/// The stack of the thread that saves.
const STACK: usize = 512 * 1024;

/// Saves a choice on the one settings thread, after every save asked before it (as the Tauri window queues each key's writes), then hands the value Cue has now to `then`. A thread that cannot start is logged and the choice answered unsaved. Inputs: the key, the value and what takes the answer.
pub fn save_in_order(key: String, value: Value, then: impl FnOnce(String, Value) + Send + 'static) {
    let job: Job = Box::new(move || {
        let now = store(&key, &value);
        then(key, now);
    });
    let mut saves = lock(&SAVES);
    let job = match saves.as_ref() {
        Some(tx) => match tx.send(job) {
            Ok(()) => return,
            Err(back) => back.0,
        },
        None => job,
    };
    let (tx, rx) = channel::<Job>();
    let started =
        std::thread::Builder::new().name("settings-save".into()).stack_size(STACK).spawn(move || rx.into_iter().for_each(|job| job()));
    match started {
        Ok(_) => {
            let _ = tx.send(job);
            *saves = Some(tx);
        }
        Err(e) => note(&format!("settings: the thread that saves could not start: {e}")),
    }
}
