//! File: log.rs
//! Purpose: Cue's activity log in the app's data folder: the writer is `cue_runtime::log`, this adds where the Tauri app keeps it.
//! Contents: init — the log in the app's data folder; the re-export of `cue_runtime::log` (init_in, note, stage, append, stage_line).

pub use cue_runtime::log::*;

use tauri::{AppHandle, Manager};

/// Remembers where `cue.log` lives, creating the data folder. Input: the app handle. Returns nothing; without a data folder `note` does nothing.
pub fn init(app: &AppHandle) {
    init_in(app.path().app_data_dir().ok(), "cue.log");
}

#[cfg(test)]
mod tests;
