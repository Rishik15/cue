//! File: crates/cue-ui/src/glyphs.rs
//! Purpose: The line icons, drawn as stroked paths at 1:1 so their strokes keep the design's weight: the Search window's 16 dip magnifier (1.6 stroke, `LookupField.tsx`, its lens on the box's left edge) and 11 dip Enter glyph (lucide `corner-down-left`, stroke 2 in its 24 box, `LookupFooter.tsx`), and the kit's round-capped icons (Artifact v19): chevron, reset, search, microphone, warning and the footer's 12 dip Enter.
//! Contents: Seg / K — an outline's pieces; magnifier; enter; Icon / icon — the kit's icons; outline — an icon's pieces; stroke — paints one stroked outline in a box.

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

/// A circle's control distance for a quarter arc as a cubic curve, per unit of radius.
const K: f32 = 0.552_284_8;

/// The 16 dip magnifier: a 4.5 radius lens and its handle from 3.5 to 7 past the lens centre on the diagonal, drawn so the lens stroke's outer edge sits on the box's left side (the field's text column) rather than 1.7 dip inside it. Input: the colour. Return: the element.
pub fn magnifier(color: Hsla) -> impl IntoElement {
    let (r, width) = (4.5, 1.6);
    let c = r + width / 2.0;
    let (x, y) = (c, 7.0);
    let k = K * r;
    let lens = [
        Seg::M(x + r, y),
        Seg::C([x + r, y + k, x + k, y + r, x, y + r]),
        Seg::C([x - k, y + r, x - r, y + k, x - r, y]),
        Seg::C([x - r, y - k, x - k, y - r, x, y - r]),
        Seg::C([x + k, y - r, x + r, y - k, x + r, y]),
    ];
    let handle = [Seg::M(x + 3.5, y + 3.5), Seg::L(x + 7.0, y + 7.0)];
    canvas(
        |_, _, _| {},
        move |b, (), w, _| {
            stroke(&lens, b, (1.0, width, false), color, (0.0, w));
            stroke(&handle, b, (1.0, width, false), color, (0.0, w));
        },
    )
    .size(px(16.0))
    .flex_none()
}

/// The 11 dip Enter glyph: lucide's `corner-down-left` (24 box, stroke 2) scaled to 11. Input: the colour. Return: the element.
pub fn enter(color: Hsla) -> impl IntoElement {
    let scale = 11.0 / 24.0;
    let head = [Seg::M(9.0, 10.0), Seg::L(4.0, 15.0), Seg::L(9.0, 20.0)];
    let tail = [Seg::M(20.0, 4.0), Seg::L(20.0, 11.0), Seg::C([20.0, 13.21, 18.21, 15.0, 16.0, 15.0]), Seg::L(4.0, 15.0)];
    canvas(
        |_, _, _| {},
        move |b, (), w, _| {
            stroke(&head, b, (scale, 2.0 * scale, false), color, (0.0, w));
            stroke(&tail, b, (scale, 2.0 * scale, false), color, (0.0, w));
        },
    )
    .size(px(11.0))
    .flex_none()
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
    Enter,
}

/// An icon's box side (dip), its stroke (dip) and the side of the box its outline is drawn in.
fn metrics(icon: Icon) -> (f32, f32, f32) {
    match icon {
        Icon::Chevron | Icon::Reset | Icon::Search => (14.0, 1.5, 14.0),
        Icon::SearchBold => (14.0, 1.75, 14.0),
        Icon::Mic => (12.0, 1.25, 12.0),
        Icon::Warning => (16.0, 1.5, 16.0),
        Icon::Enter => (12.0, 2.0 * 12.0 / 24.0, 24.0),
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
    canvas(|_, _, _| {}, move |b, (), w, _| stroke(&segs, b, (side / units, width, true), color, (degrees, w))).size(px(side)).flex_none()
}

/// Paints one stroked outline in `bounds`. Input: the outline, the bounds, the scale of its units, the stroke width in dip and whether caps and joins are round, the colour, the turn about the box's centre in degrees and the window.
fn stroke(segs: &[Seg], bounds: Bounds<Pixels>, (scale, width, round): (f32, f32, bool), color: Hsla, (turn, window): (f32, &mut Window)) {
    let (sin, cos) = turn.to_radians().sin_cos();
    let half = f32::from(bounds.size.width) / 2.0;
    let at = |x: f32, y: f32| -> Point<Pixels> {
        let (dx, dy) = (x * scale - half, y * scale - half);
        point(bounds.origin.x + px(half + dx * cos - dy * sin), bounds.origin.y + px(half + dx * sin + dy * cos))
    };
    let options = StrokeOptions {
        line_width: width,
        line_cap: if round { LineCap::Round } else { LineCap::Butt },
        line_join: if round { LineJoin::Round } else { LineJoin::Miter },
        ..StrokeOptions::default()
    };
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
