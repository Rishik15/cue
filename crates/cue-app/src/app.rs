//! File: crates/cue-app/src/app.rs
//! Purpose: The resident host: it starts in the tray and never has a window (QuitMode::Explicit, GPUI headless), listens for later launches (which open Settings or quit), starts cue_lib's keyboard input with the Dictionary shortcut, then, with all of that up, the window process (`surface`), and runs every event on the GPUI thread in one task that sleeps until one arrives. A press runs Cue's own Lookup and at the same time has the window process get ready; what the Lookup decided is handed to that process: a Card at the word or the Search window, or the open is dropped for a Notice, which Cue's own message pill shows. Quit closes the window first and waits, bounded, for what its process was writing.
//! Contents: launch — set everything up; open_on_launch — Settings at start, as Tauri; asked — a later launch's ask; run_events — the event task, and Quit; Outside / Cue — the windows, message pill and Lookup threads the events drive (the seam for the tests); handle — one event; on_press — a shortcut press; open / close — the window; decided — what a Lookup decided; hand_over — give it to the window process; tests.

use std::path::PathBuf;
use std::time::Instant;

use cue_features::dictionary::{self, Action, Asked, Event, Shown, Window};
use cue_features::settings;
use cue_lib::host;
use cue_process::surface::{Show, Told, Update};
use cue_runtime::log::note;
use futures::channel::mpsc::UnboundedReceiver;
use futures::StreamExt;
use gpui_kit::{App, AppContext, AsyncApp};

use crate::platform::{self, Ask, Instance};
use crate::popup::phase;
use crate::surface;

/// Sets up the resident host on GPUI's first turn: the event queue and its task, the tray, the wait for later launches and the keyboard input (kept for the life of the process by the settings, whose shortcut switches it re-reads). A failure is logged; with no tray, no second-launch wait or no shortcut the process quits, as it could not be reached. The window process starts last, so nothing it does delays a shortcut. Inputs: the app, this launch's single-instance events and Cue's data folder.
pub fn launch(cx: &mut App, instance: Instance, data: PathBuf) {
    let Some(queue) = dictionary::install() else {
        note("gpui: could not start: the event queue was already taken");
        return cx.quit();
    };
    cx.spawn(async move |cx| run_events(queue, cx).await).detach();
    let started = crate::tray::start(cx)
        .and_then(|()| platform::listen(instance, asked))
        .and_then(|()| host::start_input(dictionary::hooks(surface::open_settings)));
    match started {
        Ok(input) => {
            settings::install(data, move || input.refresh_enabled(), surface::theme_changed);
            note("gpui: resident in the tray");
            surface::start();
            open_on_launch();
        }
        Err(e) => {
            note(&format!("gpui: could not start: {e}"));
            cx.quit();
        }
    }
}

/// Opens Settings at start as Tauri's `setup` does: on the first run, or when Open Settings on Launch is on and Windows did not start Cue at sign-in (`--background`).
fn open_on_launch() {
    let first_run = !settings::get("onboarded").and_then(|v| v.as_bool()).unwrap_or(false);
    let background = std::env::args().any(|a| a == "--background");
    let wanted = settings::get(settings::OPEN_ON_LAUNCH).and_then(|v| v.as_bool()).unwrap_or(false);
    if first_run || (!background && wanted) {
        surface::open_settings();
    }
}

/// A later launch asked something of this one (on the instance thread): to open Settings, as Tauri's second launch does, to quit, as the tray's Quit, or to open the Kit window. Input: the ask.
fn asked(ask: Ask) {
    match ask {
        Ask::Activate => surface::open_settings(),
        Ask::Quit => dictionary::send(Event::Quit),
        Ask::Kit => surface::open_kit(),
    }
}

/// Runs each queued event on the GPUI thread; the task sleeps until one arrives. After each the hook is told whether a Card is up. Quit closes the window that is up as any close does, waits off this thread until the window process has finished writing and ended (at most 2 s), then ends the app. Input: the queue and the async app.
async fn run_events(mut queue: UnboundedReceiver<Event>, cx: &mut AsyncApp) {
    let mut window = Window::default();
    while let Some(event) = queue.next().await {
        let quit = matches!(event, Event::Quit);
        handle(event, &mut window, &Cue);
        dictionary::set_card_up(window.card());
        if quit {
            cx.background_spawn(async { surface::finish() }).await;
            return cx.update(|cx| cx.quit());
        }
    }
}

/// What the events drive outside this thread: the window, the message pill and the Lookup's thread.
trait Outside {
    /// Asks for a window. Return: its surface's generation, or why its process cannot start.
    fn open(&self) -> Result<u64, String>;
    /// Has surface `id` show its window.
    fn show(&self, id: u64, show: Show);
    /// Closes the window of surface `id`, without waiting.
    fn close(&self, id: u64);
    /// Shows a sentence on the message pill, without waiting.
    fn notice(&self, text: &str);
    /// Starts the Lookup of a press under generation `id`.
    fn look_up(&self, asked: Asked, id: u64);
    /// Decides the Search window at the pointer under generation `id`.
    fn open_search(&self, id: u64);
}

/// The real ones.
struct Cue;

impl Outside for Cue {
    /// As `surface::open_dictionary`.
    fn open(&self) -> Result<u64, String> {
        surface::open_dictionary()
    }

    /// As `surface::show_dictionary`.
    fn show(&self, id: u64, show: Show) {
        surface::show_dictionary(id, show);
    }

    /// As `surface::close`.
    fn close(&self, id: u64) {
        surface::close(id);
    }

    /// As `dictionary::notice`.
    fn notice(&self, text: &str) {
        dictionary::notice(text);
    }

    /// As `dictionary::start`.
    fn look_up(&self, asked: Asked, id: u64) {
        dictionary::start(asked, id);
    }

    /// As `dictionary::open_search`.
    fn open_search(&self, id: u64) {
        dictionary::open_search(id);
    }
}

/// One event: a press, Escape and typing (which close a Card; Escape also drops an open still in flight, and is the Search window's own once that has the keyboard), what a Lookup decided, what its process told or how it died (a Settings choice is saved), the tray's Open Search, a Settings open, and Quit, which closes what is up. Input: the event, the window and what the event drives.
fn handle(event: Event, window: &mut Window, outside: &impl Outside) {
    match event {
        Event::Press(asked) => on_press(asked, window, outside),
        Event::Typing if window.card() => close(window, outside),
        Event::Escape if !window.reads_escape() => close(window, outside),
        Event::Quit => close(window, outside),
        Event::Escape | Event::Typing => {}
        Event::Shown(shown, id, pressed) => {
            if dictionary::finish(id) {
                decided(shown, pressed, window, outside);
            }
        }
        Event::Surface(id, Update::Told(Told::Ready)) => {
            let ready = window.ready(id);
            hand_over(ready, window, outside);
        }
        Event::Surface(_, Update::Told(Told::Shown)) => {}
        Event::Surface(id, Update::Told(Told::Focused)) => window.focused(id),
        Event::Surface(id, Update::Told(Told::Set(key, value))) => surface::save(id, key, value),
        Event::Surface(id, Update::Told(Told::Closed) | Update::Ended(_)) => {
            if window.ended(id) {
                dictionary::cancel();
            }
        }
        Event::OpenSettings => surface::show_settings(),
        Event::OpenSearch if window.is_up() => {}
        Event::OpenSearch => {
            if let Some(id) = open(Instant::now(), window, outside) {
                outside.open_search(id);
            }
        }
    }
}

/// A Dictionary press, by Tauri's rule (`State::press`): starts a Lookup with its window, drops the open in flight, closes the window that is up, or is the second half of a double tap and does nothing. Input: what was taken at the press, the window and what the press drives.
fn on_press(asked: Asked, window: &mut Window, outside: &impl Outside) {
    let at = asked.press.at;
    phase("press reached the app", at);
    match window.press(at) {
        Action::Ignore => note("dictionary: press ignored, within the debounce of the one that started the lookup"),
        Action::Close => close(window, outside),
        Action::Start => {
            if let Some(id) = open(at, window, outside) {
                outside.look_up(asked, id);
            }
        }
    }
}

/// Starts an open: its generation, and its window, whose process gets ready while the selection is read. Input: the moment of the press or click, the window and what starts it. Return: the generation for the Lookup, None when the process cannot be started (logged).
fn open(at: Instant, window: &mut Window, outside: &impl Outside) -> Option<u64> {
    let id = dictionary::begin()?;
    match outside.open() {
        Ok(surface) => {
            window.opened(surface, at);
            Some(id)
        }
        Err(e) => {
            note(&format!("dictionary: its window could not be asked for: {e}"));
            dictionary::cancel();
            None
        }
    }
}

/// Closes the window that is up, or drops the open in flight with its window; nothing when neither is. Input: the window and what closes it.
fn close(window: &mut Window, outside: &impl Outside) {
    let Some(id) = window.close() else { return };
    if dictionary::cancel() {
        note("dictionary: lookup dropped");
    }
    outside.close(id);
}

/// Acts on what an open decided, logging the decision as Cue does: a Card or the Search window goes to the window process, a Notice goes on the message pill, and that or nothing closes the open. Input: the outcome, the moment of the press or click, the window and what shows it.
fn decided(shown: Shown, pressed: Instant, window: &mut Window, outside: &impl Outside) {
    phase("decision reached the app", pressed);
    let (name, ready) = match shown {
        Shown::Card { word, anchor, rtl, source } => ("card", window.decided(Some(word), anchor, (rtl, source), pressed)),
        Shown::Search { anchor, source } => ("search", window.decided(None, anchor, (false, source), pressed)),
        Shown::Notice(text) => {
            note("dictionary: decided notice");
            outside.notice(&text);
            return close(window, outside);
        }
        Shown::Nothing => {
            note("dictionary: stopped, nothing to show");
            return close(window, outside);
        }
    };
    note(&format!("dictionary: decided {name}"));
    hand_over(ready, window, outside);
}

/// Hands what the window opens on to its process, only while the window the shortcut was pressed in is still in front (the process checks again right before it shows). Input: the surface's generation and what it opens on, None when that is not complete yet, the window and what shows it.
fn hand_over(ready: Option<(u64, Show)>, window: &mut Window, outside: &impl Outside) {
    let Some((id, show)) = ready else { return };
    if !cue_platform::in_front(show.source) {
        note("dictionary: stopped, the app left the front");
        return close(window, outside);
    }
    outside.show(id, show);
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::sync::{Mutex, MutexGuard};
    use std::time::Duration;

    use cue_domain::geometry::Rect;
    use cue_domain::placement::Anchor;
    use cue_features::dictionary::capture;
    use cue_lib::host::Press;
    use cue_runtime::lock::lock;

    use super::{dictionary, handle, Asked, Event, Instant, Outside, Show, Shown, Told, Update, Window};

    /// The windows and Lookups the events asked for, none of them started.
    #[derive(Default)]
    struct Asks {
        opened: Cell<u64>,
        closed: RefCell<Vec<u64>>,
        shown: RefCell<Vec<u64>>,
        notices: RefCell<Vec<String>>,
        lookup: Cell<u64>,
    }

    impl Outside for Asks {
        /// The next surface's generation.
        fn open(&self) -> Result<u64, String> {
            self.opened.set(self.opened.get() + 1);
            Ok(self.opened.get())
        }

        /// Notes the surface shown.
        fn show(&self, id: u64, _show: Show) {
            self.shown.borrow_mut().push(id);
        }

        /// Notes the surface closed.
        fn close(&self, id: u64) {
            self.closed.borrow_mut().push(id);
        }

        /// Notes the sentence shown.
        fn notice(&self, text: &str) {
            self.notices.borrow_mut().push(text.into());
        }

        /// Keeps the Lookup's generation.
        fn look_up(&self, _asked: Asked, id: u64) {
            self.lookup.set(id);
        }

        /// Keeps the open's generation.
        fn open_search(&self, id: u64) {
            self.lookup.set(id);
        }
    }

    /// The one open in flight is the process's, so the tests that own it take turns. Return: the turn, with none in flight.
    fn turn() -> MutexGuard<'static, ()> {
        static TURN: Mutex<()> = Mutex::new(());
        let turn = lock(&TURN);
        dictionary::cancel();
        turn
    }

    /// A press of the Dictionary shortcut.
    fn press() -> Event {
        Event::Press(capture(Press::now()))
    }

    /// What surface `id` told.
    fn told(id: u64, told: Told) -> Event {
        Event::Surface(id, Update::Told(told))
    }

    /// A Lookup that decided the Search window, over no window in particular. Input: its generation.
    fn search(id: u64) -> Event {
        let work = Rect { left: 0, top: 0, right: 1920, bottom: 1040 };
        let anchor = Anchor { lines: Vec::new(), work, scale: 1.0, source: "none", ms: 0 };
        Event::Shown(Shown::Search { anchor, source: 0 }, id, Instant::now())
    }

    /// The press that closes or is ignored, as Tauri's: one while the selection is still read drops the Lookup, however soon; a double tap once the window is decided does nothing, and a later press closes it.
    #[test]
    fn a_second_press_cancels_a_read_ignores_a_double_tap_or_closes() {
        let (_turn, asks, mut window) = (turn(), Asks::default(), Window::default());
        handle(press(), &mut window, &asks);
        handle(press(), &mut window, &asks);
        assert!(!window.is_up() && *asks.closed.borrow() == [1]);
        assert!(!dictionary::finish(asks.lookup.get()), "its Lookup was dropped");

        let (first, mut again) = (Press::now(), Press::now());
        handle(Event::Press(capture(first)), &mut window, &asks);
        handle(search(asks.lookup.get()), &mut window, &asks);
        again.at = first.at + Duration::from_millis(299);
        handle(Event::Press(capture(again)), &mut window, &asks);
        assert!(window.is_up() && *asks.closed.borrow() == [1], "a double tap closed it");
        again.at = first.at + Duration::from_millis(300);
        handle(Event::Press(capture(again)), &mut window, &asks);
        assert!(!window.is_up() && *asks.closed.borrow() == [1, 2] && asks.opened.get() == 2);
    }

    /// The window says it closes (a click away, Escape; it may still be fading): a press or the tray's Open Search right after opens a new one, and nothing that still comes of the old one touches the new Lookup, which then shows.
    #[test]
    fn an_open_after_the_window_closed_opens_a_new_one() {
        for again in [press(), Event::OpenSearch] {
            opens_anew(again);
        }
    }

    /// Closes a focused Search window and opens another. Input: the event that opens it.
    fn opens_anew(again: Event) {
        let (_turn, asks, mut window) = (turn(), Asks::default(), Window::default());
        for event in [press(), told(1, Told::Ready)] {
            handle(event, &mut window, &asks);
        }
        for event in [search(asks.lookup.get()), told(1, Told::Shown), told(1, Told::Focused), told(1, Told::Closed)] {
            handle(event, &mut window, &asks);
        }
        assert!(!window.is_up());
        let old = asks.lookup.get();
        handle(again, &mut window, &asks);
        let new = asks.lookup.get();
        assert!(asks.opened.get() == 2 && new != old, "it opened, it neither closed nor did nothing");
        for event in [told(1, Told::Closed), Event::Surface(0, Update::Ended(Ok(())))] {
            handle(event, &mut window, &asks);
        }
        assert!(window.is_up() && asks.closed.borrow().is_empty());
        handle(search(new), &mut window, &asks);
        handle(told(2, Told::Ready), &mut window, &asks);
        assert_eq!(*asks.shown.borrow(), [1, 2], "the new Lookup was still wanted");
    }

    /// A window replaced by another kind, or gone with its process, takes its Lookup along, so what that decides later shows nothing.
    #[test]
    fn a_window_that_is_gone_drops_its_lookup() {
        for end in [Update::Told(Told::Closed), Update::Ended(Err("its process ended early".into()))] {
            let (_turn, asks, mut window) = (turn(), Asks::default(), Window::default());
            handle(press(), &mut window, &asks);
            handle(Event::Surface(1, end), &mut window, &asks);
            handle(search(asks.lookup.get()), &mut window, &asks);
            assert!(!window.is_up() && asks.shown.borrow().is_empty());
        }
    }

    /// A Notice shows its sentence and closes the open; one whose Lookup was dropped meanwhile (Escape) shows nothing.
    #[test]
    fn a_notice_shows_only_while_its_lookup_is_wanted() {
        for (dropped, want) in [(false, vec!["No definition for zebra"]), (true, vec![])] {
            let (_turn, asks, mut window) = (turn(), Asks::default(), Window::default());
            handle(press(), &mut window, &asks);
            if dropped {
                handle(Event::Escape, &mut window, &asks);
            }
            let notice = Shown::Notice("No definition for zebra".into());
            handle(Event::Shown(notice, asks.lookup.get(), Instant::now()), &mut window, &asks);
            assert_eq!(*asks.notices.borrow(), want, "dropped {dropped}");
            assert!(!window.is_up() && *asks.closed.borrow() == [1] && asks.shown.borrow().is_empty());
        }
    }

    /// Escape drops a Search window that was asked to show, and one that is visible, until its process says it has the keyboard; from then on Escape is the window's own.
    #[test]
    fn escape_drops_a_search_window_without_the_keyboard() {
        let cases = [(vec![], false), (vec![Told::Shown], false), (vec![Told::Shown, Told::Focused], true)];
        for (said, stays) in cases {
            let (_turn, asks, mut window) = (turn(), Asks::default(), Window::default());
            let case = format!("after {said:?}");
            handle(press(), &mut window, &asks);
            handle(told(1, Told::Ready), &mut window, &asks);
            handle(search(asks.lookup.get()), &mut window, &asks);
            assert_eq!(*asks.shown.borrow(), [1]);
            for message in said {
                handle(told(1, message), &mut window, &asks);
            }
            handle(Event::Escape, &mut window, &asks);
            assert_eq!((window.is_up(), asks.closed.borrow().len()), (stays, usize::from(!stays)), "{case}");
        }
    }

    /// Quit closes the window that is up as a close does, and drops the Lookup in flight.
    #[test]
    fn quit_closes_what_is_up() {
        let (_turn, asks, mut window) = (turn(), Asks::default(), Window::default());
        handle(press(), &mut window, &asks);
        handle(Event::Quit, &mut window, &asks);
        assert!(!window.is_up() && *asks.closed.borrow() == [1]);
        assert!(!dictionary::finish(asks.lookup.get()), "its Lookup was dropped");
    }
}
