//! File: input/press.rs
//! Purpose: The end of a shortcut press as a feature's worker sees it: the reducer marks, at the hook edge, when the last key of a press's chord went up (latched per press, so a worker that starts waiting later sees it at once), when every modifier is up, and when the key state was reset. A worker waits on that board, woken by those edges, by a cancel and by the 5 s hold limit; nothing polls and nothing runs at idle.
//! Contents: HOLD_LIMIT; Press — one shortcut press (number, moment, reset count); Stop — why a wait ended without the release; Board — the marks and the condition variable, written by the reducer and waited on by workers (`down_now` decides which modifiers count as down); Press::now — a press for a click; Press::released / keys_up / keys_clear / stopped / release_time — the waits and checks a feature uses (through the installed `Shared`); wake_waiters — a cancel wakes every wait.

use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::key::Mods;
use super::shared::global;
use crate::lock::{lock, wait_timeout};

/// How long after the press a worker waits for the keys to be let go before it gives up (`Stop::Held`): Cue never copies under the user's fingers.
pub const HOLD_LIMIT: Duration = Duration::from_secs(5);
/// How many releases the board remembers; a worker looks for its own press within moments of it, so older ones are dropped.
const KEPT: usize = 16;

/// One shortcut press: its number (one per press, never reused), the moment of the hook edge and the reset count then, so a later reset ends its waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Press {
    pub id: u64,
    pub at: Instant,
    resets: u64,
}

/// Why a wait for a press ended without it: Escape, the same shortcut pressed again, the key state was reset (lock, resume, desktop change, a full queue), or the keys were held past `HOLD_LIMIT`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Escape,
    Repress,
    Reset,
    Held,
}

/// What the reducer has marked so far.
#[derive(Default)]
struct Marks {
    released: VecDeque<(u64, Instant)>,
    resets: u64,
    all_up: u64,
    last_up: Mods,
}

/// The marks of the hook edges that end a press, with the condition variable every waiter sleeps on. The reducer writes under a short lock; workers wait.
#[derive(Default)]
pub struct Board {
    marks: Mutex<Marks>,
    changed: Condvar,
    waker: OnceLock<fn()>,
}

impl Board {
    /// A press numbered `id` at `at`, bound to the current reset count. Input: the number and the moment. Return: the press.
    pub fn press(&self, id: u64, at: Instant) -> Press {
        Press { id, at, resets: lock(&self.marks).resets }
    }

    /// Sets the function that also wakes the waits outside this board (the clipboard gate); the first call wins.
    pub fn set_waker(&self, waker: fn()) {
        let _ = self.waker.set(waker);
    }

    /// Marks press `id` released at `at` and wakes the waiters. Called by the reducer at the edge where the last chord key went up.
    pub fn released(&self, id: u64, at: Instant) {
        let mut marks = lock(&self.marks);
        marks.released.push_back((id, at));
        if marks.released.len() > KEPT {
            marks.released.pop_front();
        }
        drop(marks);
        self.changed.notify_all();
    }

    /// Marks an edge after which no modifier is down, with the modifier that edge released (Windows may still show it down for a moment), and wakes the waiters.
    pub fn all_up(&self, last: Mods) {
        let mut marks = lock(&self.marks);
        marks.all_up += 1;
        marks.last_up = last;
        drop(marks);
        self.changed.notify_all();
    }

    /// The key state was reset: every press taken before ends its waits with `Stop::Reset`, never as a release.
    pub fn reset(&self) {
        let mut marks = lock(&self.marks);
        marks.resets += 1;
        marks.released.clear();
        drop(marks);
        self.wake();
    }

    /// Wakes every waiter, here and (through the installed waker) in the clipboard waits, so they look at their cancel again.
    pub fn wake(&self) {
        drop(lock(&self.marks));
        self.changed.notify_all();
        if let Some(waker) = self.waker.get() {
            waker();
        }
    }

    /// When press `press` was released, without waiting. Return: the moment, None when not yet (or reset since).
    pub fn release_time(&self, press: &Press) -> Option<Instant> {
        let marks = lock(&self.marks);
        (marks.resets == press.resets).then(|| marks.released.iter().find(|r| r.0 == press.id).map(|r| r.1)).flatten()
    }

    /// Whether the key state was reset since the press.
    pub fn reset_since(&self, press: &Press) -> bool {
        lock(&self.marks).resets != press.resets
    }

    /// Waits until every key of the press's chord is up. A release latched before a delayed worker waits counts only when it was recorded within `HOLD_LIMIT` of the press. Input: the press and the cancel question (asked under the board's lock: it must only read atomics). Return: the release moment, or why the wait stopped (`Held` for a release recorded past the limit).
    pub fn wait_release(&self, press: &Press, cancel: &dyn Fn() -> Option<Stop>) -> Result<Instant, Stop> {
        let at = self.wait(press, cancel, |marks| marks.released.iter().find(|r| r.0 == press.id).map(|r| r.1))?;
        if at > press.at + HOLD_LIMIT {
            return Err(Stop::Held);
        }
        Ok(at)
    }

    /// Waits until no modifier is down (`down_now`), sleeping until the reducer's next all-up edge each time one is. Input: the press, Windows' physical state, the reducer's held set and the cancel question. Return: Ok when all are up, or why the wait stopped.
    pub fn wait_keys_up(
        &self,
        press: &Press,
        os: &dyn Fn() -> Mods,
        held: &dyn Fn() -> Mods,
        cancel: &dyn Fn() -> Option<Stop>,
    ) -> Result<(), Stop> {
        loop {
            let (seen, down) = self.down_now(os, held);
            if down.is_empty() {
                return Ok(());
            }
            self.wait(press, cancel, |marks| (marks.all_up != seen).then_some(()))?;
        }
    }

    /// Whether no modifier is down now, without waiting (`down_now`). Input: the two key-state readers. Return: the answer.
    pub fn keys_clear(&self, os: &dyn Fn() -> Mods, held: &dyn Fn() -> Mods) -> bool {
        self.down_now(os, held).1.is_empty()
    }

    /// The modifiers down now, with the all-up count they were judged at. Windows' state counts, plus whatever the reducer holds (it sees a press before Windows does); when the reducer holds nothing, the one modifier its last all-up edge released is left out, because the hook runs before Windows updates its key state and an edge published just before this look must not be waited for again. The count is read before the held set, so an edge that comes after the look always changes it. Input: the two key-state readers. Return: the count and the modifiers down.
    fn down_now(&self, os: &dyn Fn() -> Mods, held: &dyn Fn() -> Mods) -> (u64, Mods) {
        let (seen, last) = {
            let marks = lock(&self.marks);
            (marks.all_up, marks.last_up)
        };
        let before = held();
        let windows = os();
        let reducer = before.with(held());
        let down = if reducer.is_empty() { windows.without(last) } else { windows.with(reducer) };
        (seen, down)
    }

    /// Sleeps on the board until `done` answers, the cancel or a reset stops it, or `HOLD_LIMIT` after the press passes. Input: the press, the cancel question and the answer. Return: the answer or why it stopped.
    fn wait<T>(&self, press: &Press, cancel: &dyn Fn() -> Option<Stop>, done: impl Fn(&Marks) -> Option<T>) -> Result<T, Stop> {
        let deadline = press.at + HOLD_LIMIT;
        let mut marks = lock(&self.marks);
        loop {
            if let Some(why) = cancel() {
                return Err(why);
            }
            if marks.resets != press.resets {
                return Err(Stop::Reset);
            }
            if let Some(answer) = done(&marks) {
                return Ok(answer);
            }
            let left = deadline.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()).ok_or(Stop::Held)?;
            marks = wait_timeout(&self.changed, marks, left);
        }
    }
}

impl Press {
    /// A press for work started by a click, not a shortcut (the strip's Paste re-read): number 0, which no release ever names (press numbers start at 1), taken now on the installed board, so its modifier wait, its stop on a reset and its 5 s limit work as a press's. Return: the press.
    pub fn now() -> Press {
        let at = Instant::now();
        global().map_or(Press { id: 0, at, resets: 0 }, |s| s.board.press(0, at))
    }

    /// Waits for this press's release on the installed board. Input: the cancel question (atomics only). Return: the release moment or why it stopped; `Reset` when input never started.
    pub fn released(&self, cancel: &dyn Fn() -> Option<Stop>) -> Result<Instant, Stop> {
        global().map_or(Err(Stop::Reset), |s| s.board.wait_release(self, cancel))
    }

    /// Waits until no modifier is physically down (`Board::wait_keys_up`), under the same hold limit. Input: the cancel question. Return: Ok or why it stopped.
    pub fn keys_up(&self, cancel: &dyn Fn() -> Option<Stop>) -> Result<(), Stop> {
        let Some(shared) = global() else { return Err(Stop::Reset) };
        shared.board.wait_keys_up(self, &crate::platform::os_modifiers, &|| shared.held(), cancel)
    }

    /// Whether no modifier is physically down right now (`Board::keys_clear`), for the last look before keys are sent. Return: the answer; false when input never started.
    pub fn keys_clear(&self) -> bool {
        global().is_some_and(|shared| shared.board.keys_clear(&crate::platform::os_modifiers, &|| shared.held()))
    }

    /// Why this press's work should stop now, without waiting: the cancel, else a reset since the press. Input: the cancel question. Return: the reason, None to go on.
    pub fn stopped(&self, cancel: &dyn Fn() -> Option<Stop>) -> Option<Stop> {
        cancel().or_else(|| global().is_none_or(|s| s.board.reset_since(self)).then_some(Stop::Reset))
    }

    /// When this press was released, without waiting; None when not yet.
    pub fn release_time(&self) -> Option<Instant> {
        global().and_then(|s| s.board.release_time(self))
    }
}

/// A cancel happened (Escape, a second press): every wait for a press and the clipboard gate look at their cancel again.
pub fn wake_waiters() {
    if let Some(shared) = global() {
        shared.board.wake();
    }
}
