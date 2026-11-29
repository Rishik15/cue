//! File: platform/read_end.rs
//! Purpose: What a selection read means, decided from the plain facts it stopped at: the capture the user sees and the outcome word the log gets, together, so the two can never be wired apart. No operating system call: the Windows read only reports what it saw.
//! Contents: Seen — the fact a read stopped at; Miss — why no copy came; Answer — a copy that came, with what the read learned about it; conclude — the capture and its trace (held time left to the read); stopped / missed — the outcome word of a stop and of a missing copy; Halted / before_send — the pre-send steps and their order; refused_admission / missed_or_stopped — the fact for a refused gate and a missing copy; menu_at_press — whether a worker's menu sample stands for the press.

use std::time::{Duration, Instant};

use crate::input::Stop;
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
    /// The read stopped before its copy came or was used (Escape, a second press, a reset, keys held too long).
    Stopped(Stop),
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
    /// Why the read had stopped by the time the copy was judged, if it had.
    pub stopped: Option<Stop>,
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
        Seen::Stopped(stop) => (Capture::Cancelled, stopped(stop)),
        Seen::NoCopy { miss, said_empty } => (if said_empty { Capture::Empty } else { Capture::Unknown }, missed(miss)),
        Seen::Copied(answer) => {
            let took = answer.took;
            let (capture, outcome) = judge(*answer);
            return (capture, ReadTrace { outcome, copy: Some(took), held: None });
        }
    };
    (capture, ReadTrace::ended(outcome))
}

/// Why a read never reached its copy keys: it stopped (with why), or no copy could be asked for (with why).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Halted {
    Stopped(Stop),
    Missed(Miss),
}

/// The steps between the clipboard admission and the copy keys, in order: wait until no modifier is down (`keys_up`, long), look at the target (`look`: the clipboard unchanged and the focus still the target's, which reads UI Automation and can be slow), then, right at the send boundary, ask for a stop and check the modifiers again without waiting (`keys_clear`); a modifier pressed during the look sends the read round again. Nothing is sent unless this returns Ok. Input: the four steps. Return: what the look found, or why the read halted.
pub(crate) fn before_send<T>(
    keys_up: &dyn Fn() -> Result<(), Stop>,
    look: &mut dyn FnMut() -> Result<T, Miss>,
    keys_clear: &dyn Fn() -> bool,
    stopped: &dyn Fn() -> Option<Stop>,
) -> Result<T, Halted> {
    loop {
        keys_up().map_err(Halted::Stopped)?;
        let found = look().map_err(Halted::Missed)?;
        if let Some(stop) = stopped() {
            return Err(Halted::Stopped(stop));
        }
        if keys_clear() {
            return Ok(found);
        }
    }
}

/// The fact for a clipboard gate that did not admit the read: the stop that ended the wait, else a busy clipboard. Input: the stop, if one came. Return: the fact.
pub(crate) fn refused_admission(stop: Option<Stop>) -> Seen {
    stop.map_or(Seen::ClipboardBusy, Seen::Stopped)
}

/// The fact for a copy that never came: the read's stop when it had one (a cancel during the update wait), else the miss. Input: the miss, whether the field had said nothing is selected, and the stop. Return: the fact.
pub(crate) fn missed_or_stopped(miss: Miss, said_empty: bool, stop: Option<Stop>) -> Seen {
    stop.map_or(Seen::NoCopy { miss, said_empty }, Seen::Stopped)
}

/// Whether a menu bar had the focus at the press, from a sample of the focus taken on the reading worker (UI Automation is never used on the press path). The menu the shortcut's Alt opens appears only at the release, so a sample begun before the release is believed; a sample begun at or after it (a delayed worker) cannot tell a user's menu from the shortcut's, so it counts as open and the menu is left alone. Input: what the sample saw, when it began and when the keys were released (None: not yet). Return: whether the menu counts as open at the press.
pub(crate) fn menu_at_press(sampled: bool, sample_began: Instant, released: Option<Instant>) -> bool {
    sampled || released.is_some_and(|at| at <= sample_began)
}

/// The outcome word for a read that stopped. Input: why. Return: the outcome.
fn stopped(stop: Stop) -> ReadOutcome {
    match stop {
        Stop::Escape => ReadOutcome::Escape,
        Stop::Repress => ReadOutcome::Repress,
        Stop::Reset => ReadOutcome::Reset,
        Stop::Held => ReadOutcome::Held,
    }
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
    if let Some(stop) = answer.stopped {
        return (Capture::Cancelled, stopped(stop));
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
