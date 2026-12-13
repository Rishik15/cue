//! File: crates/cue-ui/src/settings/selector.rs
//! Purpose: The selector (Tauri's Segmented, refined by Artifact "Cue Settings shell"): a `CONTROL_H` recessed well (`Skin::well`, a hairline and an inner shadow) holding one button per option, each as wide as its word plus `SEG_PAD` a side and `SEG_GAP` apart; the chosen one sits on a raised face (`Skin::raised` with `Skin::lift`) `SEG_INSET` in from the well, which slides to it in 200 ms (`SLIDE`). A word is muted, ink when chosen or under the pointer (120 ms, `EASE`). Each option is a tab stop that Space or Enter chooses. The keyboard focus is a 2 dip accent edge inside the focused option on its `SEG_R` corners, so it never covers the raised face beside it.
//! Contents: Selector — the component and its builder; spans — each option's left edge and width; Selector::render; segment — one option.

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    div, px, AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Window,
};

use super::grid::{CONTROL_H, LABEL, LABEL_LH, SEG_GAP, SEG_INSET, SEG_PAD, SEG_R, SEG_WELL_R, TRACK};
use super::skin::Skin;
use super::surface::surface;
use super::text_width;
use crate::kit::interact::{activate, amount, focus_handle, focused, pointer, track, On};
use crate::motion::{animate, EASE, SLIDE};
use crate::tokens::blend;

/// A selector: its options, the chosen one, its screen-reader name, the skin and what choosing does.
#[derive(IntoElement)]
pub struct Selector {
    id: ElementId,
    options: Vec<SharedString>,
    chosen: usize,
    label: SharedString,
    skin: Skin,
    on: On<usize>,
}

impl Selector {
    /// A selector. Input: its id, the options, the chosen one, the name a screen reader says, the skin and the handler (given the chosen index). Return: the selector.
    pub fn new(
        id: impl Into<ElementId>,
        (options, chosen): (Vec<SharedString>, usize),
        label: impl Into<SharedString>,
        skin: &Skin,
        on: On<usize>,
    ) -> Self {
        Selector { id: id.into(), options, chosen, label: label.into(), skin: skin.clone(), on }
    }

    /// Each option's left edge inside the well's padding and its width: its word as the mockup tracks it (`TRACK`) plus `SEG_PAD` a side, `SEG_GAP` apart. Input: the window. Return: the spans.
    fn spans(&self, window: &Window) -> Vec<(f32, f32)> {
        let mut left = 0.0;
        self.options
            .iter()
            .map(|word| {
                let tracking = word.chars().count() as f32 * LABEL * TRACK;
                let w = text_width(word, LABEL, self.skin.strong, window) + tracking + 2.0 * SEG_PAD;
                let span = (left, w);
                left += w + SEG_GAP;
                span
            })
            .collect()
    }
}

impl RenderOnce for Selector {
    /// The well with the sliding raised face under the options.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let s = self.skin.clone();
        let spans = self.spans(window);
        let (x, w) = spans.get(self.chosen).copied().unwrap_or_default();
        let x = animate((self.id.clone(), "x"), x, SLIDE, window, cx);
        let w = animate((self.id.clone(), "w"), w, SLIDE, window, cx);
        let face =
            div().absolute().top(px(SEG_INSET)).bottom(px(SEG_INSET)).left(px(SEG_INSET + x)).w(px(w)).rounded(px(SEG_R)).child(surface(
                SEG_R,
                s.raised,
                s.lift.clone(),
            ));
        let segments: Vec<AnyElement> = spans.iter().enumerate().map(|(i, (_, w))| segment(&self, (i, *w), window, cx)).collect();
        div()
            .id(self.id.clone())
            .role(Role::RadioGroup)
            .aria_label(self.label.clone())
            .relative()
            .flex()
            .flex_none()
            .gap(px(SEG_GAP))
            .h(px(CONTROL_H))
            .p(px(SEG_INSET))
            .rounded(px(SEG_WELL_R))
            .bg(s.well)
            .shadow(s.well_shadow.clone())
            .child(face)
            .children(segments)
    }
}

/// One option: its word centred in its span's width in the strong weight, muted until chosen or under the pointer, over no fill of its own. Input: the selector, the option's index with its width, the window and the app. Return: the element.
fn segment(sel: &Selector, (i, w): (usize, f32), window: &mut Window, cx: &mut App) -> AnyElement {
    let (s, id) = (&sel.skin, ElementId::from((sel.id.clone(), i.to_string())));
    let state = pointer(&id, window, cx);
    let handle = focus_handle(&id, window, cx);
    let chosen = i == sel.chosen;
    let lit = chosen || amount(state.read(cx).look(None)) > 0.0;
    let ink = animate((id.clone(), "ink"), f32::from(u8::from(lit)), EASE, window, cx);
    let on = sel.on.clone();
    let body = div()
        .id(id)
        .role(Role::RadioButton)
        .aria_label(sel.options[i].clone())
        .aria_selected(chosen)
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .flex_none()
        .w(px(w))
        .h_full()
        .rounded(px(SEG_R))
        .text_size(px(LABEL))
        .line_height(px(LABEL_LH))
        .font_weight(s.strong)
        .text_color(blend(s.muted, s.ink, ink))
        .cursor_pointer()
        .track_focus(&handle)
        .when(focused(&handle, window), |d| d.child(div().absolute().inset_0().rounded(px(SEG_R)).border_2().border_color(s.accent)))
        .child(sel.options[i].clone());
    activate(track(body, &state), std::rc::Rc::new(move |w, cx| on(i, w, cx))).into_any_element()
}
