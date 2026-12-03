//! File: crates/cue-app/src/card.rs
//! Purpose: The Card of a selected word: its lifecycle around `cue_ui`'s Card content (the entry with its notch at the word, 300 dip wide and as tall as its content up to 320). The window is built hidden at the tallest card (`WindowHost`); the first layout measures the content, the Card is placed again at its own height and its window moved there, its click-away watch starts on those bounds, the host reveals it once the word's window is still in front, and only then does it fade and rise in (110 ms, `.float-card`). It never takes the keyboard: Escape, typing, a click away and the shortcut close it (`app`).
//! Contents: edge_of — which card edge carries the notch; CardView — the view; CardView::new; settle — place at the measured height, move the window, start the watch, reveal it (or close a Card that could not be placed, moved, watched or revealed); Render — the framed Card; tests.

use std::time::Instant;

use cue_data::dictionary::book::Entry;
use cue_domain::placement::{Anchor, Kind, Side, ARROW_INSET};
use cue_features::dictionary::{on_leave, send, Event};
use cue_lib::host;
use cue_runtime::log::note;
use cue_ui::dictionary::{card, fade_in, framed, Edge, CARD_MAX_H, CARD_W};
use cue_ui::theme::{palette, Palette};
use gpui_kit::base::motion;
use gpui_kit::{AppContext, Context, IntoElement, Pixels, Render, ScrollHandle, Window};

use crate::popup::{placed, px_of, window_rect};
use crate::window_host;

/// The edge the notch is on for the side of the text the card sits on (a card below the text points up from its top edge). Input: the side. Return: the edge, None for a centred card.
fn edge_of(side: Side) -> Option<Edge> {
    match side {
        Side::Below => Some(Edge::Top),
        Side::Above => Some(Edge::Bottom),
        Side::Right => Some(Edge::Left),
        Side::Left => Some(Edge::Right),
        Side::Centre => None,
    }
}

/// A Card: its number, entry (recorded in Looked Up once shown) and its view data, anchor, direction and the word's window; the palette; the entry's scroll; the notch once placed; whether it was settled and whether it is shown, and the moment of the press (for the timing line).
pub struct CardView {
    id: u64,
    entry: Entry,
    view: cue_ui::dictionary::Entry,
    anchor: Anchor,
    rtl: bool,
    source: isize,
    p: Palette,
    scroll: ScrollHandle,
    notch: Option<(Edge, f32)>,
    settled: bool,
    shown: bool,
    pressed: Instant,
}

impl CardView {
    /// A Card not yet placed at its height. Input: its number, the entry, the anchor, the direction with the word's window, and the moment of the press. Return: the view.
    pub fn new(id: u64, entry: Entry, anchor: Anchor, (rtl, source): (bool, isize), pressed: Instant) -> Self {
        let (mode, family, dark) = host::theme();
        let p = palette(&mode, &family, dark);
        let view = crate::views::entry(&entry);
        CardView {
            id,
            entry,
            view,
            anchor,
            rtl,
            source,
            p,
            scroll: ScrollHandle::new(),
            notch: None,
            settled: false,
            shown: false,
            pressed,
        }
    }

    /// The content measured `height` dip: the Card is placed at that height (at most 320), its window moved there, its notch put at the word and its click-away watch started on the window's bounds, the card grown by the transparent margin (as Tauri's `dictionary/commands.rs` `reveal`, so a click on the notch or the shadow keeps it); then the host reveals it (only while the word's window is still in front) and it goes to Looked Up (written off this thread). A Card that cannot be placed, moved, watched (it would stay up through clicks elsewhere) or revealed is closed unseen. Runs once. Input: the height, the window and the context.
    fn settle(&mut self, height: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.settled, true) {
            return;
        }
        let h = f32::from(height).clamp(1.0, CARD_MAX_H);
        let at = placed(&self.anchor, Kind::Card, (CARD_W, h), self.rtl);
        let rect = at.as_ref().map(|at| window_rect(at, self.anchor.scale));
        let handle = crate::platform::handle(window);
        let moved = rect.zip(handle).map(|(r, h)| cue_platform::place_window(h, r)).is_some();
        window.bounds_changed(cx);
        let watch = rect.filter(|_| moved).and_then(|r| cue_platform::watch_front(self.id, r, self.source, on_leave));
        let kept = watch.is_some_and(|w| window_host::keep_watch(cx, self.id, w));
        let Some(at) = at.filter(|_| kept && window_host::reveal(cx, self.id, window)) else {
            note("dictionary: card closed unseen: no room, not moved, not watched or not revealed");
            return send(Event::Close(self.id));
        };
        let scale = self.anchor.scale;
        self.notch = edge_of(at.side).zip(at.arrow(px_of(ARROW_INSET as f32, scale)).map(|a| a as f32 / scale));
        self.shown = true;
        note(&format!("dictionary: card shown at {} ms", self.pressed.elapsed().as_millis()));
        let entry = self.entry.clone();
        cx.background_spawn(async move { host::dictionary::record(&entry) }).detach();
        cx.notify();
    }
}

impl Render for CardView {
    /// The margin, then the surface fading in once placed; until then it is laid out invisibly and measured.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = motion::transition("card-in", if self.shown { 1.0_f32 } else { 0.0 }, fade_in(), window, cx);
        let view = cx.entity().downgrade();
        let content = card(&self.p, &self.view, &self.scroll, move |bounds, window, cx| {
            window.defer(cx, move |window, cx| {
                let _ = view.update(cx, |card, cx| card.settle(bounds.size.height, window, cx));
            });
        });
        framed(&self.p, true, self.notch, content, shown)
    }
}

#[cfg(test)]
mod tests {
    use super::{edge_of, Edge, Side};

    /// A card below the text points up, above it points down, beside it points sideways; a centred card has no notch.
    #[test]
    fn the_side_picks_the_edge() {
        assert_eq!(edge_of(Side::Below), Some(Edge::Top));
        assert_eq!(edge_of(Side::Above), Some(Edge::Bottom));
        assert_eq!(edge_of(Side::Right), Some(Edge::Left));
        assert_eq!(edge_of(Side::Left), Some(Edge::Right));
        assert_eq!(edge_of(Side::Centre), None);
    }
}
