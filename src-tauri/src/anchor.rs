//! File: anchor.rs
//! Purpose: Where the selection is on the screen, asked at the shortcut press on its own short-lived thread while the selection is copied (the selection does not move during the copy), and taken by the flow when it opens its window: the anchor of the Card, the Search window and the Transform Text strip. The pointer's place is read at the press and kept here, so every way the app's answer can fail (late, gone, never started, a worker still busy) still opens beside the pointer.
//! Contents: BUDGET — the most time the place may take from the press; Pending — the question in flight with the pointer at the press; start — ask it at the press; Worker / admit — at most one worker in flight; Pending::take — the anchor; Pending::found — the place answered by the deadline, else the pointer.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use crate::placement::{self, Anchor};
use crate::platform::{self, Geometry, Source};

/// The most time the selection's place may take, from the press: UI Automation and IAccessible2 usually answer in tens of ms and Chromium's first question (which builds its tree) under 100, while the copy itself takes about as long, so the place is normally ready before the text is; an app that does not answer can hold the window back by at most this, after which the pointer at the press is used.
pub const BUDGET: Duration = Duration::from_millis(150);

/// The thread's stack: COM and UI Automation calls into another process, as the other UI Automation threads.
const STACK: usize = 512 * 1024;

/// Whether an anchor worker is in flight: an app that stops answering mid-call holds its worker until the call returns, so a later press does not start another one beside it.
static RUNNING: AtomicBool = AtomicBool::new(false);

/// The question in flight: its answer (the place and when it was complete; none when no worker was started), the pointer's place at the press, the deadline and the window whose monitor a window is centred on when nothing is found.
pub struct Pending {
    answer: Option<Receiver<(Option<Geometry>, Instant)>>,
    pointer: Option<Geometry>,
    pressed: Instant,
    window: isize,
}

/// The one anchor worker in flight; dropping it (the worker ended, or never started) lets the next press start one.
struct Worker;

impl Drop for Worker {
    /// Frees the slot. Return: none.
    fn drop(&mut self) {
        RUNNING.store(false, Ordering::Release);
    }
}

/// Takes the one worker slot; the guard is made only after the slot is won, since dropping one frees the slot. Return: the slot, None while another worker is still in flight.
fn admit() -> Option<Worker> {
    if RUNNING.swap(true, Ordering::AcqRel) {
        return None;
    }
    Some(Worker)
}

/// Asks where `target`'s selection is, on a named thread that ends after the one question (nothing waits at idle) with the deadline `pressed + BUDGET`. The pointer's place is read here, at the press, on the caller's thread. While an earlier worker is still in flight no thread starts and the pointer is used (source `pointer-busy`); a thread that cannot start leaves the pointer (logged). Input: the press target and the moment of the press. Return: the question in flight.
pub fn start(target: &platform::Target, pressed: Instant) -> Pending {
    let pointer = platform::pointer_geometry();
    let Some(slot) = admit() else {
        let pointer = pointer.map(|g| Geometry { source: Source::PointerBusy, ..g });
        return Pending { answer: None, pointer, pressed, window: target.window };
    };
    let (send, answer) = mpsc::sync_channel(1);
    let (asked, deadline) = (target.clone(), pressed + BUDGET);
    let started = crate::guard::spawn("anchor", STACK, move || {
        let _slot = slot;
        let found = platform::selection_geometry(&asked, deadline);
        let _ = send.send((found, Instant::now()));
    });
    if let Err(e) = started {
        crate::log::note(&format!("placement: the anchor thread could not start: {e}"));
    }
    Pending { answer: Some(answer), pointer, pressed, window: target.window }
}

impl Pending {
    /// The anchor: `found`, else no lines on the monitor of the shortcut's window. Return: the anchor with how long the place took; None when no monitor is known.
    pub fn take(self) -> Option<Anchor> {
        let window = self.window;
        let (found, ms) = self.found();
        placement::anchor(found, ms, platform::work_area_of(window))
    }

    /// The app's place when it was complete by `BUDGET` after the press, waiting for it at most until then; an answer completed later (even one already queued), a worker that ended without one, none started and an empty answer all give the pointer at the press. Return: the place and the ms from the press to the answer (for the pointer: to the refused answer or the give-up, at most `BUDGET`).
    fn found(self) -> (Option<Geometry>, u128) {
        let deadline = self.pressed + BUDGET;
        let wait = deadline.saturating_duration_since(Instant::now());
        let answer = self.answer.and_then(|a| a.recv_timeout(wait).ok());
        let ms = |at: Instant| at.saturating_duration_since(self.pressed).as_millis();
        match answer {
            Some((Some(found), at)) if at <= deadline => (Some(found), ms(at)),
            Some((_, at)) => (self.pointer, ms(at.min(deadline))),
            None => (self.pointer, ms(Instant::now().min(deadline))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{admit, Pending, BUDGET};
    use crate::platform::{Geometry, Rect, Source};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    /// A one-line place from `source`.
    fn at(source: Source) -> Geometry {
        let line = Rect { left: 100, top: 100, right: 200, bottom: 120 };
        Geometry { source, lines: vec![line], work: Rect { left: 0, top: 0, right: 1920, bottom: 1040 }, scale: 1.0 }
    }

    /// The worker's end of a question.
    type Sender = mpsc::SyncSender<(Option<Geometry>, Instant)>;

    /// A question pressed `ago` with its answer, if any, already queued, and the worker's end (dropping it is a worker gone).
    fn pending(ago: Duration, answer: Option<(Option<Geometry>, Instant)>) -> (Pending, Sender) {
        let (send, receive) = mpsc::sync_channel(1);
        if let Some(a) = answer {
            send.send(a).expect("queued");
        }
        let pressed = Instant::now() - ago;
        (Pending { answer: Some(receive), pointer: Some(at(Source::Pointer)), pressed, window: 0 }, send)
    }

    /// An answer completed by the deadline is taken; one completed after it is refused even though it is already queued when the window asks, and the pointer at the press is used.
    #[test]
    fn a_late_answer_is_refused_even_when_queued() {
        let now = Instant::now();
        let (on_time, _keep) = pending(Duration::from_millis(500), Some((Some(at(Source::Uia)), now - Duration::from_millis(400))));
        assert_eq!(on_time.found().0.map(|g| g.source), Some(Source::Uia));
        let (late, _keep) = pending(Duration::from_millis(500), Some((Some(at(Source::Uia)), now - Duration::from_millis(200))));
        let (found, ms) = late.found();
        assert_eq!(found.map(|g| g.source), Some(Source::Pointer));
        assert_eq!(ms, BUDGET.as_millis());
    }

    /// A worker that ended without answering (its sender gone), one that is still busy past the deadline, an empty answer and no worker at all fall back to the pointer at the press.
    #[test]
    fn every_failure_falls_back_to_the_pointer() {
        let (gone, send) = pending(Duration::ZERO, None);
        drop(send);
        assert_eq!(gone.found().0.map(|g| g.source), Some(Source::Pointer));
        let (slow, _keep) = pending(BUDGET + Duration::from_millis(10), None);
        assert_eq!(slow.found().0.map(|g| g.source), Some(Source::Pointer));
        let (empty, _keep) = pending(Duration::ZERO, Some((None, Instant::now())));
        assert_eq!(empty.found().0.map(|g| g.source), Some(Source::Pointer));
        let busy = Pending { answer: None, pointer: Some(at(Source::PointerBusy)), pressed: Instant::now(), window: 0 };
        assert_eq!(busy.found().0, Some(at(Source::PointerBusy)));
    }

    /// Only one worker is admitted at a time, however many presses are refused while it runs; the slot is free again once that worker ends.
    #[test]
    fn one_worker_at_a_time() {
        let first = admit().expect("the first worker is admitted");
        for _ in 0..3 {
            assert!(admit().is_none());
        }
        drop(first);
        assert!(admit().is_some());
    }
}
