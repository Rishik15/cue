//! File: crates/cue-ui/src/kit/select.rs
//! Purpose: The select (Artifact v19): a raised 32 high trigger with the chosen value and a 14 dip chevron that turns over in 200 ms, and a floating popup under it that never takes room from the row: 8 dip corners, 4 dip padding, 32 high items with 6 dip corners (the chosen one filled, the highlighted one washed), a layered shadow, and only its opacity animating, 100 ms in and 80 ms out. as wide as its parent up to 16 rem. Up, Down, Enter, Space and Escape drive it from the keyboard.
//! Contents: Item — an option; Event — what a select reports; Select — the component and its builder; Select::render; event_of; trigger; popup; item; scrim — the catch-all that closes it on an outside click.

use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    deferred, div, px, AnyElement, App, Div, ElementId, InteractiveElement, IntoElement, MouseButton, ParentElement, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, Window,
};

use super::interact::{amount, focus_handle, focused, own_activation, pointer, track, Look, On};
use super::style::{floating, ring, shadow, BODY, SMALL};
use crate::glyphs::{icon, turned, Icon};
use crate::motion::{animate, popup_spec, CHEVRON, HOVER, PRESS, SHADOW};
use crate::state::{Key, Menu};
use crate::tokens::{blend, fade, Tokens};

/// One option: its label, the small hint at its right, and whether it carries the microphone icon.
#[derive(Clone)]
pub struct Item {
    pub label: SharedString,
    pub hint: SharedString,
    pub mic: bool,
}

/// What a select reports to its owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Toggle,
    Close,
    Hover(usize),
    Pick(usize),
    Key(Key),
}

/// A select: its options, the chosen one, its menu state, the popup's width, and the owner's handler.
#[derive(IntoElement)]
pub struct Select {
    id: ElementId,
    items: Vec<Item>,
    chosen: usize,
    menu: Menu,
    width: f32,
    tokens: Tokens,
    on: On<Event>,
}

impl Select {
    /// A select. Input: its id, the options, the chosen option, the menu state, the tokens and the handler. Return: the select, its popup 280 wide.
    pub fn new(id: impl Into<ElementId>, items: Vec<Item>, (chosen, menu): (usize, Menu), tokens: Tokens, on: On<Event>) -> Self {
        Select { id: id.into(), items, chosen, menu, width: 280.0, tokens, on }
    }

    /// Sets the popup's width (at least 160, at most 320). Input: the width in dip. Return: the select.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width.clamp(160.0, 320.0);
        self
    }
}

/// The event a keystroke means to a select, if any: Enter and Space open it, Enter picks in an open one, Up and Down step, Escape closes an open one. Input: GPUI's key name, whether a modifier is held and whether the popup is open. Return: the event.
fn event_of(name: &str, modified: bool, open: bool) -> Option<Event> {
    match name {
        _ if modified => None,
        "enter" if open => Some(Event::Key(Key::Enter)),
        "enter" | "space" => Some(Event::Toggle),
        "down" => Some(Event::Key(Key::Down)),
        "up" => Some(Event::Key(Key::Up)),
        "escape" if open => Some(Event::Key(Key::Escape)),
        _ => None,
    }
}

/// The trigger: a raised 32 high button with the value (ellipsis when long) and the chevron, turned over while open. Input: the select, the window and the app. Return: the element.
fn trigger(s: &Select, window: &mut Window, cx: &mut App) -> AnyElement {
    let (t, id) = (s.tokens, s.id.clone());
    let state = pointer(&id, window, cx);
    let handle = focus_handle(&id, window, cx);
    let look = state.read(cx).look(None);
    let hover = animate((id.clone(), "hover"), amount(look), HOVER, window, cx);
    let pressed = f32::from(u8::from(look == Look::Pressed));
    let press = animate((id.clone(), "press"), pressed, PRESS, window, cx);
    let lift = animate((id.clone(), "shadow"), pressed, SHADOW, window, cx);
    let turn = animate((id.clone(), "chevron"), f32::from(u8::from(s.menu.open)), CHEVRON, window, cx);
    let item = s.items.len().checked_sub(1).and_then(|last| s.items.get(s.chosen.min(last)));
    let (on, key, open) = (s.on.clone(), s.on.clone(), s.menu.open);
    let body = div()
        .id(id)
        .role(Role::Button)
        .aria_label(item.map_or_else(SharedString::default, |i| i.label.clone()))
        .aria_expanded(open)
        .relative()
        .top(px(press))
        .flex()
        .items_center()
        .gap(px(8.0))
        .w_full()
        .h(px(32.0))
        .px(px(8.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(t.line)
        .bg(blend(t.control, t.control_hover, hover))
        .shadow(vec![
            shadow(fade(t.hi, 1.0 - lift), 1.0, 0.0, 0.0, true),
            shadow(fade(t.drop, 1.0 - lift), 1.0, 0.0, 0.0, false),
            shadow(fade(t.drop, lift), 1.0, 2.0, 0.0, true),
        ])
        .text_color(t.ink)
        .text_size(px(BODY))
        .line_height(px(18.0))
        .when(focused(&handle, window), |d| d.child(ring(&t, 8.0)))
        .when(item.is_some_and(|i| i.mic), |d| d.child(icon(Icon::Mic, t.muted)))
        .child(div().flex_1().min_w_0().truncate().child(item.map_or_else(SharedString::default, |i| i.label.clone())))
        .child(turned(Icon::Chevron, t.muted, 180.0 * turn));
    if item.is_none() {
        return body.opacity(0.45).into_any_element();
    }
    let body = track(body.track_focus(&handle).cursor_pointer(), &state);
    own_activation(body)
        .on_click(move |_, w, cx| on(Event::Toggle, w, cx))
        .capture_key_down(move |e, w, cx| {
            if let Some(event) = event_of(e.keystroke.key.as_str(), e.keystroke.modifiers.modified(), open) {
                key(event, w, cx);
                cx.stop_propagation();
            }
        })
        .into_any_element()
}

/// One option: 32 high, 8 dip padding and gap, 6 dip corners, the chosen one filled and the highlighted one washed; the label with its microphone icon and the hint at the right. Only an open popup's options answer the pointer. Input: the select, the option's index and the tokens. Return: the element.
fn item(s: &Select, i: usize, t: &Tokens) -> impl IntoElement {
    let it = &s.items[i];
    let (hover, pick) = (s.on.clone(), s.on.clone());
    div()
        .id(("option", i))
        .role(Role::ListBoxOption)
        .aria_label(it.label.clone())
        .aria_selected(i == s.chosen)
        .flex()
        .items_center()
        .gap(px(8.0))
        .h(px(32.0))
        .px(px(8.0))
        .rounded(px(6.0))
        .overflow_hidden()
        .whitespace_nowrap()
        .when(i == s.chosen, |d| d.bg(t.selected))
        .when(i != s.chosen && s.menu.hi == i, |d| d.bg(t.hover))
        .when(s.menu.open, |d| {
            d.on_mouse_move(move |_, w, cx| hover(Event::Hover(i), w, cx)).on_click(move |_, w, cx| pick(Event::Pick(i), w, cx))
        })
        .when(it.mic, |d| d.child(icon(Icon::Mic, t.muted)))
        .child(div().flex_1().min_w_0().truncate().child(it.label.clone()))
        .when(!it.hint.is_empty(), |d| d.child(div().flex_none().text_size(px(SMALL)).text_color(t.muted).child(it.hint.clone())))
}

/// The popup: 8 dip under the trigger, right-aligned with it, its opacity moving to open (1) or closed (0) as its timing says. Once it is closed it answers nothing, and nothing is drawn after its fade. Input: the select, the window and the app. Return: the popup, None when closed.
fn popup(s: &Select, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let t = s.tokens;
    let shown = animate((s.id.clone(), "popup"), f32::from(u8::from(s.menu.open)), popup_spec(s.menu.open), window, cx);
    if !s.menu.open && shown <= 0.001 {
        return None;
    }
    let list: Div = (0..s.items.len()).fold(div().flex().flex_col().gap(px(2.0)), |d, i| d.child(item(s, i, &t)));
    let panel = div()
        .id("popup")
        .role(Role::ListBox)
        .aria_label(SharedString::from("Options"))
        .absolute()
        .right_0()
        .top_full()
        .mt(px(8.0))
        .w(px(s.width))
        .p(px(4.0))
        .rounded(px(8.0))
        .bg(t.popup)
        .shadow(floating(&t, [0.14, 0.24, 0.2]))
        .text_color(t.ink)
        .text_size(px(BODY))
        .line_height(px(18.0))
        .opacity(shown.clamp(0.0, 1.0))
        .when(s.menu.open, |d| d.occlude())
        .child(list);
    Some(deferred(panel).priority(2).into_any_element())
}

/// The scrim: a square far larger than the window that takes the first click outside the popup and closes it, blocking everything under it, drawn under the popup and over the page. Input: the handler. Return: the element.
fn scrim(on: On<Event>) -> AnyElement {
    let scrim = div()
        .absolute()
        .top(px(-4000.0))
        .left(px(-4000.0))
        .size(px(8000.0))
        .occlude()
        .on_mouse_down(MouseButton::Left, move |_, w, cx| on(Event::Close, w, cx));
    deferred(scrim).priority(1).into_any_element()
}

impl RenderOnce for Select {
    /// The trigger in a relative box with the scrim and the popup while open or fading out.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let trigger = trigger(&self, window, cx);
        let popup = popup(&self, window, cx);
        let on = Rc::clone(&self.on);
        div().relative().w_full().max_w(px(256.0)).child(trigger).when(self.menu.open, |d| d.child(scrim(on))).children(popup)
    }
}
