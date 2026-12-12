//! File: crates/cue-ui/src/kit/popover.rs
//! Purpose: The recording popover (Artifact v19 `.pop`): 240 wide and at least 104 high (it grows to hold a wrapped message), 8 dip under the shortcut tray and right-aligned with it, a floating surface with the caps held so far (live) over a hint, and a footer whose main action is Cancel with an `esc` cap. Only its opacity moves, 100 ms in and 80 ms out.
//! Contents: HINT — the hint's text; hint — the hint or a refused key's message, wrapped; popover — the element while open or fading out; the wrap test.

use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    deferred, div, px, AnyElement, App, Div, ElementId, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Window,
};

use super::footer::{Action, Footer};
use super::interact::Click;
use super::keycap::{Cap, Legend, Size};
use super::style::{floating, SMALL};
use crate::motion::{animate, popup_spec};
use crate::tokens::Tokens;

/// What the popover asks for until a key is rejected.
const HINT: &str = "Press the keys you want to use";
/// The popover's width and least height (dip).
const WIDTH: f32 = 240.0;
const HEIGHT: f32 = 104.0;

/// The hint line: the hint or the message of a rejected key, centred and wrapped to the popover's width. Input: the text and the tokens. Return: the element.
fn hint(text: &str, t: &Tokens) -> Div {
    div()
        .max_w_full()
        .text_center()
        .text_size(px(SMALL))
        .line_height(px(16.0))
        .text_color(t.muted)
        .child(SharedString::from(text.to_owned()))
}

/// The popover of the tray `id`: its opacity moving to open (1) or closed (0) as its timing says; once closed it is not drawn. Input: the tray's id, whether recording, the caps held, the message of a rejected key, the tokens, what Cancel does, the window and the app. Return: the popover, None when closed.
pub fn popover(
    id: &ElementId,
    open: bool,
    (held, message): (&[SharedString], Option<&str>),
    t: &Tokens,
    cancel: Click,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let shown = animate((id.clone(), "popover"), f32::from(u8::from(open)), popup_spec(open), window, cx);
    if !open && shown <= 0.001 {
        return None;
    }
    let caps = div().flex().items_center().gap(px(6.0)).h(px(28.0)).children(held.iter().map(|k| Cap::text(k.clone(), Size::Key, *t)));
    let body = div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .px(px(12.0))
        .child(caps)
        .child(hint(message.unwrap_or(HINT), t));
    let action = Action { on: Some(Rc::clone(&cancel)), ..Action::new("Cancel", Legend::Text("esc".into()), true) };
    let panel = div()
        .id((id.clone(), "popover"))
        .role(Role::Dialog)
        .aria_label(SharedString::from("Record shortcut"))
        .absolute()
        .right_0()
        .top_full()
        .mt(px(8.0))
        .w(px(WIDTH))
        .min_h(px(HEIGHT))
        .flex()
        .flex_col()
        .rounded(px(8.0))
        .overflow_hidden()
        .bg(t.popup)
        .shadow(floating(t, [0.14, 0.24, 0.2]))
        .text_color(t.ink)
        .opacity(shown.clamp(0.0, 1.0))
        .when(open, |d| d.occlude())
        .child(body)
        .child(Footer::new((id.clone(), "footer"), "Cue", vec![action], *t));
    Some(deferred(panel).priority(2).into_any_element())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui_kit::{canvas, div, px, Context, IntoElement, ParentElement, Render, Styled, TestAppContext, Window};

    use super::{hint, WIDTH};
    use crate::tokens::tokens;

    /// A window holding the hint in a popover-wide body and recording how tall it is laid out.
    struct Probe {
        height: Rc<Cell<f32>>,
    }

    impl Render for Probe {
        /// The hint with Cue's longest refusal in the body's width, with a canvas over it that reads its height.
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let seen = self.height.clone();
            let text = "Add a modifier key (Ctrl, Alt, Shift, Win) or use an F-key. A modifier alone needs two, or Alt or Win.";
            let measure = canvas(move |bounds, _, _| seen.set(f32::from(bounds.size.height)), |_, (), _, _| {}).absolute().size_full();
            div().w(px(WIDTH - 24.0)).child(div().relative().child(hint(text, &tokens("dark", "Inter", true))).child(measure))
        }
    }

    /// A refused key's message wraps onto several lines inside the popover's width instead of staying on one clipped line.
    #[gpui_kit::test]
    fn a_long_message_wraps_inside_the_popover(cx: &mut TestAppContext) {
        let height = Rc::new(Cell::new(0.0));
        let seen = height.clone();
        let (_, cx) = cx.add_window_view(move |_, _| Probe { height: seen });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(height.get() >= 48.0, "the message laid out {} dip high", height.get());
    }
}
