//! File: crates/cue-app/src/card.rs
//! Purpose: The Card of a selected word: its lifecycle around `cue_ui`'s Card content (the entry with its notch at the word, `CARD_W` wide and as tall as its content up to `CARD_MAX_H`). The window is built hidden at the tallest card (`WindowHost`); the first layout measures the content, the Card is placed again at its own height and its window moved there, its click-away watch starts on those bounds, the host reveals it once the word's window is still in front, and only then does it fade and rise in (`popup::appear`). It never takes the keyboard: a click away closes it here, Escape, typing and the shortcut from Cue's own process (`app`).
//! Contents: edge_of — which card edge carries the notch; CardView — the view; CardView::new; settle — place at the measured height, move the window, start the watch, reveal it (or close a Card that could not be placed, moved, watched or revealed); Render — the framed Card; tests.

use std::time::Instant;

use cue_data::dictionary::book::Entry;
use cue_domain::placement::{Kind, Side, ARROW_INSET};
use cue_process::surface::Show;
use cue_runtime::log::note;
use cue_ui::dictionary::{card, framed, Edge, CARD_MAX_H, CARD_W};
use cue_ui::theme::Palette;
use gpui_kit::{Context, IntoElement, Pixels, Render, ScrollHandle, Subscription, Window};

use crate::child::{self, Look};
use crate::popup::{appear, placed, px_of, window_rect};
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

/// A Card: its number, entry (recorded in Looked Up once shown) and its view data, what it opens on (anchor, direction, the word's window); the palette; the entry's scroll; the notch once placed; whether it was settled and whether it is shown, the moment of the press (for the timing line), and what has it follow the theme.
pub struct CardView {
    id: u64,
    entry: Entry,
    view: cue_ui::dictionary::Entry,
    on: Show,
    p: Palette,
    scroll: ScrollHandle,
    notch: Option<(Edge, f32)>,
    settled: bool,
    shown: bool,
    pressed: Instant,
    _theme: Subscription,
}

impl CardView {
    /// A Card not yet placed at its height. Input: its number, the entry, what it opens on, the moment of the press and the context. Return: the view.
    pub fn new(id: u64, entry: Entry, on: Show, pressed: Instant, cx: &mut Context<Self>) -> Self {
        let p = cx.global::<Look>().palette();
        let _theme = cx.observe_global::<Look>(|card, cx| {
            card.p = cx.global::<Look>().palette();
            cx.notify();
        });
        let view = crate::views::entry(&entry);
        CardView { id, entry, view, on, p, scroll: ScrollHandle::new(), notch: None, settled: false, shown: false, pressed, _theme }
    }

    /// The content measured `height` dip: the Card is placed at that height (at most `CARD_MAX_H`), its window moved there, its notch put at the word and its click-away watch started on the window's bounds, the card grown by the transparent margin (as Tauri's `dictionary/commands.rs` `reveal`, so a click on the notch or the shadow keeps it); then the host reveals it (only while the word's window is still in front) and it goes to Looked Up (written off this thread). A Card that cannot be placed, moved, watched (it would stay up through clicks elsewhere) or revealed is closed unseen. Runs once. Input: the height, the window and the context.
    fn settle(&mut self, height: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.settled, true) {
            return;
        }
        let h = f32::from(height).clamp(1.0, CARD_MAX_H);
        let at = placed(&self.on, Kind::Card, (CARD_W, h));
        let rect = at.as_ref().map(|at| window_rect(at, self.on.scale));
        let handle = crate::platform::handle(window);
        let moved = rect.zip(handle).map(|(r, h)| cue_platform::place_window(h, r)).is_some();
        window.bounds_changed(cx);
        let watch = rect.filter(|_| moved).and_then(|r| cue_platform::watch_front(self.id, r, self.on.source, child::close));
        let kept = watch.is_some_and(|w| window_host::keep_watch(cx, self.id, w));
        let Some(at) = at.filter(|_| kept && window_host::reveal(cx, self.id, window)) else {
            note("dictionary: card closed unseen: no room, not moved, not watched or not revealed");
            return child::close(self.id);
        };
        let scale = self.on.scale;
        self.notch = edge_of(at.side).zip(at.arrow(px_of(ARROW_INSET as f32, scale)).map(|a| a as f32 / scale));
        self.shown = true;
        note(&format!("dictionary: card shown at {} ms", self.pressed.elapsed().as_millis()));
        child::record(self.entry.clone());
        cx.notify();
    }
}

impl Render for CardView {
    /// The margin, then the surface fading in once placed; until then its window is hidden, and it is laid out and measured.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let below = appear(self.id, self.shown, window, cx);
        let view = cx.entity().downgrade();
        let content = card(&self.p, &self.view, &self.scroll, move |bounds, window, cx| {
            window.defer(cx, move |window, cx| {
                let _ = view.update(cx, |card, cx| card.settle(bounds.size.height, window, cx));
            });
        });
        framed(&self.p, self.notch, content, below)
    }
}

#[cfg(test)]
mod tests {
    use cue_domain::geometry::Rect;
    use gpui_kit::{AppContext, TestAppContext};

    use super::{edge_of, CardView, Edge, Entry, Instant, Show, Side};

    /// A Card that is up takes the colours of a theme Cue sends.
    #[gpui_kit::test]
    fn a_theme_repaints_the_card(cx: &mut TestAppContext) {
        crate::child::light(cx);
        let work = Rect { left: 0, top: 0, right: 1920, bottom: 1040 };
        let pressed = std::time::SystemTime::now();
        let on = Show { word: Some("calm".into()), lines: Vec::new(), work, scale: 1.0, rtl: false, source: 0, pressed };
        let entry = Entry { key: "calm".into(), language: "English".into(), pack: "wordnet", blocks: Vec::new() };
        let card = cx.update(|cx| cx.new(|cx| CardView::new(7, entry, on, Instant::now(), cx)));
        assert!(!card.read_with(cx, |card, _| card.p.dark));
        crate::child::darken(cx);
        assert!(card.read_with(cx, |card, _| card.p.dark));
    }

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
