//! File: crates/cue-features/src/lib.rs
//! Purpose: cue-features, the GPUI port's feature behaviour on Cue's own `cue_lib`, free of GPUI: each feature is one module with a small typed interface that the app wires to windows and views.
//! Contents: dictionary — the Dictionary shortcut's events, opens, Lookups, keyboard rules and Search state; settings — read and write Cue's settings.

pub mod dictionary;
pub mod settings;
