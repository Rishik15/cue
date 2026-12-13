//! File: crates/cue-ui/src/settings/gallery.rs
//! Purpose: The theme gallery (Tauri's ThemePicker, refined by Artifact "Cue Settings shell"): one row of `TILES` tiles `TILE_GAP` apart (on a row too narrow for that, Tauri's three columns, then fewer, rows `TILE_ROW_GAP` apart), each a miniature Cue settings window in one family's live variant (`src/ui/ThemePicker.tsx`'s 28 by 20 drawing, painted with its rectangles) inside a `THEME_PAD` frame of radius `THEME_R` with a hairline ring, the strong line under the pointer and a 2 dip accent ring when chosen (150 ms, `TILE`), and the family's name `NAME_TOP` under it, muted, ink when chosen. Each tile is a tab stop that Space or Enter chooses. The keyboard focus ring goes round the framed miniature only, concentric with it (`THEME_R`).
//! Contents: Family / families — a family's id, name and live roles, from `src/themes.json`; Gallery — the component and its builder; Gallery::render; columns — how many a row holds; tile; MINI — the miniature's shapes; miniature / paint — draw it.

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    canvas, div, fill, point, px, size, AnyElement, App, Bounds, BoxShadow, Corners, ElementId, InteractiveElement, IntoElement,
    ParentElement, Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window,
};

use super::grid::{
    GALLERY_GAP, HINT, HINT_LH, MINI_ASPECT, MINI_R, NAME_TOP, PAGE_X, ROW_PAD, SIDEBAR, THEME_PAD, THEME_R, TILES, TILE_GAP, TILE_MIN,
    TILE_ROW_GAP,
};
use super::skin::Skin;
use super::surface::surface;
use crate::kit::interact::{activate, amount, focus_handle, focused, pointer, track, On};
use crate::kit::ring;
use crate::motion::{animate, TILE};
use crate::theme::{hex, over, themes, Rgb};
use crate::tokens::blend;

/// One theme family as the gallery shows it: its id, its name and the roles of the variant that is live (bg, sidebar, card, control, ink, muted, accent).
#[derive(Clone, Debug, PartialEq)]
pub struct Family {
    pub id: SharedString,
    pub name: SharedString,
    pub roles: [Rgb; 7],
}

/// The families of `src/themes.json` in its order, each with its dark or light variant. Input: whether the dark variants are live. Return: the families (none when the file cannot be read).
pub fn families(dark: bool) -> Vec<Family> {
    let names = ["bg", "sidebar", "card", "control", "ink", "muted", "accent"];
    let list = themes()["families"].as_array().map(Vec::as_slice).unwrap_or_default();
    list.iter()
        .filter_map(|f| {
            let variant = &f[if dark { "dark" } else { "light" }];
            let roles = names.map(|n| variant[n].as_str().and_then(hex));
            let roles = roles.iter().copied().collect::<Option<Vec<Rgb>>>()?.try_into().ok()?;
            Some(Family { id: f["id"].as_str()?.to_owned().into(), name: f["name"].as_str()?.to_owned().into(), roles })
        })
        .collect()
}

/// The gallery: the families, the chosen one's index, its screen-reader name, the skin and what choosing does.
#[derive(IntoElement)]
pub struct Gallery {
    id: ElementId,
    families: Vec<Family>,
    chosen: usize,
    label: SharedString,
    skin: Skin,
    on: On<usize>,
}

impl Gallery {
    /// A gallery. Input: its id, the families with the chosen one's index, the name a screen reader says, the skin and the handler (given the chosen index). Return: the gallery.
    pub fn new(
        id: impl Into<ElementId>,
        (families, chosen): (Vec<Family>, usize),
        label: impl Into<SharedString>,
        skin: &Skin,
        on: On<usize>,
    ) -> Self {
        Gallery { id: id.into(), families, chosen, label: label.into(), skin: skin.clone(), on }
    }
}

impl RenderOnce for Gallery {
    /// Equal columns `TILE_GAP` apart, as many as the row holds (`columns`, for the row's width in the page: the window less the sidebar, the page's and the row's padding), rows of tiles `TILE_ROW_GAP` apart, `GALLERY_GAP` under the row's label.
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let width = f32::from(window.viewport_size().width) - SIDEBAR - 2.0 * (PAGE_X + ROW_PAD);
        let tiles: Vec<AnyElement> = (0..self.families.len()).map(|i| tile(&self, i, window, cx)).collect();
        div()
            .id(self.id.clone())
            .role(Role::RadioGroup)
            .aria_label(self.label.clone())
            .mt(px(GALLERY_GAP))
            .grid()
            .grid_cols(columns(width) as u16)
            .gap_x(px(TILE_GAP))
            .gap_y(px(TILE_ROW_GAP))
            .children(tiles)
    }
}

/// How many columns the gallery takes in a row this wide: all `TILES` when each tile is at least `TILE_MIN` (so no name runs into the next), else Tauri's three, then two, never none. Input: the row's width in dip. Return: the columns.
pub fn columns(width: f32) -> usize {
    [TILES, 3, 2].into_iter().find(|&n| (width - TILE_GAP * (n - 1) as f32) / n as f32 >= TILE_MIN).unwrap_or(1)
}

/// One tile: the framed miniature over the name; the frame's ring eases between the line, the strong line under the pointer, and 2 dip of accent when chosen. Input: the gallery, the family's index, the window and the app. Return: the element.
fn tile(g: &Gallery, i: usize, window: &mut Window, cx: &mut App) -> AnyElement {
    let (s, family) = (&g.skin, &g.families[i]);
    let id = ElementId::from((g.id.clone(), i.to_string()));
    let state = pointer(&id, window, cx);
    let handle = focus_handle(&id, window, cx);
    let chosen = i == g.chosen;
    let hover = animate((id.clone(), "hover"), amount(state.read(cx).look(None)), TILE, window, cx);
    let pick = animate((id.clone(), "chosen"), f32::from(u8::from(chosen)), TILE, window, cx);
    let line = blend(blend(s.line, s.line_strong, hover), s.accent, pick);
    let frame = div()
        .relative()
        .p(px(THEME_PAD))
        .rounded(px(THEME_R))
        .child(surface(
            THEME_R,
            s.card,
            vec![BoxShadow {
                color: line,
                offset: point(px(0.0), px(0.0)),
                blur_radius: px(0.0),
                spread_radius: px(1.0 + pick),
                inset: false,
            }],
        ))
        .child(miniature(family.roles))
        .when(focused(&handle, window), |d| d.child(ring(s.accent, THEME_R)));
    let on = g.on.clone();
    let body = div()
        .id(id)
        .role(Role::RadioButton)
        .aria_label(family.name.clone())
        .aria_selected(chosen)
        .relative()
        .flex()
        .flex_col()
        .gap(px(NAME_TOP))
        .min_w_0()
        .cursor_pointer()
        .track_focus(&handle)
        .child(frame)
        .child(
            div()
                .text_center()
                .whitespace_nowrap()
                .text_size(px(HINT))
                .line_height(px(HINT_LH))
                .font_weight(s.strong)
                .text_color(if chosen { s.ink } else { s.muted })
                .child(family.name.clone()),
        );
    activate(track(body, &state), std::rc::Rc::new(move |w, cx| on(i, w, cx))).into_any_element()
}

/// The miniature's shapes in its 28 by 20 units, as `ThemePicker.tsx` draws them: x, y, width, height, corner radius, the role (index into `Family::roles`) and the opacity. The two shapes at the corners are cut by the miniature's own rounding in `paint`.
const MINI: [(f32, f32, f32, f32, f32, usize, f32); 24] = [
    (0.0, 0.0, 28.0, 20.0, 0.0, 0, 1.0),
    (0.0, 2.4, 9.0, 17.6, 0.0, 1, 1.0),
    (0.0, 2.4, 28.0, 0.2, 0.0, 4, 0.12),
    (9.0, 2.4, 0.2, 17.6, 0.0, 4, 0.12),
    (1.4, 1.0, 3.0, 0.7, 0.35, 4, 0.35),
    (21.6, 0.9, 1.2, 0.9, 0.3, 4, 0.3),
    (23.6, 0.9, 1.2, 0.9, 0.3, 4, 0.3),
    (25.6, 0.9, 1.2, 0.9, 0.3, 4, 0.3),
    (1.0, 4.2, 7.0, 2.4, 0.9, 4, 0.14),
    (1.85, 4.85, 1.1, 1.1, 0.55, 4, 0.7),
    (3.7, 5.1, 3.0, 0.6, 0.3, 4, 0.7),
    (1.85, 8.05, 1.1, 1.1, 0.55, 4, 0.4),
    (3.7, 8.3, 3.2, 0.6, 0.3, 4, 0.4),
    (1.85, 10.45, 1.1, 1.1, 0.55, 4, 0.4),
    (3.7, 10.7, 2.6, 0.6, 0.3, 4, 0.4),
    (10.8, 4.4, 16.0, 7.2, 1.3, 2, 1.0),
    (10.8, 7.9, 16.0, 0.15, 0.0, 4, 0.1),
    (12.2, 5.8, 5.4, 0.8, 0.4, 4, 0.75),
    (22.6, 5.4, 2.9, 1.7, 0.85, 6, 1.0),
    (12.2, 9.3, 6.4, 0.8, 0.4, 4, 0.75),
    (22.6, 8.9, 2.9, 1.7, 0.85, 3, 1.0),
    (10.8, 13.0, 16.0, 5.0, 1.3, 2, 1.0),
    (12.2, 14.5, 4.6, 0.8, 0.4, 4, 0.75),
    (22.0, 14.4, 3.5, 2.2, 0.7, 3, 1.0),
];

/// The miniature: as wide as its frame, `MINI_ASPECT` of that high, its shapes painted to scale (and the muted hint line `ThemePicker.tsx` draws last). Input: the variant's roles. Return: the element.
fn miniature(roles: [Rgb; 7]) -> impl IntoElement {
    canvas(|_, _, _| {}, move |bounds, (), window, _| paint(bounds, roles, window)).w_full().aspect_ratio(1.0 / MINI_ASPECT)
}

/// Paints the miniature in `bounds`: each shape scaled from its 28 unit width, the background and sidebar cut to the miniature's `MINI_R` corners. Input: the bounds, the roles and the window.
fn paint(bounds: Bounds<Pixels>, roles: [Rgb; 7], window: &mut Window) {
    let k = f32::from(bounds.size.width) / 28.0;
    let at = |x: f32, y: f32| point(bounds.origin.x + px(x * k), bounds.origin.y + px(y * k));
    let hint = (12.2, 16.0, 7.4, 0.55, 0.27, 5, 1.0);
    for (n, &(x, y, w, h, r, role, alpha)) in MINI.iter().chain(std::iter::once(&hint)).enumerate() {
        let corners = match n {
            0 => Corners::all(px(MINI_R)),
            1 => Corners { bottom_left: px(MINI_R), ..Corners::all(px(r * k)) },
            _ => Corners::all(px(r * k)),
        };
        let quad = fill(Bounds::new(at(x, y), size(px(w * k), px(h * k))), over(roles[role], alpha)).corner_radii(corners);
        window.paint_quad(quad);
    }
}

#[cfg(test)]
mod tests {
    use super::columns;

    /// The approved 797 dip window keeps six columns; the 640 dip minimum takes Tauri's three; narrower rows two, then one.
    #[test]
    fn the_gallery_takes_as_many_columns_as_its_names_fit() {
        assert_eq!(columns(797.0 - 230.0 - 84.0), 6);
        assert_eq!(columns(640.0 - 230.0 - 84.0), 3);
        assert_eq!(columns(487.0 - 230.0 - 84.0), 2);
        assert_eq!(columns(60.0), 1);
        assert_eq!(columns(-5.0), 1);
    }
}
