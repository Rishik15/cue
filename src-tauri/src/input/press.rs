//! File: input/press.rs
//! Purpose: A shortcut press as a feature's worker sees it: the reducer numbers each press, marks at the hook edge when the last key of its chord went up (latched per press, so the menu sample can tell whether the shortcut's Alt was already released) and when the key state was reset. A worker reads the board without waiting; a cancel wakes the clipboard waits. Nothing polls and nothing runs at idle.
//! Contents: Press — one shortcut press (number, moment, reset count); Stop — why a press's work ended early; Board — the marks, written by the reducer and read by workers; Press::now — a press for a click; Press::stopped / release_time — the checks a feature uses (through the installed `Shared`); wake_waiters — a cancel wakes every clipboard wait.

use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use super::shared::global;
use crate::lock::lock;

/// How many releases the board remembers; a worker looks for its own press within moments of it, so older ones are dropped.
const KEPT: usize = 16;

/// One shortcut press: its number (one per press, never reused), the moment of the hook edge and the reset count then, so a later reset stops its work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Press {
    pub id: u64,
    pub at: Instant,
    resets: u64,
}

/// Why a press's work ended early: Escape, the same shortcut pressed again, or the key state was reset (lock, resume, desktop change, a full queue).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Escape,
    Repress,
    Reset,
}

/// What the reducer has marked so far.
#[derive(Default)]
struct Marks {
    released: VecDeque<(u64, Instant)>,
    resets: u64,
}

/// The marks of the hook edges that end a press, and the function that wakes the clipboard waits on a cancel. The reducer writes under a short lock; workers only read.
#[derive(Default)]
pub struct Board {
    marks: Mutex<Marks>,
    waker: OnceLock<fn()>,
}

impl Board {
    /// A press numbered `id` at `at`, bound to the current reset count. Input: the number and the moment. Return: the press.
    pub fn press(&self, id: u64, at: Instant) -> Press {
        Press { id, at, resets: lock(&self.marks).resets }
    }

    /// Sets the function that wakes the waits outside this board (the clipboard gate); the first call wins.
    pub fn set_waker(&self, waker: fn()) {
        let _ = self.waker.set(waker);
    }

    /// Marks press `id` released at `at`. Called by the reducer at the edge where the last chord key went up.
    pub fn released(&self, id: u64, at: Instant) {
        let mut marks = lock(&self.marks);
        marks.released.push_back((id, at));
        if marks.released.len() > KEPT {
            marks.released.pop_front();
        }
    }

    /// The key state was reset: every press taken before stops with `Stop::Reset` and is never marked released; the clipboard waits are woken.
    pub fn reset(&self) {
        let mut marks = lock(&self.marks);
        marks.resets += 1;
        marks.released.clear();
        drop(marks);
        self.wake();
    }

    /// Wakes every clipboard wait (through the installed waker), so it looks at its cancel again.
    pub fn wake(&self) {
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
}

impl Press {
    /// A press for work started by a click, not a shortcut (the strip's Paste re-read): number 0, which no release ever names (press numbers start at 1), taken now on the installed board, so a reset still stops it. Return: the press.
    pub fn now() -> Press {
        let at = Instant::now();
        global().map_or(Press { id: 0, at, resets: 0 }, |s| s.board.press(0, at))
    }

    /// Why this press's work should stop now: the cancel, else a reset since the press. Input: the cancel question. Return: the reason, None to go on.
    pub fn stopped(&self, cancel: &dyn Fn() -> Option<Stop>) -> Option<Stop> {
        cancel().or_else(|| global().is_none_or(|s| s.board.reset_since(self)).then_some(Stop::Reset))
    }

    /// When this press was released, without waiting; None when not yet.
    pub fn release_time(&self) -> Option<Instant> {
        global().and_then(|s| s.board.release_time(self))
    }
}

/// A cancel happened (Escape, a second press): every clipboard wait looks at its cancel again.
pub fn wake_waiters() {
    if let Some(shared) = global() {
        shared.board.wake();
    }
}
