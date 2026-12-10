//! File: crates/cue-features/src/dictionary/lookup.rs
//! Purpose: Runs an open off the GPUI thread: the selection read waits for the user's app (up to its deadline), so it runs on its own short-lived named thread, as in Cue, and hands what it decided back on the event queue under its generation; the thread ends after the read's grace. The tray's Open Search reads the recent words on the same kind of thread.
//! Contents: STACK — the thread's stack; start — a Lookup for a press; open_search — the Search window at the pointer; spawn — the named thread.

use std::time::Instant;

use cue_lib::host::dictionary::{self, Shown};
use cue_runtime::log;

use super::events::{dropped, send, Event};

/// The thread's stack: COM and UI Automation calls into another process, as Cue's `define` thread.
const STACK: usize = 512 * 1024;

/// Starts the Lookup of a press under generation `id`: its thread reads the selection of the window captured at the press, decides and queues what to show. Input: what was taken at the press and the generation.
pub fn start(asked: dictionary::Asked, id: u64) {
    let pressed = asked.press.at;
    spawn(id, move || {
        let cancel = move || dropped(id);
        dictionary::lookup(asked, &cancel, |shown| send(Event::Shown(shown, id, pressed)));
    });
}

/// Opens the Search window at the pointer with no selection read (the tray's Open Search) under generation `id`. Input: the generation.
pub fn open_search(id: u64) {
    let clicked = Instant::now();
    spawn(id, move || send(Event::Shown(dictionary::open_search(), id, clicked)));
}

/// Runs `body` of generation `id` on a named thread; a thread that cannot start is logged and shows nothing, so the open ends with its window. Input: the generation and the body.
fn spawn(id: u64, body: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new().name("define".into()).stack_size(STACK).spawn(body) {
        log::note(&format!("dictionary: could not start the lookup: {e}"));
        send(Event::Shown(Shown::Nothing, id, Instant::now()));
    }
}
