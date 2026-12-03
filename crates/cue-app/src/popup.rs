//! File: crates/cue-app/src/popup.rs
//! Purpose: The dictionary's windows, a Card or the Search window, opened through the WindowHost beside their anchor and destroyed on close, so idle keeps no window, view or pack connection. Placement is cue_domain's (`placement`): sizes in dip become physical pixels at the anchor monitor's scale, and the window is the placed card grown by the transparent margin.
//! Contents: phase — a timing line of a press; px_of / placed — the placement of a card of a size on an anchor; window_rect — the window round a placed card; open_card / open_search — build each through the host.

use std::time::Instant;

use cue_data::dictionary::book::Entry;
use cue_domain::geometry::Rect;
use cue_domain::placement::{self, Anchor, Kind, Placed, Request};
use cue_lib::host::dictionary::{self, Recent};
use cue_runtime::log::note;
use gpui_kit::AppContext;

use cue_ui::dictionary::{CARD_MAX_H, CARD_W, MARGIN, SEARCH};

use crate::card::CardView;
use crate::search::SearchView;
use crate::window_host::{self, WindowSpec};

/// A dip length as physical pixels at a scale. Input: the length and the scale. Return: the pixels, at least 1.
pub fn px_of(dip: f32, scale: f32) -> i32 {
    placement::to_px(f64::from(dip), f64::from(scale)).unwrap_or(1)
}

/// Where a card of `w` by `h` dip goes on an anchor: beside its first line as `kind` places it, centred when the anchor has no line. Input: the anchor, the kind, the size in dip and the reading direction. Return: the placement, None when there is no room.
pub fn placed(a: &Anchor, kind: Kind, (w, h): (f32, f32), rtl: bool) -> Option<Placed> {
    let scale = f64::from(a.scale);
    let size = (px_of(w, a.scale), px_of(h, a.scale));
    if a.lines.is_empty() {
        return placement::centred(a.work, size, scale);
    }
    placement::place(&Request { lines: &a.lines, kind, work: a.work, size, scale, rtl })
}

/// The window round a placed card: the card grown by the transparent margin. Input: the placement and the scale. Return: the rectangle in physical pixels.
pub fn window_rect(p: &Placed, scale: f32) -> Rect {
    placement::grown(p.rect, px_of(MARGIN, scale))
}

/// Logs how long after the press a step of an open was reached (`gpui: <step> at N ms`), so each phase of a press can be timed from the log. Input: the step and the moment of the press.
pub fn phase(step: &str, pressed: Instant) {
    note(&format!("gpui: {step} at {} ms", pressed.elapsed().as_millis()));
}

/// Builds Card `id` of a word hidden, placed first at the tallest card; the view measures its content, moves the window to its own height, starts its click-away watch and has the host reveal it (`CardView::settle`). It never takes the keyboard. Input: the app, its number, the entry, the anchor, the reading direction with the word's window, and the moment of the press. Return: none; a failure is logged.
pub fn open_card(cx: &mut gpui_kit::App, id: u64, entry: Entry, anchor: Anchor, (rtl, source): (bool, isize), pressed: Instant) {
    let Some(first) = placed(&anchor, Kind::Card, (CARD_W, CARD_MAX_H), rtl) else {
        return note("dictionary: no room for the card");
    };
    let spec = WindowSpec::card(window_rect(&first, anchor.scale), (anchor.work, anchor.scale), source);
    let built = window_host::open(cx, id, spec, |_, cx| cx.new(|_| CardView::new(id, entry, anchor, (rtl, source), pressed)));
    if built.is_some() {
        phase("window built", pressed);
    }
}

/// Builds Search window `id` hidden at its fixed 360 by 360 dip beside the anchor (centred when there is none), then reveals it, which raises it to take the keyboard; once it has it the view starts cue_platform's click-away watch on the card's bounds (`SearchView::follow`). A window that may not be revealed (the app left the front) is destroyed unseen. Input: the app, its number, the anchor, the recent words with whether a pack is installed, the window the shortcut was pressed in and the moment of the press. Return: none; a failure is logged.
pub fn open_search(cx: &mut gpui_kit::App, id: u64, anchor: Anchor, (recent, pack, source): (Vec<Recent>, bool, isize), pressed: Instant) {
    let Some(at) = placed(&anchor, Kind::Search, (SEARCH, SEARCH), false) else {
        return note("dictionary: no room for the search window");
    };
    let spec = WindowSpec::search(window_rect(&at, anchor.scale), (anchor.work, anchor.scale), source);
    let book = std::sync::Arc::new(dictionary::book());
    let Some(window) = window_host::open(cx, id, spec, |window, cx| {
        cx.new(|cx| SearchView::new(id, (recent, pack, book), (at.rect, source), pressed, window, cx))
    }) else {
        return;
    };
    phase("window built", pressed);
    if !window.update(cx, |_, window, cx| window_host::reveal(cx, id, window)).unwrap_or(false) {
        window_host::close_if(cx, id);
    }
}
