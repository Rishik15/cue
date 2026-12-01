//! File: crates/cue-features/src/dictionary/events.rs
//! Purpose: Everything that reaches the GPUI thread from elsewhere, as one queue: a Dictionary press, Escape and typed keys from cue_lib's keyboard hook, a finished Lookup, the Card's click-away watch and the tray menu. Senders run on other threads and never block; the GPUI thread drains the queue in one task, woken only when something arrives, so idle costs nothing.
//! Contents: Event — what can arrive (a press with what was taken at it, Escape, a typed key, what an open decided, a window to close by number, the tray's items); QUEUE / install / send — the queue; CARD_UP / card_up / set_card_up — whether a Card is up, read on the hook thread; Owner / OWNER — the one open in flight, by generation; begin / dropped / busy / finish / cancel — on the one owner; the input hooks (on_press, on_escape, on_typing, on_leave) and hooks — cue_lib's Hooks over them; tests.

use std::time::Instant;

use cue_lib::host::dictionary::{self, Asked, Shown};
use cue_lib::host::{Hooks, Press, Stop};
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;

/// What reaches the GPUI thread.
pub enum Event {
    Press(Asked),
    Escape,
    Typing,
    Shown(Shown, u64, Instant),
    Close(u64),
    OpenSearch,
    Quit,
}

/// The sending side of the queue; set once at start.
static QUEUE: OnceLock<UnboundedSender<Event>> = OnceLock::new();
/// Whether a Card is up: the hook thread swallows Escape and watches typing only then.
static CARD_UP: AtomicBool = AtomicBool::new(false);
/// The one owner of every open, from the shortcut or the tray.
static OWNER: Owner = Owner::new();

/// Which open is wanted: `wanted` is its generation (0 for none), `last` the last one given; an open whose generation is not wanted stops, and what it decided is dropped. Shortcut and tray opens share it, so at most one is in flight.
pub struct Owner {
    wanted: AtomicU64,
    last: AtomicU64,
}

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

impl Owner {
    /// No open wanted. Return: the owner.
    pub const fn new() -> Owner {
        Owner { wanted: AtomicU64::new(0), last: AtomicU64::new(0) }
    }

    /// Starts an open unless one is in flight. Return: its generation (also the window's number), None while another is wanted.
    pub fn begin(&self) -> Option<u64> {
        let generation = self.last.fetch_add(1, Ordering::AcqRel) + 1;
        self.wanted.compare_exchange(0, generation, Ordering::AcqRel, Ordering::Acquire).ok().map(|_| generation)
    }

    /// Why open `generation` stopped, None while it is wanted (its read's cancel, asked under the read's lock: atomics only). Input: the generation. Return: the reason.
    pub fn dropped(&self, generation: u64) -> Option<Stop> {
        (self.wanted.load(Ordering::Acquire) != generation).then_some(Stop::Escape)
    }

    /// Ends open `generation` once what it decided arrives. Input: the generation. Return: whether it was still wanted (else what it decided is dropped).
    pub fn finish(&self, generation: u64) -> bool {
        self.wanted.compare_exchange(generation, 0, Ordering::AcqRel, Ordering::Acquire).is_ok()
    }

    /// Whether an open is in flight. Return: the answer.
    pub fn busy(&self) -> bool {
        self.wanted.load(Ordering::Acquire) != 0
    }

    /// Drops the open in flight. Return: whether one was in flight.
    pub fn cancel(&self) -> bool {
        self.wanted.swap(0, Ordering::AcqRel) != 0
    }
}

/// Starts an open on the one owner. Return: its generation, None while another is in flight.
pub fn begin() -> Option<u64> {
    OWNER.begin()
}

/// Why open `generation` stopped, None while it is wanted. Input: the generation. Return: the reason.
pub fn dropped(generation: u64) -> Option<Stop> {
    OWNER.dropped(generation)
}

/// Whether an open is in flight. Return: the answer.
pub fn busy() -> bool {
    OWNER.busy()
}

/// Ends open `generation`. Input: the generation. Return: whether it was still wanted.
pub fn finish(generation: u64) -> bool {
    OWNER.finish(generation)
}

/// Drops the open in flight and wakes its read's waits. Return: whether one was in flight.
pub fn cancel() -> bool {
    let was = OWNER.cancel();
    if was {
        cue_lib::host::wake_waiters();
    }
    was
}

/// A Dictionary shortcut press (the input effects thread): the window in front and where its selection is are taken here, before the press waits in the queue. Input: the press.
fn on_press(press: Press) {
    send(Event::Press(dictionary::capture(press)));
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

#[cfg(test)]
mod tests {
    use super::Owner;

    /// Two opens queued together (two tray clicks, or the tray over a shortcut press): only the first is owned, so only one window can be built.
    #[test]
    fn one_open_at_a_time() {
        let owner = Owner::new();
        let first = owner.begin();
        assert!(first.is_some());
        assert_eq!(owner.begin(), None);
        assert!(owner.dropped(first.unwrap_or(0)).is_none());
        assert!(owner.busy());
        assert!(owner.finish(first.unwrap_or(0)));
        assert!(!owner.busy());
        assert!(owner.begin().is_some());
    }

    /// A cancelled open stops its read, and its late answer is dropped even after a newer open began.
    #[test]
    fn late_answer_of_a_dropped_open_is_refused() {
        let owner = Owner::new();
        let old = owner.begin().unwrap_or(0);
        assert!(owner.cancel());
        assert!(owner.dropped(old).is_some());
        let new = owner.begin().unwrap_or(0);
        assert_ne!(old, new);
        assert!(!owner.finish(old));
        assert!(owner.finish(new));
        assert!(!owner.cancel());
    }
}
