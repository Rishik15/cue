//! File: crates/cue-ui/src/kit/shortcut.rs
//! Purpose: The shortcut tray (Artifact v19), display only: a plain light-grey tray (8 dip corners, 36 high, 8 dip padding) holding the shortcut as 3D key caps raised 1 dip. It brightens 8 percent under the pointer over 120 ms, sinks its caps 1 dip over 80 ms while pressed, and is ringed in the accent while recording. While recording it shows the recording popover under the whole control group, the tray, an 8 dip gap and the Reset button beside it, right-aligned with the group. It interprets no key: Cue's recorder (`cue_lib::host`, wired by the app) owns capture and says what to show. The Reset button is built by the owner and only placed here.
//! Contents: Event — what the tray reports; Shortcut — the component; Shortcut::render.

use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    div, px, AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Window,
};

use super::interact::{amount, focus_handle, focused, pointer, track, Look, On};
use super::keycap::{Cap, Size};
use super::popover::popover;
use super::recorder::Recorder;
use super::style::{ring, shadow};
use crate::motion::{animate, CAP, HOVER};
use crate::tokens::{blend, brighten, Tokens};

/// What the tray reports: a click (start recording) and a click outside it or Cancel while recording (stop).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Start,
    Stop,
}

/// A shortcut tray: its recorder state, the tokens and the owner's handler.
#[derive(IntoElement)]
pub struct Shortcut {
    id: ElementId,
    recorder: Recorder,
    tokens: Tokens,
    on: On<Event>,
    reset: Option<AnyElement>,
}

impl Shortcut {
    /// A tray. Input: its id, the recorder (the keys and whether it is recording), the tokens and the handler. Return: the tray.
    pub fn new(id: impl Into<ElementId>, recorder: &Recorder, tokens: Tokens, on: On<Event>) -> Self {
        Shortcut { id: id.into(), recorder: recorder.clone(), tokens, on, reset: None }
    }

    /// Places the Reset button beside the tray, inside the group the popover aligns to. Input: the button. Return: the tray.
    pub fn reset(mut self, button: impl IntoElement) -> Self {
        self.reset = Some(button.into_any_element());
        self
    }
}

impl RenderOnce for Shortcut {
    /// The tray: caps raised 1 dip, its fill brightening under the pointer, the caps sinking while pressed, the accent ring while recording and the focus ring from the keyboard; it is a button for the keyboard and shows only.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (t, id) = (self.tokens, self.id);
        let state = pointer(&id, window, cx);
        let handle = focus_handle(&id, window, cx);
        let look = state.read(cx).look(None);
        let hover = animate((id.clone(), "hover"), amount(look), HOVER, window, cx);
        let press = animate((id.clone(), "caps"), f32::from(u8::from(look == Look::Pressed)), CAP, window, cx);
        let (start, stop, cancel) = (self.on.clone(), self.on.clone(), self.on.clone());
        let spoken = self.recorder.keys.iter().map(ToString::to_string).collect::<Vec<_>>().join(" ");
        let body = div()
            .id(id.clone())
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
            .when(self.recorder.recording, |d| d.shadow(vec![shadow(t.accent, 0.0, 0.0, 1.0, false)]))
            .when(focused(&handle, window), |d| d.child(ring(t.accent, 8.0)))
            .children(self.recorder.keys.iter().map(|k| Cap::text(k.clone(), Size::Key, t).lifted().press(press)));
        let recording = self.recorder.recording;
        let body = track(body.track_focus(&handle).cursor_pointer(), &state).on_click(move |_, w, cx| start(Event::Start, w, cx));
        let body = body.when(recording, |d| d.on_mouse_down_out(move |_, w, cx| stop(Event::Stop, w, cx)));
        let cancel = Rc::new(move |w: &mut Window, cx: &mut App| cancel(Event::Stop, w, cx));
        let held = (self.recorder.held.as_slice(), self.recorder.message.as_deref());
        let pop = popover(&id, recording, held, &t, cancel, window, cx);
        div().relative().flex().items_center().gap(px(8.0)).max_w_full().child(body).children(self.reset).children(pop)
    }
}
