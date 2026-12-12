//! File: crates/cue-ui/src/settings/switch.rs
//! Purpose: The Settings window's switch (Artifact "Cue Settings shell"): a `SWITCH_W` by `SWITCH_H` track with a `KNOB` knob `SWITCH_PAD` in from every edge; off is a faint wash of the ink with a dim knob (white in light), on a slate made of the muted colour with a white knob, never the accent. Knob, track and knob colour move together in 280 ms (`TOGGLE`); a hover deepens the track. Space or Enter flips it from the keyboard, which then shows the kit's focus ring.
//! Contents: Switch — the component and its builder; Switch::render.

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    div, px, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement,
    Styled, Window,
};

use super::grid::{KNOB, SWITCH_H, SWITCH_PAD, SWITCH_W};
use super::skin::Skin;
use super::surface::surface;
use crate::kit::interact::{activate, amount, focus_handle, focused, pointer, track, Click};
use crate::kit::ring;
use crate::motion::{animate, TOGGLE};
use crate::tokens::blend;

/// A switch: whether it is on, its screen-reader name, the skin and what flipping it does.
#[derive(IntoElement)]
pub struct Switch {
    id: ElementId,
    on: bool,
    label: SharedString,
    skin: Skin,
    flip: Click,
}

impl Switch {
    /// A switch. Input: its id, whether it is on, the name a screen reader says, the skin and the handler. Return: the switch.
    pub fn new(id: impl Into<ElementId>, on: bool, label: impl Into<SharedString>, skin: &Skin, flip: Click) -> Self {
        Switch { id: id.into(), on, label: label.into(), skin: skin.clone(), flip }
    }
}

impl RenderOnce for Switch {
    /// The track at its animated colour with the knob at its animated place, both on `TOGGLE`, and the hover on the same timing.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (s, id) = (self.skin, self.id.clone());
        let handle = focus_handle(&id, window, cx);
        let state = pointer(&id, window, cx);
        let hovered = amount(state.read(cx).look(None));
        let on = animate((id.clone(), "on"), f32::from(u8::from(self.on)), TOGGLE, window, cx);
        let hover = animate((id.clone(), "hover"), hovered, TOGGLE, window, cx);
        let off = blend(s.off, s.off_hover, hover);
        let lit = blend(s.on, s.on_hover, hover);
        let travel = SWITCH_W - 2.0 * SWITCH_PAD - KNOB;
        let knob = div().absolute().top(px(SWITCH_PAD)).left(px(SWITCH_PAD + travel * on)).size(px(KNOB)).rounded_full().child(surface(
            KNOB / 2.0,
            blend(s.knob_off, s.knob_on, on),
            s.knob_shadow.clone(),
        ));
        let body = div()
            .id(id)
            .role(Role::Switch)
            .aria_label(self.label)
            .aria_toggled(self.on.into())
            .relative()
            .flex_none()
            .w(px(SWITCH_W))
            .h(px(SWITCH_H))
            .rounded_full()
            .bg(blend(off, lit, on))
            .cursor_pointer()
            .track_focus(&handle)
            .when(focused(&handle, window), |d| d.child(ring(s.accent, SWITCH_H / 2.0)))
            .child(knob);
        activate(track(body, &state), self.flip)
    }
}
