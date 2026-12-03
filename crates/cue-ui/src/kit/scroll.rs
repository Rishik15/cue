//! File: crates/cue-ui/src/kit/scroll.rs
//! Purpose: The plain scroll area: a fixed-height column that scrolls its rows, with a 4 dip scrollbar thumb 4 dip in from the right that exists only while the content overflows, and the dictionary's 28 dip fades (`dictionary::list_fade`) at the top and the bottom while more rows are beyond them.
//! Contents: ScrollArea — the component and its builder; ScrollArea::render; the laid-out fade test.

use gpui_kit::base::{Scrollbar, ScrollbarMode};
use gpui_kit::{
    div, px, AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, ScrollHandle,
    StatefulInteractiveElement, Styled, Window,
};

use super::style::{LIST_INSET, TEXT_COLUMN};
use crate::dictionary::list_fade;
use crate::tokens::Tokens;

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
    /// The rows in a scrolling column inset 4 dip at the left and the bottom and 16 at the right, where the scrollbar stands, and over them the fade and the thumb (4 dip wide, 4 dip in, round, the strong line), which the scroll kit draws only while the rows are taller than the area.
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let thumb = self.tokens.line_strong;
        let column = div()
            .id(self.id.clone())
            .size_full()
            .flex()
            .flex_col()
            .pl(px(LIST_INSET))
            .pr(px(TEXT_COLUMN))
            .pb(px(LIST_INSET))
            .overflow_y_scroll()
            .track_scroll(&self.handle)
            .children(self.rows);
        let bar = Scrollbar::vertical(&self.handle)
            .id((self.id, "bar"))
            .mode(ScrollbarMode::Always)
            .viewport_from_layout()
            .styles(move |s| s.track(|t| t.width(px(12.0))).thumb(move |t| t.bg(thumb).width(px(4.0)).inset(px(4.0)).radius(px(2.0))));
        div()
            .relative()
            .h(px(self.height))
            .child(column)
            .child(list_fade(self.tokens.card, &self.handle, true))
            .child(div().absolute().inset_0().child(bar))
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{div, point, px, Context, IntoElement, Render, ScrollHandle, Styled, TestAppContext, Window};

    use super::ScrollArea;
    use crate::dictionary::beyond;
    use crate::tokens::tokens;

    /// A window holding twelve 40 dip rows in a 120 dip scroll area.
    struct Probe {
        handle: ScrollHandle,
    }

    impl Render for Probe {
        /// The scroll area with its twelve rows.
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let t = tokens("dark", "Inter", true);
            (0..12).fold(ScrollArea::new("probe", &self.handle, 120.0, t), |a, _| a.row(div().h(px(40.0)).flex_none()))
        }
    }

    /// Which fades the laid-out area asks for at its start (bottom only), in the middle (both) and at its end (top only).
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
    }
}
