//! File: crates/cue-ui/src/kit/footer.rs
//! Purpose: The footer (Artifact v19) of every floating surface: 44 high over a hairline, 8 dip padding, a muted label at the left and the actions at the right, each 36 high with its 28 by 28 square key cap. The main action is ink and 500, the others muted; hover recolours the label only, over 120 ms, never a fill; pressing sinks the cap 1 dip. A 1 by 16 divider can stand before the main action.
//! Contents: Action — one footer action; Footer — the component and its builder; Footer::render; action_button — one action's button.

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    div, px, App, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Window,
};

use super::interact::{activate, amount, focus_handle, focused, pointer, track, Click, Look};
use super::keycap::{Cap, Legend, Size};
use super::style::{ring, SMALL};
use crate::motion::{animate, CAP, HOVER};
use crate::tokens::{blend, Tokens};

/// One footer action: its label, the legend of its key cap, whether it is the main action, the look to force and what it does.
#[derive(Clone)]
pub struct Action {
    pub label: SharedString,
    pub legend: Legend,
    pub main: bool,
    pub look: Option<Look>,
    pub on: Option<Click>,
}

impl Action {
    /// An action. Input: the label, the key cap's legend and whether it is the main action. Return: the action.
    pub fn new(label: impl Into<SharedString>, legend: Legend, main: bool) -> Self {
        Action { label: label.into(), legend, main, look: None, on: None }
    }
}

/// A footer: its label, its actions and the tokens; a divider stands before the main action when `divided`.
#[derive(IntoElement)]
pub struct Footer {
    id: ElementId,
    label: SharedString,
    actions: Vec<Action>,
    divided: bool,
    tokens: Tokens,
}

impl Footer {
    /// A footer. Input: its id, the label at the left, the actions and the tokens. Return: the footer.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, actions: Vec<Action>, tokens: Tokens) -> Self {
        Footer { id: id.into(), label: label.into(), actions, divided: false, tokens }
    }

    /// Puts a divider before the main action. Return: the footer.
    pub fn divided(mut self) -> Self {
        self.divided = true;
        self
    }
}

/// One action: 36 high, 8 dip padding and gap, the label in muted (ink and 500 for the main action, ink while hovered) and the key cap, which sinks 1 dip while pressed. Input: the footer's id, the action's index and the action, the tokens, the window and the app. Return: the element.
fn action_button(id: &ElementId, i: usize, a: Action, t: &Tokens, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let id: ElementId = (id.clone(), format!("action-{i}")).into();
    let state = pointer(&id, window, cx);
    let handle = focus_handle(&id, window, cx);
    let look = state.read(cx).look(a.look);
    let hover = animate((id.clone(), "colour"), amount(look), HOVER, window, cx);
    let press = animate((id.clone(), "cap"), f32::from(u8::from(look == Look::Pressed)), CAP, window, cx);
    let from = if a.main { t.ink } else { t.muted };
    let body = div()
        .id(id)
        .role(Role::Button)
        .aria_label(a.label.clone())
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.0))
        .h(px(36.0))
        .px(px(8.0))
        .rounded(px(8.0))
        .text_color(blend(from, t.ink, hover))
        .when(a.main, |d| d.font_weight(FontWeight::MEDIUM))
        .when(focused(&handle, window), |d| d.child(ring(t.accent, 8.0)))
        .child(a.label)
        .child(Cap::new(a.legend, Size::Square, *t).press(press));
    let body = track(body.track_focus(&handle).cursor_pointer(), &state);
    match a.on {
        Some(on) => activate(body, on).into_any_element(),
        None => body.into_any_element(),
    }
}

impl RenderOnce for Footer {
    /// The footer: a hairline across its top, the label filling the room (ellipsis when it does not fit) and the actions.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = self.tokens;
        let main = self.actions.iter().position(|a| a.main);
        let mut row = div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .h(px(44.0))
            .px(px(8.0))
            .text_size(px(SMALL))
            .child(div().absolute().top_0().left_0().right_0().h(px(1.0)).bg(t.line))
            .child(div().flex_1().min_w_0().px(px(8.0)).text_color(t.muted).truncate().child(self.label));
        for (i, a) in self.actions.into_iter().enumerate() {
            if self.divided && main == Some(i) {
                row = row.child(div().flex_none().w(px(1.0)).h(px(16.0)).mx(px(4.0)).bg(t.line_strong));
            }
            row = row.child(action_button(&self.id, i, a, &t, window, cx));
        }
        row
    }
}
