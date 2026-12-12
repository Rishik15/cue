//! File: crates/cue-app/src/popup.rs
//! Purpose: The dictionary's windows, a Card or the Search window, opened through the WindowHost beside their anchor and destroyed on close, so idle keeps no window, view or pack connection. Placement is cue_domain's (`placement`): sizes in dip become physical pixels at the anchor monitor's scale, and the window is the placed card grown by the transparent margin.
//! Contents: phase — a timing line of a press; px_of / placed — the placement of a card of a size on an anchor; window_rect — the window round a placed card (a Card's click-away bounds); RISE / SINK / appear — how a window's surface comes and goes; open_card / open_search — build each through the host.

use std::time::Instant;

use std::sync::Arc;

use cue_data::dictionary::book::{Book, Entry};
use cue_data::dictionary::looked_up::Recent;
use cue_domain::geometry::Rect;
use cue_domain::placement::{self, Kind, Placed, Request};
use cue_process::surface::Show;
use cue_runtime::log::note;
use gpui_kit::{App, AppContext, Window};

use cue_ui::dictionary::{CARD_MAX_H, CARD_W, MARGIN, SEARCH_H, SEARCH_W};
use cue_ui::motion::{animate, SURFACE_IN, SURFACE_OUT};

use crate::card::CardView;
use crate::child;
use crate::search::SearchView;
use crate::window_host::{self, WindowSpec};

/// How far a window rises as it opens, and sinks as it closes (dip).
const RISE: f32 = 4.0;
const SINK: f32 = 2.0;

/// A dip length as physical pixels at a scale. Input: the length and the scale. Return: the pixels, at least 1.
pub fn px_of(dip: f32, scale: f32) -> i32 {
    placement::to_px(f64::from(dip), f64::from(scale)).unwrap_or(1)
}

/// Where a card of `w` by `h` dip goes on the anchor it opens on: beside its first line as `kind` places it, centred when the anchor has no line. Input: what the window opens on, the kind and the size in dip. Return: the placement, None when there is no room.
pub fn placed(a: &Show, kind: Kind, (w, h): (f32, f32)) -> Option<Placed> {
    let scale = f64::from(a.scale);
    let size = (px_of(w, a.scale), px_of(h, a.scale));
    if a.lines.is_empty() {
        return placement::centred(a.work, size, scale);
    }
    placement::place(&Request { lines: &a.lines, kind, work: a.work, size, scale, rtl: a.rtl })
}

/// The window round a placed card: the card grown by the transparent margin (Tauri's `MARGIN` at the scale, `placement::grown`); a Card's click-away watch runs on it. Input: the placement and the scale. Return: the rectangle in physical pixels.
pub fn window_rect(p: &Placed, scale: f32) -> Rect {
    placement::grown(p.rect, px_of(MARGIN, scale))
}

/// Fades window `id` and moves its surface as far as it has come: once shown it fades in (from the opacity of the fading window it replaced, if any) while its surface rises `RISE` to its place, and once closing it fades out while that sinks `SINK`, each from where it is on screen; a window faded out is ended after that last frame was drawn (`child::faded`), and one Windows refuses to fade or make opaque at once (`window_host::paint`). The compositor fades the window as one picture (`platform::fade`); the distance is whole device pixels, so everything in the surface moves as one. GPUI scales no element, so the design's scale is left out. Input: the generation, whether it is shown, the window and the app. Return: how far below its place the surface stands in dip, for `framed`.
pub fn appear(id: u64, shown: bool, window: &mut Window, cx: &mut App) -> f32 {
    let (leaving, start) = (window_host::leaving(cx, id), window_host::opacity(cx, id));
    let (spec, opacity, below) = match (leaving, shown) {
        (true, _) => (SURFACE_OUT, 0.0, SINK),
        (false, true) => (SURFACE_IN, 1.0, 0.0),
        (false, false) => (SURFACE_IN, start, RISE * (1.0 - start)),
    };
    let at = animate("appear", opacity, spec, window, cx);
    let below = animate("rise", below, spec, window, cx);
    if shown && !window_host::paint(cx, id, at, window) {
        if leaving {
            child::faded(cx, id);
        } else {
            child::dismiss(cx, id);
        }
    } else if leaving && at == 0.0 {
        window.on_next_frame(move |_, cx| child::faded(cx, id));
    }
    let scale = window.scale_factor();
    (below * scale).round() / scale
}

/// Logs how long after the press a step of an open was reached (`gpui: <step> at N ms`), so each phase of a press can be timed from the log. Input: the step and the moment of the press.
pub fn phase(step: &str, pressed: Instant) {
    note(&format!("gpui: {step} at {} ms", pressed.elapsed().as_millis()));
}

/// Builds Card `id` of a word hidden, placed first at the tallest card; the view measures its content, moves the window to its own height, starts its click-away watch and has the host reveal it (`CardView::settle`). It never takes the keyboard. Input: the app, its number, the entry, what it opens on and the moment of the press. Return: whether it was built; a failure is logged.
pub fn open_card(cx: &mut gpui_kit::App, id: u64, entry: Entry, show: Show, pressed: Instant) -> bool {
    let Some(first) = placed(&show, Kind::Card, (CARD_W, CARD_MAX_H)) else {
        note("dictionary: no room for the card");
        return false;
    };
    let spec = WindowSpec::card(window_rect(&first, show.scale), (show.work, show.scale), show.source);
    let built = window_host::open(cx, id, spec, |_, cx| cx.new(|cx| CardView::new(id, entry, show, pressed, cx)));
    if built.is_some() {
        phase("window built", pressed);
    }
    built.is_some()
}

/// Builds Search window `id` hidden at its fixed size (`SEARCH_W` by `SEARCH_H`) beside the anchor (centred when there is none), then reveals it and has it take the keyboard (`window_host::take_keyboard`); the answer goes to the view (`SearchView::answer`: once it has the keyboard it starts cue_platform's click-away watch on the card's bounds, a refusal closes it). A window that may not be revealed (the app left the front) is never seen: its generation is over (`child::gone`). Input: the app, its number, what it opens on, the recent words with the installed packs and the moment of the press. Return: whether it was shown; a failure is logged.
pub fn open_search(cx: &mut gpui_kit::App, id: u64, show: Show, words: (Vec<Recent>, Arc<Book>), pressed: Instant) -> bool {
    let Some(at) = placed(&show, Kind::Search, (SEARCH_W, SEARCH_H)) else {
        note("dictionary: no room for the search window");
        return false;
    };
    let spec = WindowSpec::search(window_rect(&at, show.scale), (show.work, show.scale), show.source);
    let Some((window, view)) =
        window_host::open(cx, id, spec, |window, cx| cx.new(|cx| SearchView::new(id, words, (at.rect, show.source), pressed, window, cx)))
    else {
        return false;
    };
    phase("window built", pressed);
    let view = view.downgrade();
    let answer = move |answer, cx: &mut gpui_kit::App| {
        let _ = view.update(cx, |view, cx| view.answer(answer, cx));
    };
    let revealed =
        window.update(cx, |_, window, cx| window_host::reveal(cx, id, window) && window_host::take_keyboard(cx, id, window, answer));
    revealed.unwrap_or(false)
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
