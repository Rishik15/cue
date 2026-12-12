//! File: crates/cue-ui/src/kit/toggle.rs
//! Purpose: The toggle (Artifact v19): a 36 by 20 track with a 16 dip thumb 2 dip in; on is the ink on the card with a thumb of the window colour, off a 16 percent wash with a white thumb. The track recolours in 160 ms and the thumb slides 16 dip in 220 ms on a curve that overshoots a little; Space or Enter flips it from the keyboard, which then shows the focus ring.
//! Contents: Toggle — the component and its builder; Toggle::render.

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    div, px, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement,
    Styled, Window,
};

use super::interact::{activate, focus_handle, focused, pointer, track, Click};
use super::style::{ring, shadow};
use crate::motion::{animate, SWITCH, THUMB};
use crate::tokens::{blend, Tokens};

/// A toggle: whether it is on, its screen-reader name, whether it is disabled, whether to force the focus ring, and what flipping it does.
#[derive(IntoElement)]
pub struct Toggle {
    id: ElementId,
    on: bool,
    label: SharedString,
    disabled: bool,
    ring: bool,
    tokens: Tokens,
    flip: Option<Click>,
}

impl Toggle {
    /// A toggle. Input: its id, whether it is on, the name a screen reader says for it and the tokens. Return: the toggle.
    pub fn new(id: impl Into<ElementId>, on: bool, label: impl Into<SharedString>, tokens: Tokens) -> Self {
        Toggle { id: id.into(), on, label: label.into(), disabled: false, ring: false, tokens, flip: None }
    }

    /// Disables it. Input: whether it is. Return: the toggle.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Shows the focus ring whatever the focus is. Return: the toggle.
    pub fn ringed(mut self) -> Self {
        self.ring = true;
        self
    }

    /// Runs `flip` when it is clicked or Space or Enter is pressed on it. Input: the handler. Return: the toggle.
    pub fn on_flip(mut self, flip: Click) -> Self {
        self.flip = Some(flip);
        self
    }
}

impl RenderOnce for Toggle {
    /// The track (36 by 20, 6 dip above and below, its edge ring and inner shadow) with the thumb at its animated place.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (t, id) = (self.tokens, self.id.clone());
        let handle = focus_handle(&id, window, cx);
        let state = pointer(&id, window, cx);
        let target = f32::from(u8::from(self.on));
        let colour = animate((id.clone(), "track"), target, SWITCH, window, cx).clamp(0.0, 1.0);
        let slide = animate((id.clone(), "thumb"), target, THUMB, window, cx);
        let thumb = blend(t.thumb_off, t.thumb_on, colour);
        let knob = div().absolute().top(px(2.0)).left(px(2.0 + 16.0 * slide)).size(px(16.0)).rounded_full().bg(thumb).shadow(vec![shadow(
            gpui_kit::black().opacity(0.35),
            1.0,
            2.0,
            0.0,
            false,
        )]);
        let body = div()
            .id(id)
            .role(Role::Switch)
            .aria_label(self.label)
            .aria_toggled(self.on.into())
            .relative()
            .flex_none()
            .my(px(6.0))
            .w(px(36.0))
            .h(px(20.0))
            .rounded(px(10.0))
            .bg(blend(t.switch_off, t.switch_on, colour))
            .shadow(vec![shadow(t.line, 0.0, 0.0, 1.0, true), shadow(t.drop, 1.0, 2.0, 0.0, true)])
            .when(self.disabled, |d| d.opacity(0.45))
            .when(focused(&handle, window) || self.ring, |d| d.child(ring(t.accent, 10.0)))
            .child(knob);
        if self.disabled {
            return body.into_any_element();
        }
        let body = track(body.track_focus(&handle).cursor_pointer(), &state);
        match self.flip {
            Some(flip) => activate(body, flip).into_any_element(),
            None => body.into_any_element(),
        }
    }
}
