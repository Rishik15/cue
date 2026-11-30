//! File: platform/read_end.rs
//! Purpose: Plain facts about how a selection read ends, with no operating system call: why no copy keys could go out, the log word of a stop, whether a worker's menu sample stands for the press, and how the copy is asked for.
//! Contents: Miss — why no copy could be asked for; stopped — the outcome word of a stop; menu_at_press — whether a worker's menu sample stands for the press; CopyBy / copy_by / focus_holds — copy keys, or a copy message to Notepad's edit control when a menu may have the focus; whether the focus is still where the copy may go.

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

/// Whether a menu bar had the focus at the press, from a sample of the focus taken on the reading worker (UI Automation is never used on the press path). The menu the shortcut's Alt opens appears only at the release, so a sample begun before the release is believed; a sample begun at or after it (a delayed worker) cannot tell a user's menu from the shortcut's, so it counts as open and the menu is left alone (the copy then goes by message where it can, `copy_by`). Input: what the sample saw, when it began and when the keys were released (None: not yet). Return: whether the menu counts as open at the press.
pub(crate) fn menu_at_press(sampled: bool, sample_began: Instant, released: Option<Instant>) -> bool {
    sampled || released.is_some_and(|at| at <= sample_began)
}

/// How the copy is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CopyBy {
    /// The copy keys, to whatever has the focus.
    Keys,
    /// A copy message (`WM_COPY`) to the control that had the focus at the press.
    Message,
}

/// The class of Windows 11 Notepad's edit control, which copies its selection on `WM_COPY` even while its menu bar has the focus, leaving the menu as it is.
const NOTEPAD_EDIT: &str = "RichEditD2DPT";

/// How to ask for the copy. A menu that counts as open at the press (`menu_at_press`: the user's, or a delayed worker's sample that cannot tell) is never left with Escape, so copy keys would go to the menu; when the control focused at the press is Notepad's edit control, a copy message to it reads the selection without touching the menu. Anything else keeps the copy keys. Input: whether the menu counts as open and the class of the control focused at the press. Return: the way.
pub(crate) fn copy_by(menu_open: bool, focus_class: &str) -> CopyBy {
    if menu_open && focus_class == NOTEPAD_EDIT {
        return CopyBy::Message;
    }
    CopyBy::Keys
}

/// Whether the copy may still go out as far as the focus goes: the control focused at the press still has the focus (or it was unknown, 0); a message to that control also passes when the focus is on Notepad's menu (`in_menu`, asked only then), the move the shortcut's Alt makes, never on another control. Input: the way, the focus window at the press and now, and whether the menu has the focus. Return: the answer.
pub(crate) fn focus_holds(by: CopyBy, pressed: isize, now: isize, in_menu: impl FnOnce() -> bool) -> bool {
    pressed == 0 || now == pressed || (by == CopyBy::Message && in_menu())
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
