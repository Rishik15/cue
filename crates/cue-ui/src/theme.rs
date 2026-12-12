//! File: crates/cue-ui/src/theme.rs
//! Purpose: Cue's theme as the dictionary windows paint it: the saved Appearance mode and family resolved against `src/themes.json` (the same file the webview pages paint from) to one variant, and the lookup surface's derived colours worked out as `src/styles.css` mixes them (`color-mix` in sRGB).
//! Contents: WELL / well — the search well, the kit's; themes — `themes.json` parsed once; Palette — the colours the Card and Search window use; resolve — the variant a mode and family give; palette — the Palette of the saved theme; hex / mix / over — colour arithmetic; tests.

use std::sync::OnceLock;

use gpui_kit::{Hsla, Rgba};
use serde_json::Value;

/// Cue's themes, the one source of every colour.
const THEMES: &str = include_str!("../../../src/themes.json");

/// How much black the light search well adds to the window colour (a dark well is the window colour itself): the kit's well, which the dictionary's search well and the Settings window share; the muted placeholder stays readable on it (4.5:1) in every family, which `scripts/check/check-themes.mjs` checks from this line.
const WELL: f32 = 0.04;

/// The search well, the kit's (`Tokens::well`): the window colour, a touch darker in a light theme. Input: whether the theme is dark and its window colour. Return: the well.
pub(crate) fn well(dark: bool, bg: Rgb) -> Rgb {
    if dark {
        bg
    } else {
        mix([0.0; 3], bg, WELL)
    }
}

/// `themes.json` parsed once for the whole process (an unreadable file is an empty value, which resolves to the fallback colours). Return: the parsed file.
pub(crate) fn themes() -> &'static Value {
    static PARSED: OnceLock<Value> = OnceLock::new();
    PARSED.get_or_init(|| serde_json::from_str(THEMES).unwrap_or_default())
}

/// The colours of the dictionary surfaces, named for their roles in `styles.css`; the search well with its inner shadow, the key cap's border, and the surface's ring and its near and far drop shadow are the approved design's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub card: Hsla,
    pub ink: Hsla,
    pub muted: Hsla,
    pub control: Hsla,
    pub line: Hsla,
    pub sel: Hsla,
    pub key: Hsla,
    pub title: Hsla,
    pub title_rule: Hsla,
    pub gloss: Hsla,
    pub thumb: Hsla,
    pub mark: Hsla,
    pub well: Hsla,
    pub well_shadow: Hsla,
    pub ring: Hsla,
    pub near: Hsla,
    pub far: Hsla,
}

/// An sRGB colour as three channels from 0 to 1.
pub(crate) type Rgb = [f32; 3];

/// The roles of the variant a saved mode ("System", "Light" or "Dark") and family give, as `resolveTheme` in `src/themes.ts`: an unknown family is the first one. Input: the themes file, the mode, the family id and whether Windows is dark. Return: whether it is dark and the variant's roles, None when the file has no families.
pub fn resolve<'a>(themes: &'a Value, mode: &str, family: &str, system_dark: bool) -> Option<(bool, &'a Value)> {
    let dark = mode == "Dark" || (mode != "Light" && system_dark);
    let families = themes.get("families")?.as_array()?;
    let found = families.iter().find(|f| f.get("id").and_then(Value::as_str) == Some(family)).or_else(|| families.first())?;
    Some((dark, found.get(if dark { "dark" } else { "light" })?))
}

/// The Palette of the saved theme, the default family's dark variant when the file cannot be read. Input: the mode, the family and whether Windows is dark. Return: the palette.
pub fn palette(mode: &str, family: &str, system_dark: bool) -> Palette {
    let (dark, roles) = resolve(themes(), mode, family, system_dark).unwrap_or((true, &Value::Null));
    let role = |name: &str, fallback: Rgb| roles.get(name).and_then(Value::as_str).and_then(hex).unwrap_or(fallback);
    let (card, ink, muted) = (role("card", [0.17, 0.17, 0.18]), role("ink", [0.96, 0.96, 0.97]), role("muted", [0.64, 0.64, 0.66]));
    let accent = role("accent", [0.04, 0.52, 1.0]);
    let (line, sel) = if dark { (0.10, 0.10) } else { (0.08, 0.07) };
    let (inset, near, far) = if dark { (0.40, 0.30, 0.38) } else { (0.10, 0.10, 0.08) };
    let black = [0.0; 3];
    Palette {
        dark,
        card: over(card, 1.0),
        ink: over(ink, 1.0),
        muted: over(muted, 1.0),
        control: over(role("control", card), 1.0),
        line: over(ink, line),
        sel: over(ink, sel),
        key: over(ink, if dark { 0.18 } else { 0.14 }),
        title: over(mix(ink, muted, 0.75), 1.0),
        title_rule: over(mix(ink, card, 0.16), 1.0),
        gloss: over(mix(ink, muted, 0.85), 1.0),
        thumb: over(mix(muted, card, 0.70), 1.0),
        mark: over(accent, 0.32),
        well: over(well(dark, role("bg", card)), 1.0),
        well_shadow: over(black, inset),
        ring: over(ink, 0.07),
        near: over(black, near),
        far: over(black, far),
    }
}

/// A `#rrggbb` colour. Input: the text. Return: its channels, None when it is not that form.
pub(crate) fn hex(text: &str) -> Option<Rgb> {
    let digits = text.strip_prefix('#').filter(|d| d.len() == 6)?;
    let channel = |i: usize| u8::from_str_radix(digits.get(i..i + 2)?, 16).ok().map(|v| f32::from(v) / 255.0);
    Some([channel(0)?, channel(2)?, channel(4)?])
}

/// `color-mix(in srgb, a p, b)`: each channel `a * p + b * (1 - p)`. Input: the two colours and the share of the first. Return: the mix.
pub(crate) fn mix(a: Rgb, b: Rgb, p: f32) -> Rgb {
    [0, 1, 2].map(|i| a[i] * p + b[i] * (1.0 - p))
}

/// A colour at an opacity, as `color-mix(in srgb, c p, transparent)` gives it. Input: the colour and the opacity. Return: the GPUI colour.
pub(crate) fn over(c: Rgb, a: f32) -> Hsla {
    Rgba { r: c[0], g: c[1], b: c[2], a }.into()
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Hsla, Rgba};

    use super::{hex, mix, palette, resolve, themes, Value, THEMES};

    /// The WCAG contrast of two opaque colours. Input: the two. Return: the ratio, 1 to 21.
    fn contrast(a: Hsla, b: Hsla) -> f32 {
        let linear = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        let light = |c: Hsla| {
            let c = Rgba::from(c);
            0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b) + 0.05
        };
        let (a, b) = (light(a), light(b));
        a.max(b) / a.min(b)
    }

    /// The muted placeholder reads on the search well (4.5:1) in every family, dark and light, and the well is darker than the card.
    #[test]
    fn the_placeholder_reads_on_every_well() {
        let families = themes()["families"].as_array().expect("families");
        assert!(!families.is_empty());
        for family in families.iter().filter_map(|f| f["id"].as_str()) {
            for mode in ["Dark", "Light"] {
                let p = palette(mode, family, false);
                let got = contrast(p.muted, p.well);
                assert!(got >= 4.5, "{family} {mode}: {got}");
                assert!(p.well.l < p.card.l, "{family} {mode}: the well is not recessed");
            }
        }
    }

    /// Each mode picks its variant: Dark and Light always, System following Windows; an unknown family is the default one.
    #[test]
    fn a_mode_and_family_pick_one_variant() {
        let themes: Value = serde_json::from_str(THEMES).expect("themes.json");
        let card = |mode, family, system| {
            resolve(&themes, mode, family, system).map(|(dark, r)| (dark, r["card"].as_str().unwrap_or_default().to_owned()))
        };
        assert_eq!(card("Dark", "default", false), Some((true, "#2c2c2e".into())));
        assert_eq!(card("Light", "default", true), Some((false, "#ffffff".into())));
        assert_eq!(card("System", "github", true), Some((true, "#161b22".into())));
        assert_eq!(card("System", "nope", false), Some((false, "#ffffff".into())));
    }

    /// Colours read as `#rrggbb` only, and a mix weighs each channel as `color-mix` in sRGB.
    #[test]
    fn colours_parse_and_mix_as_css_does() {
        assert_eq!(hex("#ff0000"), Some([1.0, 0.0, 0.0]));
        assert_eq!(hex("ff0000"), None);
        assert_eq!(hex("#ff00"), None);
        assert_eq!(mix([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.75), [0.75, 0.0, 0.25]);
    }

    /// A dark theme has the stronger hairline, highlight and shadows; a light one the softer ones.
    #[test]
    fn dark_and_light_take_their_own_strengths() {
        let (dark, light) = (palette("Dark", "default", false), palette("Light", "default", false));
        assert!(dark.dark && !light.dark);
        assert_eq!((dark.line.a, dark.sel.a, dark.well_shadow.a, dark.near.a, dark.far.a), (0.10, 0.10, 0.40, 0.30, 0.38));
        assert_eq!((light.line.a, light.sel.a, light.well_shadow.a, light.near.a, light.far.a), (0.08, 0.07, 0.10, 0.10, 0.08));
    }
}
