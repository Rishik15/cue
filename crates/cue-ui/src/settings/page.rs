//! File: crates/cue-ui/src/settings/page.rs
//! Purpose: A settings page's parts (Tauri's Page, Section, Card and Row, refined by Artifact "Cue Settings shell"): the page column `PAGE_X` in from the content area's sides with `SECTION_GAP` between sections; a section's heading (12/16 semibold, muted) on the text column `HEADING_GAP` above its card; the card (`CARD_R`, the card colour and its edge shadows); rows `ROW_PAD` in from the card's edges and at least `ROW_MIN` high, the label over its hint `LABEL_GAP` apart on the text column and the control ending on the trailing edge (under the label on a row too narrow for both), a hairline from the text column to the trailing edge between rows.
//! Contents: column — the page's sections; section — a heading and its card; card — rows divided by hairlines; row — a label, its hint and its control; stacked — a label over a wide control (the theme gallery); label — a row's text.

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{div, px, AnyElement, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled};

use super::grid::{
    CARD_R, CONTROL_GAP, GALLERY_GAP, HAIR, HEADING_GAP, HINT, HINT_LH, LABEL, LABEL_GAP, LABEL_LH, LABEL_MIN, PAGE_BOTTOM, PAGE_TOP,
    PAGE_X, ROW_MIN, ROW_PAD, SECTION_GAP,
};
use super::skin::Skin;
use super::surface::surface;
use crate::kit::HINT_WIDTH;

/// The page: its sections in a column `PAGE_X` in from each side, `PAGE_TOP` from the top and `PAGE_BOTTOM` above the end. Input: the sections. Return: the column.
pub fn column(sections: Vec<AnyElement>) -> Div {
    div().flex().flex_col().gap(px(SECTION_GAP)).px(px(PAGE_X)).pt(px(PAGE_TOP)).pb(px(PAGE_BOTTOM)).children(sections)
}

/// A section: its heading on the text column, then its card. Input: the heading (None for the page's first, untitled section), the card and the skin. Return: the section.
pub fn section(title: Option<&'static str>, card: Div, s: &Skin) -> AnyElement {
    let heading = title.map(|t| {
        div().px(px(ROW_PAD)).text_size(px(HINT)).line_height(px(HINT_LH)).font_weight(FontWeight::SEMIBOLD).text_color(s.muted).child(t)
    });
    div().flex().flex_col().gap(px(HEADING_GAP)).children(heading).child(card).into_any_element()
}

/// A card: its rows on the card colour, a hairline from the text column to the trailing edge above every row but the first. Input: the rows and the skin. Return: the card.
pub fn card(rows: Vec<AnyElement>, s: &Skin) -> Div {
    let rows = rows.into_iter().enumerate().map(|(i, row)| {
        div()
            .relative()
            .when(i > 0, |d| d.child(div().absolute().top_0().left(px(ROW_PAD)).right(px(ROW_PAD)).h(px(HAIR)).bg(s.line)))
            .child(row)
    });
    div().flex().flex_col().rounded(px(CARD_R)).child(surface(CARD_R, s.card, s.card_shadow.clone())).children(rows)
}

/// A row: its label and hint on the text column and its control ending on the trailing edge, centred on each other; on a row too narrow to leave the label `LABEL_MIN`, the control goes under it on the text column, `GALLERY_GAP` below, so the label's words never break. Input: the label, the hint, the control and the skin. Return: the row.
pub fn row(name: &'static str, hint: Option<SharedString>, control: impl IntoElement, s: &Skin) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_x(px(CONTROL_GAP))
        .gap_y(px(GALLERY_GAP))
        .p(px(ROW_PAD))
        .min_h(px(ROW_MIN))
        .child(label(name, hint, s).flex_grow_1().flex_basis(px(LABEL_MIN)))
        .child(div().flex_none().child(control))
        .into_any_element()
}

/// A row whose control is as wide as the row and sits under its label (the theme gallery). Input: the label, the control and the skin. Return: the row.
pub fn stacked(name: &'static str, control: impl IntoElement, s: &Skin) -> AnyElement {
    div().flex().flex_col().p(px(ROW_PAD)).min_h(px(ROW_MIN)).child(label(name, None, s)).child(control).into_any_element()
}

/// A row's text: the label (13/18, ink) over its hint (12/16, muted, at most 52 characters wide) `LABEL_GAP` apart. Input: the label, the hint and the skin. Return: the text.
fn label(name: &'static str, hint: Option<SharedString>, s: &Skin) -> Div {
    let hint = hint.map(|h| div().max_w(px(HINT_WIDTH)).text_size(px(HINT)).line_height(px(HINT_LH)).text_color(s.muted).child(h));
    div()
        .flex()
        .flex_col()
        .gap(px(LABEL_GAP))
        .min_w_0()
        .text_size(px(LABEL))
        .line_height(px(LABEL_LH))
        .font_weight(s.text)
        .text_color(s.ink)
        .child(name)
        .children(hint)
}
