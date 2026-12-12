//! File: settings/autostart.rs
//! Purpose: Launch at Login: the per-user Run entry ("Cue", this executable with `--background`), read and changed through `auto-launch` as the autostart plugin did, with every failure shown to the user. It needs no app handle, so the GPUI app shares it.
//! Contents: launcher — the entry; autostart / set_autostart_on — read and change it; get_autostart / set_autostart — the two commands the General page calls; enable_autostart_once — Launch at Login on at first run.

use auto_launch::{AutoLaunch, AutoLaunchBuilder};
use tauri::{AppHandle, Manager};

/// The Run entry: named "Cue" (the product name), starting this executable with `--background`. Return: it, or the system's message.
fn launcher() -> Result<AutoLaunch, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    AutoLaunchBuilder::new()
        .set_app_name("Cue")
        .set_app_path(&exe.display().to_string())
        .set_args(&["--background"])
        .build()
        .map_err(|e| e.to_string())
}

/// Whether Launch at Login is on. Return: the answer, or the system's message when the entry cannot be read, so the page can say so instead of showing "off".
pub fn autostart() -> Result<bool, String> {
    launcher()?.is_enabled().map_err(|e| e.to_string())
}

/// Turns Launch at Login on or off. Input: the wanted state. Return: Err with the system's message on failure.
pub fn set_autostart_on(on: bool) -> Result<(), String> {
    let launch = launcher()?;
    (if on { launch.enable() } else { launch.disable() }).map_err(|e| e.to_string())
}

/// Command: whether Launch at Login is on, as `autostart`.
#[tauri::command]
pub fn get_autostart() -> Result<bool, String> {
    autostart()
}

/// Command: turns Launch at Login on or off, as `set_autostart_on`. Input: the wanted state.
#[tauri::command]
pub fn set_autostart(on: bool) -> Result<(), String> {
    set_autostart_on(on)
}

/// First run (`onboarded` unset): in a release build only (a dev build must not register its own exe in the Run key), turn Launch at Login on, once. The marker is a file, not a setting, so that a user who turns Launch at Login off before finishing onboarding is not switched back on. Input: the app handle; a failure is shown to the user.
pub fn enable_autostart_once(app: &AppHandle) {
    if cfg!(debug_assertions) || super::get("onboarded").is_some() {
        return;
    }
    let Ok(dir) = app.path().app_data_dir() else { return };
    let marker = dir.join("autostart.seeded");
    if marker.exists() || std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&marker, b"")).is_err() {
        return;
    }
    if let Err(e) = set_autostart_on(true) {
        crate::status::report(app, &format!("Could not turn on Launch at Login: {e}. Turn it on in Settings."));
    }
}
