//! File: platform/tests/read_end.rs
//! Purpose: Each fact a selection read can stop at decides one capture and one outcome word together, and the capture the user sees is the one the read gave before the words existed.
//! Contents: tests of conclude, one per stage of the read.

use std::time::Duration;

use crate::platform::read_end::{conclude, Answer, Miss, Seen};
use crate::platform::{Capture, ReadOutcome, Target};

/// The refusal sentence of a capture, or a panic naming what it was instead.
fn refused(capture: &Capture) -> &str {
    match capture {
        Capture::Refused(why) => why,
        _ => panic!("not a refusal"),
    }
}

/// Before anything is sent: a busy clipboard, an administrator app, a password field and a failed setup are refusals with their own words; focus off the target is unknown; a believed empty field is nothing selected; a cancel is cancelled. None has a copy time.
#[test]
fn a_read_stopped_before_the_copy_names_why() {
    let (c, t) = conclude(Seen::ClipboardBusy);
    assert_eq!((refused(&c), t.outcome, t.copy), ("Cue is busy with another clipboard operation. Try again.", ReadOutcome::Busy, None));
    let (c, t) = conclude(Seen::Elevated);
    assert_eq!((refused(&c), t.outcome), ("This app runs as administrator, so Cue cannot read its selection.", ReadOutcome::Elevated));
    let (c, t) = conclude(Seen::Password);
    assert_eq!((refused(&c), t.outcome), ("Cue does not read from password fields.", ReadOutcome::Password));
    let (c, t) = conclude(Seen::Failed("Windows said no".into()));
    assert_eq!((refused(&c), t.outcome), ("Windows said no", ReadOutcome::Error));
    let (c, t) = conclude(Seen::OffTarget);
    assert!(matches!(c, Capture::Unknown) && t.outcome == ReadOutcome::Focus);
    let (c, t) = conclude(Seen::EmptyBelieved);
    assert!(matches!(c, Capture::Empty) && t.outcome == ReadOutcome::Empty);
    let (c, t) = conclude(Seen::CancelledBeforeSend);
    assert!(matches!(c, Capture::Cancelled) && t.outcome == ReadOutcome::Escape && t.copy.is_none());
}

/// A clipboard that cannot be borrowed is refused (`borrow`) unless UI Automation knows the text: then it is used when it came from the target's field and unknown (`focus`) when it came from another.
#[test]
fn an_unborrowed_clipboard_falls_back_to_ui_automation() {
    let (c, t) = conclude(Seen::NotBorrowed { why: "busy".into(), uia: None });
    assert_eq!((refused(&c), t.outcome), ("busy", ReadOutcome::Borrow));
    let (c, t) = conclude(Seen::NotBorrowed { why: "busy".into(), uia: Some(("hi".into(), None)) });
    assert!(matches!(c, Capture::Unknown) && t.outcome == ReadOutcome::Focus);
    let bound = Target { window: 7, ..Target::default() };
    let (c, t) = conclude(Seen::NotBorrowed { why: "busy".into(), uia: Some(("hi".into(), Some(bound))) });
    assert!(matches!(c, Capture::Text(ref x) if x.text == "hi" && x.html.is_none() && x.restored && x.target.window == 7));
    assert_eq!((t.outcome, t.copy), (ReadOutcome::Text, None));
}

/// A copy that never came is told apart by why (a clipboard changed before the send, focus that left, no update by the deadline), while the capture stays nothing selected after an empty field and unknown otherwise.
#[test]
fn a_missing_copy_names_why_and_keeps_its_capture() {
    let cases =
        [(Miss::ChangedBeforeSend, ReadOutcome::Foreign), (Miss::FocusLeft, ReadOutcome::Focus), (Miss::NoUpdate, ReadOutcome::Timeout)];
    for (miss, outcome) in cases {
        let (c, t) = conclude(Seen::NoCopy { miss, said_empty: true });
        assert!(matches!(c, Capture::Empty) && t.outcome == outcome && t.copy.is_none());
        let (c, t) = conclude(Seen::NoCopy { miss, said_empty: false });
        assert!(matches!(c, Capture::Unknown) && t.outcome == outcome);
    }
}

/// A copy that came: unproved is unknown, too long is refused, text is used, an empty copy is nothing selected, and a cancel after it wins over all of them; each keeps the copy time.
#[test]
fn a_copy_that_came_is_judged_with_its_time() {
    let answer = |accepted: bool, text: Option<&str>, too_large: bool, cancelled: bool| {
        Seen::Copied(Box::new(Answer {
            accepted,
            text: text.map(str::to_string),
            html: Some("<b>hi</b>".into()),
            too_large,
            restored: false,
            bound: Target { window: 9, ..Target::default() },
            took: Duration::from_millis(14),
            cancelled,
        }))
    };
    let took = Some(Duration::from_millis(14));
    let (c, t) = conclude(answer(false, Some("hi"), false, false));
    assert!(matches!(c, Capture::Unknown) && (t.outcome, t.copy) == (ReadOutcome::Unproved, took));
    let (c, t) = conclude(answer(true, None, true, false));
    assert_eq!((refused(&c), t.outcome, t.copy), ("The selection is too long.", ReadOutcome::TooLong, took));
    let (c, t) = conclude(answer(true, Some("hi"), false, false));
    assert!(
        matches!(c, Capture::Text(ref x) if x.text == "hi" && x.html.as_deref() == Some("<b>hi</b>") && !x.restored && x.target.window == 9)
    );
    assert_eq!((t.outcome, t.copy), (ReadOutcome::Text, took));
    for text in [None, Some("")] {
        let (c, t) = conclude(answer(true, text, false, false));
        assert!(matches!(c, Capture::Empty) && t.outcome == ReadOutcome::Blank);
    }
    for accepted in [true, false] {
        let (c, t) = conclude(answer(accepted, Some("hi"), false, true));
        assert!(matches!(c, Capture::Cancelled) && (t.outcome, t.copy) == (ReadOutcome::Escape, took));
    }
}
