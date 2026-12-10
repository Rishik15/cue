//! File: crates/cue-app/src/app.rs
//! Purpose: The resident host: it starts in the tray with no window, keeps GPUI alive with none (QuitMode::Explicit), loads Inter, listens for later launches (which open Search or quit), starts cue_lib's keyboard input with the Dictionary shortcut, and runs every event on the GPUI thread in one task that sleeps until one arrives. A press runs Cue's own decision: a Card at the word, the Search window, or a Notice (logged).
//! Contents: FONTS — the bundled Inter faces; launch — set everything up; asked — a later launch's ask; launch_kit — the dev Kit window alone; run_events — the event task; handle — one event; on_press — a shortcut press; show — what a Lookup decided.

use std::borrow::Cow;

use std::time::Instant;

use cue_lib::host;
use cue_lib::host::dictionary::{Asked, Shown};
use cue_runtime::log::note;
use futures::StreamExt;
use gpui_kit::App;

use cue_features::dictionary::{self, Event};

use crate::platform::{self, Ask, Instance};
use crate::popup;
use crate::surface;
use crate::window_host::{self, Role};

/// Inter as Cue bundles it for its native windows (`src-tauri/assets/fonts`): 400, 500 and 600, and the true 400 italic, so `.italic()` text is Inter's drawn italic rather than a slanted roman.
const FONTS: [&[u8]; 4] = [
    include_bytes!("../../../src-tauri/assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../../../src-tauri/assets/fonts/Inter-Italic.ttf"),
    include_bytes!("../../../src-tauri/assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../../../src-tauri/assets/fonts/Inter-SemiBold.ttf"),
];

/// Sets up the resident host on GPUI's first turn: the kit, the fonts, the Search window's keys, going headless again once the last window is gone (the WindowHost forgets it), the event queue and its task, the tray, the wait for later launches and the keyboard input (kept for the life of the process). A failure is logged; with no tray, no second-launch wait or no shortcut the process quits, as it could not be reached. Input: the app and this launch's single-instance events.
pub fn launch(cx: &mut App, instance: Instance) {
    gpui_kit::base::init(cx);
    if let Err(e) = cx.text_system().add_fonts(FONTS.iter().map(|f| Cow::Borrowed(*f)).collect()) {
        note(&format!("gpui: Inter could not be loaded: {e}"));
    }
    crate::search::bind(cx);
    cx.on_window_closed(window_host::closed).detach();
    let Some(queue) = dictionary::install() else {
        return;
    };
    cx.spawn(async move |cx| run_events(queue, cx).await).detach();
    let started =
        crate::tray::start(cx).and_then(|()| platform::listen(instance, asked)).and_then(|()| host::start_input(dictionary::hooks()));
    match started {
        Ok(input) => {
            std::mem::forget(input);
            note("gpui: resident in the tray");
        }
        Err(e) => {
            note(&format!("gpui: could not start: {e}"));
            cx.quit();
        }
    }
}

/// A later launch asked something of this one (on the instance thread): to open the Search window, as the tray's item, to quit, as the tray's Quit, or to open the Kit window in its own process. Input: the ask.
fn asked(ask: Ask) {
    match ask {
        Ask::Activate => dictionary::send(Event::OpenSearch),
        Ask::Quit => dictionary::send(Event::Quit),
        Ask::Kit => surface::open(surface::Role::Kit),
    }
}

/// Sets up the dev Kit window (`--kit`): the kit, the fonts and the window, which ends the process when closed. Input: the app. Return: whether the window is up.
pub fn launch_kit(cx: &mut App) -> bool {
    gpui_kit::base::init(cx);
    if let Err(e) = cx.text_system().add_fonts(FONTS.iter().map(|f| Cow::Borrowed(*f)).collect()) {
        note(&format!("gpui: Inter could not be loaded: {e}"));
    }
    cx.on_window_closed(|cx, _| cx.quit()).detach();
    crate::kit::open(cx)
}

/// Runs each queued event on the GPUI thread; the task sleeps until one arrives. After each, with no window up and no open in flight, GPUI detaches from the display again (an open that showed nothing attached it at its press). Input: the queue and the async app.
async fn run_events(mut queue: futures::channel::mpsc::UnboundedReceiver<Event>, cx: &mut gpui_kit::AsyncApp) {
    while let Some(event) = queue.next().await {
        cx.update(|cx| {
            handle(event, cx);
            if !dictionary::busy() {
                window_host::headless_when_empty(cx);
            }
        });
    }
}

/// One event: a press, Escape and typing (which close a Card or drop a Lookup), what a Lookup decided, a window to close, the tray's items. Input: the event and the app.
fn handle(event: Event, cx: &mut App) {
    match event {
        Event::Press(asked) => on_press(asked, cx),
        Event::Escape | Event::Typing if window_host::role(cx) == Some(Role::Card) => window_host::close(cx),
        Event::Escape => {
            dictionary::cancel();
        }
        Event::Typing => {}
        Event::Shown(shown, id, pressed) => {
            if dictionary::finish(id) {
                show(shown, id, pressed, cx);
            }
        }
        Event::Close(id) => window_host::close_if(cx, id),
        Event::OpenSearch if window_host::role(cx).is_none() => {
            if let Some(id) = dictionary::begin() {
                dictionary::open_search(id);
                window_host::windowed(cx);
            }
        }
        Event::OpenSearch => {}
        Event::Quit => cx.quit(),
    }
}

/// A Dictionary press: closes the window that is up, or drops the open in flight (pressed again, or the tray's), or starts a Lookup under a new generation and attaches GPUI to the display while its selection is read. Input: what was taken at the press and the app.
fn on_press(asked: Asked, cx: &mut App) {
    let asked_at = asked.press.at;
    popup::phase("press reached the app", asked_at);
    if window_host::role(cx).is_some() {
        return window_host::close(cx);
    }
    if dictionary::cancel() {
        return note("dictionary: lookup dropped, pressed again");
    }
    if let Some(id) = dictionary::begin() {
        dictionary::start(asked, id);
        window_host::windowed(cx);
        popup::phase("display attached early", asked_at);
    }
}

/// Shows what an open decided as window `id`, logging the decision as Cue does; a window is shown only while the window the shortcut was pressed in is still in front, checked here right before it is built. Input: the outcome, its generation, the moment of the press or click and the app.
fn show(shown: Shown, id: u64, pressed: Instant, cx: &mut App) {
    popup::phase("decision reached the app", pressed);
    let name = match &shown {
        Shown::Card { .. } => "card",
        Shown::Search { .. } => "search",
        Shown::Notice(_) => "notice",
        Shown::Nothing => return note("dictionary: stopped, nothing to show"),
    };
    note(&format!("dictionary: decided {name}"));
    if let Shown::Card { source, .. } | Shown::Search { source, .. } = &shown {
        if !cue_platform::in_front(*source) {
            return note("dictionary: stopped, the app left the front");
        }
    }
    match shown {
        Shown::Card { entry, anchor, rtl, source } => popup::open_card(cx, id, entry, anchor, (rtl, source), pressed),
        Shown::Search { anchor, recent, pack, source } => popup::open_search(cx, id, anchor, (recent, pack, source), pressed),
        Shown::Notice(_) => note("dictionary: notice shown"),
        Shown::Nothing => {}
    }
}
