//! File: crates/cue-ui/src/kit/reset.rs
//! Purpose: The shortcut's Reset button (Artifact v19): a 36 by 36 tray-coloured square with the reset icon, 8 dip corners, muted until the pointer is over it (then ink and 8 percent brighter, over 120 ms); disabled it is 40 percent and inert, as when the shortcut is already the default.
//! Contents: Reset — the component and its builder; hover_target — how bright it aims to be; Reset::render; tests.

use gpui_kit::{
    div, px, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement,
    Styled, Window,
};

use super::interact::{activate, amount, focus_handle, focused, pointer, track, Click, Look};
use super::style::ring;
use crate::glyphs::{icon, Icon};
use crate::motion::{animate, HOVER};
use crate::tokens::{blend, brighten, Tokens};
use gpui_kit::prelude::FluentBuilder;

/// A reset button: its screen-reader name, whether it is disabled, the tokens and what a click does.
#[derive(IntoElement)]
pub struct Reset {
    id: ElementId,
    label: SharedString,
    disabled: bool,
    tokens: Tokens,
    on: Option<Click>,
}

impl Reset {
    /// A reset button. Input: its id, the name a screen reader says (what it resets to) and the tokens. Return: the button.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, tokens: Tokens) -> Self {
        Reset { id: id.into(), label: label.into(), disabled: false, tokens, on: None }
    }

    /// Disables it. Input: whether it is. Return: the button.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Runs `on` when it is clicked or Enter or Space is pressed on it. Input: the handler. Return: the button.
    pub fn on_click(mut self, on: Click) -> Self {
        self.on = Some(on);
        self
    }
}

/// How far toward its hover look the button aims: 0 when disabled, whatever the pointer does. Input: whether it is disabled and the look. Return: 0 to 1.
fn hover_target(disabled: bool, look: Look) -> f32 {
    if disabled {
        0.0
    } else {
        amount(look)
    }
}

impl RenderOnce for Reset {
    /// The square: tray fill brightening and the icon turning ink under the pointer; inert and dimmed when disabled.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (t, id) = (self.tokens, self.id);
        let state = pointer(&id, window, cx);
        let handle = focus_handle(&id, window, cx);
        let look = state.read(cx).look(None);
        let hover = animate((id.clone(), "hover"), hover_target(self.disabled, look), HOVER, window, cx);
        let body = div()
            .id(id)
            .role(Role::Button)
            .aria_label(self.label)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(36.0))
            .rounded(px(8.0))
            .bg(blend(t.tray, brighten(t.tray, 1.08), hover))
            .when(self.disabled, |d| d.opacity(0.4))
            .when(focused(&handle, window), |d| d.child(ring(t.accent, 8.0)))
            .child(icon(Icon::Reset, blend(t.muted, t.ink, hover)));
        match (self.disabled, self.on) {
            (false, Some(on)) => activate(track(body.track_focus(&handle).cursor_pointer(), &state), on).into_any_element(),
            _ => body.into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{hover_target, Look};

    /// A disabled Reset never brightens; an enabled one does under the pointer and when pressed.
    #[test]
    fn a_disabled_reset_never_brightens() {
        assert_eq!(hover_target(true, Look::Hover), 0.0);
        assert_eq!(hover_target(true, Look::Pressed), 0.0);
        assert_eq!(hover_target(false, Look::Rest), 0.0);
        assert_eq!(hover_target(false, Look::Hover), 1.0);
        assert_eq!(hover_target(false, Look::Pressed), 1.0);
    }
}
