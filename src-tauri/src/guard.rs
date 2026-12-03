//! File: guard.rs
//! Purpose: The Tauri app's side of the panic guard (`cue_runtime::guard`): the crash log in the app's data folder, caught panics told through `status`, and a user action's thread that reports when it cannot start.
//! Contents: install — the panic hook with the app's data folder and reporter; spawn_or_report — a guarded thread for a user action, telling the user when it cannot start; the re-export of `cue_runtime::guard` (spawn, contain, Release).

pub use cue_runtime::guard::{contain, spawn, Release};

use tauri::{AppHandle, Manager};

use crate::status;

/// Installs the panic hook and finds the crash log. Input: app handle; call once at start, before any thread of Cue's own runs.
pub fn install(app: &AppHandle) {
    let reporter = app.clone();
    cue_runtime::guard::install(app.path().app_data_dir().ok(), move |problem| status::report(&reporter, problem));
}

/// Starts a named guarded thread for something the user just asked for and tells them when it cannot start. Inputs: app handle, thread name, stack size, a short phrase for the message (such as "The selection flow"), the body. Returns whether the thread started, so the caller can release what it took.
pub fn spawn_or_report(app: &AppHandle, name: &str, stack: usize, what: &str, body: impl FnOnce() + Send + 'static) -> bool {
    match spawn(name, stack, body) {
        Ok(()) => true,
        Err(e) => {
            status::report(app, &format!("{what} could not start: {e}. Restart Cue to try again."));
            false
        }
    }
}
