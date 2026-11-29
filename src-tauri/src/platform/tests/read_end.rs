//! File: platform/tests/read_end.rs
//! Purpose: The plain facts of a read's end: each stop has its own log word, and a worker's menu sample stands for the press only when it began before the release.
//! Contents: each_stop_has_its_word; a_menu_sample_counts_only_from_before_the_release.

use std::time::{Duration, Instant};

use crate::input::Stop;
use crate::platform::read_end::{menu_at_press, stopped};
use crate::platform::ReadOutcome;

/// Each way a read stops (Escape, a second press, a reset, keys held too long) is named by its own outcome word.
#[test]
fn each_stop_has_its_word() {
    let stops = [
        (Stop::Escape, ReadOutcome::Escape),
        (Stop::Repress, ReadOutcome::Repress),
        (Stop::Reset, ReadOutcome::Reset),
        (Stop::Held, ReadOutcome::Held),
    ];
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
