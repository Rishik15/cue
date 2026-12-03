//! File: input/mod.rs
//! Purpose: Input: one module owns the keyboard. A key press is routed once, by one owner, to exactly one of the tray popup, the recorder, a global shortcut or the foreground app; Escape always works while the hook delivers; a stuck or crashed part fails open. Everything outside this folder sees only the names re-exported here.
//! Contents: the public interface re-exported here (Input, PopupLease, the catalog, Edge / Origin / Verdict, Press / Stop / wake_waiters, Runtime and Sink for a platform, Mods, the key map, lift and the activity mark); behind it `api` and `bridge` (handles and the settings window's commands), `app` (start inside Cue), `headless` (start in an executable with no Tauri app, the GPUI experiment), `bare` (input with no shortcuts for the debug insert test), `core` with `route`, `ledger`, `release`, `gesture`, `recording`, `popup`, `publish`, `commands`, `bindings` and `save` (the reducer and its parts), `effects`, `press` (a shortcut press as a worker sees it: its release mark, a reset, a cancel), `driver` (glue to a platform), `key`, `chord`, `keymap`, `lift`, `shared`, `view`, `health`, `error`, `mailbox`, `catalog`, and in tests `fake` / `fake_parts` (a scripted keyboard) and `tests`.

mod api;
mod app;
#[cfg(debug_assertions)]
mod bare;
mod bindings;
pub mod bridge;
mod catalog;
mod chord;
mod commands;
mod core;
mod dirty;
mod driver;
mod effects;
mod error;
mod gesture;
mod headless;
mod health;
mod key;
mod keymap;
mod ledger;
mod lift;
mod mailbox;
mod popup;
mod press;
mod publish;
mod recording;
mod release;
mod route;
mod save;
mod shared;
mod view;

#[cfg(test)]
mod fake;
#[cfg(test)]
mod fake_parts;
#[cfg(test)]
mod tests;

pub use api::{Input, PopupLease};
pub use app::{refresh_enabled, start};
#[cfg(debug_assertions)]
pub use bare::start_bare;
pub use bridge::{window_closed, Bridge};
pub use catalog::CATALOG;
pub use chord::{Chord, Part};
pub use core::{Edge, Origin, Verdict};
pub use driver::{ArmOutcome, Runtime};
pub use effects::Sink;
pub use headless::{start_headless, Hooks};
pub use health::Health;
pub use key::{Key, Mods};
pub use keymap::{is_phantom_ctrl, slot};
pub use lift::{lift, KeyBatch, KeyStep, LiftGuard};
pub use popup::{PopupKey, Rect};
pub use press::{wake_waiters, Press, Stop};
pub use save::admissible;
pub use shared::{activity_mark, Mark};

#[cfg(test)]
pub use {
    catalog::{Catalog, Spec},
    error::InputError,
    view::{CatalogView, Event, Phase, Reason, RecorderView, Update},
};
