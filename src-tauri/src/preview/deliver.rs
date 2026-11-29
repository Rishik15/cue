//! File: preview/deliver.rs
//! Purpose: Gets a finished preview or strip result to where it goes, through the real outlet: pasted into the app it came from, or copied to the clipboard (a grab has no app to paste into, and any failure falls back to the clipboard so nothing is lost).
//! Contents: GONE / GONE_WAIT — the Destroyed signal a preview paste waits on and how long; window_gone — the preview window was destroyed; wait_gone — wait for the window to be gone; App — the real outlet (`route::Outlet`); Win — the real hand of a strip replace (`replace::Hand`); replace_selection — a strip Paste's replace, what it says and the recovery slot; deliver — deliver along a route (`route::send`), on its own thread for a preview paste; come_back / insert — the preview's way back to the app, and the insert; copy / copy_with_notice / copy_dictated — put text on the clipboard, with a note or the "Copied" pill (a dictated text whose copy fails is kept in the recovery slot); notice — show the pill with a message.

use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};

use crate::dictation::recovery;
use crate::input::Stop;
use crate::lock::{lock, wait_timeout_while};
use crate::platform::{self, InsertOptions, Read, Receipt, Target, Trigger};
use crate::prefs::Prefs;
use crate::status;
use crate::text_log::{delivered, End, Reason};

use super::replace::{self, Hand};
use super::route::{send, Handed, Outlet, Route};

/// When the preview window was last destroyed, under the lock `GONE_WAKE` waits with, so a paste wakes the moment its window is gone.
static GONE: Mutex<Option<Instant>> = Mutex::new(None);
/// Woken by `window_gone`.
static GONE_WAKE: Condvar = Condvar::new();
/// How long a preview paste waits for its window to be gone before it copies instead.
const GONE_WAIT: Duration = Duration::from_secs(2);

/// The real outlet: the app, the field token, the result and whether it is dictated (`keep`).
#[derive(Clone)]
pub(super) struct App {
    pub app: AppHandle,
    pub target: Target,
    pub result: String,
    pub keep: bool,
}

impl Outlet for App {
    /// Copies through `fallback`. Input: the note.
    fn copy(&self, note: &'static str) {
        fallback(&self.app, &self.result, note, self.keep);
    }

    /// Copies through `copy_with_notice`.
    fn copy_notice(&self) {
        copy_with_notice(&self.app, &self.result);
    }

    /// Waits for the preview window, then focuses the app (`come_back`). Return: Err with the sentence.
    fn come_back(&self) -> Result<(), &'static str> {
        come_back(&self.app, self.target.window)
    }

    /// Inserts through `insert`. Return: how it ended.
    fn insert(&self) -> (End, Reason) {
        insert(&self.app, self.target.clone(), &self.result, self.keep)
    }

    /// Replaces the selection through `replace_selection`. Return: how it ended.
    fn replace(&self, raw: &str, back: bool) -> (End, Reason) {
        replace_selection(self, raw, back)
    }
}

/// The real hand of a strip replace: the press-time window-level target.
struct Win<'a> {
    target: &'a Target,
}

impl Hand for Win<'_> {
    /// Asks `platform::target_blocks_input`.
    fn elevated(&mut self) -> bool {
        platform::target_blocks_input()
    }

    /// Reads with `Trigger::AlreadyReleased` and no cancel (the strip is hidden, so Escape is the app's: the read deadline bounds it), lets its grace run out before going on (a late copy is put back before anything is pasted or copied), then takes the focused control in front (`press_target`).
    fn reread(&mut self) -> (Read, isize) {
        let never = || None::<Stop>;
        let (read, grace) = platform::read(self.target, Trigger::AlreadyReleased, &never);
        drop(grace);
        (read, platform::press_target().focus)
    }

    /// Pastes through `platform::paste_over` into the press-time window (window level only: no field token, never typed); a refusal's rescue copy measures from the read's baseline.
    fn paste(&mut self, text: &str, restore: bool) -> Receipt {
        let options = InsertOptions {
            restore_clipboard: restore,
            target: self.target.window,
            token: Some(self.target.clone()),
            ..Default::default()
        };
        platform::paste_over(text, options)
    }

    /// Copies through `platform::copy_over_read`.
    fn copy(&mut self, text: &str) -> Result<bool, String> {
        platform::copy_over_read(text)
    }
}

/// A strip Paste: replaces the selection (`replace::replace_safely`, a panic falling back through the guarded copy), shows what it says, keeps a result that is on no clipboard in the recovery slot (`recovery::hold_note`), and logs "preview: pasted" for a sent paste (the harnesses wait for it). Input: the outlet, the press-time raw text and whether the app came back. Return: how it ended, for the replace line.
fn replace_selection(out: &App, raw: &str, back: bool) -> (End, Reason) {
    let restore = Prefs::load().restore_clipboard;
    let done = replace::replace_safely(&mut Win { target: &out.target }, back, restore, &out.target, raw, &out.result);
    if done.end == End::Sent {
        crate::log::note("preview: pasted");
    }
    let kept = if done.keep { recovery::hold_note(&out.result) } else { "" };
    if let Some(say) = done.say {
        status::report(&out.app, &format!("{say}{kept}"));
    }
    (done.end, done.reason)
}

/// Delivers a result: a preview paste waits on other programs, so it runs on its own thread and the command does not hold up the window's event loop (a thread that cannot start copies instead); a strip Paste already runs on its own thread, and copies need no wait, so both go at once. Focus is checked again at the moment of delivery; a delivery that went through is logged ("preview: pasted") for the harnesses. Input: the outlet, the route and the strip Paste.
pub(super) fn deliver(out: App, route: Route, strip: Option<Handed>) {
    if route != Route::Paste || strip.is_some() {
        return send(&out, route, strip);
    }
    let spare = out.clone();
    if let Err(e) = crate::guard::spawn("preview-apply", 512 * 1024, move || send(&out, Route::Paste, None)) {
        fallback(&spare.app, &spare.result, &format!("Could not apply the result ({e}), so it was copied to the clipboard."), spare.keep);
    }
}

/// The preview window was destroyed (its Destroyed event): wakes a paste waiting for it.
pub fn window_gone() {
    *lock(&GONE) = Some(Instant::now());
    GONE_WAKE.notify_all();
}

/// Waits until `open` says no window is left, woken by `window_gone`. Input: the check (called once per wake, under the lock, so a Destroyed event cannot slip between it and the wait) and the time limit. Return: None when the last check, made at the limit, still found a window (a window gone by then pastes), else how long ago the window waited for was destroyed (zero when none was waited for).
pub(super) fn wait_gone(open: impl Fn() -> bool, limit: Duration) -> Option<Duration> {
    let start = Instant::now();
    let mut still_open = true;
    let gone = wait_timeout_while(&GONE_WAKE, lock(&GONE), limit, |_| {
        still_open = open();
        still_open
    });
    (!still_open).then(|| gone.filter(|t| *t >= start).map_or(Duration::ZERO, |t| t.elapsed()))
}

/// Brings `window` back for a preview paste: waits for the preview's Destroyed event (`dismiss` only asks for the window to be destroyed, and returning focus while it still exists lets its closing take the focus back), then focuses `window`. Input: the app and the app window. Return: Err with the sentence the copy fallback shows.
fn come_back(app: &AppHandle, window: isize) -> Result<(), &'static str> {
    let Some(since) = wait_gone(|| app.get_webview_window(super::WINDOW).is_some(), GONE_WAIT) else {
        return Err("The window did not close in time, so the result was copied to the clipboard.");
    };
    crate::log::note(&format!("preview: paste starts {} ms after the window was destroyed", since.as_millis()));
    if !platform::focus_window(window) {
        return Err("Cue could not return to the app, so the result was copied to the clipboard.");
    }
    Ok(())
}

/// Inserts `result` into `target`, which is in front, and reports a failure (a dictated text, `keep`, through the recovery slot; a panic copies the text). Input: the app, the field token, the text and `keep`. Return: how it ended, for the replace line.
fn insert(app: &AppHandle, target: Target, result: &str, keep: bool) -> (End, Reason) {
    let prefs = Prefs::load();
    let options = InsertOptions {
        always_paste: prefs.always_paste,
        restore_clipboard: prefs.restore_clipboard,
        target: target.window,
        token: Some(target),
        ..Default::default()
    };
    let inserted = crate::guard::contain(|| platform::insert(result, &options));
    let end = delivered(inserted.as_ref());
    match inserted {
        Some(Ok(())) => crate::log::note("preview: pasted"),
        Some(Err(e)) if keep => recovery::report_failure(app, result, &e),
        Some(Err(e)) => status::report_as(app, &e.to_string(), e.pill()),
        None => fallback(app, result, "Typing the result hit a problem, so it was copied to the clipboard.", keep),
    }
    end
}

/// Copies `text` and shows `note`; a dictated text (`keep`) that cannot be copied is kept in the recovery slot.
fn fallback(app: &AppHandle, text: &str, note: &str, keep: bool) {
    if keep {
        copy_dictated(app, text, note);
    } else {
        copy(app, text, note);
    }
}

/// A grab's result goes to the clipboard, and the pill says so.
pub(super) fn copy_with_notice(app: &AppHandle, text: &str) {
    match platform::copy_text(text) {
        Ok(()) => {
            let prefs = Prefs::load();
            platform::overlay::notice("Copied", prefs.overlay_top, prefs.theme());
        }
        Err(e) => status::report(app, &format!("Could not copy the text: {e}")),
    }
}

/// Copies the text to the clipboard and shows `note` (when there is one), or reports why it could not be copied.
pub(super) fn copy(app: &AppHandle, text: &str, note: &str) {
    match platform::copy_text(text) {
        Ok(()) if !note.is_empty() => status::report(app, note),
        Ok(()) => {}
        Err(e) => status::report(app, &format!("Could not copy the result: {e}")),
    }
}

/// The native pill with a short message.
pub(super) fn notice(text: &str) {
    let prefs = Prefs::load();
    platform::overlay::notice(text, prefs.overlay_top, prefs.theme());
}

/// Copies a dictated text to the clipboard and shows `note`. Dictated text exists nowhere else, so a copy that fails keeps it in the dictation recovery slot and says so.
pub(super) fn copy_dictated(app: &AppHandle, text: &str, note: &str) {
    match platform::copy_text(text) {
        Ok(()) => {
            recovery::copied(text);
            status::report(app, note);
        }
        Err(e) => {
            let earlier = recovery::hold_note(text);
            status::report(app, &format!("Could not copy the dictated text: {e}. Cue is keeping it for this session.{earlier}"));
        }
    }
}
