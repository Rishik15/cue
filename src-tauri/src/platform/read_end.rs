//! File: platform/read_end.rs
//! Purpose: What a selection read means, decided from the plain facts it stopped at: the capture the user sees and the outcome word the log gets, together, so the two can never be wired apart. No operating system call: the Windows read only reports what it saw.
//! Contents: Seen — the fact a read stopped at; Miss — why no copy came; Answer — a copy that came, with what the read learned about it; conclude — the capture and its trace.

use std::time::Duration;

use crate::platform::{Capture, Copied, ReadOutcome, ReadTrace, Target};

/// The fact a selection read stopped at, named for what happened, not for what it means.
pub(crate) enum Seen {
    /// Another Cue clipboard operation held the clipboard.
    ClipboardBusy,
    /// The target app runs as administrator.
    Elevated,
    /// The focus was not on the target when the read began.
    OffTarget,
    /// The focused field is a password field.
    Password,
    /// The field said nothing is selected and that answer stands.
    EmptyBelieved,
    /// A clipboard or key step failed, with its sentence for the user.
    Failed(String),
    /// The clipboard could not be borrowed (`why`); UI Automation's selection text and the field it is bound to (None: another field), when it knew one.
    NotBorrowed { why: String, uia: Option<(String, Option<Target>)> },
    /// The read was cancelled before the copy keys went out.
    CancelledBeforeSend,
    /// No copy came, and whether the field had said nothing is selected.
    NoCopy { miss: Miss, said_empty: bool },
    /// A copy came.
    Copied(Box<Answer>),
}

/// Why no copy came.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Miss {
    /// The clipboard changed before the copy keys went out.
    ChangedBeforeSend,
    /// The focus left the target's window before the copy keys went out.
    FocusLeft,
    /// No clipboard update came by the deadline.
    NoUpdate,
}

/// A copy that came, with what the read learned about it.
pub(crate) struct Answer {
    /// Every sign ties it to the target's copy (`origin::accepted`).
    pub accepted: bool,
    pub text: Option<String>,
    pub html: Option<String>,
    /// The text was larger than the room for it.
    pub too_large: bool,
    /// The user's clipboard was put back.
    pub restored: bool,
    /// The field the copy is bound to.
    pub bound: Target,
    /// From the copy keys to the clipboard update.
    pub took: Duration,
    /// The read was cancelled by the time the copy was judged.
    pub cancelled: bool,
}

/// The capture and its trace for the fact a read stopped at. Input: the fact. Return: what the user is shown and the branch the log names; only a copy that came has a copy time.
pub(crate) fn conclude(seen: Seen) -> (Capture, ReadTrace) {
    let (capture, outcome) = match seen {
        Seen::ClipboardBusy => (refuse("Cue is busy with another clipboard operation. Try again."), ReadOutcome::Busy),
        Seen::Elevated => (refuse("This app runs as administrator, so Cue cannot read its selection."), ReadOutcome::Elevated),
        Seen::OffTarget => (Capture::Unknown, ReadOutcome::Focus),
        Seen::Password => (refuse("Cue does not read from password fields."), ReadOutcome::Password),
        Seen::EmptyBelieved => (Capture::Empty, ReadOutcome::Empty),
        Seen::Failed(why) => (Capture::Refused(why), ReadOutcome::Error),
        Seen::NotBorrowed { why, uia: None } => (Capture::Refused(why), ReadOutcome::Borrow),
        Seen::NotBorrowed { uia: Some((_, None)), .. } => (Capture::Unknown, ReadOutcome::Focus),
        Seen::NotBorrowed { uia: Some((text, Some(target))), .. } => {
            (Capture::Text(Copied { text, html: None, restored: true, target }), ReadOutcome::Text)
        }
        Seen::CancelledBeforeSend => (Capture::Cancelled, ReadOutcome::Escape),
        Seen::NoCopy { miss, said_empty } => (if said_empty { Capture::Empty } else { Capture::Unknown }, missed(miss)),
        Seen::Copied(answer) => {
            let took = answer.took;
            let (capture, outcome) = judge(*answer);
            return (capture, ReadTrace { outcome, copy: Some(took) });
        }
    };
    (capture, ReadTrace::ended(outcome))
}

/// The outcome word for a copy that never came. Input: why. Return: the outcome.
fn missed(miss: Miss) -> ReadOutcome {
    match miss {
        Miss::ChangedBeforeSend => ReadOutcome::Foreign,
        Miss::FocusLeft => ReadOutcome::Focus,
        Miss::NoUpdate => ReadOutcome::Timeout,
    }
}

/// What a copy that came means: a cancel wins, an unproved copy is unknown, a too-long one refused, an empty one nothing selected, else the text. Input: the answer. Return: the capture and its outcome.
fn judge(answer: Answer) -> (Capture, ReadOutcome) {
    if answer.cancelled {
        return (Capture::Cancelled, ReadOutcome::Escape);
    }
    if !answer.accepted {
        return (Capture::Unknown, ReadOutcome::Unproved);
    }
    if answer.too_large {
        return (refuse("The selection is too long."), ReadOutcome::TooLong);
    }
    match answer.text.filter(|t| !t.is_empty()) {
        Some(text) => {
            (Capture::Text(Copied { text, html: answer.html, restored: answer.restored, target: answer.bound }), ReadOutcome::Text)
        }
        None => (Capture::Empty, ReadOutcome::Blank),
    }
}

/// A refusal with a fixed sentence. Input: the sentence. Return: the capture.
fn refuse(why: &str) -> Capture {
    Capture::Refused(why.into())
}
