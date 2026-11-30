//! File: preview/replace_tests.rs
//! Purpose: Protect how a strip Paste replaces the selection, through a scripted hand (the real `replace`, with the OS signals given): each refusal gives its named outcome and exact sentence, only the same raw text in the same focused control is pasted over, a terminal never pastes, an unread paste is never retried or restored over, the clipboard rules of the fallback hold, and the line-ending rule of the comparison is checked by property.
//! Limit, documented here on purpose: a change the app itself makes to its text between the re-read and the paste is not detectable (the user cannot type meanwhile: the strip had the keyboard until Paste).
//! Contents: Script — the scripted hand; text / app / receipt — helpers; cases; properties of `same_text`.

use proptest::prelude::*;

use super::replace::{normal, replace, replace_safely, same_text, Done, Hand, CHANGED, COPIED, ELEVATED, LOST, NEWER, NOT_BACK, PANICKED};
use crate::platform::{ClipboardEnd, Failure, Placement, Read, Receipt, Refusal, Target};
use crate::text_log::{End, Reason};

/// What a scripted hand answers, and what it was asked, in order.
struct Script {
    elevated: bool,
    reread: Option<(Read, isize)>,
    paste: Receipt,
    copy: Result<bool, String>,
    /// The paste panics (a bug inside the delivery).
    panics: bool,
    /// Whether the paste was asked to put the old clipboard back.
    restore: Option<bool>,
    asked: Vec<String>,
}

impl Hand for Script {
    /// Records the question and answers `elevated`.
    fn elevated(&mut self) -> bool {
        self.asked.push("elevated".into());
        self.elevated
    }

    /// Records the re-read and answers the scripted read (Nothing once it is used).
    fn reread(&mut self) -> (Read, isize) {
        self.asked.push("reread".into());
        self.reread.take().unwrap_or((Read::Nothing, 0))
    }

    /// Records the paste with its text and restore flag and answers `paste`, or panics when `panics`.
    fn paste(&mut self, text: &str, restore: bool) -> Receipt {
        self.asked.push(format!("paste {text}"));
        self.restore = Some(restore);
        assert!(!self.panics, "a bug inside the paste");
        self.paste.clone()
    }

    /// Records the fallback copy with its text and answers `copy`.
    fn copy(&mut self, text: &str) -> Result<bool, String> {
        self.asked.push(format!("copy {text}"));
        self.copy.clone()
    }
}

/// The press-time app: Notepad's window 7 with its edit control 70 focused.
fn app() -> Target {
    Target { window: 7, pid: 1, thread: 2, class: "Notepad".into(), exe: "notepad".into(), focus: 70, ..Target::default() }
}

/// A re-read that found `text` in focused control `focus`.
fn text(text: &str, focus: isize) -> (Read, isize) {
    (Read::Text { text: text.into(), html: None, target: app() }, focus)
}

/// A paste receipt that ended at `placement`.
fn receipt(placement: Placement) -> Receipt {
    Receipt { placement, ..Receipt::nothing() }
}

/// A hand where everything works: not elevated, the same text in the same control, a paste the app read, a copy that writes.
fn happy() -> Script {
    Script {
        elevated: false,
        reread: Some(text("old text", 70)),
        paste: receipt(Placement::Sent),
        copy: Ok(true),
        panics: false,
        restore: None,
        asked: Vec::new(),
    }
}

/// Runs a replace of "old text" in `target` with "NEW" through `hand`, app handed back when `back`. Return: the outcome and what the hand was asked.
fn run_on(mut hand: Script, back: bool, target: &Target) -> (Done, Vec<String>) {
    let done = replace(&mut hand, back, true, target, "old text", "NEW");
    (done, hand.asked)
}

/// `run_on` for Notepad.
fn run(hand: Script, back: bool) -> (Done, Vec<String>) {
    run_on(hand, back, &app())
}

/// A copied fallback for `reason` with `say`.
fn copied(reason: Reason, say: &'static str) -> Done {
    Done { end: End::NotDone, reason, say: Some(say), keep: false }
}

/// The same raw text in the same focused control pastes the result once, and the result says it was delivered.
#[test]
fn the_same_text_in_the_same_control_is_pasted_over() {
    let (done, asked) = run(happy(), true);
    assert_eq!(done, Done { end: End::Sent, reason: Reason::Ok, say: None, keep: false });
    assert_eq!(asked, ["elevated", "reread", "paste NEW"]);
}

/// An app that did not come back copies with the not-back sentence, never re-reads or pastes.
#[test]
fn an_app_that_did_not_come_back_is_copied() {
    let (done, asked) = run(happy(), false);
    assert_eq!(done, copied(Reason::Focus, NOT_BACK));
    assert_eq!(asked, ["copy NEW"]);
}

/// An app running as administrator now copies with its sentence and sends no key.
#[test]
fn an_elevated_app_is_copied() {
    let (done, asked) = run(Script { elevated: true, ..happy() }, true);
    assert_eq!(done, copied(Reason::Elevated, ELEVATED));
    assert_eq!(asked, ["elevated", "copy NEW"]);
}

/// A terminal never gets a paste: copied with "Copied - press Ctrl+V to paste.", no re-read.
#[test]
fn a_terminal_never_pastes() {
    let term = Target { class: "CASCADIA_HOSTING_WINDOW_CLASS".into(), exe: "windowsterminal".into(), ..app() };
    let (done, asked) = run_on(happy(), true, &term);
    assert_eq!(done, copied(Reason::Terminal, COPIED));
    assert_eq!(COPIED, "Copied - press Ctrl+V to paste.");
    assert_eq!(asked, ["elevated", "copy NEW"]);
}

/// A selection that differs in one character, in whitespace only, the same text in another focused control, an unknown control, or a re-read that found no text, is `selection-changed`: copied, never pasted.
#[test]
fn a_changed_selection_is_copied_not_pasted() {
    let changed = [
        text("old texT", 70),
        text("old  text", 70),
        text("old text ", 70),
        text("old text", 71),
        text("old text", 0),
        (Read::Nothing, 70),
        (Read::Refused(Refusal::FocusMoved), 70),
    ];
    for reread in changed {
        let (done, asked) = run(Script { reread: Some(reread), ..happy() }, true);
        assert_eq!(done, copied(Reason::SelectionChanged, CHANGED));
        assert_eq!(asked, ["elevated", "reread", "copy NEW"]);
    }
    let unknown = Target { focus: 0, ..app() };
    assert_eq!(run_on(Script { reread: Some(text("old text", 0)), ..happy() }, true, &unknown).0.reason, Reason::SelectionChanged);
}

/// CRLF and CR line endings equal LF: an app that copies Windows line endings still matches the press-time text.
#[test]
fn line_endings_do_not_change_the_selection() {
    let mut hand = happy();
    hand.reread = Some(text("a\r\nb\rc", 70));
    let done = replace(&mut hand, true, true, &app(), "a\nb\nc", "NEW");
    assert_eq!(done.end, End::Sent);
}

/// A paste the app never read is `uncertain`: left on the clipboard with "Copied - press Ctrl+V to paste.", never retried or copied again.
#[test]
fn an_unread_paste_is_never_retried() {
    let unread = Receipt { copied: true, clipboard: ClipboardEnd::Kept, failure: Some(Failure::NotRead), ..receipt(Placement::Uncertain) };
    let (done, asked) = run(Script { paste: unread, ..happy() }, true);
    assert_eq!(done, Done { end: End::Uncertain, reason: Reason::Unread, say: Some(COPIED), keep: false });
    assert_eq!(asked, ["elevated", "reread", "paste NEW"]);
}

/// An unread paste whose text a newer copy displaced, or that could not be left on the clipboard, is kept in the recovery slot.
#[test]
fn an_unread_paste_off_the_clipboard_is_kept() {
    let newer = Receipt { newer_copy: true, failure: Some(Failure::NotRead), ..receipt(Placement::Uncertain) };
    assert_eq!(
        run(Script { paste: newer, ..happy() }, true).0,
        Done { end: End::Uncertain, reason: Reason::Unread, say: Some(NEWER), keep: true }
    );
    let lost = Receipt { failure: Some(Failure::NotRead), ..receipt(Placement::Uncertain) };
    assert_eq!(
        run(Script { paste: lost, ..happy() }, true).0,
        Done { end: End::Uncertain, reason: Reason::Unread, say: Some(LOST), keep: true }
    );
}

/// A paste refused at the last moment (focus moved, administrator, busy) is not done; the delivery's own rescue copy decides where the text is.
#[test]
fn a_paste_refused_at_the_last_moment_says_where_the_text_is() {
    let moved = Receipt { copied: true, failure: Some(Failure::FocusMoved), ..receipt(Placement::NotDone) };
    assert_eq!(run(Script { paste: moved, ..happy() }, true).0, copied(Reason::Field, CHANGED));
    let elevated = Receipt { copied: true, failure: Some(Failure::Elevated), ..receipt(Placement::NotDone) };
    assert_eq!(run(Script { paste: elevated, ..happy() }, true).0, copied(Reason::Elevated, ELEVATED));
    let busy = Receipt { copied: true, failure: Some(Failure::Busy), ..receipt(Placement::NotDone) };
    assert_eq!(run(Script { paste: busy, ..happy() }, true).0, copied(Reason::Failed, COPIED));
    let nowhere = Receipt { failure: Some(Failure::Busy), ..receipt(Placement::NotDone) };
    assert_eq!(
        run(Script { paste: nowhere, ..happy() }, true).0,
        Done { end: End::NotDone, reason: Reason::CopyFailed, say: Some(LOST), keep: true }
    );
}

/// A sent paste whose old clipboard could not be put back says so; with "restore clipboard" off the paste is asked not to put it back (the result stays on the clipboard) and nothing is said; with it on, it is asked to.
#[test]
fn a_sent_paste_honours_restore_clipboard() {
    let left = Receipt { clipboard: ClipboardEnd::LeftBehind("busy".into()), ..receipt(Placement::Sent) };
    let (done, _) = run(Script { paste: left, ..happy() }, true);
    assert_eq!((done.end, done.reason, done.keep), (End::Sent, Reason::Ok, false));
    assert!(done.say.is_some_and(|s| s.contains("previous clipboard")));
    let mut off = happy();
    let done = replace(&mut off, true, false, &app(), "old text", "NEW");
    assert_eq!((done.end, done.say, off.restore), (End::Sent, None, Some(false)));
    let mut on = happy();
    replace(&mut on, true, true, &app(), "old text", "NEW");
    assert_eq!(on.restore, Some(true));
}

/// A user copy between the re-read and the paste, then a focus that moved before the keys: the delivery's rescue finds the newer copy (it measures from the read's baseline) and leaves it, and the result goes to the recovery slot, never over the user's copy.
#[test]
fn a_copy_before_a_refused_paste_keeps_the_result_in_the_recovery_slot() {
    let kept = Receipt { newer_copy: true, failure: Some(Failure::FocusMoved), ..receipt(Placement::NotDone) };
    assert_eq!(
        run(Script { paste: kept, ..happy() }, true).0,
        Done { end: End::NotDone, reason: Reason::Field, say: Some(NEWER), keep: true }
    );
}

/// A bug inside the replace never drops the result: it goes through the same guarded copy, to the recovery slot when the clipboard is busy or holds a newer copy, and is never pasted again.
#[test]
fn a_panic_falls_back_through_the_guarded_copy() {
    let mut busy = Script { panics: true, copy: Err("busy".into()), ..happy() };
    let done = replace_safely(&mut busy, true, true, &app(), "old text", "NEW");
    assert_eq!(done, Done { end: End::Uncertain, reason: Reason::Failed, say: Some(LOST), keep: true });
    assert_eq!(busy.asked, ["elevated", "reread", "paste NEW", "copy NEW"]);
    let mut newer = Script { panics: true, copy: Ok(false), ..happy() };
    assert_eq!(replace_safely(&mut newer, true, true, &app(), "old text", "NEW").say, Some(NEWER));
    let mut free = Script { panics: true, ..happy() };
    assert_eq!(
        replace_safely(&mut free, true, true, &app(), "old text", "NEW"),
        Done { end: End::Uncertain, reason: Reason::Failed, say: Some(PANICKED), keep: false }
    );
    let mut fine = happy();
    assert_eq!(replace_safely(&mut fine, true, true, &app(), "old text", "NEW").end, End::Sent);
}

/// A newer copy on the clipboard is never overwritten by the fallback: the result goes to the recovery slot with its sentence.
#[test]
fn a_newer_copy_keeps_the_result_in_the_recovery_slot() {
    let (done, asked) = run(Script { copy: Ok(false), ..happy() }, false);
    assert_eq!(done, Done { end: End::NotDone, reason: Reason::Focus, say: Some(NEWER), keep: true });
    assert_eq!(asked, ["copy NEW"]);
    assert_eq!(NEWER, "Your clipboard has something newer, so the result was kept. Open Cue to copy it.");
}

/// A clipboard that stays busy during the fallback keeps the result in the recovery slot and logs `copy-failed`: the result is never dropped.
#[test]
fn a_busy_clipboard_keeps_the_result_in_the_recovery_slot() {
    let (done, _) = run(Script { elevated: true, copy: Err("busy".into()), ..happy() }, true);
    assert_eq!(done, Done { end: End::NotDone, reason: Reason::CopyFailed, say: Some(LOST), keep: true });
}

/// The fallback sentences are the spec's, word for word.
#[test]
fn the_sentences_are_the_specs() {
    assert_eq!(NOT_BACK, "Cue could not return to the app, so the result was copied. Press Ctrl+V to paste.");
    assert_eq!(CHANGED, "The selection changed, so the result was copied. Press Ctrl+V to paste.");
    assert_eq!(ELEVATED, "This app runs as administrator, so the result was copied. Press Ctrl+V to paste.");
    assert!(LOST.starts_with("Cue could not paste or copy the result"));
}

/// A line: one to six letters, spaces or tabs, so equal and near-equal lines come up often. Never empty: a CR break, an empty line and an LF break read as one CRLF break, by the rule.
fn plain() -> impl Strategy<Value = String> {
    "[a-c \\t]{1,6}"
}

/// Text with any mix of LF, CRLF and CR line breaks between plain pieces.
fn lined() -> impl Strategy<Value = (Vec<String>, Vec<&'static str>)> {
    (prop::collection::vec(plain(), 1..5), prop::collection::vec(prop::sample::select(vec!["\n", "\r\n", "\r"]), 4))
}

/// Joins pieces with the given breaks (cycled).
fn join(pieces: &[String], breaks: &[&str]) -> String {
    let mut out = String::new();
    for (i, piece) in pieces.iter().enumerate() {
        if i > 0 {
            out.push_str(breaks[(i - 1) % breaks.len()]);
        }
        out.push_str(piece);
    }
    out
}

proptest! {
    /// The same lines with any line endings are the same selection, and every text is the same as itself.
    #[test]
    fn any_line_endings_compare_equal((pieces, breaks) in lined()) {
        let lf = join(&pieces, &["\n"]);
        let mixed = join(&pieces, &breaks);
        prop_assert!(same_text(&lf, &mixed));
        prop_assert!(same_text(&mixed, &mixed));
    }

    /// Texts that differ anywhere outside their line endings never compare equal: two texts made of lines joined by any line breaks are the same selection exactly when their lines are the same.
    #[test]
    fn texts_that_differ_outside_line_endings_never_match((a, ab) in lined(), (b, bb) in lined()) {
        prop_assert_eq!(same_text(&join(&a, &ab), &join(&b, &bb)), a == b);
    }

    /// Normalising is idempotent: a normalised text normalises to itself.
    #[test]
    fn normalisation_is_idempotent(s in "[a-c\r\n]{0,12}") {
        let once = normal(&s).into_owned();
        prop_assert_eq!(normal(&once).into_owned(), once);
    }
}
