//! File: crates/cue-app/src/popup.rs
//! Purpose: The dictionary's windows, a Card or the Search window, opened through the WindowHost beside their anchor and destroyed on close, so idle keeps no window, view or pack connection. Placement is cue_domain's (`placement`): sizes in dip become physical pixels at the anchor monitor's scale, and the window is the placed card grown by the transparent margin.
//! Contents: phase — a timing line of a press; px_of / placed — the placement of a card of a size on an anchor; window_rect — the window round a placed card (a Card's click-away bounds); open_card / open_search — build each through the host.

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

/// The window round a placed card: the card grown by the transparent margin (Tauri's `MARGIN` at the scale, `placement::grown`); a Card's click-away watch runs on it. Input: the placement and the scale. Return: the rectangle in physical pixels.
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

/// Builds Search window `id` hidden at its fixed 360 by 360 dip beside the anchor (centred when there is none), then reveals it and has it take the keyboard (`window_host::take_keyboard`); the answer goes to the view (`SearchView::answer`: once it has the keyboard it starts cue_platform's click-away watch on the card's bounds, a refusal closes it). A window that may not be revealed (the app left the front) is destroyed unseen. Input: the app, its number, the anchor, the recent words with whether a pack is installed, the window the shortcut was pressed in and the moment of the press. Return: none; a failure is logged.
pub fn open_search(cx: &mut gpui_kit::App, id: u64, anchor: Anchor, (recent, pack, source): (Vec<Recent>, bool, isize), pressed: Instant) {
    let Some(at) = placed(&anchor, Kind::Search, (SEARCH, SEARCH), false) else {
        return note("dictionary: no room for the search window");
    };
    let spec = WindowSpec::search(window_rect(&at, anchor.scale), (anchor.work, anchor.scale), source);
    let book = std::sync::Arc::new(dictionary::book());
    let Some((window, view)) = window_host::open(cx, id, spec, |window, cx| {
        cx.new(|cx| SearchView::new(id, (recent, pack, book), (at.rect, source), pressed, window, cx))
    }) else {
        return;
    };
    phase("window built", pressed);
    let view = view.downgrade();
    let answer = move |answer, cx: &mut gpui_kit::App| {
        let _ = view.update(cx, |view, cx| view.answer(answer, cx));
    };
    let revealed =
        window.update(cx, |_, window, cx| window_host::reveal(cx, id, window) && window_host::take_keyboard(cx, id, window, answer));
    if !revealed.unwrap_or(false) {
        window_host::close_if(cx, id);
    }
}

#[cfg(test)]
mod tests {
    use super::window_rect;
    use cue_domain::geometry::Rect;
    use cue_domain::placement::{Placed, Side};

    /// Whether a point is inside a rectangle, as the click-away watch judges a click (right and bottom edges outside).
    fn inside(r: Rect, x: i32, y: i32) -> bool {
        x >= r.left && x < r.right && y >= r.top && y < r.bottom
    }

    /// At 150% the window is the card grown by Tauri's 16 dip margin (24 px): a click on the margin is inside it but not on the card, a click past it is outside.
    #[test]
    fn the_margin_is_inside_the_click_away_bounds() {
        let card = Rect { left: 1000, top: 500, right: 1450, bottom: 800 };
        let r = window_rect(&Placed { rect: card, side: Side::Below, target: None, rtl: false }, 1.5);
        assert_eq!(r, Rect { left: 976, top: 476, right: 1474, bottom: 824 });
        assert!(inside(r, 980, 600) && !inside(card, 980, 600));
        assert!(inside(r, 1200, 820) && !inside(card, 1200, 820));
        assert!(!inside(r, 975, 600) && !inside(r, 1200, 824));
    }
}
