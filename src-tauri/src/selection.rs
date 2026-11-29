//! File: selection.rs
//! Purpose: The selection shortcut: copy the selected text and open the Transform Text strip beside it (`strip`), a few chips and a command list of every action that changes it; what the user pastes goes back into the field.
//! Contents: on_press — shortcut pressed: take the window-level target at once (`platform::press_target`), run the flow on its own thread (one at a time; a press while the strip is up closes it, a press while a flow runs cancels it), logging the press and why one is ignored; gate — what a press does; cancel / stop_flow / stopped — Escape or a second press drops a flow still running, with its reason, and wakes its waits; run — build the strip window, copy the selection, build the rows, open the strip (cancellation is checked before the copy, after it and right before the strip opens); same_selection — whether two readings are one selection; anchor — where the selection is on the screen; notice — log and show a pill line; selected_text_for — the copied selection or why there is none.
//! Escape and a second press bump `CURRENT` (`WHY` says which), so a cancelled flow opens nothing; `BUSY` stays held until the cancelled flow has cleaned up.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};

use tauri::AppHandle;

use crate::actions::Source;
use crate::input::{Press, Stop};
use crate::platform::{self, overlay, Capture, Rect, Target};
use crate::prefs::Prefs;
use crate::rules::{self, model::Trigger};
use crate::{palette, status, strip, text};

/// Longest selection an action will work on: a runaway select-all in a huge document must not stall the flow or fill memory.
const MAX_SELECTION_CHARS: usize = 200_000;

/// Counts flows and cancellations: a flow whose id is no longer current was cancelled.
static CURRENT: AtomicU64 = AtomicU64::new(0);
/// A flow is running, until it has cleaned up. A second press meanwhile cancels it and starts nothing: two flows would both send Ctrl+C and fight over the clipboard.
static BUSY: AtomicBool = AtomicBool::new(false);
/// Why the last cancel happened: `REPRESS` for a second press, anything else Escape.
static WHY: AtomicU8 = AtomicU8::new(0);
const REPRESS: u8 = 2;

/// A selection is being read or its strip is being built.
pub fn is_busy() -> bool {
    BUSY.load(Ordering::Acquire)
}

/// The selection shortcut was pressed. A card that is up gives way, and a strip that is up closes (a second press is a way out). Dictation owns the overlay and the keyboard while it records, so copying then would put Ctrl+C into the middle of it; an open preview has the focus, so copying would read from it, not from the user's app.
/// The window-level target is taken here, on the input effects thread at the press, so a later change of the foreground does not change it. The flow runs on its own thread, because copying waits for the app and for the shortcut's keys to be released, which must not hold up the hotkey thread. A flow that panics closes its strip at once, so the next press is not spent closing it.
/// Every press logs `selection: press`, and every press that starts no flow logs one `selection: press ignored: <reason>` line, so a missed press says where it stopped. Input: the app and the press (its release is what the read waits for).
pub fn on_press(app: &AppHandle, press: Press) {
    let target = platform::press_target();
    crate::dictionary::cancel();
    crate::log::note("selection: press");
    match gate(strip::is_open(app), BUSY.load(Ordering::Acquire), crate::busy::busy_with(app)) {
        Gate::Close => {
            ignored("the strip was open, closed it");
            return strip::close(app);
        }
        Gate::Cancel => {
            ignored("a selection flow was running, cancelled it");
            return stop_flow(REPRESS);
        }
        Gate::Ignore(by) => return ignored(&format!("busy with {by}")),
        Gate::Run => {}
    }
    if BUSY.swap(true, Ordering::AcqRel) {
        return ignored("a selection flow started meanwhile");
    }
    let id = CURRENT.fetch_add(1, Ordering::AcqRel) + 1;
    text::Cancel::ring();
    let handle = app.clone();
    let started = crate::guard::spawn_or_report(app, "selection", 512 * 1024, "The selection flow", move || {
        let _release = crate::guard::Release(&BUSY);
        if let Err(panic) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&handle, id, target, press))) {
            strip::dismiss(&handle);
            std::panic::resume_unwind(panic);
        }
    });
    if !started {
        BUSY.store(false, Ordering::Release);
        ignored("the selection thread could not start");
    }
}

/// What a press does, from the state at the press.
#[derive(Debug, PartialEq, Eq)]
enum Gate {
    /// Close the open strip (a second press is a way out).
    Close,
    /// Cancel the running flow (a second press while it waits for the release, the clipboard or the copy).
    Cancel,
    /// Do nothing: the named feature already uses the screen or keyboard.
    Ignore(&'static str),
    /// Start a flow.
    Run,
}

/// Decides a press. Input: whether the strip is open, whether a selection flow runs, and the feature that is busy (`busy::busy_with`). Return: the decision; an open strip closes only when no flow is still building it, and a running flow is cancelled whatever else is busy.
fn gate(strip_open: bool, running: bool, busy_with: Option<&'static str>) -> Gate {
    match busy_with {
        _ if strip_open && !running => Gate::Close,
        _ if running => Gate::Cancel,
        Some(by) => Gate::Ignore(by),
        None => Gate::Run,
    }
}

/// Logs why a press started no flow. Input: the reason (no user text).
fn ignored(why: &str) {
    crate::log::note(&format!("selection: press ignored: {why}"));
}

/// Escape: drops a flow that is still running.
pub fn cancel() {
    stop_flow(0);
}

/// Drops the running flow for reason `why` (`REPRESS`, else Escape) and wakes every wait it may be in (the release, the modifier check, the clipboard gate and update). Input: the reason code.
fn stop_flow(why: u8) {
    WHY.store(why, Ordering::Release);
    CURRENT.fetch_add(1, Ordering::AcqRel);
    text::Cancel::ring();
    crate::input::wake_waiters();
}

/// Why flow `id` was dropped, None while it is current. Atomics only (asked under the board's and the gate's locks). Input: the flow's number. Return: the reason.
fn stopped(id: u64) -> Option<Stop> {
    (CURRENT.load(Ordering::Acquire) != id).then(|| if WHY.load(Ordering::Acquire) == REPRESS { Stop::Repress } else { Stop::Escape })
}

/// Logs the line and shows it on the pill.
fn notice(text: &str) {
    crate::log::note(&format!("selection: {text}"));
    let prefs = Prefs::load();
    overlay::notice(text, prefs.overlay_top, prefs.theme());
}

/// One flow. The strip window is built first thing, hidden and unfocusable (it must never take the focus, or Ctrl+C would go to it instead of the user's app), so its page loads while the selection is copied; focus is handed back to the app as a second guard. A saved action that uses the text model loads it meanwhile.
/// The target is the window-level token of the press; whether a menu bar had the focus is read now (`menu_open_at_press`: a sample begun after the release counts as open, so a user's menu is never left). Input: the app, the flow's number, the press target and the press.
fn run(app: &AppHandle, id: u64, target: Target, press: Press) {
    let pressed = press.at;
    let token = Target { menu_open: platform::menu_open_at_press(&press), ..target };
    if !strip::warm(app) {
        return crate::log::note("selection: stopped: the strip window could not be built");
    }
    if platform::foreground_window() != token.window {
        platform::focus_window(token.window);
    }
    if let Some(task) = rules::model_task_for(Trigger::Selection) {
        text::prepare(task, text::Cancel::new(move || CURRENT.load(Ordering::Acquire) != id));
    }
    let cancelled = || CURRENT.load(Ordering::Acquire) != id;
    let program = token.exe.clone();
    let Some((text, html, token)) = selected_text_for(app, token, (&press, &program), &|| stopped(id)).filter(|_| !cancelled()) else {
        return strip::dismiss(app);
    };
    let items = palette::build(&text, &program, html.as_deref(), Source::Selection);
    if items.is_empty() {
        strip::dismiss(app);
        return notice("No action changes this text");
    }
    let Some(place) = anchor(&text) else {
        strip::dismiss(app);
        return notice("Could not find the selection on the screen");
    };
    if cancelled() {
        return strip::dismiss(app);
    }
    strip::open(app, items, (text, program), token, place, pressed);
}

/// Whether two readings of one selection are the same text: the first 32 characters with all whitespace removed, so a copy and a UI Automation read that differ in line breaks or length still match. Input: the two texts. Return: the answer.
pub(crate) fn same_selection(a: &str, b: &str) -> bool {
    let start = |t: &str| t.split_whitespace().flat_map(str::chars).take(32).collect::<String>();
    start(a) == start(b)
}

/// Where the selection is, with the work area and scale of the one monitor it is on: the rectangle UI Automation gives for the selection when it reads the same text, else the caret, else the pointer. Input: the copied text. Return: None when nothing can be placed.
fn anchor(text: &str) -> Option<(Rect, Rect, f32)> {
    let rect = platform::uia_selection(64).filter(|found| same_selection(&found.text, text)).and_then(|found| found.rect);
    platform::selection_anchor(rect)
}

/// The selected text and its HTML (when the program offered any) for the window named by `token` (taken at the press), read once the shortcut's keys are up, or None after saying why there is none; keys held past the limit say "Let go of the shortcut to use it". The third value is the token of the field the text was copied from, which delivery checks. The read's `text: read` line is logged with the time since the press and the program. Input: the app, the token, the press with the program, and the cancel (atomics only).
fn selected_text_for(
    app: &AppHandle,
    token: Target,
    (press, program): (&Press, &str),
    cancel: &dyn Fn() -> Option<Stop>,
) -> Option<(String, Option<String>, Target)> {
    let class = token.class.clone();
    let (captured, trace) = platform::capture(token, false, press, cancel);
    crate::text_log::note_read(trace, press.at.elapsed(), program, &class);
    if let Some(line) = trace.outcome.notice() {
        notice(line);
        return None;
    }
    match captured {
        Capture::Text(copied) if copied.text.chars().count() > MAX_SELECTION_CHARS => notice("Selection is too long"),
        Capture::Text(copied) => match crate::sanitize::clean_selection(&copied.text) {
            clean if clean.is_empty() => notice("Nothing selected, or Cue cannot see it"),
            clean => {
                if !copied.restored {
                    status::report(app, "Cue could not put your previous clipboard back after reading the selection.");
                }
                return Some((clean, copied.html, copied.target));
            }
        },
        Capture::Empty => notice("Nothing selected, or Cue cannot see it"),
        Capture::Unknown => notice("Cue could not tell what was selected, so it used nothing"),
        Capture::Cancelled => crate::log::note("selection: cancelled before the copy was used"),
        Capture::Refused(why) => status::report(app, &why),
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{gate, Gate};

    /// An open strip with no flow building it closes; a busy feature names itself (a selection press while dictation records is ignored, as before); an idle app runs; a second press while a flow runs (waiting for the release, the clipboard or the copy, or building a strip) cancels it, whatever else is busy.
    #[test]
    fn a_press_is_gated_with_a_reason() {
        assert_eq!(gate(true, false, Some("strip")), Gate::Close);
        assert_eq!(gate(false, false, Some("dictation")), Gate::Ignore("dictation"));
        assert_eq!(gate(false, false, Some("lookup")), Gate::Ignore("lookup"));
        assert_eq!(gate(true, true, Some("strip")), Gate::Cancel);
        assert_eq!(gate(false, true, Some("selection")), Gate::Cancel);
        assert_eq!(gate(false, true, Some("dictation")), Gate::Cancel);
        assert_eq!(gate(false, false, None), Gate::Run);
    }

    /// A flow is dropped with the reason of the last cancel: a second press is `Repress`, Escape is `Escape`; the current flow is not dropped.
    #[test]
    fn a_dropped_flow_names_why() {
        let id = super::CURRENT.load(std::sync::atomic::Ordering::Acquire);
        assert_eq!(super::stopped(id), None);
        super::stop_flow(super::REPRESS);
        assert_eq!(super::stopped(id), Some(crate::input::Stop::Repress));
        super::cancel();
        assert_eq!(super::stopped(id), Some(crate::input::Stop::Escape));
    }
}
