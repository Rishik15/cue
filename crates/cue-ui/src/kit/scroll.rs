//! File: crates/cue-ui/src/kit/scroll.rs
//! Purpose: The app's one scrollbar and the plain scroll area. The scrollbar is an overlay thumb `SCROLLBAR_W` wide, fully round, `SCROLLBAR_INSET` in from the right edge, at least 24 long, in the theme's muted at 70 %, drawn only while the content overflows; the Search list, the Entry, the Card and the kit's lists all use it and none sets its own width or inset. The scroll area is a fixed-height column of rows with that scrollbar and the dictionary's 28 dip fades (`dictionary::fades`) at the top and the bottom while more rows are beyond them; its content padding never depends on the thumb.
//! Contents: SCROLLBAR_W / SCROLLBAR_INSET — the thumb's width and right inset; THUMB_END / THUMB_MIN — its inset from each end and its least length; scrollbar — the overlay; ScrollArea — the component and its builder; ScrollArea::render; the laid-out fade and thumb tests.

use gpui_kit::base::{Scrollbar, ScrollbarMode};
use gpui_kit::{
    div, px, AnyElement, App, Div, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, RenderOnce, ScrollHandle,
    StatefulInteractiveElement, Styled, Window,
};

use super::style::LIST_INSET;
use crate::dictionary::fades;
use crate::tokens::Tokens;

/// The scrollbar thumb's width, and how far its right side is in from the scroll area's right edge (dip).
pub const SCROLLBAR_W: f32 = 2.0;
pub const SCROLLBAR_INSET: f32 = 7.0;
/// How far the thumb stays in from each end of the scroll area, and its least length (dip).
const THUMB_END: f32 = 4.0;
const THUMB_MIN: f32 = 24.0;

/// The one scrollbar: a `SCROLLBAR_W` round thumb in `colour`, its right side `SCROLLBAR_INSET` in from the area's right edge and `THUMB_END` from each end, at least `THUMB_MIN` long, shown only while the content is taller than its area. The kit keeps one inset for the track's side and both ends and adds both ends to the thumb's minimum, so the overlay stands `SCROLLBAR_INSET - THUMB_END` in from the right. Input: the element's name, the scroll handle and the thumb's colour. Return: the overlay, to lay over a relative scroll area.
pub(crate) fn scrollbar(id: impl Into<ElementId>, scroll: &ScrollHandle, colour: Hsla) -> Div {
    div().absolute().top_0().bottom_0().left_0().right(px(SCROLLBAR_INSET - THUMB_END)).child(
        Scrollbar::vertical(scroll).id(id).mode(ScrollbarMode::Always).viewport_from_layout().styles(move |s| {
            s.track(|t| t.width(px(2.0 * THUMB_END + SCROLLBAR_W))).thumb(move |t| {
                t.bg(colour)
                    .width(px(SCROLLBAR_W))
                    .inset(px(THUMB_END))
                    .radius(px(SCROLLBAR_W / 2.0))
                    .min_length(px(THUMB_MIN + 2.0 * THUMB_END))
            })
        }),
    )
}

/// A plain scroll area: its id, its scroll handle, its height, its rows and the tokens.
#[derive(IntoElement)]
pub struct ScrollArea {
    id: ElementId,
    handle: ScrollHandle,
    height: f32,
    rows: Vec<AnyElement>,
    tokens: Tokens,
}

impl ScrollArea {
    /// A scroll area. Input: its id, its handle (kept by the owner so the scroll survives a redraw), its height in dip and the tokens. Return: the area, with no rows.
    pub fn new(id: impl Into<ElementId>, handle: &ScrollHandle, height: f32, tokens: Tokens) -> Self {
        ScrollArea { id: id.into(), handle: handle.clone(), height, rows: Vec::new(), tokens }
    }

    /// Adds a row. Input: the element. Return: the area.
    pub fn row(mut self, row: impl IntoElement) -> Self {
        self.rows.push(row.into_any_element());
        self
    }
}

impl RenderOnce for ScrollArea {
    /// The rows in a scrolling column inset `LIST_INSET` at the sides and the bottom, and over them the fades and the one scrollbar.
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let column = div()
            .id(self.id.clone())
            .size_full()
            .flex()
            .flex_col()
            .px(px(LIST_INSET))
            .pb(px(LIST_INSET))
            .overflow_y_scroll()
            .track_scroll(&self.handle)
            .children(self.rows);
        div().relative().h(px(self.height)).child(column).child(fades(self.tokens.card, &self.handle, 0.0)).child(scrollbar(
            (self.id, "bar"),
            &self.handle,
            self.tokens.scrollbar,
        ))
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{div, point, px, Background, Context, IntoElement, ParentElement, Render, ScrollHandle, Styled, TestAppContext, Window};

    use super::{ScrollArea, SCROLLBAR_INSET, SCROLLBAR_W};
    use crate::dictionary::beyond;
    use crate::tokens::tokens;

    /// A window holding twelve 40 dip rows in a 120 dip scroll area, 200 wide.
    struct Probe {
        handle: ScrollHandle,
    }

    impl Render for Probe {
        /// The scroll area with its twelve rows.
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let t = tokens("dark", "Inter", true);
            div()
                .w(px(200.0))
                .flex()
                .flex_col()
                .child((0..12).fold(ScrollArea::new("probe", &self.handle, 120.0, t), |a, _| a.row(div().h(px(40.0)).flex_none())))
        }
    }

    /// Which fades the laid-out area asks for at its start (bottom only), in the middle (both) and at its end (top only); its thumb is the one scrollbar, `SCROLLBAR_W` wide and `SCROLLBAR_INSET` in from the right.
    #[gpui_kit::test]
    fn the_fades_follow_the_laid_out_scroll(cx: &mut TestAppContext) {
        let handle = ScrollHandle::new();
        let seen = handle.clone();
        let (_, cx) = cx.add_window_view(move |_, _| Probe { handle: seen });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let max = f32::from(handle.max_offset().y);
        assert!(max > 0.0, "the rows laid out {max} dip beyond the area");
        for (at, want) in [(0.0, (false, true)), (max / 2.0, (true, true)), (max, (true, false))] {
            handle.set_offset(point(px(0.0), px(-at)));
            assert_eq!(beyond(-f32::from(handle.offset().y), max), want, "at {at} of {max}");
        }
        let colour = Background::from(tokens("dark", "Inter", true).scrollbar);
        for _ in 0..2 {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        }
        let thumb = cx.update(|window, _| {
            let q = window.painted_quads().into_iter().find(|q| q.background == colour).expect("a thumb");
            let dip = |v: gpui_kit::ScaledPixels| v.as_f32() / window.scale_factor();
            (dip(q.bounds.origin.x), dip(q.bounds.bottom_right().x))
        });
        assert_eq!(thumb, (200.0 - SCROLLBAR_INSET - SCROLLBAR_W, 200.0 - SCROLLBAR_INSET));
    }
}
