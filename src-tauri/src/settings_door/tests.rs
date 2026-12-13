//! File: settings_door/tests.rs
//! Purpose: Protect the settings door: the window can only write keys it really owns, with the type and range each means, so a bug or hostile page cannot plant keys or out-of-range values.
//! Contents: tests of `validate`, including the settings the harnesses write.

use serde_json::json;

use super::validate;

/// Whether a write is accepted. Inputs: key and value. Returns the verdict.
fn accepted(key: &str, value: serde_json::Value) -> bool {
    validate(key, &value).is_ok()
}

/// A key the window does not own is refused by name, so nothing can be planted.
#[test]
fn unknown_keys_are_refused_with_their_name() {
    assert_eq!(validate("dictation_shortcut", &json!("Ctrl+A")), Err("Unknown setting: dictation_shortcut".into()));
    assert_eq!(validate("__proto__", &json!(true)), Err("Unknown setting: __proto__".into()));
}

/// The removed Insert By choice is no longer a setting: dictation always pastes, so the page cannot write `insert_method`.
#[test]
fn the_removed_insert_method_is_refused() {
    assert_eq!(validate("insert_method", &json!("Always Paste")), Err("Unknown setting: insert_method".into()));
}

/// On/off keys take only booleans; a string "true" or a number is wrong.
#[test]
fn toggles_take_only_booleans() {
    assert!(accepted("show_overlay", json!(false)));
    assert!(!accepted("show_overlay", json!("true")));
    assert!(!accepted("notes_enabled", json!(1)));
    assert!(accepted("settings_shortcut_on", json!(false)));
    assert!(!accepted("settings_shortcut_on", json!("false")));
    assert_eq!(validate("check_updates", &json!(null)), Err("Invalid value for check_updates.".into()));
}

/// Choice keys take exactly one of their options.
#[test]
fn choices_take_only_listed_options() {
    assert!(accepted("dictation_mode", json!("Hold or Toggle")));
    assert!(!accepted("dictation_mode", json!("hold")));
    assert!(accepted("snippets_mode", json!("delimiter")));
    assert!(!accepted("snippets_insert", json!("paste")));
    assert!(!accepted("overlay_position", json!(3)));
}

/// Numbers keep to their range at both ends and must be whole.
#[test]
fn numbers_keep_to_their_range() {
    for (key, low, high) in
        [("max_record_secs", 30, 3600), ("notes_text_size", 12, 20), ("unload_after_secs", -1, 86_400), ("notes_alert_volume", 0, 100)]
    {
        assert!(accepted(key, json!(low)) && accepted(key, json!(high)), "{key} edges");
        assert!(!accepted(key, json!(low - 1)) && !accepted(key, json!(high + 1)), "{key} outside");
    }
    assert!(!accepted("notes_digits", json!(2.5)));
    assert!(!accepted("min_record_ms", json!("100")));
}

/// Free text keeps to its length (counted in characters) and the ending of a trigger takes no control character.
#[test]
fn text_keys_keep_to_their_length() {
    assert!(accepted("vocabulary", json!("x".repeat(20_000))));
    assert!(!accepted("vocabulary", json!("x".repeat(20_001))));
    assert!(accepted("mic_device", json!("é".repeat(200))));
    assert!(!accepted("mic_device", json!("é".repeat(201))));
    assert!(accepted("snippets_ending", json!(" .,")));
    assert!(!accepted("snippets_ending", json!("a\nb")));
}

/// Models and theme families must exist in their catalogs.
#[test]
fn models_and_themes_must_exist() {
    assert!(!accepted("speech_model", json!("no-such-model")));
    assert!(!accepted("text_model", json!("no-such-model")));
    assert!(!accepted("theme_family", json!("no-such-theme")));
    assert!(!accepted("speech_model", json!(5)));
}

/// The strip's last action used is an action id of at most 300 characters, never another type.
#[test]
fn the_strip_last_action_is_a_short_text() {
    assert!(accepted("strip_last_action", json!("action:correct")));
    assert!(accepted("strip_last_action", json!("x".repeat(300))));
    assert!(!accepted("strip_last_action", json!("x".repeat(301))));
    assert!(!accepted("strip_last_action", json!(3)));
}

/// Every setting a harness writes (`scripts/lib/settings.json`, read by bench, smoke and speech-smoke) passes the door, so a renamed key or a changed range fails here instead of in a Windows run.
#[test]
fn harness_settings_pass_the_door() {
    let all: serde_json::Value = serde_json::from_str(include_str!("../../../scripts/lib/settings.json")).unwrap();
    let harnesses = all.as_object().unwrap();
    assert!(harnesses.len() >= 3);
    for (harness, values) in harnesses {
        for (key, value) in values.as_object().unwrap() {
            assert!(validate(key, value).is_ok(), "{harness}: {key} = {value} is refused by settings_door::validate");
        }
    }
}

/// The GPUI Settings window's saved bounds pass only in their shape, with a size, a near edge and a real scale.
#[test]
fn settings_bounds_take_only_sane_rectangles() {
    assert!(accepted("settings_bounds", json!({"rect": {"left": -1900, "top": 20, "right": -1100, "bottom": 620}, "scale": 1.5})));
    assert!(!accepted("settings_bounds", json!({"rect": {"left": 0, "top": 0, "right": 0, "bottom": 620}, "scale": 1.0})));
    assert!(!accepted("settings_bounds", json!({"rect": {"left": 0, "top": 0, "right": 800, "bottom": 600}, "scale": 99.0})));
    assert!(!accepted("settings_bounds", json!("0,0,800,600")));
}
