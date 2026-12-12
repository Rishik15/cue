//! File: crates/cue-ui/src/glyphs.rs
//! Purpose: The round-capped line icons, drawn as stroked paths at 1:1 so their strokes keep the design's weight: the kit's (Artifact v19) chevron, reset, search, microphone and warning; and the Search window's 16 dip magnifier, its rows' 16 dip clock and book (lucide `clock` and `book-open`, in the magnifier's 1.5 stroke) and 12 dip Enter (lucide `corner-down-left`), as its own Artifact draws them.
//! Contents: Seg — an outline's pieces; Icon / icon — the kit's icons; outline — an icon's pieces; stroke — paints one stroked outline in a box.

use gpui_kit::{
    canvas, point, px, Bounds, Hsla, IntoElement, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, Point, StrokeOptions, Styled, Window,
};

/// One piece of an outline in its own box units: a move, a line, or a cubic curve (two controls, then the end).
enum Seg {
    M(f32, f32),
    L(f32, f32),
    C([f32; 6]),
    /// An SVG arc: the radius, the large-arc and sweep flags and the end point.
    A(f32, bool, bool, f32, f32),
    Z,
}

/// The kit's icons, each in its own square box (dip) with its own stroke, as the Artifact's SVGs draw them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Chevron,
    Reset,
    Search,
    SearchBold,
    Mic,
    Warning,
    Magnifier,
    Clock,
    Book,
    Enter,
}

/// An icon's box side (dip), its stroke (dip) and the side of the box its outline is drawn in.
fn metrics(icon: Icon) -> (f32, f32, f32) {
    match icon {
        Icon::Chevron | Icon::Reset | Icon::Search => (14.0, 1.5, 14.0),
        Icon::SearchBold => (14.0, 1.75, 14.0),
        Icon::Mic => (12.0, 1.25, 12.0),
        Icon::Warning | Icon::Magnifier => (16.0, 1.5, 16.0),
        Icon::Clock | Icon::Book => (16.0, 1.5, 24.0),
        Icon::Enter => (12.0, 1.0, 24.0),
    }
}

/// An icon's outline in its box units: the SVG paths of the design.
fn outline(icon: Icon) -> Vec<Seg> {
    use Seg::{A, L, M, Z};
    let circle = |cx: f32, cy: f32, r: f32| vec![M(cx + r, cy), A(r, false, true, cx - r, cy), A(r, false, true, cx + r, cy), Z];
    match icon {
        Icon::Chevron => vec![M(3.5, 5.25), L(7.0, 8.75), L(10.5, 5.25)],
        Icon::Reset => vec![M(2.5, 7.0), A(4.5, true, false, 3.9, 3.75), M(2.5, 2.5), L(2.5, 4.75), L(4.75, 4.75)],
        Icon::Search | Icon::SearchBold => {
            let mut lens = circle(6.0, 6.0, 3.75);
            lens.extend([M(9.0, 9.0), L(11.75, 11.75)]);
            lens
        }
        Icon::Mic => vec![
            M(4.25, 2.75),
            A(1.75, false, true, 7.75, 2.75),
            L(7.75, 5.25),
            A(1.75, false, true, 4.25, 5.25),
            Z,
            M(2.5, 5.5),
            A(3.5, false, false, 9.5, 5.5),
            M(6.0, 9.0),
            L(6.0, 11.0),
        ],
        Icon::Warning => vec![M(8.0, 2.5), L(14.0, 13.0), L(2.0, 13.0), Z, M(8.0, 6.5), L(8.0, 9.5), M(8.0, 11.25), L(8.0, 11.26)],
        Icon::Magnifier => {
            let mut lens = circle(7.0, 7.0, 4.5);
            lens.extend([M(10.5, 10.5), L(13.75, 13.75)]);
            lens
        }
        Icon::Clock => {
            let mut face = circle(12.0, 12.0, 10.0);
            face.extend([M(12.0, 6.0), L(12.0, 12.0), L(16.0, 14.0)]);
            face
        }
        Icon::Book => vec![
            M(12.0, 7.0),
            L(12.0, 21.0),
            M(3.0, 18.0),
            A(1.0, false, true, 2.0, 17.0),
            L(2.0, 4.0),
            A(1.0, false, true, 3.0, 3.0),
            L(8.0, 3.0),
            A(4.0, false, true, 12.0, 7.0),
            A(4.0, false, true, 16.0, 3.0),
            L(21.0, 3.0),
            A(1.0, false, true, 22.0, 4.0),
            L(22.0, 17.0),
            A(1.0, false, true, 21.0, 18.0),
            L(15.0, 18.0),
            A(3.0, false, false, 12.0, 21.0),
            A(3.0, false, false, 9.0, 18.0),
            Z,
        ],
        Icon::Enter => vec![
            M(9.0, 10.0),
            L(4.0, 15.0),
            L(9.0, 20.0),
            M(20.0, 4.0),
            L(20.0, 11.0),
            Seg::C([20.0, 13.21, 18.21, 15.0, 16.0, 15.0]),
            L(4.0, 15.0),
        ],
    }
}

/// A kit icon: round caps and joins, its stroke in `color`, centred in its box. Input: the icon and the colour. Return: the element.
pub fn icon(which: Icon, color: Hsla) -> impl IntoElement {
    turned(which, color, 0.0)
}

/// A kit icon turned about its centre. Input: the icon, the colour and the turn in degrees. Return: the element.
pub fn turned(which: Icon, color: Hsla, degrees: f32) -> impl IntoElement {
    let (side, width, units) = metrics(which);
    let segs = outline(which);
    canvas(|_, _, _| {}, move |b, (), w, _| stroke(&segs, b, (side / units, width), color, (degrees, w))).size(px(side)).flex_none()
}

/// Paints one outline in a round-capped stroke in `bounds`. Input: the outline, the bounds, the scale of its units and the stroke width in dip, the colour, the turn about the box's centre in degrees and the window.
fn stroke(segs: &[Seg], bounds: Bounds<Pixels>, (scale, width): (f32, f32), color: Hsla, (turn, window): (f32, &mut Window)) {
    let (sin, cos) = turn.to_radians().sin_cos();
    let half = f32::from(bounds.size.width) / 2.0;
    let at = |x: f32, y: f32| -> Point<Pixels> {
        let (dx, dy) = (x * scale - half, y * scale - half);
        point(bounds.origin.x + px(half + dx * cos - dy * sin), bounds.origin.y + px(half + dx * sin + dy * cos))
    };
    let options = StrokeOptions { line_width: width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..StrokeOptions::default() };
    let mut path = PathBuilder::default().with_style(PathStyle::Stroke(options));
    for seg in segs {
        match *seg {
            Seg::M(x, y) => path.move_to(at(x, y)),
            Seg::L(x, y) => path.line_to(at(x, y)),
            Seg::C([ax, ay, bx, by, x, y]) => path.cubic_bezier_to(at(x, y), at(ax, ay), at(bx, by)),
            Seg::A(r, large, sweep, x, y) => path.arc_to(point(px(r * scale), px(r * scale)), px(0.0), large, sweep, at(x, y)),
            Seg::Z => path.close(),
        }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}
