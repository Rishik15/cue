//! File: anchor.rs
//! Purpose: Where the selection is on the screen, asked at the shortcut press on its own short-lived thread while the selection is copied (the selection does not move during the copy), and taken by the flow when it opens its window: the anchor of the Card, the Search window and the Transform Text strip.
//! Contents: BUDGET — the most time the place may take from the press; Pending — the question in flight; start — ask it at the press; Pending::take — the anchor, waiting at most until the budget ends.

use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use crate::placement::{self, Anchor};
use crate::platform::{self, Geometry};

/// The most time the selection's place may take, from the press: UI Automation and IAccessible2 usually answer in tens of ms and Chromium's first question (which builds its tree) under 100, while the copy itself takes about as long, so the place is normally ready before the text is; an app that does not answer can hold the window back by at most this, after which the pointer at the press is used.
pub const BUDGET: Duration = Duration::from_millis(150);

/// The thread's stack: COM and UI Automation calls into another process, as the other UI Automation threads.
const STACK: usize = 512 * 1024;

/// The question in flight: its answer (the place and when it came), the press and the window whose monitor a window is centred on when nothing is found.
pub struct Pending {
    answer: Receiver<(Option<Geometry>, Instant)>,
    pressed: Instant,
    window: isize,
}

/// Asks where `target`'s selection is, on a named thread that ends after the one question (nothing waits at idle): the pointer is read here, at the press, and the question gets what is left of `BUDGET`. A thread that cannot start leaves the answer empty (logged). Input: the press target and the moment of the press. Return: the question in flight.
pub fn start(target: &platform::Target, pressed: Instant) -> Pending {
    let pointer = platform::pointer();
    let (send, answer) = mpsc::sync_channel(1);
    let budget = BUDGET.saturating_sub(pressed.elapsed());
    let asked = target.clone();
    let started = crate::guard::spawn("anchor", STACK, move || {
        let found = platform::selection_geometry(&asked, pointer, budget);
        let _ = send.send((found, Instant::now()));
    });
    if let Err(e) = started {
        crate::log::note(&format!("placement: the anchor thread could not start: {e}"));
    }
    Pending { answer, pressed, window: target.window }
}

impl Pending {
    /// The anchor: the place found, waiting for it at most until `BUDGET` after the press (a late answer is dropped), else no lines on the monitor of the shortcut's window. Return: the anchor with how long the place took; None when no monitor is known.
    pub fn take(self) -> Option<Anchor> {
        let wait = (self.pressed + BUDGET).saturating_duration_since(Instant::now());
        let (found, at) = self.answer.recv_timeout(wait).unwrap_or((None, Instant::now()));
        let ms = at.saturating_duration_since(self.pressed).as_millis();
        placement::anchor(found, ms, platform::work_area_of(self.window))
    }
}
