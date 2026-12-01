//! File: events.rs
//! Purpose: Everything that reaches the GPUI thread from elsewhere, as one queue: a Dictionary press, Escape and typed keys from cue_lib's keyboard hook, a finished Lookup, the Card's click-away watch and the tray menu. Senders run on other threads and never block; the GPUI thread drains the queue in one task, woken only when something arrives, so idle costs nothing.
//! Contents: Event — what can arrive (a press, Escape, a typed key, what a Lookup decided, a window to close by number, the tray's items); QUEUE / install / send — the queue; CARD_UP / card_up / set_card_up — whether a Card is up, read on the hook thread; WANTED / want / dropped / finish / cancel — which Lookup is wanted, for its read's cancel; the input hooks (on_press, on_escape, on_typing, on_leave) and hooks — cue_lib's Hooks over them.

use cue_lib::host::dictionary::Shown;
use cue_lib::host::{Hooks, Press, Stop};
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;

/// What reaches the GPUI thread.
pub enum Event {
    Press(Press),
    Escape,
    Typing,
    Shown(Shown, Option<Press>),
    Close(u64),
    OpenSearch,
    Quit,
}

/// The sending side of the queue; set once at start.
static QUEUE: OnceLock<UnboundedSender<Event>> = OnceLock::new();
/// Whether a Card is up: the hook thread swallows Escape and watches typing only then.
static CARD_UP: AtomicBool = AtomicBool::new(false);
/// The press number of the Lookup that is wanted, 0 for none; a read whose number is not this one stops.
static WANTED: AtomicU64 = AtomicU64::new(0);

/// Makes the queue. Return: the receiving side, for the GPUI thread; None when it was made before.
pub fn install() -> Option<UnboundedReceiver<Event>> {
    let (tx, rx) = futures::channel::mpsc::unbounded();
    QUEUE.set(tx).ok().map(|()| rx)
}

/// Queues an event; dropped when the GPUI thread is gone. Input: the event.
pub fn send(event: Event) {
    if let Some(queue) = QUEUE.get() {
        let _ = queue.unbounded_send(event);
    }
}

/// Whether a Card is up. Return: one atomic load (the hook thread asks).
fn card_up() -> bool {
    CARD_UP.load(Ordering::Acquire)
}

/// Records whether a Card is up. Input: the answer.
pub fn set_card_up(up: bool) {
    CARD_UP.store(up, Ordering::Release);
}

/// Marks the Lookup of press `id` as the wanted one. Input: the press number.
pub fn want(id: u64) {
    WANTED.store(id, Ordering::Release);
}

/// Why the Lookup of press `id` stopped, None while it is wanted (its read's cancel, asked under the read's lock: atomics only). Input: the press number. Return: the reason.
pub fn dropped(id: u64) -> Option<Stop> {
    (WANTED.load(Ordering::Acquire) != id).then_some(Stop::Escape)
}

/// Ends the Lookup of press `id` once what it decided arrives. Input: the press number. Return: whether it was still wanted (else what it decided is dropped).
pub fn finish(id: u64) -> bool {
    WANTED.compare_exchange(id, 0, Ordering::AcqRel, Ordering::Acquire).is_ok()
}

/// Drops the Lookup in flight and wakes its read's waits. Return: whether one was in flight.
pub fn cancel() -> bool {
    let was = WANTED.swap(0, Ordering::AcqRel) != 0;
    if was {
        cue_lib::host::wake_waiters();
    }
    was
}

/// A Dictionary shortcut press (the input effects thread). Input: the press.
fn on_press(press: Press) {
    send(Event::Press(press));
}

/// Escape (the input effects thread).
fn on_escape() {
    send(Event::Escape);
}

/// A key typed while a Card is up (the input effects thread).
fn on_typing() {
    send(Event::Typing);
}

/// The Card's click-away watch saw the user leave (its watch thread). Input: the window's number.
pub fn on_leave(id: u64) {
    send(Event::Close(id));
}

/// cue_lib's input hooks over these functions. Return: the hooks.
pub fn hooks() -> Hooks {
    Hooks { press: on_press, escape: on_escape, typing: on_typing, card_up }
}
