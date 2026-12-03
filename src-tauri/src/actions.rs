//! File: actions.rs
//! Purpose: The text actions as the Tauri app serves them: the registry itself is `cue_domain::actions`, re-exported here; this adds the catalogue command the action editors call.
//! Contents: the re-export of `cue_domain::actions`; ActionInfo — one action as the pages list it; list_actions — the catalogue the action editors read.

pub use cue_domain::actions::*;

use serde::Serialize;

/// One action as the pages list it: its id, label, hint, and whether it needs the model or runs on dictation.
#[derive(Serialize)]
pub struct ActionInfo {
    id: &'static str,
    label: &'static str,
    hint: &'static str,
    model: bool,
    dictation: bool,
}

#[tauri::command]
/// Every action for the Rules page. Return: id, label, hint and flags of each.
pub fn list_actions() -> Vec<ActionInfo> {
    Action::all()
        .map(|a| ActionInfo { id: a.id(), label: a.label(), hint: a.hint(), model: a.needs_model(), dictation: a.for_dictation() })
        .collect()
}
