//! File: crates/cue-ui/src/settings/surface.rs
//! Purpose: A rounded surface (its shadows and fill) with CSS's corners: GPUI draws a shadow's spread with the box's own radius, so a ring comes out thicker at the corners; here each drop shadow is given the box grown by its spread and the radius grown with it.
//! Contents: surface — the element; grown — a spread shadow's corner radius; tests.

use gpui_kit::{canvas, fill, px, BoxShadow, Corners, Hsla, IntoElement, Styled};

/// The corner radius of a box of `radius` grown (or shrunk) by `spread`, as CSS rounds a spread box-shadow. Input: the box's radius and the spread. Return: the radius.
fn grown(radius: f32, spread: f32) -> f32 {
    (radius + spread).max(0.0)
}

/// The back of a rounded box, to be its first child: the drop shadows, the fill, then the inset shadows. Input: the box's corner radius, its fill and its shadows. Return: the element.
pub fn surface(radius: f32, color: Hsla, shadows: Vec<BoxShadow>) -> impl IntoElement {
    let paint = move |bounds: gpui_kit::Bounds<gpui_kit::Pixels>, (), window: &mut gpui_kit::Window, _: &mut gpui_kit::App| {
        for shadow in shadows.iter().filter(|s| !s.inset) {
            let spread = shadow.spread_radius;
            let flat = BoxShadow { spread_radius: px(0.0), ..*shadow };
            window.paint_drop_shadows(bounds.dilate(spread), Corners::all(px(grown(radius, f32::from(spread)))), &[flat]);
        }
        let corners = Corners::all(px(radius));
        window.paint_quad(fill(bounds, color).corner_radii(corners));
        window.paint_inset_shadows(bounds, corners, &shadows);
    };
    canvas(|_, _, _| {}, paint).absolute().top_0().left_0().size_full()
}

#[cfg(test)]
mod tests {
    use super::grown;

    /// A ring outside a rounded box is concentric with it; a shadow pulled in never gets a negative radius.
    #[test]
    fn a_spread_shadow_keeps_concentric_corners() {
        assert_eq!(grown(8.0, 2.0), 10.0);
        assert_eq!(grown(8.0, -2.0), 6.0);
        assert_eq!(grown(4.0, -8.0), 0.0);
    }
}
