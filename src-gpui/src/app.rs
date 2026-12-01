//! File: app.rs
//! Purpose: The resident host: it starts in the tray with no window, keeps GPUI alive with none (QuitMode::Explicit), loads Inter, starts cue_lib's keyboard input with the Dictionary shortcut, and runs every event on the GPUI thread in one task that sleeps until one arrives. A press runs Cue's own decision: a Card at the word, the Search window, or a Notice (logged).
//! Contents: FONTS — the bundled Inter faces; launch — set everything up; run_events — the event task; handle — one event; on_press — a shortcut press; show — what a Lookup decided.

use std::borrow::Cow;

use cue_lib::host::dictionary::Shown;
use cue_lib::host::{self, Press};
use futures::StreamExt;
use gpui_kit::App;

use crate::events::{self, Event};
use crate::{lookup, popup};

/// Inter as Cue bundles it for its native windows (`src-tauri/assets/fonts`): 400, 500 and 600.
const FONTS: [&[u8]; 3] = [
    include_bytes!("../../src-tauri/assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../../src-tauri/assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../../src-tauri/assets/fonts/Inter-SemiBold.ttf"),
];

/// Sets up the resident host on GPUI's first turn: the kit, the fonts, the Search window's keys, going headless again once the last window is gone, the event queue and its task, the tray and the keyboard input (kept for the life of the process). A failure is logged; with no tray or no shortcut the process quits, as it could not be reached. Input: the app.
pub fn launch(cx: &mut App) {
    gpui_kit::base::init(cx);
    if let Err(e) = cx.text_system().add_fonts(FONTS.iter().map(|f| Cow::Borrowed(*f)).collect()) {
        host::note(&format!("gpui: Inter could not be loaded: {e}"));
    }
    crate::search::bind(cx);
    cx.on_window_closed(|cx, _| popup::headless_when_empty(cx)).detach();
    let Some(queue) = events::install() else {
        return;
    };
    cx.spawn(async move |cx| run_events(queue, cx).await).detach();
    let started = crate::tray::start(cx).and_then(|()| host::start_input(events::hooks()));
    match started {
        Ok(input) => {
            std::mem::forget(input);
            host::note("gpui: resident in the tray");
        }
        Err(e) => {
            host::note(&format!("gpui: could not start: {e}"));
            cx.quit();
        }
    }
}

/// Runs each queued event on the GPUI thread; the task sleeps until one arrives. Input: the queue and the async app.
async fn run_events(mut queue: futures::channel::mpsc::UnboundedReceiver<Event>, cx: &mut gpui_kit::AsyncApp) {
    while let Some(event) = queue.next().await {
        cx.update(|cx| handle(event, cx));
    }
}

/// One event: a press, Escape and typing (which close a Card or drop a Lookup), what a Lookup decided, a window to close, the tray's items. Input: the event and the app.
fn handle(event: Event, cx: &mut App) {
    match event {
        Event::Press(press) => on_press(press, cx),
        Event::Escape | Event::Typing if popup::is_card(cx) => popup::close(cx),
        Event::Escape => {
            events::cancel();
        }
        Event::Typing => {}
        Event::Shown(shown, press) => {
            if press.is_none_or(|p| events::finish(p.id)) {
                show(shown, press.map(|p| p.at), cx);
            }
        }
        Event::Close(id) => popup::close_if(cx, id),
        Event::OpenSearch if !popup::is_open(cx) => lookup::open_search(),
        Event::OpenSearch => {}
        Event::Quit => cx.quit(),
    }
}

/// A Dictionary press: closes the window that is up, or drops the Lookup in flight (pressed again), or starts one. Input: the press and the app.
fn on_press(press: Press, cx: &mut App) {
    if popup::is_open(cx) {
        return popup::close(cx);
    }
    if events::cancel() {
        return host::note("dictionary: lookup dropped, pressed again");
    }
    lookup::start(press);
}

/// Shows what a Lookup decided, logging the decision as Cue does. Input: the outcome, the moment of the press (now for the tray) and the app.
fn show(shown: Shown, pressed: Option<std::time::Instant>, cx: &mut App) {
    let pressed = pressed.unwrap_or_else(std::time::Instant::now);
    let name = match &shown {
        Shown::Card { .. } => "card",
        Shown::Search { .. } => "search",
        Shown::Notice(_) => "notice",
        Shown::Nothing => return host::note("dictionary: stopped, nothing to show"),
    };
    host::note(&format!("dictionary: decided {name}"));
    match shown {
        Shown::Card { entry, anchor, rtl, source } => popup::open_card(cx, entry, anchor, rtl, source, pressed),
        Shown::Search { anchor, recent, pack } => popup::open_search(cx, anchor, recent, pack, pressed),
        Shown::Notice(_) => host::note("dictionary: notice shown"),
        Shown::Nothing => {}
    }
}
