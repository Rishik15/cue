//! File: dictionary/mod.rs
//! Purpose: The dictionary shortcut: with a word selected it opens a Card below the word (a webview window whose notch points at its middle), with nothing selected a search window at the caret or the pointer (both through `crate::placement`). One window and one page serve both; the window exists only while shown.
//! Contents: on_press / start / cancel / escape / cancel_for / stopped — the shortcut starts a lookup or closes the window (`State::press` decides; the press's window-level target is taken at once), Escape drops a lookup or closes a card, each with its reason, and the waits of a read are woken; is_looking / card_up / dismiss_on_typing — what the other shortcuts and the keyboard hook ask; installed_book — the packs as one book; owns — whether a window label is the dictionary's.
//! `flow` runs one lookup, `open` publishes its card or search window, `close` is every way a window ends (`dismiss`, `on_focus`, `forget`). `book` (`cue_data`) answers the two questions (a word's entry, the words that start with a prefix), `state` (`cue_domain`) the session and handshake, `window` the webview window, `commands` what the page calls, `lookup` the selection read. What the GPUI port shares is in the crates: `state`, `label` and the read's meaning (`picked`) in `cue_domain::dictionary`, the packs, the decision (`decide`) and Looked Up in `cue_data::dictionary`; its own Lookup is `cue_features::dictionary`. The window is never built ahead and never kept: idle costs nothing. Packs are opened read-only (`pack`, `cue_data`): an entry per question, the search of an open window on one connection kept until the window closes or a pack changes (`catalog` holds the gate between reads and a pack's swap or delete); every card lookup and every opened entry is recorded in `words` (`saved` has the Looked Up page's commands).

pub mod catalog;
mod close;
pub mod commands;
mod flow;
mod lookup;
mod open;
pub mod saved;
mod window;

#[cfg(test)]
mod tests;

/// Serializes every test that touches the production `window::BOOK` or runs `publish_pack` / `changed` (which drop it); hold the guard from setup to the last assertion. Return: the guard.
#[cfg(test)]
pub(crate) fn serial_test() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    lock(&LOCK)
}

pub use cue_data::dictionary::book;
use cue_data::dictionary::words;
use cue_domain::dictionary::{label, state};

use crate::input::{Press, Stop};
use crate::lock::lock;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use tauri::AppHandle;

use book::Book;
use state::{Phase, State};

pub use close::{dismiss, forget, on_focus};
use close::{dismiss_if, left};
use flow::note_front;
use open::send;

/// The lifecycle: which lookup owns the window, the session and the page's readiness. Every change of hands happens under this lock, so a cancel, a close and a publish are never interleaved.
static STATE: Mutex<State> = Mutex::new(State::CLOSED);
/// The app, for the hook thread's closer, which is a plain function.
static APP: OnceLock<AppHandle> = OnceLock::new();

/// Whether a Card is up, mirrored from `STATE` on every release of its guard. The keyboard hook thread reads it through `card_up`, so the hook never takes the lock that publication holds across disk and event work.
static CARD_UP: AtomicBool = AtomicBool::new(false);
/// The wanted lookup's number, mirrored from `STATE` like `CARD_UP`, so a read's waits ask whether it was dropped without the lock.
static CURRENT: AtomicU64 = AtomicU64::new(0);
/// Why the last lookup was dropped: `REPRESS` for the shortcut pressed again, anything else Escape (or another feature taking over).
static WHY: AtomicU8 = AtomicU8::new(0);
const REPRESS: u8 = 2;
/// A lookup's thread is alive, until it has cleaned up: a new lookup waits for it (`is_looking`), even after a cancel closed the window.
static RUNNING: AtomicBool = AtomicBool::new(false);

/// The locked state; on drop it refreshes `CARD_UP` before the lock is released, so every mutation reaches the mirror.
pub(crate) struct StateGuard(std::sync::MutexGuard<'static, State>);

impl std::ops::Deref for StateGuard {
    type Target = State;

    /// The locked state, read-only. Return: the state.
    fn deref(&self) -> &State {
        &self.0
    }
}

impl std::ops::DerefMut for StateGuard {
    /// The locked state, mutable. Return: the state.
    fn deref_mut(&mut self) -> &mut State {
        &mut self.0
    }
}

impl Drop for StateGuard {
    /// Publishes whether a Card is up, and the wanted lookup's number, while the lock is still held.
    fn drop(&mut self) {
        CARD_UP.store(self.0.is_card(), Ordering::Release);
        CURRENT.store(self.0.current(), Ordering::Release);
    }
}

/// Locks the state, surviving a panic elsewhere. Return: the guard.
fn state() -> StateGuard {
    StateGuard(lock(&STATE))
}

/// Whether a window label belongs to the dictionary (its windows are named for the lookup they serve). Input: the label.
pub fn owns(label: &str) -> bool {
    label::id_of(label).is_some()
}

/// Milliseconds since the press that started the current lookup, for the timing log.
fn since_press() -> u128 {
    state().since_press().map_or(0, |t| t.as_millis())
}

/// A lookup is running, or a dropped one is still cleaning up: the other shortcuts wait for it, or they would copy from the wrong place. A window that is up does not hold them back: they close it.
pub fn is_looking() -> bool {
    RUNNING.load(Ordering::Acquire) || state().phase() == Phase::Looking
}

/// The shortcut starts a lookup; pressing it again (after a short debounce) closes the window or drops the lookup (`cancelled:repress` while its read waits). The window-level target is taken here, on the input effects thread at the press. Input: the app and the press.
pub fn on_press(app: &AppHandle, press: Press) {
    let target = crate::platform::press_target();
    let action = state().press(Instant::now());
    match action {
        state::Press::Ignore => crate::log::note("dictionary: press ignored, within the debounce of the one that started the lookup"),
        state::Press::Close => cancel_for(REPRESS),
        state::Press::Start => start(app, target, press),
    }
}

/// Starts a lookup on its own thread, unless one is up or still cleaning up, or dictation or a palette has the keyboard (dictation owns the overlay and the keyboard while it records; an open palette has the focus, so copying would read from it). The thread is its own because copying waits for the app, which must not hold up the hotkey thread. The thread first samples whether a menu bar had the focus (`menu_open_at_press`: a sample begun after the release counts as open, so a user's menu is never left), runs the lookup, settles it and frees `RUNNING`, and only then drops the read's grace (at most 1 s), so another shortcut is not held back by it; a new read ends that grace. Where the selection is on the screen is asked here too (`anchor::start`), on its own thread while the text is copied. Input: the app, the press target and the press. Return: none.
fn start(app: &AppHandle, target: crate::platform::Target, press: Press) {
    if crate::busy::busy(app) {
        return crate::log::note("dictionary: press ignored, another feature is busy");
    }
    let _ = APP.set(app.clone());
    let Some(id) = state().begin(press.at) else { return crate::log::note("dictionary: press ignored, a lookup is already up") };
    RUNNING.store(true, Ordering::Release);
    let app_for_run = app.clone();
    let place = crate::anchor::start(&target, press.at);
    let spawned = crate::guard::spawn("define", 512 * 1024, move || {
        let running = crate::guard::Release(&RUNNING);
        let settle = flow::Settle(id, app_for_run.clone());
        let target = crate::platform::Target { menu_open: crate::platform::menu_open_at_press(&press), ..target };
        let cancel = move || stopped(id);
        let grace = flow::run(&app_for_run, id, &target, (press, place), &cancel);
        drop(settle);
        drop(running);
        drop(grace);
    });
    if let Err(e) = spawned {
        RUNNING.store(false, Ordering::Release);
        state().close_if(id, |_| true);
        crate::log::note(&format!("dictionary: could not start the flow: {e}"));
        crate::status::report(app, "Could not look the word up. Try again.");
    }
}

/// Another shortcut, a dictation, Escape or typing: drop a lookup in flight and close the window. Runs on the input effects thread, so an idle window costs one lock.
pub fn cancel() {
    cancel_for(0);
}

/// Drops a lookup in flight for reason `why` (`REPRESS`, else Escape), closes the window and wakes the waits of its read. Input: the reason code.
fn cancel_for(why: u8) {
    if state().phase() == Phase::Idle {
        return;
    }
    WHY.store(why, Ordering::Release);
    if let Some(app) = APP.get() {
        dismiss(app);
    }
    crate::input::wake_waiters();
}

/// Why lookup `id` was dropped, None while it is wanted. Atomics only (asked under the gate's lock). Input: the number. Return: the reason.
fn stopped(id: u64) -> Option<Stop> {
    (CURRENT.load(Ordering::Acquire) != id).then(|| if WHY.load(Ordering::Acquire) == REPRESS { Stop::Repress } else { Stop::Escape })
}

/// Escape: closes a lookup or a card; the search window handles Escape itself (back to the results, then close), because it has the keyboard.
pub fn escape() {
    if state().is_search() {
        return;
    }
    cancel();
}

/// Whether a card is up: a typed key in the word's window closes it and Escape is held for it (the search window has the keyboard, so it needs neither). Read on the keyboard hook thread, so it is one atomic load of `CARD_UP` and never waits for the state lock. Return: the answer.
pub fn card_up() -> bool {
    CARD_UP.load(Ordering::Acquire)
}

/// A key was typed in the window the word is in: the text moved on, so the card goes (the hotkey thread calls this for keys that are not part of a Cue shortcut).
pub fn dismiss_on_typing() {
    if card_up() {
        cancel();
    }
}

/// The installed packs as one book. Input: the app.
pub(crate) fn installed_book(app: &AppHandle) -> Book {
    Book::new(catalog::installed_packs(app).into_iter().filter_map(|p| Some((p.id, p.name, catalog::path(app, p)?))).collect())
}
