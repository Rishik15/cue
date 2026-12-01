//! File: card.rs
//! Purpose: The Card of a selected word in GPUI: the entry's layout (`entry`) on the surface with its notch at the word, 300 dip wide and as tall as its content up to 320. The window is built at the tallest card; the first layout measures the content, the Card is placed again at its own height and its window moved there, its click-away watch starts on those bounds, and only then does it fade and rise in (110 ms, `.float-card`). It never takes the keyboard: Escape, typing, a click away and the shortcut close it (`app`).
//! Contents: CardView — the view; CardView::new; settle — place at the measured height, move the window, start the watch, show (or close a Card that could not be placed, moved or watched, or whose app left the front); Render — the surface with its fade.

use std::time::{Duration, Instant};

use cue_lib::host::dictionary::Entry;
use cue_lib::host::{self, Anchor, Kind, ARROW_INSET};
use gpui_kit::base::{motion, ElementExt, Transition};
use gpui_kit::{div, px, AppContext, Context, IntoElement, ParentElement, Pixels, Render, ScrollHandle, Styled, Window};

use crate::events::{on_leave, send, Event};
use crate::popup::{placed, px_of, window_rect, Popup};
use crate::surface::{edge_of, surface, Edge, CARD_MAX_H, CARD_W, MARGIN};
use crate::theme::{palette, Palette};

/// The open and rise of a shown surface: 110 ms on `.float-card`'s curve (cubic-bezier(0.2, 0.8, 0.2, 1)).
pub fn fade_in() -> Transition {
    let curve = gpui_kit::base::Easing::cubic_bezier(0.2, 0.8, 0.2, 1.0).ok();
    curve.into_iter().fold(Transition::new(Duration::from_millis(110)), Transition::easing)
}

/// A Card: its number, entry, anchor, direction and the word's window; the palette; the entry's scroll; the notch once placed; whether it was settled and whether it is shown, and the moment of the press (for the timing line).
pub struct CardView {
    id: u64,
    entry: Entry,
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
        let scroll = ScrollHandle::new();
        CardView { id, entry, anchor, rtl, source, p, scroll, notch: None, settled: false, shown: false, pressed }
    }

    /// The content measured `height` dip: the Card is placed at that height (at most 320), its window moved there, its notch put at the word and its click-away watch started on the card's own bounds (a click on the transparent margin round it is outside); then, if the word's window is still in front, it is shown and goes to Looked Up (written off this thread). A Card that cannot be placed, moved or watched (it would stay up through clicks elsewhere), or whose app left the front, is closed unseen. Runs once. Input: the height, the window and the context.
    fn settle(&mut self, height: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.settled, true) {
            return;
        }
        let h = f32::from(height).clamp(1.0, CARD_MAX_H);
        let at = placed(&self.anchor, Kind::Card, (CARD_W, h), self.rtl);
        let rect = at.as_ref().map(|at| window_rect(at, self.anchor.scale));
        let moved = rect.is_some_and(|r| crate::platform::set_bounds(window, r));
        let watch = at.as_ref().filter(|_| moved).and_then(|at| host::watch_front(self.id, at.rect, self.source, on_leave));
        let (Some(at), Some(watch)) = (at.filter(|_| host::in_front(self.source)), watch) else {
            host::note("dictionary: card closed unseen: no room, not moved, not watched or the app left the front");
            return send(Event::Close(self.id));
        };
        let scale = self.anchor.scale;
        self.notch = edge_of(at.side).zip(at.arrow(px_of(ARROW_INSET as f32, scale)).map(|a| a as f32 / scale));
        if let Some(open) = cx.default_global::<Popup>().open.as_mut().filter(|o| o.id == self.id) {
            open.watch = Some(watch);
        }
        self.shown = true;
        host::note(&format!("dictionary: card shown at {} ms", self.pressed.elapsed().as_millis()));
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
        let content =
            gpui_kit::base::v_flex().w(px(CARD_W)).max_h(px(CARD_MAX_H)).child(crate::entry::entry(&self.p, &self.entry, &self.scroll));
        let measured = content.on_prepaint(move |bounds, window, cx| {
            window.defer(cx, move |window, cx| {
                let _ = view.update(cx, |card, cx| card.settle(bounds.size.height, window, cx));
            });
        });
        div()
            .size_full()
            .p(px(MARGIN))
            .font_family("Inter")
            .child(surface(&self.p, true, self.notch, measured).opacity(shown).mt(px((1.0 - shown) * 3.0)))
    }
}
