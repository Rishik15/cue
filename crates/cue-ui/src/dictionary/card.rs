//! File: crates/cue-ui/src/dictionary/card.rs
//! Purpose: The Card's content as `src/ui/DictCard.tsx` lays it out: the entry `CARD_W` wide and as tall as its content up to `CARD_MAX_H`, its bottom fade rounded to the Card's own corner, measured once laid out so the app can place the window at that height.
//! Contents: card.

use gpui_kit::base::{v_flex, ElementExt};
use gpui_kit::{px, App, Bounds, Div, ParentElement, Pixels, ScrollHandle, Styled, Window};

use super::entry::{entry, Entry};
use super::surface::{CARD_MAX_H, CARD_W, RADIUS};
use crate::theme::Palette;

/// The Card's content column, reporting its laid-out bounds to `measured` at each prepaint. Input: the palette, the entry, its scroll handle and what to do with the bounds. Return: the element, for `framed`.
pub fn card(p: &Palette, e: &Entry, scroll: &ScrollHandle, measured: impl FnOnce(Bounds<Pixels>, &mut Window, &mut App) + 'static) -> Div {
    v_flex().w(px(CARD_W)).max_h(px(CARD_MAX_H)).child(entry(p, e, scroll, RADIUS)).on_prepaint(measured)
}
