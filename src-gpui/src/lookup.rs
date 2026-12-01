//! File: lookup.rs
//! Purpose: Runs a Lookup off the GPUI thread: the selection read waits for the user's app (up to its deadline), so it runs on its own short-lived named thread, as in Cue, and hands what it decided back on the event queue; the thread ends after the read's grace. The tray's Open Search reads the recent words on the same kind of thread.
//! Contents: STACK — the thread's stack; start — a Lookup for a press; open_search — the Search window at the pointer; spawn — the named thread.

use cue_lib::host::{self, dictionary, Press};

use crate::events::{dropped, send, want, Event};

/// The thread's stack: COM and UI Automation calls into another process, as Cue's `define` thread.
const STACK: usize = 512 * 1024;

/// Starts the Lookup of a press: it becomes the wanted one, and its thread reads the selection, decides and queues what to show. Input: the press.
pub fn start(press: Press) {
    want(press.id);
    spawn(move || {
        let cancel = move || dropped(press.id);
        dictionary::lookup(press, &cancel, |shown| send(Event::Shown(shown, Some(press))));
    });
}

/// Opens the Search window at the pointer with no selection read (the tray's Open Search).
pub fn open_search() {
    spawn(|| send(Event::Shown(dictionary::open_search(), None)));
}

/// Runs `body` on a named thread; a thread that cannot start is logged. Input: the body.
fn spawn(body: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new().name("define".into()).stack_size(STACK).spawn(body) {
        host::note(&format!("dictionary: could not start the lookup: {e}"));
    }
}
