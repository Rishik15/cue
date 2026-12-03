//! File: crates/cue-ui/src/kit/style.rs
//! Purpose: The few measures and shapes every kit component shares: the type sizes of the design (body 13.33, row title 14, small 12), the soft layered shadows of a floating surface and of a raised control, and the keyboard focus ring.
//! Contents: BODY / TITLE / SMALL / KEY / HINT_WIDTH / TEXT_COLUMN / LIST_INSET — text sizes, the hint's width and the text column (dip); floating — a floating surface's shadow stack; edge — a raised control's shadows; ring — the focus ring; shadow — one box shadow.

use gpui_kit::{div, point, px, BoxShadow, Div, Hsla, Styled};

use crate::tokens::{fade, Tokens};

/// Body text: 13.33 dip on an 18 dip line, as the Artifact's root.
pub const BODY: f32 = 13.33;
/// A row's title and a list item: 14 dip on a 20 dip line.
pub const TITLE: f32 = 14.0;
/// Hints, headings, meta and footers: 12 dip on a 16 dip line.
pub const SMALL: f32 = 12.0;
/// 52 characters of a 12 dip hint: the checked-in Inter Regular's zero advances 1292/2048 em, 7.5703125 dip at 12 dip, so the CSS `max-width: 52ch` is 393.65625 dip.
pub const HINT_WIDTH: f32 = 393.65625;
/// The one text column of every surface (dip), and the inset of a list within its card (dip): a list's rows pad the difference.
pub const TEXT_COLUMN: f32 = 16.0;
pub const LIST_INSET: f32 = 4.0;
/// A key cap's legend: 11 dip on a 14 dip line.
pub const KEY: f32 = 11.0;

/// One box shadow. Input: the colour, the offset down, the blur, the spread and whether it is inset. Return: the shadow.
pub fn shadow(color: Hsla, y: f32, blur: f32, spread: f32, inset: bool) -> BoxShadow {
    BoxShadow { color, offset: point(px(0.0), px(y)), blur_radius: px(blur), spread_radius: px(spread), inset }
}

/// The soft layered shadow of a floating surface (a popup, a card): a 1 dip ring in the strong line, then three soft drops, 2, 8 and 24 dip down. Input: the tokens, the ring colour and the three drops' alphas. Return: the shadows.
pub fn floating(t: &Tokens, drops: [f32; 3]) -> Vec<BoxShadow> {
    let black = |a: f32| Hsla { h: 0.0, s: 0.0, l: 0.0, a };
    vec![
        shadow(t.line_strong, 0.0, 0.0, 1.0, false),
        shadow(black(drops[0]), 2.0, 4.0, 0.0, false),
        shadow(black(drops[1]), 8.0, 16.0, 0.0, false),
        shadow(black(drops[2]), 24.0, 40.0, 0.0, false),
    ]
}

/// A raised control's edge at a press: the lit top edge and the drop line fade out as an inner shadow fades in. Input: the tokens and the press (0 to 1). Return: the shadows.
pub fn edge(t: &Tokens, press: f32) -> Vec<BoxShadow> {
    vec![
        shadow(fade(t.hi, 1.0 - press), 1.0, 0.0, 0.0, true),
        shadow(fade(t.drop, 1.0 - press), 1.0, 0.0, 0.0, false),
        shadow(fade(t.drop, press), 1.0, 2.0, 0.0, true),
    ]
}

/// The keyboard focus ring: a 2 dip accent outline 2 dip outside a control of the given corner radius, drawn only for a control the keyboard focused. Input: the tokens and the control's radius. Return: the overlay, to add as a child of a relative control.
pub fn ring(t: &Tokens, radius: f32) -> Div {
    div().absolute().inset(px(-4.0)).rounded(px(radius + 4.0)).border_2().border_color(t.accent)
}
