//! File: preview/replace.rs
//! Purpose: How a strip Paste replaces the selection, decided with no OS call over what a hand reports: once the app is back in front, refuse an administrator app and a terminal, re-read the selection and paste only over exactly the same raw text (line endings aside) in the same focused control, as one paste; any refusal leaves the result on the clipboard unless a newer copy is there, and then in the recovery slot, so it is never dropped and never pasted twice.
//! Limit: a second copy proves the same text is selected in the same window and control, not the same range (identical text elsewhere in that control passes), and a change the app itself makes between the re-read and the paste is not seen.
//! Contents: NOT_BACK / CHANGED / ELEVATED / COPIED / NEWER / LOST / PANICKED — the sentences; Hand — the signals and steps a replace needs; Done — how it ended, what to say and whether to keep the result; replace_safely — a replace whose panic still falls back; replace — the order; after_paste / fallback / landed — what a paste or a copy left; same_text / normal — the comparison.

use std::borrow::Cow;

use crate::platform::{ClipboardEnd, Failure, Placement, Read, Receipt, Target};
use crate::text_log::{End, Reason};

/// The app did not take the foreground back at Paste.
pub(super) const NOT_BACK: &str = "Cue could not return to the app, so the result was copied. Press Ctrl+V to paste.";
/// The re-read did not find the press-time text in the press-time control.
pub(super) const CHANGED: &str = "The selection changed, so the result was copied. Press Ctrl+V to paste.";
/// The app runs as administrator, so Cue's keys would be dropped.
pub(super) const ELEVATED: &str = "This app runs as administrator, so the result was copied. Press Ctrl+V to paste.";
/// A terminal, an unread paste, or any other paste not done: the result is on the clipboard.
pub(super) const COPIED: &str = "Copied - press Ctrl+V to paste.";
/// The clipboard holds a newer copy, which is left alone.
pub(super) const NEWER: &str = "Your clipboard has something newer, so the result was kept. Open Cue to copy it.";
/// The clipboard could not be written.
pub(super) const LOST: &str = "Cue could not paste or copy the result, so it was kept. Open Cue to copy it.";
/// A bug inside the replace: the result was copied instead (the paste may or may not have gone in, so it is never sent again).
pub(super) const PANICKED: &str = "Pasting the result hit a problem, so it was copied to the clipboard.";
/// A sent paste whose old clipboard could not be put back.
const NOT_RESTORED: &str = "The result was pasted, but Cue could not put your previous clipboard back.";

/// The signals and steps of one replace, as the operating system (or a test) gives them. The app is in front when any is asked.
pub(super) trait Hand {
    /// Whether the app in front runs as administrator.
    fn elevated(&mut self) -> bool;
    /// Reads the selection again against the press-time target (a click's press: held modifiers lifted around the copy keys, not cancellable). Return: the read and the focused control of the target's thread after it (0 when unknown).
    fn reread(&mut self) -> (Read, isize);
    /// Pastes `text` over the selection as one paste with the receipt, the foreground checked right before the keys; puts the old clipboard back after the app read it only when `restore`. Input: the text and `restore`. Return: the receipt.
    fn paste(&mut self, text: &str, restore: bool) -> Receipt;
    /// Puts `text` on the clipboard as a Cue-marked entry, only while the clipboard is as Cue's last read left it. Return: Ok(true) written, Ok(false) a newer copy is there (left alone), Err when the clipboard could not be written.
    fn copy(&mut self, text: &str) -> Result<bool, String>;
}

/// How a replace ended: the end and reason for the `text: replace` line, the sentence to show (None for nothing), and whether the result must go to the recovery slot (it is on no clipboard).
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Done {
    pub end: End,
    pub reason: Reason,
    pub say: Option<&'static str>,
    pub keep: bool,
}

/// `replace`, with a panic inside it (a bug) caught: the result then goes through the same guarded copy as every fallback (`Hand::copy`), so it lands on the clipboard or in the recovery slot and is never pasted again. Input and return: as `replace`.
pub(super) fn replace_safely(hand: &mut impl Hand, back: bool, restore: bool, target: &Target, raw: &str, result: &str) -> Done {
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| replace(hand, back, restore, target, raw, result)));
    caught.unwrap_or_else(|_| landed(End::Uncertain, Reason::Failed, PANICKED, hand.copy(result).ok()))
}

/// Replaces the selection with `result`, in this order: the app came back (`back`), not an administrator app, not a terminal, the re-read found exactly `raw` (`same_text`) in the press-time focused control, then one paste that puts the old clipboard back only when `restore`. Input: the hand, whether the app took the foreground back at Paste, the "restore clipboard" setting, the press-time target, the raw text read at the press and the result. Return: how it ended.
pub(super) fn replace(hand: &mut impl Hand, back: bool, restore: bool, target: &Target, raw: &str, result: &str) -> Done {
    if !back {
        return fallback(hand, result, Reason::Focus, NOT_BACK);
    }
    if hand.elevated() {
        return fallback(hand, result, Reason::Elevated, ELEVATED);
    }
    if target.is_terminal() {
        return fallback(hand, result, Reason::Terminal, COPIED);
    }
    let same = match hand.reread() {
        (Read::Text { text, .. }, focus) => same_text(&text, raw) && focus != 0 && focus == target.focus,
        _ => false,
    };
    if !same {
        return fallback(hand, result, Reason::SelectionChanged, CHANGED);
    }
    after_paste(&hand.paste(result, restore))
}

/// What a paste's receipt means: sent (saying only when the old clipboard was lost), uncertain (never retried; where the text is decides what to say), or not done for the reason the delivery gave, its own rescue copy having decided where the text is. Input: the receipt. Return: how it ended.
fn after_paste(receipt: &Receipt) -> Done {
    let (end, reason, say) = match (receipt.placement, &receipt.failure) {
        (Placement::Sent, _) => {
            let lost = matches!(receipt.clipboard, ClipboardEnd::LeftBehind(_));
            return Done { end: End::Sent, reason: Reason::Ok, say: lost.then_some(NOT_RESTORED), keep: false };
        }
        (Placement::Uncertain, _) => (End::Uncertain, Reason::Unread, COPIED),
        (Placement::NotDone, Some(Failure::Elevated)) => (End::NotDone, Reason::Elevated, ELEVATED),
        (Placement::NotDone, Some(Failure::FocusMoved)) => (End::NotDone, Reason::Field, CHANGED),
        (Placement::NotDone, _) => (End::NotDone, Reason::Failed, COPIED),
    };
    let written = if receipt.copied {
        Some(true)
    } else if receipt.newer_copy {
        Some(false)
    } else {
        None
    };
    landed(end, reason, say, written)
}

/// A result not pasted goes to the clipboard (`Hand::copy`). Input: the hand, the result, the reason and the sentence for a copy that worked. Return: how it ended.
fn fallback(hand: &mut impl Hand, result: &str, reason: Reason, say: &'static str) -> Done {
    landed(End::NotDone, reason, say, hand.copy(result).ok())
}

/// Where a result not pasted ended: on the clipboard (`say`), kept in the recovery slot because a newer copy is there (`NEWER`), or kept there because the clipboard could not be written (`LOST`, and a not-done end is logged as `copy-failed`). Input: the end, the reason, the sentence for a copy and the copy's outcome (Some(true) written, Some(false) a newer copy, None failed). Return: how it ended.
fn landed(end: End, reason: Reason, say: &'static str, written: Option<bool>) -> Done {
    match written {
        Some(true) => Done { end, reason, say: Some(say), keep: false },
        Some(false) => Done { end, reason, say: Some(NEWER), keep: true },
        None if end == End::NotDone => Done { end, reason: Reason::CopyFailed, say: Some(LOST), keep: true },
        None => Done { end, reason, say: Some(LOST), keep: true },
    }
}

/// Whether two selections are the same text: exactly equal once CRLF and CR are read as LF, nothing else. Input: the two texts. Return: the answer.
pub(super) fn same_text(a: &str, b: &str) -> bool {
    normal(a) == normal(b)
}

/// The text with CRLF and CR line endings as LF (borrowed when it has no CR). Input: the text. Return: the normalised text.
pub(super) fn normal(text: &str) -> Cow<'_, str> {
    if text.contains('\r') {
        Cow::Owned(text.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(text)
    }
}
