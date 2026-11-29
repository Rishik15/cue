//! File: dictionary/lookup.rs
//! Purpose: What the dictionary shortcut finds at the press: the selected text and the line rectangles it occupies on the screen, or the knowledge that nothing is selected (the search window opens then).
//! Contents: Selected — a selection and its lines; Picked — a selection, nothing selected, or a flow that ended; pick — read it, bound to the window the shortcut was pressed in; notice — a short message pill; place_after_copy — the lines of a copied selection once an app's accessibility tree is ready; kind — a capture's outcome named for the log.

use std::time::{Duration, Instant};

use tauri::AppHandle;

use crate::input::{Press, Stop};
use crate::platform::{self, overlay, Capture, ReadOutcome, ReadTrace, Rect, Target};
use crate::prefs::Prefs;
use crate::status;

/// UI Automation is asked for no more than this. The copy fallback returns whatever is selected, so `pack::normalize` is what refuses a longer selection.
const MAX_SELECTION: usize = 64;

/// A selection as the dictionary sees it.
pub(super) struct Selected {
    pub text: String,
    /// One rectangle per visible line, in physical pixels; empty when the app gave none.
    pub lines: Vec<Rect>,
}

impl AsRef<str> for Selected {
    /// The selected text, for `decide`.
    fn as_ref(&self) -> &str {
        &self.text
    }
}

/// What reading the press found.
pub(super) enum Picked {
    Word(Selected),
    /// Nothing is selected, or the app cannot say: the search window opens.
    Nothing,
    /// The flow ended: it was cancelled, or the reason was already shown (a password field, an administrator app).
    Stop,
}

/// Shows a short message on the pill. Input: the sentence; it never carries the user's word into the log.
pub(super) fn notice(text: &str) {
    crate::log::note("dictionary: notice shown");
    let prefs = Prefs::load();
    overlay::notice(text, prefs.overlay_top, prefs.theme());
}

/// The first UI Automation call makes a browser build its accessibility tree, and the tree is not always ready when the copy has finished: ask again for the lines only, a few times, so the first lookup in a browser sits at the word like the later ones (otherwise it falls back to the caret or pointer, a little off). Both texts are compared by the same rule, so lines of another selection are never taken. Input: the copied text, the target, and when the shortcut's keys were released with the read's stop question. Return: the lines, empty when none came.
fn place_after_copy(text: &str, target: &Target, read: (Option<Instant>, &dyn Fn() -> bool)) -> Vec<Rect> {
    const TRIES: u32 = 5;
    for attempt in 0..TRIES {
        let found =
            platform::uia_selection_for(target, read, MAX_SELECTION).filter(|found| crate::selection::same_selection(&found.text, text));
        if let Some(found) = found.filter(|f| !f.lines.is_empty()) {
            return found.lines;
        }
        if attempt + 1 < TRIES {
            std::thread::sleep(Duration::from_millis(40));
        }
    }
    Vec::new()
}

/// The name of a capture's outcome for the log, never its text. Input: the capture. Return: the name.
fn kind(captured: &Capture) -> &'static str {
    match captured {
        Capture::Text(_) => "Text",
        Capture::Empty => "Empty",
        Capture::Unknown => "Unknown",
        Capture::Cancelled => "Cancelled",
        Capture::Refused(_) => "Refused",
    }
}

/// Reads the selection of the window the shortcut was pressed in: UI Automation first (text and lines at once, without touching the clipboard, and with no wait for the keys), only an app that does not expose its text is copied from, once the shortcut's keys are up. Input: the app, the window-level token taken at the press, the press and the cancel (atomics only). Return: what was found; a refusal (password field, administrator app) is reported to the user and ends the flow, keys held past the limit say "Let go of the shortcut to use it". Either read logs its `text: read` line (a UI Automation answer is `text` with no copy time and, before the release, no held time).
pub(super) fn pick(app: &AppHandle, target: &Target, press: &Press, cancel: &dyn Fn() -> Option<Stop>) -> Picked {
    let exe = &target.exe;
    let stop = || press.stopped(cancel).is_some();
    if let Some(found) = platform::uia_selection_for(target, (press.release_time(), &stop), MAX_SELECTION) {
        let blank = crate::sanitize::clean_selection(&found.text).is_empty();
        crate::log::note(&format!("dictionary: picked UI Automation selection, blank {blank}"));
        let held = press.release_time().map(|at| at.saturating_duration_since(press.at));
        crate::text_log::note_read(ReadTrace { held, ..ReadTrace::ended(ReadOutcome::Text) }, press.at.elapsed(), exe, &target.class);
        return Picked::Word(Selected { text: found.text, lines: found.lines });
    }
    let (captured, trace) = platform::capture(target.clone(), true, press, cancel);
    crate::text_log::note_read(trace, press.at.elapsed(), exe, &target.class);
    if let Some(line) = trace.outcome.notice() {
        notice(line);
        return Picked::Stop;
    }
    let released = trace.held.map(|held| press.at + held);
    crate::log::note(&format!("dictionary: picked no UI Automation selection, copy {}", kind(&captured)));
    match captured {
        Capture::Text(copied) => {
            let (warning, text) = super::copied::read(&copied);
            if let Some(line) = warning {
                status::report(app, line);
            }
            if text.is_empty() {
                crate::log::note("dictionary: the copy cleaned to nothing");
                return Picked::Nothing;
            }
            Picked::Word(Selected { lines: place_after_copy(&text, target, (released, &stop)), text })
        }
        Capture::Empty | Capture::Unknown => Picked::Nothing,
        Capture::Cancelled => Picked::Stop,
        Capture::Refused(why) => {
            status::report(app, &why);
            Picked::Stop
        }
    }
}
