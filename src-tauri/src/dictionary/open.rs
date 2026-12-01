//! File: dictionary/open.rs
//! Purpose: Opening the window for a decided lookup: the Card and the search window beside the selected text (or the caret, or the pointer at the press), and handing the session and the open event to the window.
//! Contents: RECENT / OPEN_EVENT — the words the search lists and the page's event; open_card / open_search — build the session on the anchor asked at the press; no_screen — the notice when no monitor is known; publish — stores the session and sends the event once the page is ready; send — the event itself.

use serde_json::json;
use tauri::AppHandle;

use super::book::Entry;
use super::flow::say;
use super::state::{Mode, Session, State};
use super::{installed_book, label, saved, state};
use crate::anchor::Pending;
use crate::placement;

/// The open event the page receives.
const OPEN_EVENT: &str = "dict-open";
/// How many recent words the empty search window lists.
pub(super) const RECENT: usize = 8;

/// Opens the Card for a selected word below (or above) its first line, its notch pointing at the middle of the word (`anchor`: the selection asked at the press; a caret or the pointer when the app gives no selection, centred when nothing is known): its Entry, one session; the Entry is recorded in Looked Up once the Card is published. Input: the app, the lookup's number, the word's window, the anchor question, the selected text and its Entry.
pub(super) fn open_card(app: &AppHandle, id: u64, (source, place): (isize, Pending), text: &str, entry: Entry) {
    let Some(anchor) = place.take() else { return no_screen(id) };
    let open = json!({ "session": id, "mode": "card", "theme": crate::settings::get_theme(), "entry": entry });
    let rtl = placement::is_rtl(text);
    let session = Session { id, mode: Mode::Card, anchor, rtl, source, placed: None, open: Some(open) };
    if publish(app, id, session) {
        saved::record(app, &entry);
    }
}

/// Opens the search window on the Card's anchor (the caret, or the pointer at the press, when nothing is selected), listing the words looked up lately: below and to the right of it (above or to its left when there is no room), with no notch; in the middle of the monitor the user is working on only when nothing is known. Input: the app, the lookup's number, the window the shortcut was pressed in and the anchor question.
pub(super) fn open_search(app: &AppHandle, id: u64, (source, place): (isize, Pending)) {
    let Some(anchor) = place.take() else { return no_screen(id) };
    let pack = !installed_book(app).is_empty();
    let recent = saved::recent(app, RECENT);
    let open = json!({ "session": id, "mode": "search", "theme": crate::settings::get_theme(), "recent": recent, "pack": pack });
    let session = Session { id, mode: Mode::Search, anchor, rtl: false, source, placed: None, open: Some(open) };
    publish(app, id, session);
}

/// Logs and says that no monitor was found to open on. Input: the lookup's number.
fn no_screen(id: u64) {
    crate::log::note("dictionary: no screen to open on");
    say(id, "Could not find the screen");
}

/// Stores the session and sends the open event once the page is ready; the lookup becomes an open window. A lookup cancelled or replaced meanwhile opens nothing: the check, the change of phase and the store are one step under the lock. Input: the app, the lookup's number and the session (which says its mode). Return: whether the window was opened.
fn publish(app: &AppHandle, id: u64, session: Session) -> bool {
    let mut s = state();
    let Some(ready) = s.publish(id, session) else {
        crate::log::note("dictionary: not published, the lookup was closed or replaced meanwhile");
        return false;
    };
    let at = s.since_press().map_or(0, |t| t.as_millis());
    crate::log::note(&format!("dictionary: window ready at {at} ms, page ready {ready}"));
    if ready {
        send(app, &mut s);
    }
    true
}

/// Sends the open event the caller claimed to the window it is for; a failed send leaves it to be claimed again. Input: the app and the locked state.
pub(super) fn send(app: &AppHandle, s: &mut State) {
    let Some((id, payload)) = s.claim() else { return };
    let at = s.since_press().map_or(0, |t| t.as_millis());
    if !crate::window_guard::send_open(app, "dictionary", &label::label(id), OPEN_EVENT, payload, at) {
        s.unsent();
    }
}
