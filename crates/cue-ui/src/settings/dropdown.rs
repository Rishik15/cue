//! File: crates/cue-ui/src/settings/dropdown.rs
//! Purpose: The dropdown (Tauri's settings Select, refined by Artifact "Cue Settings shell"): a raised `DROPDOWN_W` by `CONTROL_H` button (`Skin::raised`, `Skin::button_lift`) with the chosen value and a 14 dip chevron, a touch lighter under the pointer or while open (120 ms, `EASE`), and a menu of the button's width and edges, `MENU_GAP` under it, or over it when the window has no room below: `MENU_PAD` padding, `ITEM_H` items `ITEM_GAP` apart, the chosen one filled and the highlighted one washed. Only the menu's opacity moves (140 ms in, 80 out; GPUI cannot scale it). The keys and the outside click are the kit select's (`event_of`, `scrim`), the state is the owner's `state::Menu`.
//! Contents: Dropdown — the component and its builder; Placed — the button's last laid-out bounds; Dropdown::render; button; menu; item; upward — whether the menu opens over the button.

use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    canvas, deferred, div, px, AnyElement, App, Bounds, ElementId, Entity, InteractiveElement, IntoElement, ParentElement, Pixels,
    RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window,
};

use super::grid::{
    CONTROL_H, CONTROL_R, DROPDOWN_LEFT, DROPDOWN_RIGHT, DROPDOWN_W, ITEM_GAP, ITEM_H, ITEM_PAD, ITEM_R, LABEL, LABEL_LH, MENU_GAP,
    MENU_PAD, MENU_R,
};
use super::skin::Skin;
use super::surface::surface;
use crate::glyphs::{icon, Icon};
use crate::kit::interact::{amount, focus_handle, focused, own_activation, pointer, track, On};
use crate::kit::{event_of, ring, scrim, SelectEvent as Event};
use crate::motion::{animate, EASE, MENU_IN, MENU_OUT};
use crate::state::Menu;
use crate::tokens::blend;

/// A dropdown: its options, the chosen one with its menu state, its screen-reader name, the skin and the owner's handler.
#[derive(IntoElement)]
pub struct Dropdown {
    id: ElementId,
    options: Vec<SharedString>,
    chosen: usize,
    menu: Menu,
    label: SharedString,
    skin: Skin,
    on: On<Event>,
}

/// The button's bounds as last laid out, from which the menu decides whether it opens over the button.
#[derive(Default)]
struct Placed(Option<Bounds<Pixels>>);

impl Dropdown {
    /// A dropdown. Input: its id, the options, the chosen one and the menu state, the name a screen reader says, the skin and the handler. Return: the dropdown.
    pub fn new(
        id: impl Into<ElementId>,
        options: Vec<SharedString>,
        (chosen, menu): (usize, Menu),
        label: impl Into<SharedString>,
        skin: &Skin,
        on: On<Event>,
    ) -> Self {
        Dropdown { id: id.into(), options, chosen, menu, label: label.into(), skin: skin.clone(), on }
    }
}

/// Whether the menu opens over the button: when, laid out under it, it would pass the window's bottom edge. Input: the button's bounds, the number of options and the window's height. Return: the answer.
fn upward(button: Bounds<Pixels>, items: usize, window_h: f32) -> bool {
    let menu = 2.0 * MENU_PAD + items as f32 * ITEM_H + items.saturating_sub(1) as f32 * ITEM_GAP;
    f32::from(button.bottom()) + MENU_GAP + menu > window_h
}

impl RenderOnce for Dropdown {
    /// The button, and while open or fading out the scrim and the menu.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let placed = window.use_keyed_state((self.id.clone(), "placed"), cx, |_, _| Placed::default());
        let button = button(&self, &placed, window, cx);
        let menu = menu(&self, &placed, window, cx);
        let on = Rc::clone(&self.on);
        div().relative().flex_none().child(button).when(self.menu.open, |d| d.child(scrim(on))).children(menu)
    }
}

/// The button: the chosen value (an ellipsis when long) and the chevron, raised, lighter under the pointer or while open; its bounds are kept for the menu. Input: the dropdown, where its bounds go, the window and the app. Return: the element.
fn button(d: &Dropdown, placed: &Entity<Placed>, window: &mut Window, cx: &mut App) -> AnyElement {
    let (s, id) = (&d.skin, d.id.clone());
    let state = pointer(&id, window, cx);
    let handle = focus_handle(&id, window, cx);
    let lit = d.menu.open || amount(state.read(cx).look(None)) > 0.0;
    let hover = animate((id.clone(), "hover"), f32::from(u8::from(lit)), EASE, window, cx);
    let value = d.options.get(d.chosen).cloned().unwrap_or_default();
    let keep = placed.clone();
    let measure = canvas(move |bounds, _, cx| keep.update(cx, |p, _| p.0 = Some(bounds)), |_, (), _, _| {}).absolute().size_full();
    let (on, key, open) = (d.on.clone(), d.on.clone(), d.menu.open);
    let body = div()
        .id(id)
        .role(Role::ComboBox)
        .aria_label(d.label.clone())
        .aria_expanded(open)
        .relative()
        .flex()
        .items_center()
        .justify_between()
        .w(px(DROPDOWN_W))
        .h(px(CONTROL_H))
        .pl(px(DROPDOWN_LEFT))
        .pr(px(DROPDOWN_RIGHT))
        .rounded(px(CONTROL_R))
        .text_size(px(LABEL))
        .line_height(px(LABEL_LH))
        .font_weight(s.strong)
        .text_color(s.ink)
        .cursor_pointer()
        .track_focus(&handle)
        .child(surface(CONTROL_R, blend(s.raised, s.button_hover, hover), s.button_lift.clone()))
        .child(measure)
        .when(focused(&handle, window), |e| e.child(ring(s.accent, CONTROL_R)))
        .child(div().min_w_0().truncate().child(value))
        .child(icon(Icon::Down, s.muted));
    own_activation(track(body, &state))
        .on_click(move |_, w, cx| on(Event::Toggle, w, cx))
        .capture_key_down(move |e, w, cx| {
            if let Some(event) = event_of(e.keystroke.key.as_str(), e.keystroke.modifiers.modified(), open) {
                key(event, w, cx);
                cx.stop_propagation();
            }
        })
        .into_any_element()
}

/// The menu, at its animated opacity, under the button or over it when there is no room below, with the button's width and edges; once closed it answers nothing and is not drawn after its fade. Input: the dropdown, the button's bounds, the window and the app. Return: the menu, None when closed.
fn menu(d: &Dropdown, placed: &Entity<Placed>, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let s = &d.skin;
    let spec = if d.menu.open { MENU_IN } else { MENU_OUT };
    let shown = animate((d.id.clone(), "menu"), f32::from(u8::from(d.menu.open)), spec, window, cx);
    if !d.menu.open && shown <= 0.001 {
        return None;
    }
    let window_h = f32::from(window.viewport_size().height);
    let up = placed.read(cx).0.is_some_and(|b| upward(b, d.options.len(), window_h));
    let items = (0..d.options.len()).fold(div().flex().flex_col().gap(px(ITEM_GAP)), |list, i| list.child(item(d, i)));
    let panel = div()
        .id((d.id.clone(), "menu"))
        .role(Role::ListBox)
        .aria_label(d.label.clone())
        .absolute()
        .right_0()
        .map(|p| if up { p.bottom_full().mb(px(MENU_GAP)) } else { p.top_full().mt(px(MENU_GAP)) })
        .w(px(DROPDOWN_W))
        .p(px(MENU_PAD))
        .rounded(px(MENU_R))
        .text_size(px(LABEL))
        .line_height(px(LABEL_LH))
        .font_weight(s.strong)
        .text_color(s.ink)
        .opacity(shown.clamp(0.0, 1.0))
        .when(d.menu.open, |p| p.occlude())
        .child(surface(MENU_R, s.menu, s.menu_shadow.clone()))
        .child(items);
    Some(deferred(panel).priority(2).into_any_element())
}

/// One option: `ITEM_H` high, `ITEM_PAD` a side, the chosen one filled and the highlighted one washed; only an open menu's options answer the pointer. Input: the dropdown and the option's index. Return: the element.
fn item(d: &Dropdown, i: usize) -> impl IntoElement {
    let s = &d.skin;
    let (hover, pick) = (d.on.clone(), d.on.clone());
    div()
        .id(("option", i))
        .role(Role::ListBoxOption)
        .aria_label(d.options[i].clone())
        .aria_selected(i == d.chosen)
        .flex()
        .items_center()
        .h(px(ITEM_H))
        .px(px(ITEM_PAD))
        .rounded(px(ITEM_R))
        .when(i == d.chosen, |e| e.bg(s.selected))
        .when(i != d.chosen && d.menu.hi == i, |e| e.bg(s.hover))
        .when(d.menu.open, |e| {
            e.on_mouse_move(move |_, w, cx| hover(Event::Hover(i), w, cx)).on_click(move |_, w, cx| pick(Event::Pick(i), w, cx))
        })
        .child(div().min_w_0().truncate().child(d.options[i].clone()))
}

#[cfg(test)]
mod tests {
    use gpui_kit::{point, px, size, Bounds};

    use super::upward;

    /// The General page's button (its bottom at 498 in the 565 high window) opens its four-option menu upward, as the mockup does; the same button near the top opens it downward.
    #[test]
    fn the_menu_flips_when_there_is_no_room_below() {
        let at = |top: f32| Bounds::new(point(px(611.0), px(top)), size(px(144.0), px(28.0)));
        assert!(upward(at(470.0), 4, 565.0));
        assert!(!upward(at(227.0), 4, 565.0));
    }
}
