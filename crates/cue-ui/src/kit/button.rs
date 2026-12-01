//! File: crates/cue-ui/src/kit/button.rs
//! Purpose: The button (Artifact v19): primary (accent fill, 500 label), secondary (a raised control: lit top edge, 1 dip ring, drop line) and text (no fill, a quiet hover), 32 high with 16 dip padding and 8 dip corners; danger recolours the label. Hover brightens the fill over 120 ms (a primary button's brightness, label included, switches at once), a press sinks the button 1 dip over 90 ms and trades its edge light for an inner shadow; disabled is 45 percent and inert; the keyboard's focus shows a 2 dip ring.
//! Contents: Kind — the three buttons; Button — the component and its builder; Button::render; fill — the fill at a hover amount; edge — the shadows of a raised button at a press.

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    div, px, App, BoxShadow, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Window,
};

use super::interact::{activate, amount, focus_handle, focused, pointer, track, Click, Look};
use super::style::{ring, shadow, BODY};
use crate::motion::{animate, HOVER, PRESS, SHADOW};
use crate::tokens::{blend, brighten, fade, Tokens};

/// Which button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Secondary,
    Text,
}

/// A button: its label and kind, whether it is dangerous or disabled, the look to force (for the Kit window), whether to force the focus ring, and what a click does.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    kind: Kind,
    danger: bool,
    disabled: bool,
    look: Option<Look>,
    ring: bool,
    tokens: Tokens,
    on: Option<Click>,
}

impl Button {
    /// A secondary button. Input: its id, the label and the tokens. Return: the button.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, tokens: Tokens) -> Self {
        Button {
            id: id.into(),
            label: label.into(),
            kind: Kind::Secondary,
            danger: false,
            disabled: false,
            look: None,
            ring: false,
            tokens,
            on: None,
        }
    }

    /// Makes it the given kind. Input: the kind. Return: the button.
    pub fn kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }

    /// Colours the label as a danger. Return: the button.
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    /// Disables it. Input: whether it is. Return: the button.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Shows a look whatever the pointer does. Input: the look. Return: the button.
    pub fn show(mut self, look: Look) -> Self {
        self.look = Some(look);
        self
    }

    /// Shows the focus ring whatever the focus is. Return: the button.
    pub fn ringed(mut self) -> Self {
        self.ring = true;
        self
    }

    /// Runs `on` when it is clicked or Enter or Space is pressed on it. Input: the handler. Return: the button.
    pub fn on_click(mut self, on: Click) -> Self {
        self.on = Some(on);
        self
    }
}

/// The fill at a hover amount: the control, the accent, or nothing, moving to its hover colour. Input: the tokens, the kind and the amount (0 at rest, 1 hovered). Return: the fill.
fn fill(t: &Tokens, kind: Kind, hover: f32) -> Hsla {
    match kind {
        Kind::Primary => blend(t.accent, brighten(t.accent, 1.06), hover),
        Kind::Secondary => blend(t.control, t.control_hover, hover),
        Kind::Text => fade(t.hover, hover),
    }
}

/// A raised button's edge at a press: the lit top edge and the drop line fade out as an inner shadow fades in. Input: the tokens and the press (0 to 1). Return: the shadows.
fn edge(t: &Tokens, press: f32) -> Vec<BoxShadow> {
    vec![
        shadow(fade(t.hi, 1.0 - press), 1.0, 0.0, 0.0, true),
        shadow(fade(t.drop, 1.0 - press), 1.0, 0.0, 0.0, false),
        shadow(fade(t.drop, press), 1.0, 2.0, 0.0, true),
    ]
}

impl RenderOnce for Button {
    /// The button: 32 high, its fill and label for its kind, its edge and its place at the press, dimmed and inert when disabled, with its ring when the keyboard focused it.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (t, id) = (self.tokens, self.id.clone());
        let state = pointer(&id, window, cx);
        let look = if self.disabled { Look::Rest } else { state.read(cx).look(self.look) };
        let handle = focus_handle(&id, window, cx);
        let hover = animate((id.clone(), "hover"), amount(look), HOVER, window, cx);
        let pressed = f32::from(u8::from(look == Look::Pressed));
        let press = animate((id.clone(), "press"), pressed, PRESS, window, cx);
        let lift = animate((id.clone(), "shadow"), pressed, SHADOW, window, cx);
        let primary = self.kind == Kind::Primary;
        let lit = if primary { amount(look) } else { 0.0 };
        let label = if self.danger {
            t.danger
        } else if primary {
            blend(t.on_accent, brighten(t.on_accent, 1.06), lit)
        } else {
            t.ink
        };
        let raised = self.kind != Kind::Text && !self.disabled;
        let body = div()
            .id(id)
            .role(Role::Button)
            .aria_label(self.label.clone())
            .relative()
            .top(px(press))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(px(32.0))
            .px(px(16.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(if self.kind == Kind::Secondary { t.line } else { Hsla::transparent_black() })
            .bg(fill(&t, self.kind, if primary { lit } else { hover }))
            .when_some(raised.then(|| edge(&t, lift)), |d, s| d.shadow(s))
            .text_color(label)
            .text_size(px(BODY))
            .line_height(px(18.0))
            .whitespace_nowrap()
            .when(primary, |d| d.font_weight(FontWeight::MEDIUM))
            .when(self.disabled, |d| d.opacity(0.45))
            .when(focused(&handle, window) || self.ring, |d| d.child(ring(&t, 8.0)))
            .child(self.label);
        if self.disabled {
            return body.into_any_element();
        }
        let body = track(body.track_focus(&handle).cursor_pointer(), &state);
        match self.on {
            Some(on) => activate(body, on).into_any_element(),
            None => body.into_any_element(),
        }
    }
}
