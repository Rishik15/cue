//! File: text_log/tests.rs
//! Purpose: The per-press log lines carry every outcome word, `-` for an absent time, and stay one line whatever the program or class is called.
//! Contents: tests of read_line, replace_line and delivered.

use std::time::Duration;

use super::{delivered, read_line, replace_line, End, Reason};
use crate::platform::ReadOutcome;

/// Milliseconds as a duration, for short test lines.
fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// A read with every time known names them all in order; absent times are `-`.
#[test]
fn a_read_line_names_its_times_or_a_dash() {
    assert_eq!(
        read_line(ReadOutcome::Text, Some(ms(120)), Some(ms(14)), Some(ms(3)), ms(180), "notepad", "Notepad"),
        "text: read text in notepad (Notepad) held 120 copy 14 late 3 total 180"
    );
    assert_eq!(
        read_line(ReadOutcome::Timeout, None, None, None, ms(2040), "notepad", "Notepad"),
        "text: read nothing:timeout in notepad (Notepad) held - copy - late - total 2040"
    );
}

/// Each branch of a read has its own word, so a timeout, an unproved copy, a foreign copy, a focus change and each refusal are told apart in the log.
#[test]
fn every_read_outcome_has_its_word() {
    let cases = [
        (ReadOutcome::Text, "text"),
        (ReadOutcome::Blank, "nothing:blank"),
        (ReadOutcome::Timeout, "nothing:timeout"),
        (ReadOutcome::Unproved, "refused:unproved"),
        (ReadOutcome::Foreign, "refused:foreign"),
        (ReadOutcome::Focus, "refused:focus"),
        (ReadOutcome::Elevated, "refused:elevated"),
        (ReadOutcome::Password, "refused:password"),
        (ReadOutcome::Busy, "refused:busy"),
        (ReadOutcome::Borrow, "refused:borrow"),
        (ReadOutcome::TooLong, "refused:too-long"),
        (ReadOutcome::Error, "refused:error"),
        (ReadOutcome::Escape, "cancelled:escape"),
        (ReadOutcome::Repress, "cancelled:repress"),
        (ReadOutcome::Reset, "cancelled:reset"),
        (ReadOutcome::Held, "cancelled:held"),
        (ReadOutcome::SendFailed, "refused:send"),
    ];
    for (outcome, word) in cases {
        let line = read_line(outcome, None, None, None, ms(5), "x", "y");
        assert_eq!(line, format!("text: read {word} in x (y) held - copy - late - total 5"));
    }
}

/// A program or class with spaces or non-ASCII letters is written as it is; a line break in one cannot start a second log line.
#[test]
fn names_stay_on_one_line() {
    let line = read_line(ReadOutcome::Text, None, Some(ms(9)), None, ms(30), "mein programm", "Fenster Ä\r\nfake: line");
    assert_eq!(line, "text: read text in mein programm (Fenster Ä  fake: line) held - copy 9 late - total 30");
    let line = replace_line(End::Sent, Reason::Ok, None, ms(1), "日本語\nx");
    assert!(!line.contains('\n') && line.contains("日本語 x"));
}

/// A replace names how it ended, why, the hand-back time or `-`, and its total.
#[test]
fn a_replace_line_names_its_end() {
    assert_eq!(
        replace_line(End::Sent, Reason::Ok, Some(ms(40)), ms(95), "winword"),
        "text: replace sent ok in winword handback 40 total 95"
    );
    assert_eq!(
        replace_line(End::NotDone, Reason::Focus, None, ms(12), "notepad"),
        "text: replace notdone focus in notepad handback - total 12"
    );
}

/// Every replace end and reason has its own word.
#[test]
fn every_replace_word_is_written() {
    let sent = [(End::Sent, "sent"), (End::Uncertain, "uncertain"), (End::NotDone, "notdone")];
    for (s, word) in sent {
        assert!(replace_line(s, Reason::Ok, None, ms(1), "x").starts_with(&format!("text: replace {word} ok ")));
    }
    let reasons = [
        (Reason::Ok, "ok"),
        (Reason::Focus, "focus"),
        (Reason::Field, "field"),
        (Reason::Elevated, "elevated"),
        (Reason::Terminal, "terminal"),
        (Reason::SelectionChanged, "selection-changed"),
        (Reason::Unread, "unread"),
        (Reason::CopyFailed, "copy-failed"),
        (Reason::CopyOutput, "copy-output"),
        (Reason::ActionsChanged, "actions-changed"),
        (Reason::Failed, "failed"),
    ];
    for (r, word) in reasons {
        assert_eq!(replace_line(End::NotDone, r, None, ms(1), "x"), format!("text: replace notdone {word} in x handback - total 1"));
    }
}

/// An insert that went in (also one whose clipboard restore, copy, submit or caret step failed afterwards) is sent; administrator and field changes are not done with their reason; a possibly-delivered text is uncertain; a panic is uncertain, never reported as not done.
#[test]
fn an_insert_result_names_its_replace_end() {
    use crate::platform::InsertError;
    let end = |r: Result<(), InsertError>| delivered(Some(&r));
    assert_eq!(end(Ok(())), (End::Sent, Reason::Ok));
    assert_eq!(end(Err(InsertError::NotRestored)), (End::Sent, Reason::Ok));
    assert_eq!(end(Err(InsertError::Caret("x".into()))), (End::Sent, Reason::Ok));
    assert_eq!(end(Err(InsertError::Elevated)), (End::NotDone, Reason::Elevated));
    assert_eq!(end(Err(InsertError::FocusMoved { copied: true })), (End::NotDone, Reason::Field));
    assert_eq!(end(Err(InsertError::Failed { why: "busy".into(), copied: true })), (End::NotDone, Reason::Failed));
    assert_eq!(end(Err(InsertError::Uncertain { why: "late".into(), copied: true })), (End::Uncertain, Reason::Failed));
    assert_eq!(delivered(None), (End::Uncertain, Reason::Failed));
}
