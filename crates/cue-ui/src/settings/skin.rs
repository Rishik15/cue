//! File: crates/cue-ui/src/settings/skin.rs
//! Purpose: The Settings window's colours, shadows and weights for one theme variant, worked out from `src/themes.json`'s roles as the approved Artifact "Cue Settings shell" (step 7, `steps.css` over `src/styles.css`) mixes them, `color-mix` in sRGB: the neutral roles and their derived lines and fills, the recessed wells (the search field and the selector's track), the raised face (the selection and the dropdown button), the card and the menu, and the switch. Light and dark differ only where the design gives two values.
//! Contents: Skin — every colour, shadow and weight of the window; skin — the Skin of a saved mode and family; Skin::of — the Skin of one variant's roles; ring / drop — shadow shorthands; tests.

use gpui_kit::{point, px, BoxShadow, FontWeight, Hsla};

use crate::theme::{hex, mix, over, resolve, themes, Rgb};

/// Every colour, shadow and weight the Settings window paints, named for its role.
#[derive(Clone, Debug, PartialEq)]
pub struct Skin {
    pub dark: bool,
    pub bg: Hsla,
    pub sidebar: Hsla,
    pub card: Hsla,
    pub ink: Hsla,
    pub muted: Hsla,
    pub accent: Hsla,
    pub line: Hsla,
    pub line_strong: Hsla,
    pub hover: Hsla,
    pub selected: Hsla,
    pub mark: Hsla,
    pub close: Hsla,
    pub white: Hsla,
    pub field: Hsla,
    pub field_line: Hsla,
    pub field_shadow: Vec<BoxShadow>,
    pub placeholder: Hsla,
    pub well: Hsla,
    pub well_shadow: Vec<BoxShadow>,
    pub raised: Hsla,
    pub lift: Vec<BoxShadow>,
    pub button_lift: Vec<BoxShadow>,
    pub button_hover: Hsla,
    pub menu: Hsla,
    pub menu_shadow: Vec<BoxShadow>,
    pub card_shadow: Vec<BoxShadow>,
    pub off: Hsla,
    pub off_hover: Hsla,
    pub on: Hsla,
    pub on_hover: Hsla,
    pub knob_off: Hsla,
    pub knob_on: Hsla,
    pub knob_shadow: Vec<BoxShadow>,
    pub scrollbar: Hsla,
    pub text: FontWeight,
    pub strong: FontWeight,
}

const BLACK: Rgb = [0.0; 3];
const WHITE: Rgb = [1.0; 3];
/// The caption close button's hover red, the same in every theme as on Windows (`--close`).
const CLOSE: Rgb = [196.0 / 255.0, 43.0 / 255.0, 28.0 / 255.0];
/// The dark knob when off (`#b9b9be`).
const KNOB_OFF: Rgb = [185.0 / 255.0, 185.0 / 255.0, 190.0 / 255.0];

/// A ring of `spread` dip in a colour, outside or inset. Input: the colour, the spread and whether it is inset. Return: the shadow.
fn ring(color: Hsla, spread: f32, inset: bool) -> BoxShadow {
    BoxShadow { color, offset: point(px(0.0), px(0.0)), blur_radius: px(0.0), spread_radius: px(spread), inset }
}

/// A soft drop shadow in black, from the mockup's CSS values. GPUI's blur is the shadow's sigma, half of the CSS blur (INVARIANTS), so the blur is halved here. Input: the alpha, the offset down, the CSS blur, the spread and whether it is inset. Return: the shadow.
fn drop(alpha: f32, y: f32, blur: f32, spread: f32, inset: bool) -> BoxShadow {
    BoxShadow { color: over(BLACK, alpha), offset: point(px(0.0), px(y)), blur_radius: px(blur / 2.0), spread_radius: px(spread), inset }
}

/// A dark surface's lit top edge, a 1 dip inset line of white, before its other shadows. Input: the white's alpha and the other shadows. Return: the shadows.
fn lit(alpha: f32, rest: Vec<BoxShadow>) -> Vec<BoxShadow> {
    let edge =
        BoxShadow { color: over(WHITE, alpha), offset: point(px(0.0), px(1.0)), blur_radius: px(0.0), spread_radius: px(0.0), inset: true };
    std::iter::once(edge).chain(rest).collect()
}

/// The Skin of the saved mode ("System", "Light" or "Dark") and family, the default family's dark variant when the file cannot be read. Input: the mode, the family id and whether Windows is dark. Return: the skin.
pub fn skin(mode: &str, family: &str, system_dark: bool) -> Skin {
    let (dark, roles) = resolve(themes(), mode, family, system_dark).unwrap_or((true, &serde_json::Value::Null));
    let fallback = if dark { FALLBACK_DARK } else { FALLBACK_LIGHT };
    let role = |i: usize, name: &str| roles.get(name).and_then(serde_json::Value::as_str).and_then(hex).unwrap_or(fallback[i]);
    let names = ["bg", "sidebar", "card", "ink", "muted", "accent"];
    Skin::of(dark, std::array::from_fn(|i| role(i, names[i])))
}

/// The default family's roles, used when `themes.json` cannot be read, in the order bg, sidebar, card, ink, muted, accent.
const FALLBACK_DARK: [Rgb; 6] =
    [[0.118, 0.118, 0.118], [0.145, 0.145, 0.153], [0.173, 0.173, 0.18], [0.961, 0.961, 0.969], [0.643, 0.643, 0.659], [0.039, 0.518, 1.0]];
const FALLBACK_LIGHT: [Rgb; 6] =
    [[0.961, 0.961, 0.969], [0.922, 0.922, 0.941], [1.0, 1.0, 1.0], [0.114, 0.114, 0.122], [0.416, 0.416, 0.435], [0.0, 0.443, 0.89]];

impl Skin {
    /// The Skin of one variant. Input: whether it is dark and its roles bg, sidebar, card, ink, muted and accent. Return: the skin.
    pub fn of(dark: bool, [bg, sidebar, card, ink, muted, accent]: [Rgb; 6]) -> Skin {
        let derive = |name: &str| themes()["derive"].get(name).and_then(serde_json::Value::as_f64).map_or(0.1, |v| v as f32);
        let line = over(ink, derive("line"));
        let raised = if dark { mix(ink, card, 0.13) } else { card };
        let base = Skin {
            dark,
            bg: over(bg, 1.0),
            sidebar: over(sidebar, 1.0),
            card: over(card, 1.0),
            ink: over(ink, 1.0),
            muted: over(muted, 1.0),
            accent: over(accent, 1.0),
            line,
            line_strong: over(ink, derive("lineStrong")),
            hover: over(ink, derive("hover")),
            selected: over(ink, derive("selected")),
            mark: over(accent, derive("accentMark")),
            close: over(CLOSE, 1.0),
            white: over(WHITE, 1.0),
            field: over(bg, 1.0),
            field_line: line,
            field_shadow: vec![drop(0.4, 1.0, 2.0, 0.0, true)],
            placeholder: over(muted, 1.0),
            well: over(bg, 1.0),
            well_shadow: vec![ring(line, 1.0, true), drop(0.4, 1.0, 2.0, 0.0, true)],
            raised: over(raised, 1.0),
            lift: lit(0.06, vec![ring(over(WHITE, 0.05), 1.0, false), drop(0.36, 1.0, 3.0, 0.0, false)]),
            button_lift: lit(0.06, vec![ring(over(WHITE, 0.05), 1.0, false)]),
            button_hover: over(mix(ink, raised, 0.04), 1.0),
            menu: over(card, 1.0),
            menu_shadow: vec![ring(line, 1.0, false)],
            card_shadow: lit(0.04, vec![ring(line, 1.0, false), drop(0.24, 1.0, 2.0, 0.0, false)]),
            off: over(ink, 0.11),
            off_hover: over(ink, 0.16),
            on: over(mix(muted, card, 0.88), 1.0),
            on_hover: over(mix(muted, ink, 0.88), 1.0),
            knob_off: over(KNOB_OFF, 1.0),
            knob_on: over(WHITE, 1.0),
            knob_shadow: vec![drop(0.24, 1.0, 2.0, 0.0, false), drop(0.16, 0.0, 1.0, 0.0, false)],
            scrollbar: over(mix(muted, card, 0.70), 1.0),
            text: FontWeight::NORMAL,
            strong: FontWeight::MEDIUM,
        };
        if dark {
            base
        } else {
            Skin::light(base, (sidebar, card, ink, muted))
        }
    }

    /// The light variant's own values over the dark rules: a pale well, soft layered lifts, a fainter dropdown edge and a white knob. Input: the skin as the dark rules give it and the roles sidebar, card, ink and muted. Return: the skin.
    fn light(base: Skin, (sidebar, card, ink, muted): (Rgb, Rgb, Rgb, Rgb)) -> Skin {
        let tint = over(mix(muted, ink, 0.8), 1.0);
        Skin {
            field: over(mix(sidebar, BLACK, 0.94), 1.0),
            field_line: over(ink, 0.09),
            field_shadow: vec![drop(0.12, 1.0, 2.0, 0.0, true)],
            placeholder: tint,
            well: over(mix(card, BLACK, 0.93), 1.0),
            well_shadow: vec![ring(base.line, 1.0, true), drop(0.1, 1.0, 2.0, 0.0, true)],
            lift: vec![ring(over(BLACK, 0.06), 1.0, false), drop(0.08, 1.0, 2.0, 0.0, false), drop(0.08, 2.0, 6.0, -2.0, false)],
            button_lift: vec![ring(over(BLACK, 0.1), 1.0, false)],
            menu_shadow: vec![ring(over(BLACK, 0.08), 1.0, false)],
            card_shadow: vec![ring(over(BLACK, 0.06), 1.0, false), drop(0.04, 1.0, 3.0, 0.0, false)],
            off: over(ink, 0.13),
            off_hover: over(ink, 0.18),
            on: over(mix(muted, card, 0.9), 1.0),
            on_hover: over(muted, 1.0),
            knob_off: over(WHITE, 1.0),
            strong: FontWeight(470.0),
            knob_shadow: vec![ring(over(BLACK, 0.06), 0.5, false), drop(0.22, 1.0, 3.0, 0.0, false)],
            ..base
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::Rgba;

    use super::skin;

    /// The rendered mockup's colours: the dark selection is ink 13 percent over the card, the dark on-track muted 88 over the card, the light well the card 93 over black and the light search field the sidebar 94 over black.
    #[test]
    fn the_mixes_match_the_mockups_render() {
        let near = |a: f32, b: f32| (a - b).abs() < 0.002;
        let dark = skin("Dark", "default", false);
        assert!(near(Rgba::from(dark.raised).r, 0.27502));
        assert!(near(Rgba::from(dark.on).r, 0.586667));
        let light = skin("Light", "default", false);
        assert!(near(Rgba::from(light.well).r, 0.93));
        assert!(near(Rgba::from(light.field).r, 0.866275));
        assert!(near(Rgba::from(light.placeholder).r, 0.355294));
        assert!(dark.dark && !light.dark);
    }

    /// The menu is opaque in both variants, its card colour, as the mockup's blurred menu renders over a plain card: GPUI has no backdrop blur, so a translucent menu would show the theme names behind it.
    #[test]
    fn the_menu_is_opaque() {
        for mode in ["Dark", "Light"] {
            let s = skin(mode, "default", false);
            assert_eq!((s.menu.a, s.menu), (1.0, s.card), "{mode}");
        }
    }

    /// A CSS shadow "0 1 2" becomes GPUI's sigma 1: half its blur, the same offset.
    #[test]
    fn a_css_blur_is_halved_to_gpuis_sigma() {
        let shadow = super::drop(0.24, 1.0, 2.0, 0.0, false);
        assert_eq!((f32::from(shadow.blur_radius), f32::from(shadow.offset.y)), (1.0, 1.0));
    }

    /// Every family gives both variants a readable ink and muted text on the card.
    #[test]
    fn every_family_reads() {
        for id in ["default", "github", "sepia", "aubergine", "terracotta", "forest"] {
            for mode in ["Dark", "Light"] {
                let s = skin(mode, id, false);
                assert!((s.ink.l - s.card.l).abs() > 0.5 && (s.muted.l - s.card.l).abs() > 0.2, "{id} {mode}");
            }
        }
    }
}
