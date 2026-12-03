//! File: crates/cue-data/src/lib.rs
//! Purpose: cue-data, Cue's stored data shared by both hosts (the Tauri app's `cue_lib` and the GPUI port): the files and databases and how they are read. No Tauri, no GPUI.
//! Contents: dictionary — the installed dictionary packs (`pack`) the book over them (`book`) and the Looked Up words (`words`); notes — the notes database; fsutil — the one way a file is written (atomically) or set aside; settings — the settings file and its in-memory store.

pub mod dictionary;
pub mod fsutil;
pub mod notes;
pub mod settings;
