//! File: input/tests/press.rs
//! Purpose: The worker side of a press, as pure decisions on the board: a release is latched per press, a reset is never a release and stops every earlier press, a click's press (number 0) never sees a release, and a wake reaches the clipboard waits.
//! Contents: board tests.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use crate::input::press::Board;

/// A release is latched for its own press only: a worker that looks later still sees its moment; another press's release is not this one's.
#[test]
fn a_release_is_latched_per_press() {
    let board = Board::default();
    let (first, second) = (board.press(1, Instant::now()), board.press(2, Instant::now()));
    let at = Instant::now();
    board.released(1, at);
    assert_eq!(board.release_time(&first), Some(at));
    assert_eq!(board.release_time(&second), None);
}

/// A reset (lock, resume, desktop change, overflow) forgets a release already marked and stops every press taken before it, not one taken after.
#[test]
fn a_reset_is_not_a_release() {
    let board = Board::default();
    let press = board.press(3, Instant::now());
    board.released(3, Instant::now());
    board.reset();
    assert_eq!(board.release_time(&press), None);
    assert!(board.reset_since(&press));
    assert!(!board.reset_since(&board.press(4, Instant::now())));
}

/// A click's press (`Press::now`: number 0, which no release names) never sees a release.
#[test]
fn a_click_press_sees_no_release() {
    let board = Board::default();
    let click = board.press(0, Instant::now());
    board.released(1, Instant::now());
    assert_eq!(board.release_time(&click), None);
}

/// A wake (a cancel) and a reset each call the installed waker, so the clipboard waits look at their cancel again.
#[test]
fn a_wake_reaches_the_clipboard_waits() {
    static WOKEN: AtomicU32 = AtomicU32::new(0);
    /// Counts a wake.
    fn count() {
        WOKEN.fetch_add(1, Ordering::SeqCst);
    }
    let board = Board::default();
    board.set_waker(count);
    board.wake();
    board.reset();
    assert_eq!(WOKEN.load(Ordering::SeqCst), 2);
}
