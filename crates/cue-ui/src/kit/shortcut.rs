//! File: crates/cue-ui/src/kit/shortcut.rs
//! Purpose: The shortcut tray (Artifact v19): a plain light-grey tray (8 dip corners, 36 high, 8 dip padding) holding the shortcut as 3D key caps raised 1 dip. It brightens 8 percent under the pointer over 120 ms, sinks its caps 1 dip over 80 ms while pressed, and is ringed in the accent while recording. The Reset button and the recording popover are not part of this component.
//! Contents: Event — what the tray reports; Shortcut — the component and its builder; names — modifier names; Shortcut::render.

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    div, px, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement,
    Styled, Window,
};

use super::interact::{amount, focus_handle, focused, own_activation, pointer, track, Look, On};
use super::keycap::{Cap, Size};
use super::style::{ring, shadow};
use crate::motion::{animate, CAP, HOVER};
use crate::tokens::{blend, brighten, Tokens};

/// What the tray reports: a click or Enter or Space (start recording), a click outside it or the focus leaving it while recording (stop), a key going down (the modifiers held, then the key's GPUI name) and the modifiers changing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Start,
    Stop,
    Key(Vec<String>, String),
    Mods(Vec<String>),
}

/// A shortcut tray: its keys, whether it is recording and the owner's handler.
#[derive(IntoElement)]
pub struct Shortcut {
    id: ElementId,
    keys: Vec<SharedString>,
    recording: bool,
    tokens: Tokens,
    on: On<Event>,
}

impl Shortcut {
    /// A tray. Input: its id, the keys, the tokens and the handler. Return: the tray, idle.
    pub fn new(id: impl Into<ElementId>, keys: Vec<SharedString>, tokens: Tokens, on: On<Event>) -> Self {
        Shortcut { id: id.into(), keys, recording: false, tokens, on }
    }

    /// Rings the tray in the accent while the shortcut is being recorded. Input: whether it is. Return: the tray.
    pub fn recording(mut self, recording: bool) -> Self {
        self.recording = recording;
        self
    }
}

/// The names of the modifiers GPUI reports held, in the order Ctrl, Alt, Shift, Win. Input: the modifiers. Return: the names.
pub fn names(m: &gpui_kit::Modifiers) -> Vec<String> {
    [(m.control, "Ctrl"), (m.alt, "Alt"), (m.shift, "Shift"), (m.platform, "Win")]
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, n)| n.to_owned())
        .collect()
}

impl RenderOnce for Shortcut {
    /// The tray: caps raised 1 dip, its fill brightening under the pointer, the caps sinking while pressed, the accent ring while recording and the focus ring from the keyboard; it takes the keyboard to record.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (t, id) = (self.tokens, self.id);
        let state = pointer(&id, window, cx);
        let handle = focus_handle(&id, window, cx);
        let look = state.read(cx).look(None);
        let hover = animate((id.clone(), "hover"), amount(look), HOVER, window, cx);
        let press = animate((id.clone(), "caps"), f32::from(u8::from(look == Look::Pressed)), CAP, window, cx);
        let (start, stop, keys, mods) = (self.on.clone(), self.on.clone(), self.on.clone(), self.on.clone());
        let spoken = self.keys.iter().map(ToString::to_string).collect::<Vec<_>>().join(" ");
        let _blur = window.use_keyed_state((id.clone(), "blur"), cx, |window, cx| {
            let leave = self.on.clone();
            window.on_focus_out(&handle, cx, move |_, w, app| leave(Event::Stop, w, app))
        });
        let body = div()
            .id(id)
            .role(Role::Button)
            .aria_label(SharedString::from(spoken))
            .relative()
            .flex()
            .items_center()
            .gap(px(8.0))
            .max_w_full()
            .h(px(36.0))
            .px(px(8.0))
            .rounded(px(8.0))
            .bg(blend(t.tray, brighten(t.tray, 1.08), hover))
            .when(self.recording, |d| d.shadow(vec![shadow(t.accent, 0.0, 0.0, 1.0, false)]))
            .when(focused(&handle, window), |d| d.child(ring(&t, 8.0)))
            .children(self.keys.into_iter().map(|k| Cap::text(k, Size::Key, t).lifted().press(press)));
        let recording = self.recording;
        let body = track(body.track_focus(&handle).cursor_pointer(), &state).on_click(move |_, w, cx| start(Event::Start, w, cx));
        let body = if recording { own_activation(body) } else { body };
        body.when(recording, |d| {
            d.capture_key_down(move |e, w, cx| {
                keys(Event::Key(names(&e.keystroke.modifiers), e.keystroke.key.clone()), w, cx);
                cx.stop_propagation();
            })
            .on_modifiers_changed(move |e, w, cx| mods(Event::Mods(names(&e.modifiers)), w, cx))
            .on_mouse_down_out(move |_, w, cx| stop(Event::Stop, w, cx))
        })
    }
}
