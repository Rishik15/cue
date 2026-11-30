//! File: placement/note.rs
//! Purpose: The one `placement:` log line per placement of a window, so a window in the wrong place can be told apart from a wrong anchor, a wrong size or a wrong monitor from the log alone. Rectangles and numbers only: never text, names or automation ids.
//! Contents: line — the line; edges — a rectangle as text.

use super::{Anchor, Placed};
use crate::platform::Rect;

/// The log line of one placement: the window, whether it is the first placement or a re-placement, the anchor's source, line count and bounding rectangle, the monitor's work area and scale, the size asked for, the window's rectangle and side, and how long the anchor took from the press. Input: the window's name, whether it is the first, the anchor, the size in px and the result. Return: the line.
pub fn line(window: &str, first: bool, anchor: &Anchor, size: (i32, i32), placed: &Placed) -> String {
    let bound = anchor.lines.iter().copied().reduce(|a, b| Rect {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    });
    format!(
        "placement: {window} {}, source {}, lines {}, anchor {}, work {}, scale {}, size {}x{}, rect {}, side {:?}, geometry {} ms",
        if first { "place" } else { "re-place" },
        anchor.source,
        anchor.lines.len(),
        bound.map_or_else(|| "none".to_string(), |r| edges(&r)),
        edges(&anchor.work),
        anchor.scale,
        size.0,
        size.1,
        edges(&placed.rect),
        placed.side,
        anchor.ms,
    )
}

/// A rectangle as `(left,top)-(right,bottom)`. Input: the rectangle. Return: the text.
fn edges(r: &Rect) -> String {
    format!("({},{})-({},{})", r.left, r.top, r.right, r.bottom)
}
