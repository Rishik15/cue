//! File: input/tests/press.rs
//! Purpose: The worker side of a press, as pure decisions on the board: a release latched before the wait, a release that wakes it, a reset that is never a release, the 5 s hold limit (a latched release recorded past it included), a cancel that wakes it promptly with its reason, the final modifier check for every modifier key, and a click's press (no release) that still waits out a held modifier.
//! Contents: board tests; `later` — does something on another thread after a pause.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::input::press::{Board, Stop, HOLD_LIMIT};
use crate::input::Mods;

/// No cancel.
fn none() -> Option<Stop> {
    None
}

/// Runs `f` on another thread after `ms` milliseconds. Return: the thread.
fn later(ms: u64, f: impl FnOnce() + Send + 'static) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(ms));
        f();
    })
}

/// A release that came before the worker waits is latched: the wait returns at once with its moment; another press's release is not this one's.
#[test]
fn a_release_before_the_wait_is_latched() {
    let board = Board::default();
    let (first, second) = (board.press(1, Instant::now()), board.press(2, Instant::now()));
    let at = Instant::now();
    board.released(1, at);
    assert_eq!(board.wait_release(&first, &none), Ok(at));
    assert_eq!(board.release_time(&first), Some(at));
    assert_eq!(board.release_time(&second), None);
}

/// A release that comes while the worker waits wakes it at once, long before the hold limit.
#[test]
fn a_release_during_the_wait_wakes_it() {
    let board = Arc::new(Board::default());
    let press = board.press(7, Instant::now());
    let b = board.clone();
    let t = later(30, move || b.released(7, Instant::now()));
    let start = Instant::now();
    assert!(board.wait_release(&press, &none).is_ok());
    assert!(start.elapsed() < Duration::from_secs(1));
    t.join().unwrap();
}

/// A reset (lock, resume, desktop change, overflow) ends the wait as `Reset`, never as a release, also for a release already marked, and also for the final modifier check.
#[test]
fn a_reset_is_not_a_release() {
    let board = Arc::new(Board::default());
    let press = board.press(3, Instant::now());
    board.released(3, Instant::now());
    board.reset();
    assert_eq!(board.wait_release(&press, &none), Err(Stop::Reset));
    assert_eq!(board.release_time(&press), None);
    let waiting = board.press(4, Instant::now());
    let b = board.clone();
    let t = later(30, move || b.reset());
    assert_eq!(board.wait_release(&waiting, &none), Err(Stop::Reset));
    t.join().unwrap();
    let held = board.press(5, Instant::now());
    let b = board.clone();
    let t = later(30, move || b.reset());
    assert_eq!(board.wait_keys_up(&held, &|| Mods::CTRL_L, &|| Mods::CTRL_L, &none), Err(Stop::Reset));
    t.join().unwrap();
}

/// Keys held to 5 s after the press end the wait as `Held` at the limit, not before.
#[test]
fn keys_held_past_the_limit_give_held() {
    let board = Board::default();
    let press = board.press(1, Instant::now() - HOLD_LIMIT + Duration::from_millis(60));
    let start = Instant::now();
    assert_eq!(board.wait_release(&press, &none), Err(Stop::Held));
    assert!(start.elapsed() >= Duration::from_millis(50));
    assert!(start.elapsed() < Duration::from_secs(1));
}

/// A release latched before a delayed worker waits counts only when it was recorded within the hold limit: exactly at `press.at + HOLD_LIMIT` it is the release, a moment after it is `Held`, even though the worker only asks later.
#[test]
fn a_latched_release_past_the_limit_is_held() {
    let board = Board::default();
    let at = Instant::now() - HOLD_LIMIT - Duration::from_secs(2);
    let (on_time, late) = (board.press(1, at), board.press(2, at));
    board.released(1, at + HOLD_LIMIT);
    board.released(2, at + HOLD_LIMIT + Duration::from_millis(1));
    assert_eq!(board.wait_release(&on_time, &none), Ok(at + HOLD_LIMIT));
    assert_eq!(board.wait_release(&late, &none), Err(Stop::Held));
}

/// Escape and a second press wake every wait at once (release, final modifier check) with their own reason.
#[test]
fn a_cancel_wakes_the_wait_with_its_reason() {
    for (code, why) in [(1u8, Stop::Escape), (2, Stop::Repress)] {
        let board = Arc::new(Board::default());
        let flag = Arc::new(AtomicU8::new(0));
        let read = flag.clone();
        let cancel = move || match read.load(Ordering::Acquire) {
            1 => Some(Stop::Escape),
            2 => Some(Stop::Repress),
            _ => None,
        };
        let press = board.press(1, Instant::now());
        let (b, f) = (board.clone(), flag.clone());
        let t = later(30, move || {
            f.store(code, Ordering::Release);
            b.wake();
        });
        let start = Instant::now();
        assert_eq!(board.wait_release(&press, &cancel), Err(why));
        assert!(start.elapsed() < Duration::from_secs(1));
        t.join().unwrap();
        assert_eq!(board.wait_keys_up(&press, &|| Mods::SHIFT_L, &|| Mods::SHIFT_L, &cancel), Err(why));
    }
}

/// The final check passes at once when neither Windows nor the reducer shows a modifier down.
#[test]
fn no_modifier_down_passes_at_once() {
    let board = Board::default();
    let press = board.press(1, Instant::now());
    assert_eq!(board.wait_keys_up(&press, &|| Mods::NONE, &|| Mods::NONE, &none), Ok(()));
}

/// A modifier down at the check, on either side of Ctrl, Shift, Alt and Win, waits for the reducer's next all-up edge and then goes on; without that edge it gives up at the hold limit.
#[test]
fn a_held_modifier_waits_for_the_next_all_up_edge() {
    let every = [Mods::CTRL_L, Mods::CTRL_R, Mods::SHIFT_L, Mods::SHIFT_R, Mods::ALT_L, Mods::ALT_R, Mods::WIN_L, Mods::WIN_R];
    for m in every {
        let board = Arc::new(Board::default());
        let press = board.press(1, Instant::now());
        let b = board.clone();
        let t = later(30, move || b.all_up(m));
        let start = Instant::now();
        assert_eq!(board.wait_keys_up(&press, &move || m, &|| Mods::NONE, &none), Ok(()), "{m:?}");
        assert!(start.elapsed() >= Duration::from_millis(20), "{m:?} went on before the edge");
        t.join().unwrap();
        let fresh = Board::default();
        let stuck = fresh.press(2, Instant::now() - HOLD_LIMIT + Duration::from_millis(40));
        assert_eq!(fresh.wait_keys_up(&stuck, &move || m, &|| Mods::NONE, &none), Err(Stop::Held), "{m:?}");
    }
}

/// An all-up edge while the reducer still counts a modifier down (pressed again at once) keeps the wait going.
#[test]
fn an_edge_with_a_modifier_still_held_keeps_waiting() {
    let board = Arc::new(Board::default());
    let press = board.press(1, Instant::now() - HOLD_LIMIT + Duration::from_millis(150));
    let b = board.clone();
    let t = later(30, move || b.all_up(Mods::ALT_L));
    assert_eq!(board.wait_keys_up(&press, &|| Mods::ALT_L, &|| Mods::ALT_L, &none), Err(Stop::Held));
    t.join().unwrap();
}

/// The all-up edge was published before the worker looked, and Windows still shows the modifier it released (the hook runs before Windows updates its key state): the worker goes on at once instead of waiting for an edge that already came.
#[test]
fn an_edge_published_before_the_check_is_not_lost() {
    let board = Board::default();
    let press = board.press(1, Instant::now() - HOLD_LIMIT + Duration::from_millis(100));
    board.all_up(Mods::ALT_L);
    assert_eq!(board.wait_keys_up(&press, &|| Mods::ALT_L, &|| Mods::NONE, &none), Ok(()));
    assert!(board.keys_clear(&|| Mods::ALT_L, &|| Mods::NONE));
}

/// A modifier Windows shows down that the reducer never saw (not the one its last all-up edge released) still holds the copy back; one the reducer already counts down (Windows not caught up yet) does too.
#[test]
fn only_the_lagging_modifier_is_forgiven() {
    let board = Board::default();
    board.all_up(Mods::ALT_L);
    assert!(!board.keys_clear(&|| Mods::CTRL_R, &|| Mods::NONE));
    assert!(!board.keys_clear(&|| Mods::NONE, &|| Mods::SHIFT_L));
    assert!(board.keys_clear(&|| Mods::NONE, &|| Mods::NONE));
    let press = board.press(1, Instant::now() - HOLD_LIMIT + Duration::from_millis(40));
    assert_eq!(board.wait_keys_up(&press, &|| Mods::CTRL_R, &|| Mods::NONE, &none), Err(Stop::Held));
}

/// A click's press (`Press::now`: number 0, which no release names) never sees a release, but its modifier wait holds the re-read's copy keys while the user holds Shift through the Paste click, and lets them go at the all-up edge, long before the hold limit.
#[test]
fn a_click_press_waits_out_a_held_shift() {
    let board = Arc::new(Board::default());
    let click = board.press(0, Instant::now());
    board.released(1, Instant::now());
    assert_eq!(board.release_time(&click), None);
    let shift = Arc::new(AtomicU8::new(1));
    let (b, s) = (board.clone(), shift.clone());
    let t = later(40, move || {
        s.store(0, Ordering::SeqCst);
        b.all_up(Mods::SHIFT_L);
    });
    let os = move || if shift.load(Ordering::SeqCst) == 1 { Mods::SHIFT_L } else { Mods::NONE };
    let start = Instant::now();
    assert_eq!(board.wait_keys_up(&click, &os, &|| Mods::NONE, &none), Ok(()));
    assert!(start.elapsed() >= Duration::from_millis(35), "the copy keys waited for Shift");
    assert!(start.elapsed() < Duration::from_secs(1));
    t.join().unwrap();
}
