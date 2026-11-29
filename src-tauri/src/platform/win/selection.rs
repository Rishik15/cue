//! File: selection.rs
//! Purpose: Read the text selected in the focused app by copying it, without disturbing what the user had on the clipboard, without a fixed sleep and without trusting a clipboard change that is not provably the target's copy.
//! The shortcut's Alt can leave the app's menu bar active; `menu::leave_for` ends that before the read (see `menu`).
//! Contents: capture — wait for the shortcut's release (`Halt` — what ends a read early: a cancel, a reset, keys held 5 s), then one transaction: refuse a password field or an administrator app, check the focus is still the target, return at once when the field says nothing is selected, listen for clipboard changes, then admit and borrow the clipboard (in that order, so no foreign copy can fall between), wait until no modifier is physically down (nothing is lifted), send Ctrl+C, wait for the change message or one deadline, read the copy and its owner in one open, accept it only if every sign agrees (`origin`), put the old clipboard back against that copy's own sequence number.
//! uia_selection_for — the selection and its lines, read through UI Automation and kept only when it belongs to the shortcut's target.
//! copy_and_look / ready — the modifier and focus checks up to the send (`read_end::before_send`), the copy and the read, logging the keys, the place and the clipboard sequence at the send and at a timeout; moved / place — log lines for a focus change and a place, with control types and no automation ids (`place` is shared with `insert`); bind — the field the result belongs to; read / Tried / check_field / settle — the read reports the fact it stopped at (`read_end::Seen`), and `read_end::conclude` decides what it means; uia_fallback — the selection as UI Automation knows it when the clipboard cannot be borrowed.

use std::time::{Duration, Instant};

use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, VK_C, VK_CONTROL};

use super::app_name::foreground_app;
use super::borrow::{Borrow, Ours};
use super::clipboard::{look_within, sequence, Looked, HTML_BYTES, TEXT_BYTES};
use super::clipboard_tx::origin::{accepted, descends_from, Signs};
use super::clipboard_tx::{self, Owner};
use super::context::{field_state, selection_in, Field, FieldState, Session};
use super::elevation;
use super::focus::{foreground, target_now};
use super::insert::{ctrl_shift_chord, key_chord, send};
use crate::input::{Press, Stop};
use crate::platform::read_end::{before_send, conclude, missed_or_stopped, refused_admission, Answer, Halted, Miss, Seen};
use crate::platform::{Capture, ReadTrace, Target, UiaSelection};

/// How long the target gets to answer Ctrl+C: apps answer within milliseconds, a few (spreadsheets, remote desktops) render lazily and a busy machine is slower. Only an app that never answers waits the full time, and that is reported as unknown, not as nothing selected.
const COPY_TIMEOUT: Duration = Duration::from_millis(2000);
/// The longest selection read through UI Automation when the clipboard cannot be borrowed.
const MAX_UIA_CHARS: usize = 200_000;

/// Copies the selection of `target` and returns it, once the shortcut's keys are up: it first waits for the release of `press` (latched, so a release before the call counts), and right before Ctrl+C for every modifier to be physically up; no held key is lifted by software. A cancel (`cancel`: Escape, a second press), a reset of the key state or keys held 5 s after the press end the release wait, the modifier wait and the clipboard gate at once and nothing is sent after it; once Ctrl+C is out, the update is still waited for (2 s) so a copy that arrives is restored under the same rule as any copy, and the stop decides the outcome. The token's field is kept: a copy from another field of the same window is not the target's and reads as `Unknown` (a window with unstable ids, `Target::has_unstable_field_ids`, is compared at the window level only). Both callers pass the window-level token taken at the press (`press_target`: no field), so only the window level is checked before the copy. The field that has the keyboard when Ctrl+C goes out is bound into the returned `Copied.target`, and delivery checks that token with the same `Target::same_as`. The stop (`Halt`) is asked before the copy is sent and before its result is used. `believe_empty` makes a field's "nothing is selected" stand in every window (the dictionary: its Search window is the fallback, and a 2 s wait for a copy that never comes is what made it slow); without it browsers and Cue webviews are still copied (see `trusts_empty`). `Empty` at once when the field says nothing is selected and that answer stands, `Unknown` when the target did not answer or the change is not provably its copy (nothing is used, nothing is restored over it), `Refused` with a line for the user when the field is a password, the app is elevated, the selection is too long, or the clipboard cannot be borrowed and UI Automation does not know the text. Beside the capture goes its `ReadTrace`: the branch that decided it, the time from Ctrl+C to the clipboard update and the time from the press to the release, for the per-press log line (`read_end::conclude` decides the first two).
pub fn capture(target: Target, believe_empty: bool, press: &Press, cancel: &dyn Fn() -> Option<Stop>) -> (Capture, ReadTrace) {
    let halt = Halt { press, cancel };
    let (seen, released) = match press.released(cancel) {
        Ok(at) => (read(target, believe_empty, &halt, at), Some(at)),
        Err(stop) => (Seen::Stopped(stop), None),
    };
    let (capture, mut trace) = conclude(seen);
    trace.held = released.map(|at| at.saturating_duration_since(press.at));
    (capture, trace)
}

/// What ends a read early: its press (a reset since it, keys held too long) and the caller's cancel.
struct Halt<'a> {
    press: &'a Press,
    cancel: &'a dyn Fn() -> Option<Stop>,
}

impl Halt<'_> {
    /// Why the read should stop now, without waiting. Return: the reason, None to go on.
    fn now(&self) -> Option<Stop> {
        self.press.stopped(self.cancel)
    }

    /// Waits until no modifier is physically down. Return: Ok, or why the wait stopped.
    fn keys_up(&self) -> Result<(), Stop> {
        self.press.keys_up(self.cancel)
    }
}

/// The read after the release, as `capture` describes it, holding the clipboard transaction throughout. Input: the target, `believe_empty`, the stop and the release moment (the Notepad menu limit runs from it). Return: the fact it stopped at, which `conclude` turns into the capture and its outcome.
fn read(target: Target, believe_empty: bool, halt: &Halt, released: Instant) -> Seen {
    let tx = match clipboard_tx::enter_unless(&|| halt.now().is_some()) {
        Ok(tx) => tx,
        Err(_) => return refused_admission(halt.now()),
    };
    if elevation::target_blocks_input() {
        return Seen::Elevated;
    }
    super::menu::leave_held(&target, &tx, (Some(released), Some(super::menu::RECENT)), &|| halt.now().is_some());
    let begun = Instant::now();
    let session = Session::open();
    if !on_target(&target, &target_now) {
        crate::log::note(&moved(&target, &target_now(names_field(&target))));
        return Seen::OffTarget;
    }
    let said_empty = match check_field(session.as_ref(), &target) {
        FieldState::Password => return Seen::Password,
        FieldState::Empty if trusts_empty(&target, &foreground_app(), believe_empty) => return Seen::EmptyBelieved,
        FieldState::Empty => true,
        FieldState::Other => false,
    };
    let owner = match Owner::new() {
        Ok(owner) => owner,
        Err(e) => return Seen::Failed(e),
    };
    let listening = match owner.listen() {
        Ok(listening) => listening,
        Err(e) => return Seen::Failed(e),
    };
    let borrow = match Borrow::begin() {
        Ok(borrow) => borrow,
        Err(refused) => return uia_fallback(session.as_ref(), refused.reason(), &target),
    };
    if let Some(stop) = halt.now() {
        return Seen::Stopped(stop);
    }
    let found = copy_and_look(&owner, &target, borrow.sequence(), halt);
    drop(listening);
    crate::log::note(&format!(
        "selection: {} in {} ms",
        if matches!(found, Ok(Tried::Copied(_))) { "copied" } else { "none" },
        begun.elapsed().as_millis()
    ));
    settle(found, said_empty, borrow, &owner, halt)
}

/// What Ctrl+C got: the copy with the signs that tie it to the target, the field it is bound to and the time from the send to the clipboard update, why none came, or that the read stopped before the keys went out.
enum Tried {
    Copied(Box<(Looked, Signs, Target, Duration)>),
    Missed(Miss),
    Stopped(Stop),
}

/// Looks at the focused field before anything is sent and logs what it says. Input: the UI Automation session and the target. Return: the field's state.
fn check_field(session: Option<&Session>, target: &Target) -> FieldState {
    let state = field_state(session);
    crate::log::note(&format!("selection: field {state:?} in {} ({})", foreground_app(), target.class));
    state
}

/// Whether the window is a terminal. Input: the window class and the program name (lower case, no `.exe`). Return: whether it is a terminal.
fn is_terminal(class: &str, exe: &str) -> bool {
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
    CLASSES.contains(&class) || EXES.contains(&exe)
}

/// The keys that copy the selection: Ctrl+C everywhere, but Ctrl+Shift+C in a terminal, where Ctrl+C interrupts the running program when nothing is selected and Ctrl+Shift+C copies the selection and does nothing otherwise. Input: the window class and the program name. Return: the key events.
fn copy_keys(class: &str, exe: &str) -> Vec<INPUT> {
    if is_terminal(class, exe) {
        return ctrl_shift_chord(VK_C).to_vec();
    }
    key_chord(VK_CONTROL, VK_C).to_vec()
}

/// Whether a field's "nothing is selected" answer can be believed before Ctrl+C is sent. A Cue webview window (a Note) or a browser's text surface (Google Docs, Office on the web) answers with a collapsed range while text is selected, so there the copy is always tried and an unchanged clipboard is what proves nothing was selected; elsewhere the answer stands (an Electron app such as VS Code included), which also keeps Ctrl+C from reaching a terminal as an interrupt. A caller that believes the answer everywhere (`believe`, the dictionary) skips the copy in those windows too. Input: the token, the program name (lower case, no `.exe`) and `believe`. Return: whether the answer stands.
fn trusts_empty(target: &Target, exe: &str, believe: bool) -> bool {
    const BROWSERS: [&str; 7] = ["chrome", "msedge", "brave", "vivaldi", "opera", "firefox", "arc"];
    believe
        || !(target.class == "Tauri Window"
            || matches!(target.class.as_str(), "Chrome_WidgetWin_1" | "MozillaWindowClass") && BROWSERS.contains(&exe))
}

/// Sends Ctrl+C once the read is ready (`ready`), waits for the clipboard-change message or one deadline, and reads the copy with its owner and the facts that tie it to the target. The clipboard was admitted at sequence `before` with the change listener already registered, so a foreign copy after the admission is heard as an update: one heard before Ctrl+C goes out ends the capture unknown, one heard after makes two updates and the copy is not accepted. Missed with why when the clipboard changed first, the focus left or nothing changed in time; the copy time runs from the moment the keys went out to the moment the update was heard, and the send's log line is written after the wait so its disk write is never charged to the app. A stop after the send does not end the wait: the copy keys are out, so a copy that comes within the deadline is still read and put back under the conditional rule (`settle`), and the stop decides the outcome. Err with a line for the user when the key could not be sent or the clipboard stayed busy.
fn copy_and_look(owner: &Owner, target: &Target, before: u32, halt: &Halt) -> Result<Tried, String> {
    let bound = match ready(owner, target, before, halt) {
        Ok(bound) => bound,
        Err(Halted::Stopped(stop)) => return Ok(Tried::Stopped(stop)),
        Err(Halted::Missed(miss)) => return Ok(Tried::Missed(miss)),
    };
    let keys = copy_keys(&target.class, &foreground_app());
    send(&keys)?;
    let sent_at = Instant::now();
    owner.pump_until(sent_at + COPY_TIMEOUT, || owner.updates() > 0);
    let took = sent_at.elapsed();
    crate::log::note(&format!("selection: copy keys sent: lifted [], {} keys, to {}, clipboard {before}", keys.len(), place(&bound)));
    if owner.updates() == 0 {
        crate::log::note(&format!(
            "selection: no clipboard update in {} ms, now {}, clipboard {} (was {before})",
            COPY_TIMEOUT.as_millis(),
            place(&target_now(true)),
            sequence()
        ));
        return Ok(Tried::Missed(Miss::NoUpdate));
    }
    let looked = look_within(TEXT_BYTES, HTML_BYTES).ok_or("The clipboard is busy, so Cue could not read the selection.")?;
    owner.drain();
    let now = target_now(true);
    let signs = Signs {
        before,
        after: looked.sequence,
        updates: owner.updates(),
        still_there: now.window != 0 && bound.same_as(&now),
        owner_pid: looked.owner_pid,
        target_pid: target.pid,
        owner_in_tree: looked.owner_pid != 0 && looked.owner_pid != target.pid && descends_from(looked.owner_pid, target.pid),
    };
    Ok(Tried::Copied(Box::new((looked, signs, bound, took))))
}

/// The steps before the copy keys (`read_end::before_send`): wait until no modifier is physically down (a key pressed after the shortcut included; nothing is lifted by software), check the clipboard has not changed and the focus is still in the target's window (a UI Automation read), then stop or go, with the modifiers checked again right at the send. Input: the clipboard owner, the target, the admitted sequence and the stop. Return: the field the copy will be bound to, or why nothing may be sent.
fn ready(owner: &Owner, target: &Target, before: u32, halt: &Halt) -> Result<Target, Halted> {
    let look = &mut || {
        owner.drain();
        if owner.updates() > 0 || sequence() != before {
            return Err(Miss::ChangedBeforeSend);
        }
        bind(target, &target_now(true)).ok_or_else(|| {
            crate::log::note("selection: the focus left the window before Ctrl+C, nothing was sent");
            Miss::FocusLeft
        })
    };
    before_send(&|| halt.keys_up(), look, &|| halt.press.keys_clear(), &|| halt.now())
}

/// A place for a log line, with no user text: the window, its class, the focused field's runtime id and the control types of its key. The automation ids in the key are left out, since apps fill them with names and page text; a piece whose prefix is not a number is skipped. Input: the token. Return: the text.
pub(super) fn place(t: &Target) -> String {
    let types: Vec<i32> = t.key.split('/').filter_map(|s| s.split_once(':')?.0.parse().ok()).collect();
    format!("window {:#x} ({}) field {:?} types {types:?}", t.window, t.class, t.runtime_id)
}

/// The log line for a focus that left the target before the copy. Input: the token taken at the press and the focus now. Return: the line, with both places through `place`.
fn moved(target: &Target, now: &Target) -> String {
    format!("selection: the focus is no longer in the window the shortcut was pressed in (press {}, now {})", place(target), place(now))
}

/// The token delivery will check for a copy about to be made from `now`: the window the shortcut was pressed in (None when focus has left it or is unknown) with the field that has the keyboard at this moment, so the result goes back only to the field it was read from.
fn bind(window: &Target, now: &Target) -> Option<Target> {
    if now.window == 0 || !window.same_as(now) {
        return None;
    }
    Some(Target { runtime_id: now.runtime_id.clone(), key: now.key.clone(), ..window.clone() })
}

/// The token for a read of the field `field` in the foreground window, kept only when it is still the place `target` names: the same window and, when the token names a field, the same field. Input: the token taken at the press, the field the text was read from and the foreground window now. Return: the bound token, None when the read is not the target's.
fn bind_read(target: &Target, field: Field, window: Target) -> Option<Target> {
    bind(target, &Target { runtime_id: Some(field.runtime_id), key: field.key, ..window })
}

/// What the copy's result is, as facts: a failure, why no copy came, or the copy with whether every sign ties it to the target. Only the target's own copy is restored over, and only against that copy's own sequence number; a change that is not provably the target's leaves the clipboard as it is now. Input: the copy's result, whether the field said nothing is selected, the borrowed clipboard, its owner and the stop (asked last; a stop wins over a missing copy too). Return: the fact.
fn settle(found: Result<Tried, String>, said_empty: bool, borrow: Borrow, owner: &Owner, halt: &Halt) -> Seen {
    let (looked, signs, bound, took) = match found {
        Err(why) => return Seen::Failed(why),
        Ok(Tried::Stopped(stop)) => return Seen::Stopped(stop),
        Ok(Tried::Missed(miss)) => return missed_or_stopped(miss, said_empty, halt.now()),
        Ok(Tried::Copied(copy)) => *copy,
    };
    let accepted = accepted(&signs);
    if !accepted {
        crate::log::note(&format!("selection: the clipboard changed but not provably by the target, nothing used ({signs:?})"));
    }
    let restored = accepted
        && borrow
            .finish(Ours::Sequence(looked.sequence), owner, None)
            .inspect_err(|why| crate::log::note(&format!("selection: could not put the clipboard back: {why}")))
            .is_ok();
    let Looked { text, html, too_large, .. } = looked;
    Seen::Copied(Box::new(Answer { accepted, text, html, too_large, restored, bound, took, stopped: halt.now() }))
}

/// The selection as UI Automation knows it (without its formatting) when the clipboard cannot be borrowed (`why`), with the field it is bound to: None when the focus left the window of `target` or moved to another field during the read. Return: the fact.
fn uia_fallback(session: Option<&Session>, why: String, target: &Target) -> Seen {
    let uia =
        session.and_then(|s| selection_in(s, MAX_UIA_CHARS)).map(|(found, field)| (found.text, bind_read(target, field, foreground())));
    Seen::NotBorrowed { why, uia }
}

/// The selection of the field `target` names as UI Automation reads it, with each line's rectangle: None unless the element the text was read from is in the window the shortcut was pressed in, so the text, the rectangles and the source can never belong to different selections. Input: the token taken at the press (window level) and the longest text wanted. A menu mode the shortcut's Alt started (within a second of `released`, None when the keys are not up yet) is left first, unless the read's `stop` says it stopped. Return: the selection, or None.
pub fn uia_selection_for(target: &Target, (released, stop): (Option<Instant>, &dyn Fn() -> bool), limit: usize) -> Option<UiaSelection> {
    super::menu::leave_for(target, released, stop);
    let session = Session::open()?;
    let (found, field) = selection_in(&session, limit)?;
    bind_read(target, field, foreground()).map(|_| found)
}

/// Whether the focus is still at the place `target` names, asked right now. The focused element is read only when the token names a field (`names_field`), so the shared window-only capture stays cheap. An unknown foreground never passes. Input: the token and the snapshot provider (`target_now` here, a fake in the test; its argument is whether to read the focused element). Return: the answer.
fn on_target(target: &Target, now: &dyn Fn(bool) -> Target) -> bool {
    bind(target, &now(names_field(target))).is_some()
}

/// Whether a token names a field, so a check against it has to read the focused element too. Input: the token. Return: the answer.
fn names_field(target: &Target) -> bool {
    target.runtime_id.is_some()
}

#[cfg(test)]
mod tests {
    use super::{bind, bind_read, is_terminal, moved, names_field, on_target, place, trusts_empty};
    use crate::platform::win::context::Field;
    use crate::platform::Target;

    /// Terminals are told by window class or program (they copy with Ctrl+Shift+C); editors, browsers and chat apps are not terminals and copy with Ctrl+C.
    #[test]
    fn terminals_are_told_by_class_or_program() {
        assert!(is_terminal("CASCADIA_HOSTING_WINDOW_CLASS", "windowsterminal"));
        assert!(is_terminal("ConsoleWindowClass", "cmd"));
        assert!(is_terminal("Window Class", "alacritty"));
        assert!(is_terminal("mintty", "bash"));
        assert!(!is_terminal("Chrome_WidgetWin_1", "code"));
        assert!(!is_terminal("Chrome_WidgetWin_1", "chrome"));
        assert!(!is_terminal("Notepad", "notepad"));
    }

    /// A Cue webview and a browser surface (Chrome, Edge, Firefox) are copied after an empty answer; other windows (a terminal, a chat app, Notepad) keep theirs, and a caller that believes the answer (the dictionary) keeps it everywhere.
    #[test]
    fn only_a_browser_surface_is_copied_after_an_empty_answer() {
        let on = |class: &str| Target { class: class.into(), ..Target::default() };
        assert!(!trusts_empty(&on("Chrome_WidgetWin_1"), "chrome", false));
        assert!(!trusts_empty(&on("Chrome_WidgetWin_1"), "msedge", false));
        assert!(trusts_empty(&on("Chrome_WidgetWin_1"), "code", false));
        assert!(!trusts_empty(&on("MozillaWindowClass"), "firefox", false));
        assert!(!trusts_empty(&on("Tauri Window"), "cue", false));
        assert!(trusts_empty(&on("MozillaWindowClass"), "other", false));
        assert!(trusts_empty(&on("CASCADIA_HOSTING_WINDOW_CLASS"), "windowsterminal", false));
        assert!(trusts_empty(&on("Notepad"), "notepad", false));
        assert!(trusts_empty(&on("Chrome_WidgetWin_1"), "chrome", true));
        assert!(trusts_empty(&on("Tauri Window"), "cue", true));
    }

    /// The copy is bound to the field that has the keyboard when Ctrl+C goes out, in the same window; another window or an unknown foreground binds nothing.
    #[test]
    fn a_copy_is_bound_to_the_field_in_focus_at_the_send() {
        let window = Target { window: 7, pid: 1, thread: 2, ..Target::default() };
        let now = Target { runtime_id: Some(vec![3, 4]), key: "50004:b".into(), ..window.clone() };
        let bound = bind(&window, &now).unwrap();
        assert_eq!((bound.runtime_id, bound.key), (Some(vec![3, 4]), "50004:b".to_string()));
        assert!(bind(&window, &Target { window: 8, ..now.clone() }).is_none());
        assert!(bind(&window, &Target::default()).is_none());
    }

    /// A selection read from another field of the same window is not the target's: the field captured at the press is kept, not cleared, so focus moving between two controls while the window warms binds nothing.
    #[test]
    fn a_read_from_another_field_of_the_same_window_binds_nothing() {
        let window = Target { window: 7, pid: 1, thread: 2, ..Target::default() };
        let target = Target { runtime_id: Some(vec![3, 4]), key: "50004:a".into(), ..window.clone() };
        let same = Field { runtime_id: vec![3, 4], key: "50004:a".into() };
        let other = Field { runtime_id: vec![9, 9], key: "50004:b".into() };
        assert!(bind_read(&target, same, window.clone()).is_some());
        assert!(bind_read(&target, other, window).is_none());
    }

    /// A provider of fabricated focus snapshots: it answers like `target_now`, with the focused element only when asked for it.
    fn provider(focus: Target) -> impl Fn(bool) -> Target {
        move |with_element| if with_element { focus.clone() } else { Target { runtime_id: None, key: String::new(), ..focus.clone() } }
    }

    /// The preflight of `capture` reads the focused element for a token that names a field, so an unchanged field passes (also a password field: refusing it is the field check's job) and another field or an unreadable focus does not; a window-only token needs no element. Going back to `target_now(false)` fails the unchanged-field case.
    #[test]
    fn the_preflight_asks_for_the_field_a_token_names() {
        let window = Target { window: 7, pid: 1, thread: 2, ..Target::default() };
        let token = Target { runtime_id: Some(vec![3, 4]), key: "50004:a".into(), ..window.clone() };
        assert!(names_field(&token) && !names_field(&window));
        let unchanged = provider(token.clone());
        assert!(on_target(&token, &unchanged));
        let other = Target { runtime_id: Some(vec![9, 9]), key: "50004:b".into(), ..window.clone() };
        assert!(!on_target(&token, &provider(other)));
        assert!(!on_target(&token, &provider(window.clone())));
        assert!(!on_target(&token, &provider(Target::default())));
        assert!(on_target(&window, &provider(window.clone())));
    }

    /// A log line, a place or a focus change, names the window, its class, the field's runtime id and its control types, never the automation ids of the field or its parents, which apps fill with customer names or page text.
    #[test]
    fn a_place_logs_no_automation_ids() {
        let t = Target {
            window: 0x7e09ca,
            class: "Chrome_WidgetWin_1".into(),
            runtime_id: Some(vec![42, 7]),
            key: "50004:jane.doe@example.com/50033:Invoice 2291: Acme/Jane Doe:x/50030:".into(),
            ..Target::default()
        };
        let line = place(&t);
        assert_eq!(line, "window 0x7e09ca (Chrome_WidgetWin_1) field Some([42, 7]) types [50004, 50033, 50030]");
        assert!(!line.contains("jane") && !line.contains("Jane") && !line.contains("Invoice") && !line.contains("Acme"));
        let now = Target {
            window: 0x51a,
            class: "Notepad".into(),
            runtime_id: Some(vec![9]),
            key: "50033:Salary 2026.xlsx".into(),
            ..Target::default()
        };
        let line = moved(&t, &now);
        assert!(line.contains("types [50004, 50033, 50030]") && line.contains("window 0x51a (Notepad) field Some([9]) types [50033]"));
        assert!(
            !line.contains("jane")
                && !line.contains("Jane")
                && !line.contains("Invoice")
                && !line.contains("Acme")
                && !line.contains("Salary")
        );
    }
}
