//! File: crates/cue-ui/src/kit/scroll.rs
//! Purpose: The plain scroll area: a fixed-height column that scrolls its rows, with a 4 dip scrollbar thumb 4 dip in from the right that exists only while the content overflows, and no fades. (The lookup list is the one scroll area with fades, `lookup.rs`.)
//! Contents: ScrollArea — the component and its builder; ScrollArea::render.

use gpui_kit::base::{Scrollbar, ScrollbarMode};
use gpui_kit::{
    div, px, AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, ScrollHandle,
    StatefulInteractiveElement, Styled, Window,
};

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
    /// The rows in a scrolling column and over them the thumb (4 dip wide, 4 dip in, round, the strong line), which the scroll kit draws only while the rows are taller than the area.
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let thumb = self.tokens.line_strong;
        let column =
            div().id(self.id.clone()).size_full().flex().flex_col().overflow_y_scroll().track_scroll(&self.handle).children(self.rows);
        let bar = Scrollbar::vertical(&self.handle)
            .id((self.id, "bar"))
            .mode(ScrollbarMode::Always)
            .viewport_from_layout()
            .styles(move |s| s.track(|t| t.width(px(12.0))).thumb(move |t| t.bg(thumb).width(px(4.0)).inset(px(4.0)).radius(px(2.0))));
        div().relative().h(px(self.height)).child(column).child(div().absolute().inset_0().child(bar))
    }
}
