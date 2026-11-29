//! File: input/tests/mod.rs
//! Purpose: Tests of input through its public interface and the scripted keyboard: what passes or is swallowed per edge, which actions are active, one final event per recording, and what the app downstream receives.
//! Contents: shared helpers (a three-shortcut test catalog, view readers) and the scenario modules.

use tauri::AppHandle;

use super::fake::Fake;
use super::view::{Event, RecorderView, Subscription, Update};
use super::{Catalog, Key, Mods, Spec};

mod bare;
mod chord;
mod cost;
mod fixes;
mod gesture;
mod keymap;
mod lift;
mod popup;
mod press;
mod recording;
mod release;
mod saves;
mod shortcuts;
mod stored;

/// A press action that does nothing.
fn noop(_: &AppHandle, _: super::press::Press) {}
/// A hold action that does nothing.
fn noop_hold(_: &AppHandle, _: bool) {}

pub const CA: Mods = Mods(Mods::CTRL_L.0 | Mods::ALT_L.0);

static SPECS: [Spec; 4] = [
    Spec::hold("dictation", "Dictation", (Mods::CTRL_L, Key::Space), noop_hold),
    Spec::press("selection", "Transform Text", (CA, Key::Space), noop),
    Spec::press("grab", "Grab Text", (CA, Key::G), noop),
    Spec::hold("f8", "F8 Hold", (Mods::NONE, Key::F8), noop_hold),
];

pub static CAT: Catalog = Catalog { specs: &SPECS, on_escape: &[], on_key_down: &[], typing_wanted: || true, holds_escape: || false };

/// The same catalog with no listener waiting for typing.
pub static CAT_DEAF: Catalog = Catalog { specs: &SPECS, on_escape: &[], on_key_down: &[], typing_wanted: || false, holds_escape: || false };

/// The same catalog with an open surface that holds Escape.
pub static CAT_HOLD: Catalog = Catalog { specs: &SPECS, on_escape: &[], on_key_down: &[], typing_wanted: || false, holds_escape: || true };

/// A keyboard over the test catalog.
pub fn fake() -> Fake {
    Fake::new(&CAT)
}

/// Every update waiting on the subscription, in order.
pub fn drain(sub: &Subscription<RecorderView>) -> Vec<RecorderView> {
    let mut seen = Vec::new();
    while let Some(update) = sub.try_next() {
        match update {
            Update::Next(v) | Update::Resnapshot(v) => seen.push(v),
        }
    }
    seen
}

/// How many views carry a final event (a cancel or a failure).
pub fn terminals(views: &[RecorderView]) -> usize {
    views.iter().filter(|v| matches!(v.event, Event::Cancelled { .. } | Event::Failed { .. })).count()
}
