//! File: crates/cue-ui/src/kit/search.rs
//! Purpose: The recessed search well of a lookup list (Artifact v19 `.fld`, SPEC "recessed well everywhere"): 32 high with the list's `LIST_INSET` margin and its magnifier on the kit's `TEXT_COLUMN`, 8 dip corners, the well colour with an inner shadow and a hairline, the dictionary's magnifier and the placeholder in muted. Display only: the dictionary's own Input field is the live one.
//! Contents: search_well — the element.

use gpui_kit::{div, px, Div, ParentElement, SharedString, Styled};

use super::style::{shadow, LIST_INSET, TEXT_COLUMN};
use crate::glyphs::{icon, Icon};
use crate::tokens::Tokens;

/// A search well showing `placeholder`, its magnifier on `TEXT_COLUMN` (the margin, the 1 dip border and the padding add up to it). Input: the tokens and the placeholder. Return: the well.
pub fn search_well(t: &Tokens, placeholder: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.0))
        .h(px(32.0))
        .m(px(LIST_INSET))
        .px(px(TEXT_COLUMN - LIST_INSET - 1.0))
        .rounded(px(8.0))
        .bg(t.well)
        .border_1()
        .border_color(t.line)
        .shadow(vec![shadow(t.drop, 1.0, 2.0, 0.0, true)])
        .text_color(t.muted)
        .child(icon(Icon::Magnifier, t.muted))
        .child(div().flex_1().min_w_0().child(placeholder.into()))
}
