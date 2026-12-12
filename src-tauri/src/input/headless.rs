//! File: input/headless.rs
//! Purpose: Input for an executable with no Tauri app (the GPUI experiment `cue-gpui`): the same core, settings-backed bindings and keyboard hook as the app, with only the Dictionary and Settings shortcuts. Their presses, Escape and typed keys go to plain functions the executable gives, on the effects thread; whether a Card is up is asked on the hook thread, so that function must return at once.
//! Contents: Hooks — what the executable is told and asked; HOOKS / escape / typing / card_up / never — the catalog's functions, forwarding to the hooks; SPECS / CATALOG — the two shortcuts; carry_out / spawn_effects — the effects thread; start_headless — starts it all.

use std::sync::mpsc;
use std::sync::{Arc, OnceLock};

use tauri::AppHandle;

use super::api::Input;
use super::app::{launch, ChannelSink, SettingsStore, QUEUE};
use super::catalog::{self, Catalog, Spec, DEFINE, SETTINGS};
use super::effects::{Effect, Gate, Gens, Sink};
use super::error::InputError;
use super::press::Press;

/// What the executable does with the keyboard: `press` runs on a Dictionary shortcut press, `settings` on a Settings shortcut press, `escape` on every Escape, `typing` on a typed key while `card_up` says a Card is up (which also swallows Escape then). `card_up` runs on the hook thread: one atomic load, no lock.
pub struct Hooks {
    pub press: fn(Press),
    pub settings: fn(),
    pub escape: fn(),
    pub typing: fn(),
    pub card_up: fn() -> bool,
}

/// The hooks given to `start_headless`; set once.
static HOOKS: OnceLock<Hooks> = OnceLock::new();

/// Escape was pressed: tells the executable.
fn escape() {
    if let Some(hooks) = HOOKS.get() {
        (hooks.escape)();
    }
}

/// A key was typed while a Card is up: tells the executable.
fn typing() {
    if let Some(hooks) = HOOKS.get() {
        (hooks.typing)();
    }
}

/// Whether a Card is up, asked on the hook thread. Return: the executable's answer, false before it gave its hooks.
fn card_up() -> bool {
    HOOKS.get().is_some_and(|hooks| (hooks.card_up)())
}

/// The catalog's action of a shortcut; never called, the effects thread here hands the press to `Hooks` instead.
fn never(_: &AppHandle, _: Press) {}

/// The Dictionary and Settings shortcuts, with the app's ids (so their stored bindings and switches are read) and defaults.
static SPECS: [Spec; 2] = [
    Spec::press(DEFINE, "Dictionary", catalog::SPECS[3].default, never),
    Spec::press(SETTINGS, "Settings", catalog::SPECS[5].default, never),
];

/// The two shortcuts and the observers of Escape and typing, as the app's catalog has them for the dictionary.
static CATALOG: Catalog =
    Catalog { specs: &SPECS, on_escape: &[escape], on_key_down: &[typing], typing_wanted: card_up, holds_escape: card_up };

/// Carries out one effect: a fresh press goes to `Hooks::press` (Dictionary) or `Hooks::settings`, Escape and typing to their observers, a report to the log. Input: the gate, the hooks and the effect.
fn carry_out(gate: &mut Gate, hooks: &Hooks, effect: Effect) {
    match effect {
        Effect::Action { idx, down, gen, press } => {
            if !(gate.admit(idx as usize, down, gen) && down) {
                return;
            }
            match (idx, press) {
                (0, Some(press)) => (hooks.press)(press),
                (1, _) => (hooks.settings)(),
                _ => {}
            }
        }
        Effect::Escape => CATALOG.on_escape.iter().for_each(|f| f()),
        Effect::Typing => CATALOG.on_key_down.iter().for_each(|f| f()),
        Effect::Report(message) => crate::log::note(&format!("input: {message}")),
        Effect::Check | Effect::Views => {}
    }
}

/// Starts the effects thread and returns the queue to it. Input: the shortcut generations. Return: the sink, or why the thread could not start.
fn spawn_effects(gens: Arc<Gens>) -> Result<Box<dyn Sink>, InputError> {
    let (tx, rx) = mpsc::sync_channel::<Effect>(QUEUE);
    crate::guard::spawn("cue-input-effects", 256 * 1024, move || {
        let mut gate = Gate::new(gens, SPECS.len());
        while let Ok(effect) = rx.recv() {
            if let Some(hooks) = HOOKS.get() {
                let _ = crate::guard::contain(|| carry_out(&mut gate, hooks, effect));
            }
            let _ = gate.owed_releases();
        }
    })
    .map_err(|e| InputError::Unavailable(format!("Cue could not start its shortcuts: {e}")))?;
    Ok(Box::new(ChannelSink(tx)))
}

/// Starts input for an executable with no Tauri app: the stored Dictionary binding, the effects thread and the keyboard hook. Settings must be read first (`settings::open_in`). Input: the hooks (only the first call's are kept). Return: the handles once the hook is installed, or the reason it could not be, as a sentence.
pub fn start_headless(hooks: Hooks) -> Result<Input, String> {
    let _ = HOOKS.set(hooks);
    launch(&CATALOG, Arc::new(SettingsStore), |core| spawn_effects(core.gens())).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::{catalog, SPECS};

    /// The two shortcuts are the app's Dictionary and Settings shortcuts, with their ids and defaults, in the order `carry_out` reads them.
    #[test]
    fn the_shortcuts_are_the_apps() {
        for (ours, app, id) in [(&SPECS[0], &catalog::SPECS[3], catalog::DEFINE), (&SPECS[1], &catalog::SPECS[5], catalog::SETTINGS)] {
            assert_eq!((ours.id, ours.default), (app.id, app.default));
            assert_eq!(app.id, id);
        }
    }
}
