//! File: crates/cue-ui/src/glyphs.rs
//! Purpose: The two line icons of the Search window, drawn as stroked paths at 1:1 so their strokes keep the design's weight: the field's 16 dip magnifier (1.6 stroke, `LookupField.tsx`, its lens on the box's left edge) and the footer's 11 dip Enter glyph (lucide `corner-down-left`, stroke 2 in its 24 box, `LookupFooter.tsx`).
//! Contents: magnifier; enter; stroke — paints one stroked outline in a box.

use gpui_kit::{canvas, point, px, Bounds, Hsla, IntoElement, PathBuilder, Pixels, Styled, Window};

/// One piece of an outline in its own box units: a move, a line, or a cubic curve (two controls, then the end).
enum Seg {
    M(f32, f32),
    L(f32, f32),
    C([f32; 6]),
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
            stroke(&lens, b, 1.0, width, color, w);
            stroke(&handle, b, 1.0, width, color, w);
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
            stroke(&head, b, scale, 2.0 * scale, color, w);
            stroke(&tail, b, scale, 2.0 * scale, color, w);
        },
    )
    .size(px(11.0))
    .flex_none()
}

/// Paints one stroked outline in `bounds`, its units scaled by `scale`. Input: the outline, the bounds, the scale, the stroke width in dip, the colour and the window.
fn stroke(segs: &[Seg], bounds: Bounds<Pixels>, scale: f32, width: f32, color: Hsla, window: &mut Window) {
    let at = |x: f32, y: f32| point(bounds.origin.x + px(x * scale), bounds.origin.y + px(y * scale));
    let mut path = PathBuilder::stroke(px(width));
    for seg in segs {
        match *seg {
            Seg::M(x, y) => path.move_to(at(x, y)),
            Seg::L(x, y) => path.line_to(at(x, y)),
            Seg::C([ax, ay, bx, by, x, y]) => path.cubic_bezier_to(at(x, y), at(ax, ay), at(bx, by)),
        }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}
