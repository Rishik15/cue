//! File: crates/cue-ui/src/kit/layout.rs
//! Purpose: The settings layout of the design (Artifact v19): a section is a 12 px muted heading over a card group of rows; a row is at least 60 high with 12 and 16 dip padding, its title (14, 500) and hint (12, muted, at most 52 characters wide) at the left and its control at the right in a fixed 224 dip column (a shortcut's is as wide as its keys, at most 70 percent), a hairline between rows.
//! Contents: ROW_MIN / CONTROL / FIT_SHARE / LIST_HEIGHT — the measures; Row — one row and its builder; group — the card group; rows — a group of rows; section — a heading over its content; inline — controls in a line; list_row — a word of a scrolling list; page — the scrolling page the sections stand on; tests.

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    div, px, relative, AnyElement, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, ScrollHandle, SharedString, Stateful,
    StatefulInteractiveElement, Styled,
};

use super::style::{shadow, BODY, HINT_WIDTH, LIST_INSET, SMALL, TEXT_COLUMN, TITLE};
use crate::tokens::Tokens;

/// A row is at least this high (dip).
const ROW_MIN: f32 = 60.0;
/// The fixed control column of a row (dip).
const CONTROL: f32 = 224.0;
/// The most of a row a shortcut's column may take.
const FIT_SHARE: f32 = 0.7;
/// The height of the list of words (dip).
pub const LIST_HEIGHT: f32 = 132.0;
/// A page's padding and the gap between its sections (dip).
const PAGE: f32 = 24.0;
/// The gap between controls in a line (dip).
const GAP: f32 = 8.0;

/// One row: its title, its hint (none for a bare setting), its control and whether the control sits in a column as wide as its content.
pub struct Row {
    title: SharedString,
    hint: Option<SharedString>,
    control: AnyElement,
    fit: bool,
}

impl Row {
    /// A row. Input: the title and the control. Return: the row, with no hint and the fixed control column.
    pub fn new(title: impl Into<SharedString>, control: impl IntoElement) -> Self {
        Row { title: title.into(), hint: None, control: control.into_any_element(), fit: false }
    }

    /// Adds the hint under the title. Input: the hint. Return: the row.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Lets the control column be as wide as its content, at most 70 percent. Return: the row.
    pub fn fit(mut self) -> Self {
        self.fit = true;
        self
    }

    /// The row as an element: its text, its control and, unless it is the first, the hairline above it. Input: the tokens and whether it is first. Return: the element.
    fn render(self, t: &Tokens, first: bool) -> Div {
        let title = div().text_size(px(TITLE)).line_height(px(20.0)).font_weight(FontWeight::MEDIUM).child(self.title);
        let text =
            div().flex().flex_col().flex_1().min_w_0().when(self.hint.is_none(), |d| d.min_h(px(36.0)).justify_center()).child(title);
        let text = text.children(
            self.hint.map(|h| div().max_w(px(HINT_WIDTH)).text_size(px(SMALL)).line_height(px(16.0)).text_color(t.muted).child(h)),
        );
        let control = div().flex().flex_none().justify_end().min_w_0().when(!self.fit, |d| d.pt(px(2.0))).child(self.control);
        div()
            .relative()
            .flex()
            .items_start()
            .justify_between()
            .gap(px(16.0))
            .min_h(px(ROW_MIN))
            .px(px(16.0))
            .py(px(12.0))
            .when(!first, |d| d.child(div().absolute().top_0().left(px(16.0)).right(px(16.0)).h(px(1.0)).bg(t.line)))
            .child(text)
            .child(if self.fit { control.max_w(relative(FIT_SHARE)) } else { control.w(px(CONTROL)) })
    }
}

/// A card group: the card's fill, 12 dip corners, a 1 dip ring and a lit top edge, holding its children in a column. Input: the tokens. Return: the empty group.
pub fn group(t: &Tokens) -> Div {
    div().flex().flex_col().bg(t.card).rounded(px(12.0)).border_1().border_color(t.line).shadow(vec![shadow(t.hi, 1.0, 0.0, 0.0, true)])
}

/// A group of rows. Input: the tokens and the rows. Return: the group.
pub fn rows(t: &Tokens, rows: Vec<Row>) -> Div {
    group(t).children(rows.into_iter().enumerate().map(|(i, r)| r.render(t, i == 0)))
}

/// A section: the heading (12, 500, muted, 4 dip in) 8 dip over its content. Input: the tokens, the heading and the content. Return: the element.
pub fn section(t: &Tokens, heading: impl Into<SharedString>, content: impl IntoElement) -> impl IntoElement {
    let title = div().px(px(4.0)).text_size(px(SMALL)).line_height(px(16.0)).font_weight(FontWeight::MEDIUM).text_color(t.muted);
    div().flex().flex_col().gap(px(8.0)).child(title.child(heading.into())).child(content)
}

/// Controls side by side, 8 dip apart and centred. Input: the controls. Return: the line.
pub fn inline(controls: impl IntoIterator<Item = impl IntoElement>) -> Div {
    div().flex().items_center().gap(px(GAP)).children(controls)
}

/// A word of a scrolling list: 32 high and never shrunk, padding that, with the list's inset, makes the 16 dip text column, the word and its muted meta. Input: the tokens, the word and the meta. Return: the row.
pub fn list_row(t: &Tokens, word: impl Into<SharedString>, meta: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(GAP))
        .h(px(32.0))
        .px(px(TEXT_COLUMN - LIST_INSET))
        .rounded(px(8.0))
        .child(word.into())
        .child(div().text_size(px(SMALL)).text_color(t.muted).child(meta.into()))
}

/// The page of a window: the window's colour, Inter at body size, scrolling when the window is shorter, its sections 24 dip apart inside 24 dip of padding. Input: the tokens, its scroll handle and the sections. Return: the page.
pub fn page(t: &Tokens, handle: &ScrollHandle, sections: impl IntoIterator<Item = impl IntoElement>) -> Stateful<Div> {
    let column = div().flex().flex_col().gap(px(PAGE)).p(px(PAGE)).children(sections);
    div()
        .id("page")
        .size_full()
        .bg(t.bg)
        .text_color(t.ink)
        .font_family("Inter")
        .text_size(px(BODY))
        .line_height(px(18.0))
        .overflow_y_scroll()
        .track_scroll(handle)
        .child(column)
}

#[cfg(test)]
mod tests {
    use super::{CONTROL, FIT_SHARE, ROW_MIN};
    use crate::kit::style::HINT_WIDTH;

    /// The measures are the design's: a 60 high row, a 224 control column, a shortcut at most 70 percent, a hint of 52 zeros of Inter 12.
    #[test]
    fn the_measures_are_the_designs() {
        assert_eq!((ROW_MIN, CONTROL, FIT_SHARE), (60.0, 224.0, 0.7));
        assert!((HINT_WIDTH - 52.0 * 1292.0 / 2048.0 * 12.0).abs() < 1e-3);
    }
}
