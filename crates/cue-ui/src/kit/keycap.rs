//! File: crates/cue-ui/src/kit/keycap.rs
//! Purpose: The 3D key cap (Artifact v19): a flat face with a lit top edge, a 1 dip ring, a darker solid side and a soft shadow under it, in three sizes (the shortcut's 24 high cap, the footer's 28 by 28 square cap, the strip chip's 24 by 24 cap). It sinks 1 dip and loses its side as it is pressed; the control that holds it passes how far.
//! Contents: Legend / Size — what a cap shows and how big it is; Cap — the component; Cap::render; shadows — the cap's shadow stack at a press.

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{div, px, App, BoxShadow, Div, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window};

use super::style::{shadow, KEY};
use crate::glyphs::{icon, Icon};
use crate::tokens::Tokens;

/// What a cap shows: a word or letter, or an icon.
#[derive(Clone)]
pub enum Legend {
    Text(SharedString),
    Icon(Icon),
}

/// How big a cap is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// 24 high, at least 24 wide (it grows with its legend), 8 dip padding: a key of a shortcut.
    Key,
    /// 28 by 28: a footer action's key.
    Square,
    /// 24 by 24 with a 10 dip legend: a strip chip's number.
    Chip,
}

/// A key cap. `press` is how far it is pressed (0 up, 1 down) and `lifted` raises it 1 dip at rest, as in the shortcut tray.
#[derive(IntoElement)]
pub struct Cap {
    legend: Legend,
    size: Size,
    press: f32,
    lifted: bool,
    tokens: Tokens,
}

impl Cap {
    /// A cap. Input: the legend, the size and the tokens. Return: the cap, up and level.
    pub fn new(legend: Legend, size: Size, tokens: Tokens) -> Self {
        Cap { legend, size, press: 0.0, lifted: false, tokens }
    }

    /// A word or letter on a cap. Input: the text, the size and the tokens. Return: the cap.
    pub fn text(text: impl Into<SharedString>, size: Size, tokens: Tokens) -> Self {
        Self::new(Legend::Text(text.into()), size, tokens)
    }

    /// How far the cap is pressed, 0 to 1. Input: the amount. Return: the cap.
    pub fn press(mut self, press: f32) -> Self {
        self.press = press;
        self
    }

    /// Raises the cap 1 dip at rest. Return: the cap.
    pub fn lifted(mut self) -> Self {
        self.lifted = true;
        self
    }
}

/// The shadow stack of a cap at a press: the lit top edge and ring inside, then the solid side (2 dip for a key, 1 for the square and chip) and the soft shadow (3 dip blur 3 for a key, 2 for the others), both shrinking to nothing and 1 as the cap goes down. Input: the tokens, the size and the press. Return: the shadows.
fn shadows(t: &Tokens, size: Size, press: f32) -> Vec<BoxShadow> {
    let (side, drop) = if size == Size::Key { (2.0, 3.0) } else { (1.0, 2.0) };
    let toward = |from: f32, to: f32| from + (to - from) * press;
    vec![
        shadow(t.cap.hi, 1.0, 0.0, 0.0, true),
        shadow(t.cap.ring, 0.0, 0.0, 1.0, true),
        shadow(t.cap.side, toward(side, 0.0), 0.0, 0.0, false),
        shadow(t.cap.shadow, toward(drop, 1.0), toward(drop, 1.0), 0.0, false),
    ]
}

impl RenderOnce for Cap {
    /// The cap as a box: its face, 6 dip corners, the legend centred in 11 dip medium (10 on a chip), the shadows at the press, and its place 1 dip higher when lifted and 1 dip lower when pressed.
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let t = self.tokens;
        let rest = if self.lifted { -1.0 } else { 0.0 };
        let (w, h, px_) = match self.size {
            Size::Key => (24.0, 24.0, 8.0),
            Size::Square => (28.0, 28.0, 0.0),
            Size::Chip => (24.0, 24.0, 0.0),
        };
        let body: Div = div()
            .relative()
            .top(px(rest + (1.0 - rest) * self.press))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(px(h))
            .when(self.size == Size::Key, |d| d.min_w(px(w)))
            .when(self.size != Size::Key, |d| d.w(px(w)))
            .px(px(px_))
            .rounded(px(6.0))
            .bg(t.cap.face)
            .shadow(shadows(&t, self.size, self.press))
            .text_color(t.ink)
            .text_size(px(if self.size == Size::Chip { 10.0 } else { KEY }))
            .line_height(px(14.0))
            .font_weight(FontWeight::MEDIUM);
        match self.legend {
            Legend::Text(text) => body.child(text),
            Legend::Icon(which) => body.child(icon(which, t.ink)),
        }
    }
}
