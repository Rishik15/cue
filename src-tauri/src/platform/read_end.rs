//! File: platform/read_end.rs
//! Purpose: Plain facts about how a selection read ends, with no operating system call: why no copy keys could go out, the log word of a stop, and whether a worker's menu sample stands for the press.
//! Contents: Miss — why no copy could be asked for; stopped — the outcome word of a stop; menu_at_press — whether a worker's menu sample stands for the press.

use std::time::Instant;

use crate::input::Stop;
use crate::platform::ReadOutcome;

/// Why no copy could be asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Miss {
    /// The clipboard changed before the copy keys went out.
    ChangedBeforeSend,
    /// The focus left the target's window before the copy keys went out.
    FocusLeft,
}

/// Whether a menu bar had the focus at the press, from a sample of the focus taken on the reading worker (UI Automation is never used on the press path). The menu the shortcut's Alt opens appears only at the release, so a sample begun before the release is believed; a sample begun at or after it (a delayed worker) cannot tell a user's menu from the shortcut's, so it counts as open and the menu is left alone. Input: what the sample saw, when it began and when the keys were released (None: not yet). Return: whether the menu counts as open at the press.
pub(crate) fn menu_at_press(sampled: bool, sample_began: Instant, released: Option<Instant>) -> bool {
    sampled || released.is_some_and(|at| at <= sample_began)
}

/// The outcome word for a read that stopped. Input: why. Return: the outcome.
pub(crate) fn stopped(stop: Stop) -> ReadOutcome {
    match stop {
        Stop::Escape => ReadOutcome::Escape,
        Stop::Repress => ReadOutcome::Repress,
        Stop::Reset => ReadOutcome::Reset,
        Stop::Held => ReadOutcome::Held,
    }
}
