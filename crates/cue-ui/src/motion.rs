//! File: crates/cue-ui/src/motion.rs
//! Purpose: Every duration and curve of the kit's motion and of the dictionary windows', as their approved designs set them in CSS, as one table of `Spec`s a component asks for by name; a transition's value is sampled by `animate` from the one place that owns the clock (GPUI's `motion::transition`, which retargets from the value on screen and follows the reduced-motion setting).
//! Contents: Curve / Spec — a timing; the named specs (HOVER, PRESS, SHADOW, SWITCH, THUMB, CHEVRON, POPUP_IN, POPUP_OUT, FADE, CAP, SURFACE_IN, SURFACE_OUT, ROW) and the Settings window's (TOGGLE, SLIDE, EASE, TILE, MENU_IN, MENU_OUT, FLASH); easing — a curve as GPUI's Easing; play — a one-shot fall from 1 to 0; transition — a Spec as GPUI's Transition; animate — a value moving to its target; popup_spec — the opening or closing popup's timing; tests.

use std::time::Duration;

use gpui_kit::base::motion::{transition, Transition};
use gpui_kit::base::{animate_keyframes, Easing, Keyframe, Keyframes, Timing};
use gpui_kit::{App, ElementId, Window};

/// A CSS timing function.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Curve {
    Ease,
    EaseIn,
    EaseOut,
    Bezier(f32, f32, f32, f32),
}

/// How long a property takes to reach its target and on which curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spec {
    pub ms: u64,
    pub curve: Curve,
}

/// A button, tray, caps and footer label take 120 ms to change colour (`transition: ... 120ms`, the default `ease`).
pub const HOVER: Spec = Spec { ms: 120, curve: Curve::Ease };
/// A raised control's press: 90 ms on the sharp ease-out `cubic-bezier(.22, 1, .36, 1)`.
pub const PRESS: Spec = Spec { ms: 90, curve: Curve::Bezier(0.22, 1.0, 0.36, 1.0) };
/// A raised control's shadows: 90 ms on plain `ease`, not the press curve.
pub const SHADOW: Spec = Spec { ms: 90, curve: Curve::Ease };
/// A key cap's press: 80 ms.
pub const CAP: Spec = Spec { ms: 80, curve: Curve::Ease };
/// The toggle's track colour: 160 ms.
pub const SWITCH: Spec = Spec { ms: 160, curve: Curve::Ease };
/// The toggle's thumb slide: 220 ms on `cubic-bezier(.3, 1.35, .5, 1)`, which overshoots a little before it settles.
pub const THUMB: Spec = Spec { ms: 220, curve: Curve::Bezier(0.3, 1.35, 0.5, 1.0) };
/// The select chevron's turn: 200 ms on the press curve.
pub const CHEVRON: Spec = Spec { ms: 200, curve: Curve::Bezier(0.22, 1.0, 0.36, 1.0) };
/// A popup fading in: 100 ms ease-out.
pub const POPUP_IN: Spec = Spec { ms: 100, curve: Curve::EaseOut };
/// A popup fading out: 80 ms ease-out, quicker than it opened.
pub const POPUP_OUT: Spec = Spec { ms: 80, curve: Curve::EaseOut };
/// A list's edge fade appearing or going: 120 ms ease-out.
pub const FADE: Spec = Spec { ms: 120, curve: Curve::EaseOut };
/// A dictionary window opening: 110 ms on `.float-card`'s curve.
pub const SURFACE_IN: Spec = Spec { ms: 110, curve: Curve::Bezier(0.2, 0.8, 0.2, 1.0) };
/// A dictionary window closing: 80 ms ease-in.
pub const SURFACE_OUT: Spec = Spec { ms: 80, curve: Curve::EaseIn };
/// The highlight of a listed word moving to another row: 80 ms ease-out.
pub const ROW: Spec = Spec { ms: 80, curve: Curve::EaseOut };

/// The Settings window's switch: knob, track and knob colours together in 280 ms on `--ease-toggle`, `cubic-bezier(0.4, 0, 0.2, 1)`, symmetric and without overshoot.
pub const TOGGLE: Spec = Spec { ms: 280, curve: Curve::Bezier(0.4, 0.0, 0.2, 1.0) };
/// The selector's selection sliding to the chosen segment: 200 ms on `cubic-bezier(0.32, 0.72, 0, 1)`.
pub const SLIDE: Spec = Spec { ms: 200, curve: Curve::Bezier(0.32, 0.72, 0.0, 1.0) };
/// The Settings window's colour changes (header buttons, segments, the dropdown button): 120 ms on `--ease-out`, `cubic-bezier(0.23, 1, 0.32, 1)`.
pub const EASE: Spec = Spec { ms: 120, curve: Curve::Bezier(0.23, 1.0, 0.32, 1.0) };
/// A theme tile's ring changing: 150 ms on `--ease-out`.
pub const TILE: Spec = Spec { ms: 150, curve: Curve::Bezier(0.23, 1.0, 0.32, 1.0) };
/// The dropdown's menu opening (140 ms) and closing (80 ms) on `--ease-out`.
pub const MENU_IN: Spec = Spec { ms: 140, curve: Curve::Bezier(0.23, 1.0, 0.32, 1.0) };
pub const MENU_OUT: Spec = Spec { ms: 80, curve: Curve::Bezier(0.23, 1.0, 0.32, 1.0) };
/// A setting opened from search flashing its row: 1.2 s on `--ease-out` (`@keyframes flash`).
pub const FLASH: Spec = Spec { ms: 1200, curve: Curve::Bezier(0.23, 1.0, 0.32, 1.0) };

/// A curve as GPUI's easing (CSS `ease` is `cubic-bezier(.25, .1, .25, 1)`, `ease-in` `cubic-bezier(.42, 0, 1, 1)` and `ease-out` `cubic-bezier(0, 0, .58, 1)`).
fn easing(curve: Curve) -> Easing {
    match curve {
        Curve::Ease => Easing::Ease,
        Curve::EaseIn => Easing::EaseIn,
        Curve::EaseOut => Easing::EaseOut,
        Curve::Bezier(x1, y1, x2, y2) => Easing::CubicBezier { x1, y1, x2, y2 },
    }
}

/// A one-shot fall from 1 to 0 on a spec, from the first frame that asks for it under this id; a new id plays it again, and reduced motion skips it. Input: the id (with a generation of the caller's to replay), the spec, the window and the app. Return: the value now.
pub fn play(id: impl Into<ElementId>, spec: Spec, window: &mut Window, cx: &mut App) -> f32 {
    let Ok(frames) = Keyframes::try_new([Keyframe::new(0.0, 1.0_f32).ease(easing(spec.curve)), Keyframe::new(1.0, 0.0)]) else {
        return 0.0;
    };
    animate_keyframes(id.into(), &frames, Timing::new(Duration::from_millis(spec.ms)), window, cx).value
}

/// A Spec as GPUI's Transition. Input: the spec. Return: the transition.
pub fn transition_of(spec: Spec) -> Transition {
    Transition::new(Duration::from_millis(spec.ms)).easing(easing(spec.curve))
}

/// A value moving toward its target as the spec says, from where it is on screen when the target changes; it asks for the next frame only while it moves, so a still control costs nothing. Input: a name for this value (unique within the element), its target, the spec, the window and the app. Return: the value now.
pub fn animate(id: impl Into<ElementId>, target: f32, spec: Spec, window: &mut Window, cx: &mut App) -> f32 {
    transition(id.into(), target, transition_of(spec), window, cx)
}

/// The timing of a popup's opacity: in when it is going to be open, out when it is going to close. Input: whether it is open. Return: the spec.
pub fn popup_spec(open: bool) -> Spec {
    if open {
        POPUP_IN
    } else {
        POPUP_OUT
    }
}

#[cfg(test)]
mod tests {
    use super::{easing, popup_spec, Curve, POPUP_IN, POPUP_OUT, THUMB};

    /// A popup opens in 100 ms and closes in 80, the close being the quicker.
    #[test]
    fn a_popup_closes_faster_than_it_opens() {
        assert_eq!((popup_spec(true).ms, popup_spec(false).ms), (100, 80));
        const { assert!(POPUP_OUT.ms < POPUP_IN.ms) };
    }

    /// The thumb's curve starts at 0, passes 1 (the overshoot) and ends at 1; ease-out is fast first.
    #[test]
    fn the_thumb_overshoots_and_settles() {
        let thumb = easing(THUMB.curve);
        let peak = (1..100).map(|i| thumb.sample(i as f32 / 100.0)).fold(0.0_f32, f32::max);
        assert_eq!((thumb.sample(0.0), thumb.sample(1.0)), (0.0, 1.0));
        assert!(peak > 1.0 && peak < 1.2, "peak {peak}");
        assert!(easing(Curve::EaseOut).sample(0.5) > 0.6);
    }
}
