//! File: strip/mod.rs
//! Purpose: The selection shortcut's Transform Text strip: a webview window at the mouse pointer with a few chips, a command list and a result card. Rust owns the copied text, its rows, running a row, delivery and where the window goes; the page owns drawing, keys, filtering and motion. Rust sends the page ONE event (`strip-open`: rows, text, chips and theme) once the page is ready and the text is copied, whichever comes last; the page answers with one command per user action (`commands`), and Rust places the window round each card the page measures (`strip_place`, `bounds`).
//! Contents: LAST; OPEN_EVENT; CLOSE_EVENT; Open — the event; warm — build the window at the press; open — hand over the copied text; is_open; close — close after the page's close animation; dismiss — close at once; dismiss_if — close at once, the very window a watchdog guarded, when it is still the current one; finish — what every close does; HAND_BACK_WAIT; Retired — what a Paste keeps until its delivery ends, and that end; Parcel; paste / hand_over — Paste: on its own thread hand the app back, hide the strip without activating anything, deliver; hand_back — give the app the foreground when that very strip is in front, and confirm it took; hand_back_and_destroy — a close: hand back without waiting, then destroy the strip; on_focus — close when the user clicks away; forget — drop the session when the window is gone; send — send the event and log the timing.
//! shortcut: one strip at a time, kept in a process-wide state like the preview window's; enough while the selection shortcut is the only opener.

mod bounds;
mod choose;
#[cfg(test)]
mod choose_tests;
pub mod commands;
mod state;
#[cfg(test)]
mod tests;
mod window;

use crate::lock::lock;
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::palette::{self, Group, Item};
use crate::platform::{self, Rect, Target};
use crate::preview::{self, Handed};
use crate::settings;
use crate::text_log::Replace;
use crate::window_guard::{self, Focus};
use choose::Candidate;
use state::{Session, State};

/// The settings key holding the id of the last action pasted from the strip; it earns that action a chip next time.
pub const LAST: &str = "strip_last_action";
/// The one event Rust sends the page.
const OPEN_EVENT: &str = "strip-open";
/// The event that asks the page to play its close animation and then call `strip_close`.
const CLOSE_EVENT: &str = "strip-close";

static STATE: Mutex<State> = Mutex::new(State::CLOSED);
/// How long a Paste waits for its app to take the foreground it handed back, woken by the foreground-change event.
const HAND_BACK_WAIT: Duration = Duration::from_millis(150);
/// Which window has held the keyboard: clicking away closes it only after that and only when it is no longer in front.
static FOCUS: Focus = Focus::new();

/// What the page is sent: everything it needs to paint without asking.
#[derive(Serialize, Clone)]
struct Open<'a> {
    session: u64,
    text: &'a str,
    rows: Vec<state::Row<'a>>,
    chips: &'a [usize],
    theme: settings::Map,
}

/// Locks the state, surviving a panic elsewhere. Return: the guard.
fn state() -> std::sync::MutexGuard<'static, State> {
    lock(&STATE)
}

/// Builds the strip window hidden at the press, so its page loads while the selection is copied. Input: the app. Return: whether the window exists.
pub fn warm(app: &AppHandle) -> bool {
    if !window::exists(app) {
        *state() = State::CLOSED;
    }
    window::warm(app)
}

/// Whether the strip window exists. Input: the app. Return: the answer.
pub fn is_open(app: &AppHandle) -> bool {
    window::exists(app)
}

/// The copied selection is ready: picks the chips, stores the session and sends it to the page once the page is ready. A window closed meanwhile (the watchdog, a click away) gets nothing and keeps no text. Input: the app, the rows (never empty), the cleaned text, the raw text as copied and its program, the field token, the pointer's box (None when unknown: the card is centred) and its monitor's work area and scale (`placement::at_pointer`), and when the shortcut was pressed.
pub fn open(
    app: &AppHandle,
    items: Vec<Item>,
    (text, raw, program): (String, String, String),
    target: Target,
    (pointer, work, scale): (Option<Rect>, Rect, f32),
    pressed: Instant,
) {
    if !window::exists(app) {
        state().session = None;
        return;
    }
    let last = settings::get_str(LAST);
    let candidates: Vec<Candidate> = items.iter().map(|i| Candidate { id: &i.id, saved: i.group == Group::Rule }).collect();
    let chips = choose::chips(&candidates, last.as_deref(), &text);
    let epoch = palette::open();
    let session = Session {
        id: epoch,
        epoch,
        items,
        chips,
        text,
        raw,
        program,
        target,
        work,
        scale,
        pointer,
        frame: None,
        results: Vec::new(),
        pressed,
        shown: false,
    };
    crate::log::note(&format!("strip: rows built at {} ms", pressed.elapsed().as_millis()));
    let mut s = state();
    if s.store(session) {
        send(app, &mut s);
    }
}

/// Sends the open event the caller claimed; a failed send leaves it to be claimed again. Input: the app and the locked state.
fn send(app: &AppHandle, s: &mut State) {
    let Some(session) = s.session.as_ref() else { return };
    let open = Open {
        session: session.id,
        text: &session.text,
        rows: state::rows(&session.items, &session.text),
        chips: &session.chips,
        theme: settings::get_theme(),
    };
    if !window_guard::send_open(app, "strip", window::LABEL, OPEN_EVENT, open, session.pressed.elapsed().as_millis()) {
        s.unsent();
    }
}

/// Closes the strip the way the user sees it close: nothing is pasted, any model run stops and every later command finds no session, then the page fades the card out and calls `strip_close`. A page that does not answer within `CLOSE_DEADLINE` is closed anyway; a window never shown, or one already closing, closes at once. Input: the app.
pub fn close(app: &AppHandle) {
    let shown = state().session.take().is_some_and(|s| s.shown);
    palette::cancel();
    if !shown || app.emit_to(window::LABEL, CLOSE_EVENT, ()).is_err() {
        return dismiss(app);
    }
    window::rearm(app, window::CLOSE_DEADLINE);
}

/// Closes the strip at once without pasting: stops any model run, forgets the text, ends the watchdog and destroys the window. Input: the app.
pub fn dismiss(app: &AppHandle) {
    state().session = None;
    finish(app);
}

/// The watchdog of window `owner` expired: closes at once like `dismiss`, but only while `owner` is still the window now built. The check, the model-run cancel, the watchdog's end and the grab of the window all happen under one state lock, and the destroy is of that grabbed window, so a thread that pauses after the check can never close a replacement. Input: the app and the window's number.
fn dismiss_if(app: &AppHandle, owner: u64) {
    let (window, back) = {
        let mut s = state();
        if !s.retire(owner) {
            return;
        }
        palette::cancel();
        window::WATCH.disarm_if(owner);
        (window::get(app), s.back.clone())
    };
    if let Some(window) = window {
        hand_back_and_destroy(window, &back);
    }
}

/// What every close does once the session is gone: stops any model run, ends the watchdog, hands the app back the foreground and destroys the window. Input: the app.
fn finish(app: &AppHandle) {
    palette::cancel();
    window::WATCH.disarm();
    let back = state().back.clone();
    if let Some(window) = window::get(app) {
        hand_back_and_destroy(window, &back);
    }
}

/// What a Paste retired and keeps until its delivery ends: the session (the press-time text and target, the session and window ids), the chosen row and the window's number.
struct Retired {
    session: Session,
    row: String,
    owner: u64,
}

impl Retired {
    /// Delivery ended: remembers the row as the last action used (after the app is back, so the write never delays it), logs the end, destroys the strip window (that very window, never a newer strip) and drops the session. Input: the hidden strip window.
    fn end(self, window: Option<tauri::WebviewWindow>) {
        settings::remember(LAST, self.row.into());
        crate::log::note(&format!("strip: delivery of session {} (window {}) ended", self.session.id, self.owner));
        if let Some(window) = window {
            let _ = window.destroy();
        }
    }
}

/// A Paste on its way to its thread: what it retired, the strip window and the result.
type Parcel = (Retired, Option<tauri::WebviewWindow>, String);

/// Paste of a session already retired with its window's number (`State::paste`), timed from the command (`asked`): stops any model run and the watchdog, then on its own thread (the foreground confirmation pumps that thread's messages, which the window event loop must not do) hands the app back the foreground and confirms it, hides the strip without activating any window and delivers (`hand_over`). No wait for the window's Destroyed event and no focus retry; the retired session and the window are kept until delivery ends (`Retired::end`). When the thread cannot start, the Paste is delivered here without a hand-back, which copies it with the not-back sentence. Input: the app, the Paste and when the command came.
fn paste(app: &AppHandle, parcel: Parcel, asked: Instant) {
    palette::cancel();
    window::WATCH.disarm_if(parcel.0.owner);
    let (sender, waiting) = mpsc::channel::<Parcel>();
    let handle = app.clone();
    let spawned = crate::guard::spawn("strip-paste", 256 * 1024, move || {
        if let Ok(parcel) = waiting.recv() {
            hand_over(&handle, parcel, asked, true);
        }
    });
    let unsent = match spawned {
        Ok(()) => sender.send(parcel).err().map(|e| e.0),
        Err(_) => Some(parcel),
    };
    if let Some(parcel) = unsent {
        hand_over(app, parcel, asked, false);
    }
}

/// Hands the app the foreground and confirms it (only when `back`), hides the strip without activating anything, then delivers with the press-time raw text for the re-read (`preview::Handed`); the `handback` time runs from the command. Input: the app, the Paste, when the command came and whether to hand back.
fn hand_over(app: &AppHandle, (mut retired, window, text): Parcel, asked: Instant, back: bool) {
    let replace = Replace::new(&retired.session.program, asked);
    let strip = window.as_ref().and_then(window_guard::handle).unwrap_or(0);
    let handback = (back && hand_back(strip, &retired.session.target)).then(|| replace.since());
    if strip != 0 {
        platform::hide_window(strip);
    }
    let (program, target, row) = (retired.session.program.clone(), retired.session.target.clone(), retired.row.clone());
    let raw = std::mem::take(&mut retired.session.raw);
    let end = Box::new(move || retired.end(window));
    preview::deliver(app, &row, &program, target, text, Handed { replace, handback, raw, end });
}

/// A strip that goes while it is in front leaves Windows to pick the next window, and over Edge it picked another of Edge's top-level windows, so the app never came back. While the strip is in front Cue owns the foreground, so handing it to the app first is honoured. The test is on the strip's own handle, never the label again, so an older strip cannot raise its app over a newer strip; the app is raised only while its handle still names the same process and thread (`state::hands_back`). Asked once, then confirmed by the foreground-change event within `HAND_BACK_WAIT` (`platform::raise_and_confirm`). Input: the strip's handle (0 when unknown) and the app window kept at the press. Return: whether the app is in front now.
fn hand_back(strip: isize, back: &Target) -> bool {
    state::hands_back(strip, platform::foreground_window(), back, &platform::window_owner(back.window))
        && platform::raise_and_confirm(back.window, HAND_BACK_WAIT)
}

/// Closes `window` the way the user sees a strip go (Escape, a second press, a click away, the watchdog): gives the app the foreground when that very strip is in front (`state::hands_back`), asking once without waiting (this runs on the window event loop), then destroys it. Input: the strip window to destroy and the app window to return to.
fn hand_back_and_destroy(window: tauri::WebviewWindow, back: &Target) {
    let strip = window_guard::handle(&window).unwrap_or(0);
    if state::hands_back(strip, platform::foreground_window(), back, &platform::window_owner(back.window)) {
        platform::raise_window(back.window);
    }
    let _ = window.destroy();
}

/// Focus moved to or from the window: a pasted strip's number is retired, so its blur does nothing; once it has held the keyboard, losing it (a click elsewhere) closes it, unless the window is still in front (taking the keyboard makes WebView2 report a loss and a gain while the window stays in front, so without this the strip closed at once over Edge and Notepad). Input: the app and whether it gained focus.
pub fn on_focus(app: &AppHandle, focused: bool) {
    let owner = state().window;
    if focused {
        return FOCUS.gained(owner);
    }
    if FOCUS.lost(owner, window_guard::in_front(app, window::LABEL)) {
        close(app);
    }
}

/// The window is gone (closed by any means): its text must not linger, its model run and its watchdog must stop. A destroyed event of an older window while a newer one exists changes nothing. Input: the app.
pub fn forget(app: &AppHandle) {
    if window::exists(app) {
        return;
    }
    palette::cancel();
    window::WATCH.disarm();
    *state() = State::CLOSED;
}
