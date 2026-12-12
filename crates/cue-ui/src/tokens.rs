//! File: crates/cue-ui/src/tokens.rs
//! Purpose: The kit's colours as typed tokens: the saved theme's eight roles and derive percentages from `src/themes.json` (parsed once, `theme::themes`) worked out to every colour a component paints, so no component holds a colour of its own. Light and dark differ only in the few rows of `Tokens::of` that the design gives two values.
//! Contents: Cap — the 3D key cap's colours; Tokens — every kit colour; tokens — the Tokens of a saved mode and family; of — the Tokens of one variant's roles; blend / brighten / fade — colour arithmetic; tests.

use gpui_kit::{Hsla, Rgba};

use crate::theme::{hex, mix, over, resolve, themes, Rgb};

/// The 3D key cap: the face, the lit top edge, the 1 dip ring, the darker solid side and the soft shadow under it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cap {
    pub face: Hsla,
    pub hi: Hsla,
    pub ring: Hsla,
    pub side: Hsla,
    pub shadow: Hsla,
}

/// Every colour of the kit for one variant of a theme, named for its role.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tokens {
    pub dark: bool,
    pub bg: Hsla,
    pub card: Hsla,
    pub control: Hsla,
    pub control_hover: Hsla,
    pub well: Hsla,
    pub tray: Hsla,
    pub ink: Hsla,
    pub muted: Hsla,
    pub accent: Hsla,
    pub on_accent: Hsla,
    pub danger: Hsla,
    pub danger_wash: Hsla,
    pub danger_line: Hsla,
    pub add_wash: Hsla,
    pub line: Hsla,
    pub line_strong: Hsla,
    pub hover: Hsla,
    pub selected: Hsla,
    pub row_on: Hsla,
    pub field: Hsla,
    pub hi: Hsla,
    pub drop: Hsla,
    pub popup: Hsla,
    pub switch_on: Hsla,
    pub switch_off: Hsla,
    pub thumb_on: Hsla,
    pub thumb_off: Hsla,
    pub scrollbar: Hsla,
    pub cap: Cap,
}

/// How opaque a popup is: GPUI has no backdrop blur, so it is the design's 94 percent rather than `themes.json`'s blurred 85.
const POPUP: f32 = 0.94;

/// The Tokens of the saved mode ("System", "Light" or "Dark") and family, the default family's dark variant when the file has none. Input: the mode, the family id and whether Windows is dark. Return: the tokens.
pub fn tokens(mode: &str, family: &str, system_dark: bool) -> Tokens {
    let (dark, roles) = resolve(themes(), mode, family, system_dark).unwrap_or((true, &serde_json::Value::Null));
    let role = |name: &str, fallback: Rgb| roles.get(name).and_then(serde_json::Value::as_str).and_then(hex).unwrap_or(fallback);
    let derive =
        |name: &str, fallback: f32| themes()["derive"].get(name).and_then(serde_json::Value::as_f64).map_or(fallback, |v| v as f32);
    let fallback = if dark { DARK } else { LIGHT };
    let roles = Roles {
        bg: role("bg", fallback[0]),
        card: role("card", fallback[1]),
        control: role("control", fallback[2]),
        ink: role("ink", fallback[3]),
        muted: role("muted", fallback[4]),
        accent: role("accent", fallback[5]),
        danger: role("danger", fallback[6]),
    };
    of(dark, &roles, &|name| derive(name, 0.1))
}

/// The eight roles of a variant that the kit reads.
struct Roles {
    bg: Rgb,
    card: Rgb,
    control: Rgb,
    ink: Rgb,
    muted: Rgb,
    accent: Rgb,
    danger: Rgb,
}

/// The roles used when `themes.json` cannot be read: the default family's dark variant, in the order bg, card, control, ink, muted, accent, danger.
const DARK: [Rgb; 7] = [
    [0.12, 0.12, 0.12],
    [0.17, 0.17, 0.18],
    [0.23, 0.23, 0.24],
    [0.96, 0.96, 0.97],
    [0.64, 0.64, 0.66],
    [0.04, 0.52, 1.0],
    [1.0, 0.49, 0.46],
];
/// The roles used for a light variant when the file cannot be read.
const LIGHT: [Rgb; 7] =
    [[0.96, 0.96, 0.97], [1.0, 1.0, 1.0], [0.94, 0.94, 0.96], [0.11, 0.11, 0.12], [0.42, 0.42, 0.44], [0.0, 0.44, 0.89], [0.84, 0.0, 0.08]];

const BLACK: Rgb = [0.0; 3];
const WHITE: Rgb = [1.0; 3];

/// The Tokens of one variant. Input: whether it is dark, its roles and the derive percentage of a name. Return: the tokens.
fn of(dark: bool, r: &Roles, derive: &dyn Fn(&str) -> f32) -> Tokens {
    let ink = r.ink;
    let well = if dark { r.bg } else { mix(BLACK, r.bg, 0.04) };
    let tray = if dark { mix(ink, r.card, 0.12) } else { well };
    let (add, shadow) = if dark { ([0.37, 0.84, 0.54], 0.35) } else { ([0.06, 0.48, 0.23], 0.18) };
    Tokens {
        dark,
        bg: over(r.bg, 1.0),
        card: over(r.card, 1.0),
        control: over(r.control, 1.0),
        control_hover: over(mix(ink, r.control, 0.04), 1.0),
        well: over(well, 1.0),
        tray: over(tray, 1.0),
        ink: over(ink, 1.0),
        muted: over(r.muted, 1.0),
        accent: over(r.accent, 1.0),
        on_accent: over(if dark { mix(BLACK, r.bg, 0.5) } else { WHITE }, 1.0),
        danger: over(r.danger, 1.0),
        danger_wash: over(r.danger, if dark { 0.08 } else { 0.06 }),
        danger_line: over(r.danger, if dark { 0.24 } else { 0.22 }),
        add_wash: over(add, if dark { 0.16 } else { 0.14 }),
        line: over(ink, derive("line")),
        line_strong: over(ink, derive("lineStrong")),
        hover: over(ink, derive("hover")),
        selected: over(ink, derive("selected")),
        row_on: over(ink, if dark { derive("selected") } else { 0.07 }),
        field: over(ink, derive("field")),
        hi: over(WHITE, if dark { 0.06 } else { 0.9 }),
        drop: over(BLACK, if dark { 0.4 } else { 0.14 }),
        popup: over(r.card, POPUP),
        switch_on: over(ink, 1.0),
        switch_off: over(ink, 0.16),
        thumb_on: over(if dark { r.bg } else { WHITE }, 1.0),
        thumb_off: over(WHITE, 1.0),
        scrollbar: over(mix(r.muted, r.card, 0.70), 1.0),
        cap: Cap {
            face: over(if dark { mix(ink, r.card, 0.25) } else { r.card }, 1.0),
            hi: over(WHITE, if dark { 0.14 } else { 1.0 }),
            ring: over(BLACK, if dark { 0.25 } else { 0.1 }),
            side: over(if dark { mix(BLACK, r.card, 0.2) } else { mix(ink, r.card, 0.3) }, 1.0),
            shadow: over(BLACK, shadow),
        },
    }
}

/// A colour a share of the way from `a` to `b`, mixed in sRGB as CSS `color-mix` does, alpha included. Input: both colours and the share (0 is `a`, 1 is `b`). Return: the mix.
pub fn blend(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let (a, b) = (Rgba::from(a), Rgba::from(b));
    let at = |x: f32, y: f32| x + (y - x) * t;
    Rgba { r: at(a.r, b.r), g: at(a.g, b.g), b: at(a.b, b.b), a: at(a.a, b.a) }.into()
}

/// A colour with each channel scaled, as CSS `filter: brightness(k)` does (channels stop at 1). Input: the colour and the factor. Return: the colour.
pub fn brighten(c: Hsla, k: f32) -> Hsla {
    let c = Rgba::from(c);
    Rgba { r: (c.r * k).min(1.0), g: (c.g * k).min(1.0), b: (c.b * k).min(1.0), a: c.a }.into()
}

/// A colour with its alpha scaled. Input: the colour and the factor. Return: the colour.
pub fn fade(c: Hsla, k: f32) -> Hsla {
    Hsla { a: c.a * k, ..c }
}

#[cfg(test)]
mod tests {
    use super::{blend, brighten, tokens};
    use gpui_kit::Rgba;

    /// Every theme family gives both variants a distinct card and a readable ink on it, so a saved theme never paints the kit unreadable.
    #[test]
    fn every_family_has_a_card_and_readable_ink() {
        let families = crate::theme::themes()["families"].as_array().map_or(0, Vec::len);
        assert_eq!(families, 6);
        for id in ["default", "github", "one", "catppuccin", "tokyo-night", "dracula"] {
            for mode in ["Dark", "Light"] {
                let t = tokens(mode, id, false);
                assert_eq!(t.dark, mode == "Dark");
                assert!((t.ink.l - t.card.l).abs() > 0.5, "{id} {mode}");
            }
        }
    }

    /// A hairline is the ink at `themes.json`'s 8 percent, the strong line at its 20, and an unknown family is the default family.
    #[test]
    fn derived_colours_follow_the_theme_file() {
        let t = tokens("Dark", "default", false);
        assert_eq!((t.line.a, t.line_strong.a, t.selected.a), (0.08, 0.2, 0.1));
        assert_eq!(tokens("Dark", "nope", false), t);
    }

    /// A blend is a channel-wise mix, and brightness scales the channels and stops at white.
    #[test]
    fn blend_and_brightness_work_per_channel() {
        let (black, white) = (Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }.into(), Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }.into());
        let half = Rgba::from(blend(black, white, 0.5));
        assert!((half.r - 0.5).abs() < 1e-5 && (half.a - 1.0).abs() < 1e-5);
        assert_eq!(Rgba::from(brighten(white, 1.06)).r, 1.0);
    }
}
