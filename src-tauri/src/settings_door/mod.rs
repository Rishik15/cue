//! File: settings_door/mod.rs
//! Purpose: The settings window's write door, the one for both hosts (the Tauri app and, through `host`, the GPUI port): checks a write against the allow-list, saves it through `settings::update` and has the host carry out the effects the key has, so `settings` itself stays a store that knows no feature.
//! Contents: save — one checked write, for any host; set_setting — the window's write command; validate — the allow-list; effects — what each saved key changes.

mod effects;
mod validate;

use std::path::PathBuf;

use serde_json::Value;
use tauri::AppHandle;

pub use effects::Effect;
use validate::validate;

/// Writes one setting the user chose: checks it, saves it (the snippet keys that decide clashes under the snippets' lock) and then has the host carry out each of the key's effects. Inputs: where the snippets file is, asked only for those snippet keys, the key, the value and what carries out an effect. Returns Err with a message when validation fails, the settings are read-only or the save fails; nothing is changed then. Blocking; call it from a worker thread.
pub fn save(snippets: impl FnOnce() -> Result<PathBuf, String>, key: &str, value: &Value, apply: impl Fn(Effect)) -> Result<(), String> {
    validate(key, value)?;
    crate::snippets::change_setting(snippets, key, value, || crate::settings::update(&[(key, Some(value.clone()))]))?;
    effects::effects(key).iter().for_each(|effect| apply(*effect));
    Ok(())
}

/// Writes one validated setting from the UI and applies its effects (`save`). Inputs: the app, the key and the value. Returns Err with a message when validation fails, the settings are read-only or the save fails; the UI restores its previous value then.
#[tauri::command]
pub async fn set_setting(app: AppHandle, key: String, value: Value) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        save(|| crate::snippets::db_path(&app), &key, &value, |effect| effects::apply(&app, effect))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests;
