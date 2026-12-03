//! File: settings/mod.rs
//! Purpose: The settings file and its in-memory store, without any app: one flat JSON key map read once into a shared snapshot and changed only through one serialized, atomic update. Where the file lives, the typed reads and the window's commands are `cue_lib`'s `settings`.
//! Contents: file — the file on disk (load, classify, set aside, write atomically); store — the snapshot and its one writer.

pub mod file;
pub mod store;
