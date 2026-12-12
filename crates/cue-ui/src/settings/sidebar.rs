//! File: crates/cue-ui/src/settings/sidebar.rs
//! Purpose: The Settings window's sidebar (Tauri's Sidebar and SearchResults, refined by Artifact "Cue Settings shell"; the page list comes with the pages): `SIDEBAR` wide on the sidebar colour with a hairline at its right edge; the search field `FIELD_M` in from the top and sides, the deep well (`Skin::field`, its line and inner shadow; no change on hover or focus) holding the magnifier, the live text field and, once something is typed, a clear button; under it, while there is a query, the results: each matching page with its matching settings indented under it, the matched letters marked in the accent, the highlighted result filled, or "No settings match". The results scroll under the app's one scrollbar.
//! Contents: Result — one result as drawn; Event — what the sidebar reports; Sidebar — the component and its builder; Sidebar::render; field; results; result — one row; marked — a label with its match marked.

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    div, px, AnyElement, App, Div, ElementId, InteractiveElement, IntoElement, MouseButton, ParentElement, RenderOnce, Role, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Window,
};

use super::grid::{
    CLEAR, EMPTY_X, FIELD_GAP, FIELD_H, FIELD_M, FIELD_PAD, FIELD_R, GROUP_GAP, HAIR, HINT, HINT_LH, LABEL, LABEL_LH, MARK_H, MARK_R,
    RESULTS_TOP, RESULTS_X, RESULT_H, RESULT_INDENT, RESULT_PAD, RESULT_R, SIDEBAR, TILE, TILE_R, TILE_SMALL,
};
use super::skin::Skin;
use crate::glyphs::{icon, Icon};
use crate::kit::interact::On;
use crate::kit::scrollbar;

/// One result as the sidebar draws it: its label split around the match (before, match, after), whether it is a setting under its page, and whether it is the highlighted one.
#[derive(Clone, Debug, PartialEq)]
pub struct Result {
    pub parts: [SharedString; 3],
    pub setting: bool,
    pub highlighted: bool,
}

/// What the sidebar reports: a result was clicked (its index among all results), the clear button, or a press on the field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Open(usize),
    Clear,
    Focus,
}

/// The sidebar: the field's live text element, whether anything is typed, the results grouped by page (None while there is no query), the results' scroll, the skin and the owner's handler.
#[derive(IntoElement)]
pub struct Sidebar {
    input: AnyElement,
    typed: bool,
    groups: Option<Vec<Vec<Result>>>,
    scroll: ScrollHandle,
    skin: Skin,
    on: On<Event>,
}

impl Sidebar {
    /// A sidebar. Input: the field's text element, whether anything is typed, the groups of results (None with no query), the results' scroll handle, the skin and the handler. Return: the sidebar.
    pub fn new(
        (input, typed): (AnyElement, bool),
        groups: Option<Vec<Vec<Result>>>,
        scroll: &ScrollHandle,
        skin: &Skin,
        on: On<Event>,
    ) -> Self {
        Sidebar { input, typed, groups, scroll: scroll.clone(), skin: skin.clone(), on }
    }
}

impl RenderOnce for Sidebar {
    /// The column: the field, then the results while there is a query.
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let s = self.skin.clone();
        let results = self.groups.as_ref().map(|groups| results(groups, &self.scroll, &s, &self.on));
        let field = field(self.input, self.typed, &s, self.on.clone());
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(SIDEBAR))
            .h_full()
            .min_h_0()
            .bg(s.sidebar)
            .border_r_1()
            .border_color(s.line)
            .child(field)
            .children(results)
    }
}

/// The search field: the well (its line `HAIR` wide over the fill, and inside it the fill with its inner shadow, as CSS draws a border over its own background and outside an inset shadow) with the magnifier, the text in 13/18 and, once something is typed, the clear button; a press anywhere on it gives the text the keyboard. Input: the text element, whether anything is typed, the skin and the handler. Return: the field.
fn field(input: AnyElement, typed: bool, s: &Skin, on: On<Event>) -> Div {
    let clear = on.clone();
    let clear = div()
        .id("clear-search")
        .role(gpui_kit::Role::Button)
        .aria_label(SharedString::from("Clear search"))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(CLEAR))
        .cursor_pointer()
        .on_click(move |_, w, cx| clear(Event::Clear, w, cx))
        .child(icon(Icon::Clear, s.muted));
    let well = div()
        .flex()
        .flex_1()
        .items_center()
        .gap(px(FIELD_GAP))
        .px(px(FIELD_PAD))
        .rounded(px(FIELD_R - HAIR))
        .bg(s.field)
        .shadow(s.field_shadow.clone())
        .text_size(px(LABEL))
        .line_height(px(LABEL_LH))
        .text_color(s.ink)
        .child(icon(Icon::Find, s.placeholder))
        .child(div().flex_1().min_w_0().child(input))
        .when(typed, |d| d.child(clear));
    div()
        .flex()
        .flex_none()
        .mx(px(FIELD_M))
        .mt(px(FIELD_M))
        .h(px(FIELD_H))
        .p(px(HAIR))
        .rounded(px(FIELD_R))
        .bg(s.field.blend(s.field_line))
        .on_mouse_down(MouseButton::Left, move |_, w, cx| on(Event::Focus, w, cx))
        .child(well)
}

/// The results under the field, scrolling with the one scrollbar: the groups `GROUP_GAP` apart, a group's rows 1 dip apart, or the empty state. Input: the groups, the scroll handle, the skin and the handler. Return: the element.
fn results(groups: &[Vec<Result>], scroll: &ScrollHandle, s: &Skin, on: &On<Event>) -> AnyElement {
    let mut index = 0;
    let lists = groups.iter().map(|group| {
        let rows = group.iter().map(|r| {
            index += 1;
            result(r, index - 1, s, on.clone())
        });
        div().flex().flex_col().gap(px(1.0)).children(rows.collect::<Vec<_>>())
    });
    let empty = groups
        .is_empty()
        .then(|| div().px(px(EMPTY_X)).text_size(px(HINT)).line_height(px(HINT_LH)).text_color(s.muted).child("No settings match"));
    let list = div()
        .id("search-results")
        .role(Role::ListBox)
        .aria_label(SharedString::from("Search results"))
        .size_full()
        .flex()
        .flex_col()
        .gap(px(GROUP_GAP))
        .px(px(RESULTS_X))
        .pt(px(RESULTS_TOP))
        .pb(px(RESULTS_X))
        .overflow_y_scroll()
        .track_scroll(scroll)
        .children(lists.collect::<Vec<_>>())
        .children(empty);
    div().relative().flex_1().min_h_0().child(list).child(scrollbar("results-bar", scroll, s.scrollbar)).into_any_element()
}

/// One result: `RESULT_H` high, its tile (the page's gear) and its marked label, a setting indented under its page; the highlighted one filled. Input: the result, its index among all results, the skin and the handler. Return: the element.
fn result(r: &Result, i: usize, s: &Skin, on: On<Event>) -> AnyElement {
    let (side, glyph) = if r.setting { (TILE_SMALL, Icon::GearSmall) } else { (TILE, Icon::Gear) };
    let tile = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(side))
        .rounded(px(TILE_R))
        .border(px(HAIR))
        .border_color(s.line_strong)
        .bg(s.card)
        .child(icon(glyph, s.ink));
    div()
        .id(ElementId::from(("result", i)))
        .role(Role::ListBoxOption)
        .aria_selected(r.highlighted)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(FIELD_GAP))
        .h(px(RESULT_H))
        .pl(px(if r.setting { RESULT_INDENT } else { RESULT_PAD }))
        .pr(px(RESULT_PAD))
        .rounded(px(RESULT_R))
        .when(r.highlighted, |d| d.bg(s.selected))
        .cursor_pointer()
        .on_click(move |_, w, cx| on(Event::Open(i), w, cx))
        .child(tile)
        .child(marked(&r.parts, s))
        .into_any_element()
}

/// A label with its match marked: the match on the accent's mark with `MARK_R` corners, 16 high in the 18 dip line, the text around it plain. Input: the label's three parts and the skin. Return: the element.
fn marked(parts: &[SharedString; 3], s: &Skin) -> Div {
    let plain = |t: &SharedString| (!t.is_empty()).then(|| div().flex_none().child(t.clone()));
    let mark = (!parts[1].is_empty())
        .then(|| div().flex_none().h(px(MARK_H)).flex().items_center().rounded(px(MARK_R)).bg(s.mark).child(parts[1].clone()));
    div()
        .flex()
        .items_center()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_size(px(LABEL))
        .line_height(px(LABEL_LH))
        .text_color(s.ink)
        .children(plain(&parts[0]))
        .children(mark)
        .children(plain(&parts[2]))
}
