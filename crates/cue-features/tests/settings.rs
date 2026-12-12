//! File: crates/cue-features/tests/settings.rs
//! Purpose: The GPUI app's settings end to end on a real settings file: Cue's data folders point at a temporary one, so this is a process of its own with one test.
//! Contents: the calls counted; the test of a refused, a saved and an early write.

use std::sync::atomic::{AtomicU32, Ordering};

use cue_features::settings::{get, install, save};
use serde_json::{json, Value};

/// How often the shortcut engine was told to re-read its switches, and the windows to follow the theme.
static SHORTCUTS: AtomicU32 = AtomicU32::new(0);
static THEME: AtomicU32 = AtomicU32::new(0);

/// The shortcut engine's re-read, counted.
fn shortcuts() {
    SHORTCUTS.fetch_add(1, Ordering::SeqCst);
}

/// The windows' look at the theme, counted.
fn theme() {
    THEME.fetch_add(1, Ordering::SeqCst);
}

/// The two counts.
fn told() -> (u32, u32) {
    (SHORTCUTS.load(Ordering::SeqCst), THEME.load(Ordering::SeqCst))
}

/// A write before the app is ready is refused; after it a good value is on disk, read back and followed by its effect, and a bad key, type or range is refused with Tauri's sentence, saves nothing and reaches nothing.
#[test]
fn a_write_passes_tauris_door_and_reaches_its_effects() {
    let root = tempfile::tempdir().expect("a folder");
    for folder in ["APPDATA", "LOCALAPPDATA"] {
        std::env::set_var(folder, root.path());
    }
    let data = cue_lib::host::start("cue.log").expect("the data folders").data;
    assert!(save("theme_mode", &json!("Dark")).is_err_and(|e| e.contains("not ready")));
    install(data.clone(), shortcuts, theme);

    save("theme_mode", &json!("Dark")).expect("saved");
    assert_eq!((get("theme_mode"), told()), (Some(json!("Dark")), (0, 1)));
    assert_eq!(cue_lib::host::theme().0, "Dark");
    save("define_shortcut_on", &json!(false)).expect("saved");
    assert_eq!(told(), (1, 2));
    save("snippets_match_case", &json!(true)).expect("checked against the snippets and saved");

    let before = told();
    for (key, value, why) in [
        ("theme_mode", json!("dark"), "Invalid value for theme_mode."),
        ("theme_family", json!("no-such-theme"), "Invalid value for theme_family."),
        ("max_record_secs", json!(3601), "Invalid value for max_record_secs."),
        ("define_shortcut", json!("Ctrl+A"), "Unknown setting: define_shortcut"),
    ] {
        assert_eq!(save(key, &value), Err(why.into()));
    }
    assert_eq!(told(), before);
    let file: Value = serde_json::from_slice(&std::fs::read(data.join("settings.json")).expect("the file")).expect("json");
    assert_eq!(file, json!({ "theme_mode": "Dark", "settings_version": 1, "define_shortcut_on": false, "snippets_match_case": true }));
}
