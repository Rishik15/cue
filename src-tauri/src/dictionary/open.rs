//! File: dictionary/open.rs
//! Purpose: Opening the window for a decided lookup: the Card and the search window beside the pointer, and handing the session and the open event to the window.
//! Contents: RECENT / OPEN_EVENT — the words the search lists and the page's event; open_card / open_search — build the session; at_pointer — where either window opens; no_screen — the notice when no monitor is known; publish — stores the session and sends the event once the page is ready; send — the event itself.

use serde_json::json;
use tauri::AppHandle;

use super::book::Entry;
use super::flow::say;
use super::state::{Anchor, Mode, Session, State};
use super::{installed_book, label, saved, state};
use crate::placement::{self, Kind};
use crate::platform::{self, Rect};

/// The open event the page receives.
const OPEN_EVENT: &str = "dict-open";
/// How many recent words the empty search window lists.
const RECENT: usize = 8;

/// Opens the Card for a selected word beside the pointer, its notch pointing at it (centred when the pointer cannot be read): its Entry, one session; the Entry is recorded in Looked Up once the Card is published. Input: the app, the lookup's number, the word's window, the selected text and its Entry.
pub(super) fn open_card(app: &AppHandle, id: u64, source: isize, text: &str, entry: Entry) {
    let Some((anchor, work, scale)) = at_pointer(source, Kind::Card, placement::is_rtl(text)) else { return no_screen(id) };
    let open = json!({ "session": id, "mode": "card", "theme": crate::settings::get_theme(), "entry": entry });
    let session = Session { id, mode: Mode::Card, anchor, work, scale, source, placed: None, open: Some(open) };
    if publish(app, id, session) {
        saved::record(app, &entry);
    }
}

/// Opens the search window next to the pointer, listing the words looked up lately: below and to the right of it (above or to its left when there is no room) on the pointer's monitor, with no notch; in the middle of the monitor the user is working on only when the pointer cannot be read. Input: the app, the lookup's number and the window the shortcut was pressed in.
pub(super) fn open_search(app: &AppHandle, id: u64, source: isize) {
    let Some((anchor, work, scale)) = at_pointer(source, Kind::Search, false) else { return no_screen(id) };
    let pack = !installed_book(app).is_empty();
    let recent = saved::recent(app, RECENT);
    let open = json!({ "session": id, "mode": "search", "theme": crate::settings::get_theme(), "recent": recent, "pack": pack });
    let session = Session { id, mode: Mode::Search, anchor, work, scale, source, placed: None, open: Some(open) };
    publish(app, id, session);
}

/// Where a window of `kind` opens (`placement::at_pointer`): the pointer's box as its anchor on the pointer's monitor, read once; else no anchor (centred) on the monitor of the shortcut's window. Input: the window the shortcut was pressed in, the window placed and the reading direction. Return: the anchor, the work area and the scale; None when Windows lists no monitor.
fn at_pointer(source: isize, kind: Kind, rtl: bool) -> Option<(Option<Anchor>, Rect, f32)> {
    let (pointer, work, scale) = placement::at_pointer(platform::pointer_box(), platform::work_area_of(source))?;
    Some((pointer.map(|at| Anchor { lines: vec![at], kind, rtl }), work, scale))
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
