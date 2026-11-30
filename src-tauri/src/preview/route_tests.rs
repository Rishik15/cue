//! File: preview/route_tests.rs
//! Purpose: Protect where a chosen result goes and what delivery does with it, through a recording outlet (the real `send`, with the OS effects recorded): a strip Paste replaces the selection with its press-time raw text, telling whether its app came back, a saved Copy action and a changed action copy, the grab palette copies, the preview comes back before inserting, and a strip Paste's end (window destroyed, retired session dropped) runs exactly once on every strip route.
//! Contents: Seen / Recorder — the recording outlet; strip / deliver — helpers; cases.

use std::cell::RefCell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::route::{route, send, Action, Handed, Outlet, Route};
use crate::rules::model::Output;
use crate::text_log::{End, Reason, Replace};

/// What a recording outlet saw: each copy's note, a grab's "Copied" copy, each insert and each replace (with its raw text and whether the app came back), in order.
#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Copy(&'static str),
    CopyNotice,
    CameBack,
    Insert,
    Replace(String, bool),
}

/// An outlet that records what delivery asked of it; `back` is what the preview's way back answers, `went_in` what an insert answers.
struct Recorder {
    seen: RefCell<Vec<Seen>>,
    back: Result<(), &'static str>,
    went_in: (End, Reason),
}

impl Outlet for Recorder {
    /// Records the copy and its note.
    fn copy(&self, note: &'static str) {
        self.seen.borrow_mut().push(Seen::Copy(note));
    }

    /// Records a grab's copy.
    fn copy_notice(&self) {
        self.seen.borrow_mut().push(Seen::CopyNotice);
    }

    /// Records the preview's way back and answers `back`.
    fn come_back(&self) -> Result<(), &'static str> {
        self.seen.borrow_mut().push(Seen::CameBack);
        self.back
    }

    /// Records the insert and answers `went_in`.
    fn insert(&self) -> (End, Reason) {
        self.seen.borrow_mut().push(Seen::Insert);
        self.went_in
    }

    /// Records the replace and answers `went_in`.
    fn replace(&self, raw: &str, back: bool) -> (End, Reason) {
        self.seen.borrow_mut().push(Seen::Replace(raw.to_string(), back));
        self.went_in
    }
}

/// A recorder whose way back works and whose insert went in.
fn recorder() -> Recorder {
    Recorder { seen: RefCell::new(Vec::new()), back: Ok(()), went_in: (End::Sent, Reason::Ok) }
}

/// A strip Paste whose app came back (`Some`) or not, counting how often its end ran (the window's destroy and the retired session's drop).
fn strip(handback: Option<Duration>, ends: &Arc<AtomicUsize>) -> Handed {
    let ends = ends.clone();
    Handed {
        replace: Replace::new("notepad", Instant::now()),
        handback,
        raw: "old\r\ntext".into(),
        end: Box::new(move || {
            ends.fetch_add(1, Ordering::SeqCst);
        }),
    }
}

/// Delivers `route` through a fresh recorder, as a strip Paste with `handback` (or a preview paste for `None`). Return: what the outlet saw and how often the strip's end ran.
fn deliver(route: Route, handback: Option<Option<Duration>>) -> (Vec<Seen>, usize) {
    let (out, ends) = (recorder(), Arc::new(AtomicUsize::new(0)));
    send(&out, route, handback.map(|h| strip(h, &ends)));
    (out.seen.into_inner(), ends.load(Ordering::SeqCst))
}

/// A strip Paste whose app took the foreground back replaces the selection with its press-time raw text, never waits for a window, refocuses or inserts, and ends once.
#[test]
fn a_handed_back_strip_paste_replaces_and_ends_once() {
    let seen = vec![Seen::Replace("old\r\ntext".into(), true)];
    assert_eq!(deliver(Route::Paste, Some(Some(Duration::from_millis(12)))), (seen, 1));
}

/// A strip Paste whose app did not come back is still handed to the replace, which copies it (`replace` tests the sentence), and still ends once (window destroyed).
#[test]
fn a_strip_paste_whose_app_did_not_come_back_goes_to_the_replace_as_not_back() {
    assert_eq!(deliver(Route::Paste, Some(None)), (vec![Seen::Replace("old\r\ntext".into(), false)], 1));
}

/// A saved action whose output is Copy copies, never pastes, and the strip still ends once; so does a row whose saved actions changed.
#[test]
fn a_saved_copy_action_copies_and_ends_the_strip() {
    assert_eq!(route(false, Action::Saved(Output::Copy)), Route::Copy("The result was copied to the clipboard.", Reason::CopyOutput));
    let (seen, ends) = deliver(route(false, Action::Saved(Output::Copy)), Some(Some(Duration::ZERO)));
    assert_eq!((seen, ends), (vec![Seen::Copy("The result was copied to the clipboard.")], 1));
    let gone = route(false, Action::Gone);
    assert!(matches!(gone, Route::Copy(_, Reason::ActionsChanged)));
    assert_eq!(deliver(gone, Some(None)).1, 1);
    assert_eq!(route(false, Action::Saved(Output::Insert)), Route::Paste);
    assert_eq!(route(false, Action::Plain), Route::Paste);
}

/// Grab Text's palette copies with the "Copied" pill, whatever the row.
#[test]
fn the_grab_palette_copies() {
    assert_eq!(route(true, Action::Plain), Route::CopyNotice);
    assert_eq!(deliver(Route::CopyNotice, None), (vec![Seen::CopyNotice], 0));
}

/// A preview paste keeps its own way back (the wait for its window, then focus) before inserting, and copies with that way's sentence when it fails.
#[test]
fn a_preview_paste_comes_back_before_inserting() {
    assert_eq!(deliver(Route::Paste, None), (vec![Seen::CameBack, Seen::Insert], 0));
    let out = Recorder { back: Err("The window did not close in time, so the result was copied to the clipboard."), ..recorder() };
    send(&out, Route::Paste, None);
    let seen = out.seen.into_inner();
    assert_eq!(seen, vec![Seen::CameBack, Seen::Copy("The window did not close in time, so the result was copied to the clipboard.")]);
}
