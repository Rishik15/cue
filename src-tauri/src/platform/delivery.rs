//! File: delivery.rs
//! Purpose: The platform-neutral vocabulary of text delivery, shared by the Windows backend and the stub so both have one surface: where the text is going (Target), how it is delivered, what follows it, and an honest receipt of what happened.
//! Contents: ReadOutcome / ReadTrace — which branch of the read decided it, how long the copy took, how long the keys were held and when a late copy came, for the per-press log line (never the text); Trigger / Read / Refusal — what starts a `read` (a press, or a click whose keys are already up), what it found and why it found nothing (with the sentence the user sees, `Refusal::sentence`); Target — an opaque token for the window and field the text is for, with `NONE`, `is_terminal` and `same_as` (window, process and thread equal and, when the token carries a UIA runtime id, the same field: that id, or the same control type and automation id after an app rebuilt the element; a press-time placeholder token of a window with unstable ids, `has_unstable_field_ids`, compares the window level only); InsertOptions — how one delivery goes; Submit — the key pressed after the text; Receipt / Placement / Caret / ClipboardEnd — what happened, one fact each (with the sequence a rescue may overwrite, `Receipt::rescue_baseline`); InsertError — the receipt as the pill and status line need it.
//! A sent key is not a placed text: `Placement::Sent` means the input was injected, never that the app accepted it (only a UIA read-back could say so, and none is done), so nothing here is called confirmed.

use std::fmt;
use std::time::{Duration, Instant};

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

/// The key pressed once, after the text went in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Submit {
    #[default]
    None,
    Enter,
    CtrlEnter,
}

/// How one delivery goes; the defaults are what most people want.
pub struct InsertOptions {
    /// Skip typing and always paste, even for short single-line text.
    pub always_paste: bool,
    /// Put the previous clipboard back after a paste.
    pub restore_clipboard: bool,
    /// The window the text is for (0 for any): when focus is elsewhere at the moment of delivery, nothing is typed and the text goes to the clipboard.
    pub target: isize,
    /// The finer token (window, process, thread, focused element) taken earlier, when the caller has one; it replaces `target`.
    pub token: Option<Target>,
    /// Fits the text to the few characters before the cursor, read under the delivery lock from the field the text lands in (dictation: capitalisation and spacing); None leaves the text as it is.
    pub fit: Option<fn(&str, &str) -> String>,
    /// Extra time a paste waits for the target to take the text before the old clipboard goes back, and before the submit key; typed text is not affected.
    pub settle: std::time::Duration,
    /// Leave the inserted text on the clipboard once the insertion (and any restore) is over.
    pub keep_copy: bool,
    /// The key pressed after the text went in.
    pub submit: Submit,
    /// Typed or pasted after the text, and not part of what `keep_copy` leaves on the clipboard (dictation adds a space so the next words do not run into it).
    pub separator: &'static str,
    /// Called once, at the moment the text is known to be sent (typed, or a paste the target has read), before the paste's settle wait and the clipboard restore; never for a delivery that is uncertain or did nothing. Runs on the delivery thread under the clipboard lock: keep it short.
    pub on_sent: Option<Box<dyn Fn() + Send + Sync>>,
    /// Asked at the last moment before the keys go out, under the clipboard lock: false cancels the delivery (nothing is erased or typed; a paste's text is left on the clipboard). Keep it short; None never cancels.
    pub proceed: Option<Box<dyn Fn() -> bool + Send + Sync>>,
}

impl Default for InsertOptions {
    /// Typing or pasting as fits the text, the old clipboard restored, no target check, no copy, no submit key.
    fn default() -> Self {
        InsertOptions {
            always_paste: false,
            restore_clipboard: true,
            target: 0,
            token: None,
            fit: None,
            settle: std::time::Duration::ZERO,
            keep_copy: false,
            submit: Submit::None,
            separator: "",
            on_sent: None,
            proceed: None,
        }
    }
}

impl InsertOptions {
    /// The place the text is for: the token when there is one, else the window alone.
    pub fn place(&self) -> Target {
        self.token.clone().unwrap_or_else(|| Target::window_only(self.target))
    }

    /// Whether the delivery may still go ahead: false once the `proceed` hook says no.
    pub fn may_proceed(&self) -> bool {
        self.proceed.as_ref().is_none_or(|ask| ask())
    }

    /// Runs the `on_sent` hook when `placement` is `Sent`, and does nothing for any other. The delivery calls it once, where the placement becomes known.
    pub fn notify(&self, placement: Placement) {
        if let (Placement::Sent, Some(hook)) = (placement, &self.on_sent) {
            hook();
        }
    }
}

/// Whether the text went where it was sent. Never "confirmed": no app acknowledges input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// The input was injected (and a paste was read by the target, when it was a paste).
    Sent,
    /// Some of the input may have gone in, or nobody asked for a pasted text: do not send it again by itself.
    Uncertain,
    /// Nothing was sent.
    NotDone,
}

/// What happened to the caret move after a paste or typed text with a `{cursor}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Caret {
    /// No move was asked for.
    NotNeeded,
    /// The caret was moved.
    Moved,
    /// The move was skipped or failed, for this reason: a move after the user typed or switched windows would land in the wrong place.
    NotDone(String),
}

/// What became of the clipboard the user had.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClipboardEnd {
    /// Never borrowed.
    Untouched,
    /// The old clipboard is back.
    Restored,
    /// It was left on purpose: the user copied something newer, or a clipboard agent read the text first (ADR 0014).
    Kept,
    /// It could not be put back or was never borrowed, for this reason.
    LeftBehind(String),
}

/// Everything a delivery did, one fact each.
#[derive(Clone, Debug)]
pub struct Receipt {
    pub placement: Placement,
    pub caret: Caret,
    pub clipboard: ClipboardEnd,
    /// The text is on the clipboard for the user to paste by hand (a rescue, or `keep_copy`).
    pub copied: bool,
    /// Somebody else copied something while the text waited on the clipboard, so the text is not on it and the newer copy was left alone.
    pub newer_copy: bool,
    /// The clipboard sequence number as Cue last left it (after its own publication), so a rescue copy can tell a newer copy by someone else; None until Cue wrote the clipboard.
    pub clipboard_seq: Option<u32>,
    /// The target itself asked for the pasted text (a paste only).
    pub target_read: bool,
    /// Why nothing, or not everything, was sent.
    pub failure: Option<Failure>,
    /// The submit key failed, for this reason.
    pub submit: Option<String>,
    /// Copying the text afterwards (`keep_copy`) failed.
    pub keep_copy_failed: bool,
}

/// Why a delivery did not send everything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The app runs as administrator; Windows drops Cue's input.
    Elevated,
    /// Focus or the field is not where the text was meant for.
    FocusMoved,
    /// Nobody had asked for the pasted text when the wait ended. The app may still take it (a slow app processes the keys late), so the text is neither reported as lost nor sent again.
    NotRead,
    /// Another Cue operation kept the coordinator for 5 s.
    Busy,
    /// The caller's `proceed` hook said no just before the keys went out.
    Cancelled,
    /// Something failed for this reason.
    Other(String),
}

impl Receipt {
    /// A receipt of a delivery that has done nothing yet.
    pub fn nothing() -> Receipt {
        Receipt {
            placement: Placement::NotDone,
            caret: Caret::NotNeeded,
            clipboard: ClipboardEnd::Untouched,
            copied: false,
            newer_copy: false,
            clipboard_seq: None,
            target_read: false,
            failure: None,
            submit: None,
            keep_copy_failed: false,
        }
    }

    /// The clipboard sequence a rescue copy may overwrite: Cue's own publication when this delivery wrote one, else the caller's baseline (`start`: the sequence at the start of the delivery, or for a strip Paste the one its re-read's restore left); None overwrites nothing. Input: the baseline. Return: the sequence.
    pub fn rescue_baseline(&self, start: Option<u32>) -> Option<u32> {
        self.clipboard_seq.or(start)
    }

    /// The receipt as the error the pill and status line report; None when everything asked for happened, and for a delivery its caller cancelled that left the old clipboard as it was (the caller decided; only a lost clipboard is worth telling).
    pub fn into_result(self) -> Result<(), InsertError> {
        if let Some(failure) = &self.failure {
            let copied = self.copied;
            if *failure == Failure::Cancelled && !matches!(self.clipboard, ClipboardEnd::LeftBehind(_)) {
                return Ok(());
            }
            if self.newer_copy {
                let why = "you copied something newer, so Cue left your clipboard alone".to_string();
                return Err(InsertError::Failed { why, copied: false });
            }
            return Err(match failure {
                Failure::Elevated if copied => InsertError::Elevated,
                Failure::NotRead => {
                    InsertError::Uncertain { why: "the app had not asked for the pasted text yet, so it may still appear".into(), copied }
                }
                Failure::Elevated => InsertError::Failed { why: "the app runs as administrator".into(), copied },
                Failure::FocusMoved => InsertError::FocusMoved { copied },
                Failure::Cancelled => {
                    InsertError::Failed { why: "it was cancelled and your previous clipboard could not be put back".into(), copied }
                }
                Failure::Busy => InsertError::Failed { why: "Cue is busy with another clipboard operation".into(), copied },
                Failure::Other(why) if self.placement == Placement::Uncertain => InsertError::Uncertain { why: why.clone(), copied },
                Failure::Other(why) => InsertError::Failed { why: why.clone(), copied },
            });
        }
        if let ClipboardEnd::LeftBehind(_) = self.clipboard {
            return Err(InsertError::NotRestored);
        }
        if self.keep_copy_failed {
            return Err(InsertError::KeepCopy);
        }
        if let Some(why) = self.submit {
            return Err(InsertError::Submit(why));
        }
        match self.caret {
            Caret::NotDone(why) => Err(InsertError::Caret(why)),
            _ => Ok(()),
        }
    }
}

/// How a delivery ended when it did not fully succeed. `copied` says whether the text was left on the clipboard instead.
#[derive(Debug)]
pub enum InsertError {
    /// The focused app runs as administrator; Windows blocks our input. The text was copied for a manual paste.
    Elevated,
    /// Focus was not in the target window (or field) at the moment of delivery, so nothing was typed.
    FocusMoved { copied: bool },
    /// Inserting failed for `why`.
    Failed { why: String, copied: bool },
    /// Part of the input may have gone in (`why` says what failed): it is not retried by itself.
    Uncertain { why: String, copied: bool },
    /// The text went in, but the clipboard the user had before could not be put back.
    NotRestored,
    /// The text went in, but copying it to the clipboard afterwards failed.
    KeepCopy,
    /// The text went in, but the submit key could not be pressed.
    Submit(String),
    /// The text went in, but the caret was not moved to its place.
    Caret(String),
}

impl InsertError {
    /// Whether the text reached the app even though this error is reported.
    pub fn text_went_in(&self) -> bool {
        matches!(self, InsertError::NotRestored | InsertError::KeepCopy | InsertError::Submit(_) | InsertError::Caret(_))
    }

    /// Whether the text was left on the clipboard instead of reaching the app.
    pub fn copied(&self) -> bool {
        matches!(
            self,
            InsertError::Elevated
                | InsertError::FocusMoved { copied: true }
                | InsertError::Uncertain { copied: true, .. }
                | InsertError::Failed { copied: true, .. }
        )
    }

    /// The short line for the pill on screen: it says where the text went.
    pub fn pill(&self) -> &'static str {
        match self {
            InsertError::Elevated
            | InsertError::FocusMoved { copied: true }
            | InsertError::Uncertain { copied: true, .. }
            | InsertError::Failed { copied: true, .. } => "Could not insert, copied to clipboard",
            InsertError::FocusMoved { .. } | InsertError::Failed { .. } | InsertError::Uncertain { .. } => "Could not insert the text",
            InsertError::NotRestored => "Inserted, but your old clipboard was not restored",
            InsertError::KeepCopy => "Inserted, but not copied to clipboard",
            InsertError::Submit(_) => "Inserted, but the submit key failed",
            InsertError::Caret(_) => "Inserted, but the cursor was not moved",
        }
    }
}

impl fmt::Display for InsertError {
    /// The full sentence for the status line.
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            InsertError::Elevated => {
                f.write_str("This app runs as administrator, so Cue cannot type into it. The text is on your clipboard.")
            }
            InsertError::FocusMoved { copied: true } => {
                f.write_str("You switched windows, so the text was copied to the clipboard. Paste it with Ctrl+V.")
            }
            InsertError::FocusMoved { copied: false } => f.write_str("You switched windows and the text could not be copied."),
            InsertError::Failed { why, copied: true } => write!(f, "Could not insert text: {why}, so the text is on your clipboard"),
            InsertError::Failed { why, copied: false } => {
                write!(f, "Could not insert text: {why}, and the text could not be saved to the clipboard")
            }
            InsertError::Uncertain { why, copied: true } => {
                write!(f, "The text may or may not have been inserted ({why}). Look at the field before pasting; the whole text is on your clipboard.")
            }
            InsertError::Uncertain { why, copied: false } => {
                write!(f, "The text may or may not have been inserted ({why}), and it could not be saved to the clipboard")
            }
            InsertError::NotRestored => f.write_str("The text was inserted, but Cue could not put your previous clipboard back."),
            InsertError::KeepCopy => f.write_str("The text was inserted but could not be copied to the clipboard."),
            InsertError::Submit(why) => write!(f, "The text was inserted, but Cue could not press the submit key: {why}"),
            InsertError::Caret(why) => write!(f, "The text was inserted, but Cue did not move the cursor: {why}"),
        }
    }
}

impl From<String> for InsertError {
    /// A plain failure message becomes a failed delivery; the caller learns afterwards whether the text could be kept.
    fn from(why: String) -> Self {
        InsertError::Failed { why, copied: false }
    }
}

/// Which branch of a selection read decided its end, named in the `text: read` log line. It carries no text, so it can never put the selection in the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadOutcome {
    /// The selection was read.
    Text,
    /// The target's own copy was accepted but held no text.
    Blank,
    /// No clipboard update came by the copy deadline.
    Timeout,
    /// The clipboard changed, but not provably by the target's copy.
    Unproved,
    /// The clipboard changed before the copy keys went out.
    Foreign,
    /// The focus left the target's window or field.
    Focus,
    /// The app runs as administrator.
    Elevated,
    /// The field is a password field.
    Password,
    /// Another Cue clipboard operation held the clipboard.
    Busy,
    /// The clipboard could not be borrowed.
    Borrow,
    /// The copied text was larger than the room for it.
    TooLong,
    /// A clipboard or key-sending step failed.
    Error,
    /// The read was cancelled by Escape (or another feature taking over).
    Escape,
    /// The same shortcut was pressed again while the read waited.
    Repress,
    /// The key state was reset (lock, resume, desktop change, a full input queue) while the read waited.
    Reset,
    /// The shortcut's keys were held past the 5 s limit; nothing was sent.
    Held,
    /// The copy keys could not be sent.
    SendFailed,
}

/// How one selection read ended, written in its `text: read` line: the deciding branch, when the copy keys got a clipboard update the time from sending them to that update, and the time the shortcut's keys were held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadTrace {
    pub outcome: ReadOutcome,
    pub copy: Option<Duration>,
    /// From the press to the release of the shortcut's keys; None when the read ended before the release.
    pub held: Option<Duration>,
    /// From the copy keys to an update that came after the read deadline; None without one.
    pub late: Option<Duration>,
}

impl ReadTrace {
    /// A read that ended without a clipboard update. Input: the deciding branch. Return: the trace with no copy time.
    pub fn ended(outcome: ReadOutcome) -> ReadTrace {
        ReadTrace { outcome, copy: None, held: None, late: None }
    }
}

/// What starts a `read`: a shortcut press, whose release is waited for, or a click (the strip's Paste re-read), whose keys are already up: no release wait, but a held modifier is still waited out under the 5 s limit and a reset still stops it.
#[derive(Clone, Copy, Debug)]
pub enum Trigger {
    Press(crate::input::Press),
    AlreadyReleased,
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
    /// Escape, a second press, a reset or keys held too long ended the read.
    Cancelled(crate::input::Stop),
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
