//! File: crates/cue-ui/src/dictionary/surface.rs
//! Purpose: The dictionary window's surface as `src/ui/LookupSurface.tsx` and `.lookup-card` draw it: the card colour, radius 16 for a Card and the Search window alike (one radius scale), a soft drop shadow in the window's 16 dip transparent margin, and for a Card the soft notch (the macOS Look Up popover's wide shallow pointer) whose tip is at the word, 36 dip from the card's start edge.
//! Contents: MARGIN / SIZES / RADIUS — the transparent border, the two surfaces' sizes and their corner radius; fade_in — the open's fade and rise; Edge — which card edge carries the notch; NOTCH / notch_point — the notch outline in its 36 by 9 box and its place on an edge; surface — the card with its shadow and notch; framed — the window's content: the margin round the surface fading in; paint_notch — draws it; tests.

use std::time::Duration;

use gpui_kit::base::Transition;
use gpui_kit::{canvas, div, point, px, BoxShadow, Div, Hsla, ParentElement, PathBuilder, Pixels, Point, Styled, Window};

use crate::theme::Palette;

/// The transparent border round the card, in dip: room for the shadow and the notch (`dictionary/window.rs` MARGIN).
pub const MARGIN: f32 = 16.0;
/// A Card is 300 wide and as tall as its content up to 320; the Search window is 360 by 360 (dip, `LookupSurface.tsx` SIZES).
pub const CARD_W: f32 = 300.0;
pub const CARD_MAX_H: f32 = 320.0;
pub const SEARCH: f32 = 360.0;
/// The corner radius of a Card and of the Search window (dip, `styles.css` `.lookup-card`).
pub const RADIUS: f32 = 16.0;

/// The open and rise of a shown surface: 110 ms on `.float-card`'s curve (cubic-bezier(0.2, 0.8, 0.2, 1)).
pub fn fade_in() -> Transition {
    let curve = gpui_kit::base::Easing::cubic_bezier(0.2, 0.8, 0.2, 1.0).ok();
    curve.into_iter().fold(Transition::new(Duration::from_millis(110)), Transition::easing)
}

/// The card edge the notch stands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

/// One step of the notch outline in its 36 by 9 box: its base on the edge at y 8, 18 either side of the middle, the tip at (18, 0); closed 1 dip inside the card so no seam shows (`ARROW.fill` in `LookupSurface.tsx`).
enum Step {
    Move(f32, f32),
    Line(f32, f32),
    Cubic([f32; 6]),
    Quad([f32; 4]),
}

/// The notch outline: control points before the end point, as in the SVG path.
const NOTCH: [Step; 8] = [
    Step::Move(0.0, 8.0),
    Step::Cubic([5.0, 8.0, 7.93, 7.39, 11.0, 4.8]),
    Step::Line(15.39, 1.1),
    Step::Quad([18.0, -1.1, 20.61, 1.1]),
    Step::Line(25.0, 4.8),
    Step::Cubic([28.07, 7.39, 31.0, 8.0, 36.0, 8.0]),
    Step::Line(36.0, 9.0),
    Step::Line(0.0, 9.0),
];

/// Where a point of the notch box lands on the card: the box is put so the middle of its base, (18, 8), is `arrow` dip along the edge, then turned about that point so its tip leaves the card (`arrowStyle` in `LookupSurface.tsx`). Input: the edge, the arrow's offset along it, the card's size and the point in the box. Return: the point in card coordinates (dip).
pub fn notch_point(edge: Edge, arrow: f32, (w, h): (f32, f32), (x, y): (f32, f32)) -> (f32, f32) {
    match edge {
        Edge::Top => (arrow - 18.0 + x, y - 8.0),
        Edge::Bottom => (arrow + 18.0 - x, h + 8.0 - y),
        Edge::Left => (y - 8.0, arrow + 18.0 - x),
        Edge::Right => (w + 8.0 - y, arrow + x - 18.0),
    }
}

/// Paints the notch on a card whose bounds start at `origin`. Input: the edge and arrow offset, the card's origin and size, the fill and the window.
fn paint_notch((edge, arrow): (Edge, f32), origin: Point<Pixels>, size: (f32, f32), fill: Hsla, window: &mut Window) {
    let at = |x: f32, y: f32| {
        let (cx, cy) = notch_point(edge, arrow, size, (x, y));
        point(origin.x + px(cx), origin.y + px(cy))
    };
    let mut path = PathBuilder::fill();
    for step in &NOTCH {
        match *step {
            Step::Move(x, y) => path.move_to(at(x, y)),
            Step::Line(x, y) => path.line_to(at(x, y)),
            Step::Cubic([ax, ay, bx, by, x, y]) => path.cubic_bezier_to(at(x, y), at(ax, ay), at(bx, by)),
            Step::Quad([cx, cy, x, y]) => path.curve_to(at(x, y), at(cx, cy)),
        }
    }
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, fill);
    }
}

/// The window's content: the transparent margin in Inter round the surface, which fades and rises 3 dip in as `shown` goes from 0 to 1. Input: the palette, whether it is a Card, the notch, the card element holding the content and how far it is shown. Return: the element, for the view to add its keys and margin clicks to.
pub fn framed(p: &Palette, card: bool, notch: Option<(Edge, f32)>, content: Div, shown: f32) -> Div {
    div().size_full().p(px(MARGIN)).font_family("Inter").child(surface(p, card, notch, content).opacity(shown).mt(px((1.0 - shown) * 3.0)))
}

/// The surface: the card (radius 16, its colour and its drop shadow, children clipped to its corners' bounding rectangle) and, for a Card, the notch over its edge. Input: the palette, whether it is a Card, the notch (edge and offset in dip) and the card element holding the content. Return: the element, the card's size set by the caller.
fn surface(p: &Palette, card: bool, notch: Option<(Edge, f32)>, content: Div) -> Div {
    let (dy, blur) = if card { (2.0, 9.0) } else { (3.0, 8.0) };
    let shadow = BoxShadow { color: p.shadow, offset: point(px(0.0), px(dy)), blur_radius: px(blur), spread_radius: px(0.0), inset: false };
    let fill = p.card;
    let mut outer = div().relative().child(content.rounded(px(RADIUS)).bg(p.card).shadow(vec![shadow]).overflow_hidden());
    if let Some(notch) = notch {
        outer = outer.child(
            canvas(
                |_, _, _| {},
                move |bounds, (), window, _| {
                    let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                    paint_notch(notch, bounds.origin, size, fill, window);
                },
            )
            .absolute()
            .inset_0(),
        );
    }
    outer
}

#[cfg(test)]
mod tests {
    use super::{notch_point, Edge};

    /// The tip, (18, 0) in the box, stands 8 dip off the edge at the arrow's offset, and the base's middle, (18, 8), on the edge, for every edge.
    #[test]
    fn the_tip_leaves_the_card_at_the_arrow() {
        let size = (300.0, 200.0);
        let tip = |edge| notch_point(edge, 36.0, size, (18.0, 0.0));
        let base = |edge| notch_point(edge, 36.0, size, (18.0, 8.0));
        assert_eq!((tip(Edge::Top), base(Edge::Top)), ((36.0, -8.0), (36.0, 0.0)));
        assert_eq!((tip(Edge::Bottom), base(Edge::Bottom)), ((36.0, 208.0), (36.0, 200.0)));
        assert_eq!((tip(Edge::Left), base(Edge::Left)), ((-8.0, 36.0), (0.0, 36.0)));
        assert_eq!((tip(Edge::Right), base(Edge::Right)), ((308.0, 36.0), (300.0, 36.0)));
    }
}
