//! File: platform/tests/read_end.rs
//! Purpose: The plain facts of a read's end: each stop has its own log word, a worker's menu sample stands for the press only when it began before the release, and how the copy is asked for (keys, or always a copy message to Notepad's edit control).
//! Contents: each_stop_has_its_word; a_menu_sample_counts_only_from_before_the_release; notepads_editor_always_copies_by_message; a_message_copy_passes_only_the_same_control_or_the_menu.

use std::time::{Duration, Instant};

use crate::input::Stop;
use crate::platform::read_end::{copy_by, focus_holds, menu_at_press, stopped, CopyBy};
use crate::platform::ReadOutcome;

/// Each way a read stops (Escape, a second press, a reset) is named by its own outcome word.
#[test]
fn each_stop_has_its_word() {
    let stops = [(Stop::Escape, ReadOutcome::Escape), (Stop::Repress, ReadOutcome::Repress), (Stop::Reset, ReadOutcome::Reset)];
    for (stop, outcome) in stops {
        assert_eq!(stopped(stop), outcome);
    }
}

/// The menu-bar state at the press, from a worker's sample: a sample begun before the release (or with the keys still down) is believed either way; a worker that sampled only after the release (delayed) cannot tell the user's menu from the shortcut's Alt's, so the menu counts as open and is left alone.
#[test]
fn a_menu_sample_counts_only_from_before_the_release() {
    let began = Instant::now();
    for sampled in [true, false] {
        assert_eq!(menu_at_press(sampled, began, None), sampled);
        assert_eq!(menu_at_press(sampled, began, Some(began + Duration::from_millis(5))), sampled);
    }
    assert!(menu_at_press(false, began + Duration::from_millis(5), Some(began)), "delayed worker: left alone");
    assert!(menu_at_press(true, began + Duration::from_millis(5), Some(began)));
}

/// Notepad's edit control focused at the press is always copied by message, whatever the menu sample said: with the shortcut's Alt still held, the lift around copy keys would release it and Notepad enters its menu on that release. Any other control keeps the copy keys, the menu host included.
#[test]
fn notepads_editor_always_copies_by_message() {
    assert_eq!(copy_by("RichEditD2DPT"), CopyBy::Message);
    assert_eq!(copy_by("InputSiteWindowClass"), CopyBy::Keys, "a user's menu had the focus at the press");
    assert_eq!(copy_by("Edit"), CopyBy::Keys);
    assert_eq!(copy_by(""), CopyBy::Keys);
}

/// Keys need the control focused at the press to have the focus still (or it was unknown); a message to that control passes too when the focus moved to Notepad's menu (the shortcut's Alt), but never when it moved to another control, such as the Find box.
#[test]
fn a_message_copy_passes_only_the_same_control_or_the_menu() {
    assert!(focus_holds(CopyBy::Keys, 5, 5, || true));
    assert!(focus_holds(CopyBy::Keys, 0, 9, || false));
    assert!(!focus_holds(CopyBy::Keys, 5, 9, || true), "keys would go to the menu");
    assert!(focus_holds(CopyBy::Message, 5, 5, || false), "the same control");
    assert!(focus_holds(CopyBy::Message, 5, 9, || true), "the menu host has the focus");
    assert!(!focus_holds(CopyBy::Message, 5, 9, || false), "another control (the Find box)");
}
