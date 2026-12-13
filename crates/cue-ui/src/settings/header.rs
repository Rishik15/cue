//! File: crates/cue-ui/src/settings/header.rs
//! Purpose: The Settings window's header band (Tauri's TitleBar, refined by Artifact "Cue Settings shell"): `HEADER` high over a hairline, its text `TITLE_DROP` under the centre, split like the body: "Cue" in muted over the sidebar (`BAND_PAD` in, a hairline at the sidebar's edge); over the page the back and forward arrows from `SIDEBAR + BAND_PAD` (ink, a wash under the pointer; muted at 40 percent when there is nowhere to go) and the page name in semibold `NAME_GAP` after them; minimize and close at the right edge, `CAPTION_W` each over the band down to its hairline, close turning Windows red under the pointer. Colours ease in 120 ms (`EASE`). Everything but the buttons drags the window.
//! Contents: Event — what the header reports; Header — the component and its builder; Header::render; arrow — one history arrow; caption — one window button.

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    div, px, AnyElement, App, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, WindowControlArea,
};

use super::grid::{ARROW_H, ARROW_W, BAND_PAD, CAPTION_W, CONTROL_R, HEADER, LABEL, LABEL_LH, NAME_GAP, SIDEBAR, TITLE_DROP};
use super::skin::Skin;
use crate::glyphs::{icon, Icon};
use crate::kit::interact::{amount, pointer, track, On};
use crate::motion::{animate, EASE};
use crate::tokens::{blend, fade};

/// What the header reports to its owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Back,
    Forward,
    Minimize,
    Close,
}

/// The header: the page name, whether back and forward lead anywhere, the skin and the owner's handler.
#[derive(IntoElement)]
pub struct Header {
    page: SharedString,
    back: bool,
    forward: bool,
    skin: Skin,
    on: On<Event>,
}

impl Header {
    /// A header. Input: the page name, whether there is a page to go back and forward to, the skin and the handler. Return: the header.
    pub fn new(page: impl Into<SharedString>, (back, forward): (bool, bool), skin: &Skin, on: On<Event>) -> Self {
        Header { page: page.into(), back, forward, skin: skin.clone(), on }
    }
}

impl RenderOnce for Header {
    /// The band over its hairline: the app's name, the arrows and the page name, and the window buttons.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let s = &self.skin;
        let name = div()
            .id("app-name")
            .window_control_area(WindowControlArea::Drag)
            .flex()
            .items_center()
            .flex_none()
            .w(px(SIDEBAR))
            .h_full()
            .px(px(BAND_PAD))
            .border_r_1()
            .border_color(s.line)
            .text_color(s.muted)
            .child(div().relative().top(px(TITLE_DROP)).child("Cue"));
        let middle = div()
            .id("page-name")
            .window_control_area(WindowControlArea::Drag)
            .flex()
            .flex_1()
            .items_center()
            .h_full()
            .pl(px(BAND_PAD))
            .child(arrow(&self, Event::Back, window, cx))
            .child(arrow(&self, Event::Forward, window, cx))
            .child(
                div()
                    .relative()
                    .top(px(TITLE_DROP))
                    .pl(px(NAME_GAP))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(s.ink)
                    .child(self.page.clone()),
            );
        div()
            .flex()
            .flex_none()
            .h(px(HEADER))
            .border_b_1()
            .border_color(s.line)
            .text_size(px(LABEL))
            .line_height(px(LABEL_LH))
            .font_weight(s.text)
            .child(name)
            .child(middle)
            .child(caption(&self, Event::Minimize, window, cx))
            .child(caption(&self, Event::Close, window, cx))
    }
}

/// One history arrow: a `ARROW_W` by `ARROW_H` button with its 16 dip chevron in ink and a wash under the pointer, or muted at 40 percent and inert when it leads nowhere. Input: the header, which arrow, the window and the app. Return: the element.
fn arrow(h: &Header, which: Event, window: &mut Window, cx: &mut App) -> AnyElement {
    let s = &h.skin;
    let (label, glyph, enabled) = if which == Event::Back { ("Back", Icon::Back, h.back) } else { ("Forward", Icon::Forward, h.forward) };
    let id = ElementId::from(label);
    let state = pointer(&id, window, cx);
    let hover = animate((id.clone(), "hover"), amount(state.read(cx).look(None)) * f32::from(u8::from(enabled)), EASE, window, cx);
    let body = div()
        .id(id)
        .role(Role::Button)
        .aria_label(SharedString::from(label))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(px(ARROW_W))
        .h(px(ARROW_H))
        .rounded(px(CONTROL_R))
        .bg(fade(s.hover, hover))
        .when(!enabled, |d| d.opacity(0.4))
        .child(icon(glyph, if enabled { s.ink } else { s.muted }));
    if !enabled {
        return body.into_any_element();
    }
    let on = h.on.clone();
    track(body, &state).on_click(move |_, w, cx| on(which, w, cx)).into_any_element()
}

/// One window button over the whole band above its hairline (`HEADER - HAIR`): minimize (a 14 dip line) or close (a 16 dip cross), muted, washed and ink under the pointer, close red with a white cross. Input: the header, which button, the window and the app. Return: the element.
fn caption(h: &Header, which: Event, window: &mut Window, cx: &mut App) -> AnyElement {
    let s = &h.skin;
    let close = which == Event::Close;
    let (label, glyph) = if close { ("Close", Icon::Close) } else { ("Minimize", Icon::Minimize) };
    let id = ElementId::from(label);
    let state = pointer(&id, window, cx);
    let hover = animate((id.clone(), "hover"), amount(state.read(cx).look(None)), EASE, window, cx);
    let (wash, ink): (Hsla, Hsla) = if close { (s.close, s.white) } else { (s.hover, s.ink) };
    let on = h.on.clone();
    let body = div()
        .id(id)
        .role(Role::Button)
        .aria_label(SharedString::from(label))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(px(CAPTION_W))
        .h_full()
        .bg(fade(wash, hover))
        .child(icon(glyph, blend(s.muted, ink, hover)));
    track(body, &state).on_click(move |_, w, cx| on(which, w, cx)).into_any_element()
}
