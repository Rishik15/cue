//! File: selection.rs
//! Purpose: The vocabulary of reading the selected text at a shortcut press, shared by whoever reads it (`cue_lib`'s `platform::read`) and by what is decided from it: where the text is, what the read found, why it found nothing and why it ended early. Plain values: nothing here reads anything.
//! Contents: Target — an opaque token for the window and field the text is for, with `NONE`, `is_terminal` and `same_as` (window, process and thread equal and, when the token carries a UIA runtime id, the same field: that id, or the same control type and automation id after an app rebuilt the element; a press-time placeholder token of a window with unstable ids, `has_unstable_field_ids`, compares the window level only); hands_back — whether a closing window of Cue's gives the app it was opened over the foreground (the strip's and the GPUI dictionary's); Stop — why a press's work ended early; Read / Refusal — what a read found and why it found nothing (with the sentence the user sees, `Refusal::sentence`); tests.

use std::time::Instant;

/// The window and field a text is for, taken before anything slow happens. Without a UIA runtime id only the window level is enforced; that limit is deliberate (many apps expose no runtime id).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Target {
    /// The top-level window; 0 for any window.
    pub window: isize,
    /// The window class name.
    pub class: String,
    /// The process id.
    pub pid: u32,
    /// The thread id that owns the window.
    pub thread: u32,
    /// The program's executable name (lower case, no `.exe`), when the token was taken at a shortcut press (`press_target`); empty otherwise. Not part of `same_as`.
    pub exe: String,
    /// The window that had the keyboard focus in the target's thread at the press (`GetGUIThreadInfo`), 0 when unknown. Not part of `same_as`.
    pub focus: isize,
    /// UI Automation's runtime id of the focused element, when it could be read.
    pub runtime_id: Option<Vec<i32>>,
    /// What stays the same when an app rebuilds the focused element (its control type and automation id); empty when the element has no automation id.
    pub key: String,
    /// Whether the focused element was already an item of a menu bar at the press, before the shortcut's keys were released (set by `capture_target`, or by a reading worker through `menu_open`): such a menu was the user's, not the shortcut's Alt's. Not part of `same_as`.
    pub menu_open: bool,
    /// When the token was taken at the press (set by `capture_target` and `press_target`); None for a token that records no press. Not part of `same_as`.
    pub pressed: Option<Instant>,
}

impl Target {
    /// No window, process, thread or field, usable in a `const` (`Target::default()` is not).
    pub const NONE: Target = Target {
        window: 0,
        class: String::new(),
        pid: 0,
        thread: 0,
        exe: String::new(),
        focus: 0,
        runtime_id: None,
        key: String::new(),
        menu_open: false,
        pressed: None,
    };

    /// A target that names only a window (the caller has nothing finer): any state of it matches.
    pub fn window_only(window: isize) -> Target {
        Target { window, ..Target::default() }
    }

    /// Whether `now` is still the place this token was taken at: the same window, process and thread, and the same field when this token has a runtime id (see `same_field`). A token with a runtime id never matches a `now` without one. A token for window 0 matches anything. The read and delivery both use this one rule.
    pub fn same_as(&self, now: &Target) -> bool {
        if self.window == 0 {
            return true;
        }
        let window_level =
            self.window == now.window && (self.pid == 0 || self.pid == now.pid) && (self.thread == 0 || self.thread == now.thread);
        window_level && self.same_field(now)
    }

    /// Whether the window's UI Automation runtime ids and keys cannot name a field: a Chromium host (`Chrome_WidgetWin_*`: Chrome, Edge, Electron apps) and a Cue webview (`Tauri Window`) hand out placeholder ids until their accessibility tree is built, which the first UI Automation read triggers, so the same field has other ids a moment later. Only the window level (window, process, thread) can be compared there, and the freshly observed selection text is what ties a read to the field. Delivery decides this here, nowhere else. It matters only for a token that names no field yet (empty key: the press-time placeholder); a token bound later, with a key, is checked normally so a changed field or tab is refused. Firefox is not included: it is untested.
    pub fn has_unstable_field_ids(&self) -> bool {
        self.class == "Tauri Window" || self.class.starts_with("Chrome_WidgetWin_")
    }

    /// Whether the window is a terminal, by window class or program (lower case, no `.exe`): it copies with Ctrl+Shift+C, and a replace there is copied, never pasted. Return: the answer.
    pub fn is_terminal(&self) -> bool {
        const CLASSES: [&str; 4] = ["CASCADIA_HOSTING_WINDOW_CLASS", "ConsoleWindowClass", "mintty", "VirtualConsoleClass"];
        const EXES: [&str; 14] = [
            "windowsterminal",
            "windowsterminalpreview",
            "wt",
            "cmd",
            "conhost",
            "openconsole",
            "powershell",
            "pwsh",
            "wezterm-gui",
            "alacritty",
            "mintty",
            "kitty",
            "putty",
            "ghostty",
        ];
        CLASSES.contains(&self.class.as_str()) || EXES.contains(&self.exe.as_str())
    }

    /// Whether the focused element of `now` is this token's field: the same runtime id, or, when an app rebuilt the element, the same non-empty key (control type and automation id). A token without a runtime id names no field, and neither does a placeholder one: an empty key in a window with unstable ids (`has_unstable_field_ids`).
    fn same_field(&self, now: &Target) -> bool {
        let Some(id) = self.runtime_id.as_ref().filter(|_| !(self.has_unstable_field_ids() && self.key.is_empty())) else { return true };
        now.runtime_id.as_ref() == Some(id) || (!self.key.is_empty() && self.key == now.key && now.runtime_id.is_some())
    }
}

/// Whether closing Cue's window `closing` must hand the foreground to `back`: that very window (not a newer one) is the window in front, and `now`, what `back`'s handle names today, is still that window of that process and thread (Windows reuses the handles of closed windows). Input: the closing window's handle (0 when unknown), the window in front, the app window kept when Cue's opened, and its owner now. Return: the answer.
pub fn hands_back(closing: isize, front: isize, back: &Target, now: &Target) -> bool {
    let known = back.window != 0 && back.pid != 0 && back.thread != 0;
    closing != 0 && closing == front && known && (now.window, now.pid, now.thread) == (back.window, back.pid, back.thread)
}

/// Why a press's work ended early: Escape, the same shortcut pressed again, or the key state was reset (lock, resume, desktop change, a full queue).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Escape,
    Repress,
    Reset,
}

/// What one `read` of the selection found. `Text` is the raw copied text: the caller sanitizes it.
#[derive(Debug, PartialEq, Eq)]
pub enum Read {
    /// A copy proved to be the target's answer to Cue's copy keys, with its HTML and the window-level target it came from.
    Text { text: String, html: Option<String>, target: Target },
    /// The copy keys went out and no clipboard update came by the deadline (or the copy held no text).
    Nothing,
    /// Nothing was read, for this reason.
    Refused(Refusal),
    /// Escape, a second press or a reset ended the read.
    Cancelled(Stop),
}

/// Why a `read` read nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The app runs as administrator; no key was sent.
    Elevated,
    /// The focused field is a password field; no key was sent.
    Password,
    /// Another Cue clipboard operation held the clipboard.
    Busy,
    /// The clipboard could not be borrowed, with the sentence saying why.
    Borrow(String),
    /// The clipboard changed before the copy keys; nothing was sent.
    ForeignBeforeSend,
    /// The foreground window or its focused control changed before the copy keys; nothing was sent.
    FocusMoved,
    /// The copy keys could not be sent.
    SendFailed,
    /// An update came, but not provably the target's copy.
    Unproved,
    /// The copied text was larger than the room for it.
    TooLong,
    /// A clipboard step failed, with the sentence saying why.
    Failed(String),
}

impl Refusal {
    /// The sentence the user is shown, None for a refusal that shows nothing (a password field, a focus that moved). Return: the sentence.
    pub fn sentence(&self) -> Option<&str> {
        Some(match self {
            Refusal::Password | Refusal::FocusMoved => return None,
            Refusal::Elevated => "This app runs as administrator, so Cue cannot read it",
            Refusal::Busy => "Cue is busy with another clipboard operation. Try again.",
            Refusal::Borrow(why) | Refusal::Failed(why) => why,
            Refusal::ForeignBeforeSend | Refusal::Unproved => "Cue could not tell what was selected, so it used nothing",
            Refusal::SendFailed => "Cue could not send the copy keys to the app.",
            Refusal::TooLong => "Selection is too long",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{hands_back, Target};

    /// An app window `window` of process 7, thread 9.
    fn app(window: isize) -> Target {
        Target { window, pid: 7, thread: 9, ..Target::default() }
    }

    /// The foreground is handed back only by the window being destroyed, while that very window is in front: an older one's close never raises its app over a newer one in front, and a window with no handle hands nothing.
    #[test]
    fn only_the_window_in_front_hands_back() {
        let back = app(0x2a);
        assert!(hands_back(0x10, 0x10, &back, &app(0x2a)));
        assert!(!hands_back(0x10, 0x20, &back, &app(0x2a)), "a newer window is in front");
        assert!(!hands_back(0, 0, &back, &app(0x2a)), "no handle for the window");
    }

    /// The app window is raised only while the handle still names that window of that process and thread: a closed window or a handle reused by another process or thread is left alone, and no window or an unknown owner hands nothing.
    #[test]
    fn a_gone_or_reused_app_window_is_not_raised() {
        let back = app(0x2a);
        assert!(!hands_back(0x10, 0x10, &back, &Target::window_only(0x2a)), "the window is gone");
        assert!(!hands_back(0x10, 0x10, &back, &Target { pid: 8, ..app(0x2a) }), "reused by another process");
        assert!(!hands_back(0x10, 0x10, &back, &Target { thread: 3, ..app(0x2a) }), "reused by another thread");
        assert!(!hands_back(0x10, 0x10, &Target::default(), &Target::default()), "no app window");
        assert!(!hands_back(0x10, 0x10, &Target::window_only(0x2a), &Target::window_only(0x2a)), "owner unknown");
    }
}
