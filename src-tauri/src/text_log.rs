//! File: text_log.rs
//! Purpose: The one summary line per selection read and per strip Paste in `cue.log`: the app, the timings and the outcome, never the text (ADR 0018), so the read deadline can be tuned from real use.
//! Contents: read_line — the `text: read` line; note_read — log it for a read that ended; replace_line — the `text: replace` line; End / Reason — how a replace ended; delivered — what an insert result means for the replace line; Replace — one strip Paste being timed, which logs its line; word / ms / one_line — a read's outcome word, a time or `-`, a name kept on one line.

use std::time::{Duration, Instant};

use crate::platform::{InsertError, ReadOutcome, ReadTrace};

/// The `text: read` line. Input: the deciding branch, the press-to-release time, the copy-keys-to-update time, the late-update time, the press-to-end time, the program and the window class; an absent time is `-`. Return: the line.
pub fn read_line(
    outcome: ReadOutcome,
    held: Option<Duration>,
    copy: Option<Duration>,
    late: Option<Duration>,
    total: Duration,
    exe: &str,
    class: &str,
) -> String {
    format!(
        "text: read {} in {} ({}) held {} copy {} late {} total {}",
        word(outcome),
        one_line(exe),
        one_line(class),
        ms(held),
        ms(copy),
        ms(late),
        total.as_millis()
    )
}

/// Logs the read line of a read that ended, with its press-to-release time (`-` when it ended before the release) and the time of a copy that came after the deadline (`-` without one). Input: the read's trace, the press-to-end time, the program and the window class.
pub fn note_read(trace: ReadTrace, total: Duration, exe: &str, class: &str) {
    crate::log::note(&read_line(trace.outcome, trace.held, trace.copy, trace.late, total, exe, class));
}

/// How a strip Paste ended: the text went in, may have gone in, or was not sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Sent,
    Uncertain,
    NotDone,
}

/// Why a strip Paste ended as it did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// It went in.
    Ok,
    /// Cue could not bring the target back to the front.
    Focus,
    /// The focus was not in the target's field at delivery.
    Field,
    /// The app runs as administrator.
    Elevated,
    /// The app is a terminal: the result is copied, never pasted.
    Terminal,
    /// The re-read did not find the press-time text in the press-time control.
    SelectionChanged,
    /// The app never read the paste: the result is left on the clipboard, never retried.
    Unread,
    /// The result could not be pasted or copied: it is in the recovery slot.
    CopyFailed,
    /// The saved action's output is Copy.
    CopyOutput,
    /// The saved actions changed while the strip was open.
    ActionsChanged,
    /// Any other failure (a busy clipboard, a key that could not be sent, a panic, a thread that would not start).
    Failed,
}

/// The `text: replace` line. Input: how it ended, why, the Paste-to-target-in-front time (absent when it never was), the Paste-to-end time and the program. Return: the line.
pub fn replace_line(sent: End, reason: Reason, handback: Option<Duration>, total: Duration, exe: &str) -> String {
    let sent = match sent {
        End::Sent => "sent",
        End::Uncertain => "uncertain",
        End::NotDone => "notdone",
    };
    let reason = match reason {
        Reason::Ok => "ok",
        Reason::Focus => "focus",
        Reason::Field => "field",
        Reason::Elevated => "elevated",
        Reason::Terminal => "terminal",
        Reason::SelectionChanged => "selection-changed",
        Reason::Unread => "unread",
        Reason::CopyFailed => "copy-failed",
        Reason::CopyOutput => "copy-output",
        Reason::ActionsChanged => "actions-changed",
        Reason::Failed => "failed",
    };
    format!("text: replace {sent} {reason} in {} handback {} total {}", one_line(exe), ms(handback), total.as_millis())
}

/// What an insert result means for the replace line: text that went in is sent (a failed restore, copy, submit or caret step afterwards included), a text that may have gone in is uncertain, and a panic (None) is uncertain too. Input: the result, None when the insert panicked. Return: the end and its reason.
pub fn delivered(result: Option<&Result<(), InsertError>>) -> (End, Reason) {
    match result {
        Some(Ok(())) => (End::Sent, Reason::Ok),
        Some(Err(e)) if e.text_went_in() => (End::Sent, Reason::Ok),
        Some(Err(InsertError::Elevated)) => (End::NotDone, Reason::Elevated),
        Some(Err(InsertError::FocusMoved { .. })) => (End::NotDone, Reason::Field),
        Some(Err(InsertError::Uncertain { .. })) | None => (End::Uncertain, Reason::Failed),
        Some(Err(_)) => (End::NotDone, Reason::Failed),
    }
}

/// One strip Paste being timed from the moment its command came, for its `text: replace` line.
#[derive(Clone)]
pub struct Replace {
    asked: Instant,
    exe: String,
}

impl Replace {
    /// Times a Paste from the moment its command came. Input: the program the result goes to and that moment.
    pub fn new(exe: &str, asked: Instant) -> Replace {
        Replace { asked, exe: exe.to_string() }
    }

    /// The time since the Paste command. Return: the duration.
    pub fn since(&self) -> Duration {
        self.asked.elapsed()
    }

    /// Logs the replace line with the time since the Paste command as its total. Input: how it ended, why and the hand-back time.
    pub fn note(&self, sent: End, reason: Reason, handback: Option<Duration>) {
        crate::log::note(&replace_line(sent, reason, handback, self.since(), &self.exe));
    }
}

/// The outcome word of a read: `text`, `nothing:<why>`, `refused:<why>` or `cancelled:<why>`. Input: the branch. Return: the word.
fn word(outcome: ReadOutcome) -> &'static str {
    match outcome {
        ReadOutcome::Text => "text",
        ReadOutcome::Blank => "nothing:blank",
        ReadOutcome::Timeout => "nothing:timeout",
        ReadOutcome::Unproved => "refused:unproved",
        ReadOutcome::Foreign => "refused:foreign",
        ReadOutcome::Focus => "refused:focus",
        ReadOutcome::Elevated => "refused:elevated",
        ReadOutcome::Password => "refused:password",
        ReadOutcome::Busy => "refused:busy",
        ReadOutcome::Borrow => "refused:borrow",
        ReadOutcome::TooLong => "refused:too-long",
        ReadOutcome::Error => "refused:error",
        ReadOutcome::Escape => "cancelled:escape",
        ReadOutcome::Repress => "cancelled:repress",
        ReadOutcome::Reset => "cancelled:reset",
        ReadOutcome::Held => "cancelled:held",
        ReadOutcome::SendFailed => "refused:send",
    }
}

/// A time in whole milliseconds, `-` when it is absent. Input: the time. Return: the text.
fn ms(time: Option<Duration>) -> String {
    time.map_or_else(|| "-".into(), |t| t.as_millis().to_string())
}

/// A program or class name kept on one log line: control characters (a line break included) become spaces. Input: the name. Return: the text.
fn one_line(name: &str) -> String {
    name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

#[cfg(test)]
mod tests;
