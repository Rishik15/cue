//! File: crates/cue-ui/src/kit/interact.rs
//! Purpose: What every interactive component shares: the pointer's state per control (hovered, pressed) kept by GPUI with the control, the look it gives (which the Kit window can force to show every state), the keyboard focus handle (a tab stop) and whether to show its ring, and the handler type through which a component reports to the view that owns its state.
//! Contents: Look — a control's visible state; Pointer / pointer — its state; track — the handlers that keep it; activate — click (and GPUI's keyboard click); own_activation — a control that takes Enter and Space itself; focus_handle / focused — the keyboard focus; On / Click / emit / click — reporting to the owner; amount — a look as an animation target.

use std::rc::Rc;

use gpui_kit::{App, Context, ElementId, Entity, FocusHandle, InteractiveElement, MouseButton, StatefulInteractiveElement, Window};

/// How a control looks now: at rest, under the pointer, or pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Rest,
    Hover,
    Pressed,
}

/// The pointer's state over one control.
#[derive(Default)]
pub struct Pointer {
    hovered: bool,
    pressed: bool,
}

impl Pointer {
    /// The look the state gives. Input: a look to show instead (for the Kit window's state boards). Return: the look.
    pub fn look(&self, forced: Option<Look>) -> Look {
        forced.unwrap_or(match (self.hovered, self.pressed) {
            (true, true) => Look::Pressed,
            (true, false) => Look::Hover,
            _ => Look::Rest,
        })
    }
}

/// The pointer state of the control `id`, kept while it is drawn. Input: the id, the window and the app. Return: the state.
pub fn pointer(id: &ElementId, window: &mut Window, cx: &mut App) -> Entity<Pointer> {
    window.use_keyed_state((id.clone(), "pointer"), cx, |_, _| Pointer::default())
}

/// Adds the handlers that keep a control's pointer state: entering and leaving, pressing and releasing. Input: the element and its state. Return: the element.
pub fn track<E: InteractiveElement + StatefulInteractiveElement>(element: E, state: &Entity<Pointer>) -> E {
    let (hover, down, up) = (state.clone(), state.clone(), state.clone());
    element
        .on_hover(move |on, _, cx| {
            hover.update(cx, |s, cx| {
                s.hovered = *on;
                s.pressed &= *on;
                cx.notify();
            });
        })
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            down.update(cx, |s, cx| {
                s.pressed = true;
                cx.notify();
            })
        })
        .on_mouse_up(MouseButton::Left, move |_, _, cx| {
            up.update(cx, |s, cx| {
                s.pressed = false;
                cx.notify();
            })
        })
}

/// Makes a control act on a click; GPUI's own keyboard click covers Enter and Space while it has the focus. Input: the element and the handler. Return: the element.
pub fn activate<E: StatefulInteractiveElement>(element: E, on: Click) -> E {
    element.on_click(move |_, window, cx| on(window, cx))
}

/// Takes Enter and Space for the control itself and stops GPUI's keyboard click, which would fire on the key's release. Input: the element. Return: the element.
pub fn own_activation<E: InteractiveElement>(element: E) -> E {
    element.capture_key_up(|event, _, cx| {
        if matches!(event.keystroke.key.as_str(), "enter" | "space") {
            cx.stop_propagation();
        }
    })
}

/// The keyboard focus handle of the control `id`, kept while it is drawn. Input: the id, the window and the app. Return: the handle.
pub fn focus_handle(id: &ElementId, window: &mut Window, cx: &mut App) -> FocusHandle {
    window.use_keyed_state((id.clone(), "focus"), cx, |_, cx| cx.focus_handle().tab_stop(true)).read(cx).clone()
}

/// Whether a control shows its focus ring: it has the focus and the last input was the keyboard's. Input: its handle and the window. Return: the answer.
pub fn focused(handle: &FocusHandle, window: &Window) -> bool {
    handle.is_focused(window) && window.last_input_was_keyboard()
}

/// What a component tells the view that owns its state.
pub type On<E> = Rc<dyn Fn(E, &mut Window, &mut App)>;

/// A plain click handler.
pub type Click = Rc<dyn Fn(&mut Window, &mut App)>;

/// A handler that runs on the view `cx` belongs to, for a component to call with what happened. Input: the view's context and its method. Return: the handler.
pub fn emit<V: 'static, E: 'static>(cx: &Context<V>, f: impl Fn(&mut V, E, &mut Window, &mut Context<V>) + 'static) -> On<E> {
    let view = cx.entity();
    Rc::new(move |event, window, app| view.update(app, |v, cx| f(v, event, window, cx)))
}

/// A click handler that runs on the view `cx` belongs to. Input: the view's context and its method. Return: the handler.
pub fn click<V: 'static>(cx: &Context<V>, f: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static) -> Click {
    let view = cx.entity();
    Rc::new(move |window, app| view.update(app, |v, cx| f(v, window, cx)))
}

/// A look as the target of an animation: 0 at rest, 1 under the pointer or pressed. Input: the look. Return: the target.
pub fn amount(look: Look) -> f32 {
    f32::from(u8::from(look != Look::Rest))
}
