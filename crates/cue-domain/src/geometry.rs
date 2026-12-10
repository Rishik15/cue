//! File: geometry.rs
//! Purpose: Where the selection is on the screen, as the platform answers it (`selection_geometry`): the source that answered and one rectangle per visual line of the selection (or the caret, or a box round the pointer at the press), in physical pixels, with the work area and scale of its monitor. The rules here are pure, so they are tested without the OS.
//! Contents: Rect — a rectangle on the screen in physical pixels; Source — which source answered (with `name` for the log); Geometry — the answer; usable — the check every rectangle passes (solid, 4 to 200 dip high, inside the target's window); caret_line — a caret as a one-line rectangle; around — the pointer's box; on_line / union — whether a character is on a visual line, and two rectangles joined; Ends / boundary_lines / edge_line — a long selection's complete first and last lines, measured from its ends; bridged — those lines with a window-wide block over the unmeasured lines between them.
//! All edge arithmetic is widened to i64 and saturated back, so hostile coordinates cannot overflow.

use std::ops::ControlFlow;

use serde::{Deserialize, Serialize};

/// A rectangle on the screen in physical pixels; it crosses to a window's own process.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Which source gave the selection's place, best first: UI Automation's selected range, IAccessible2's selected characters (Gecko), the caret of the target's GUI thread, the MSAA caret object, the pointer at the press; `PointerBusy` is the pointer used without asking the app because an earlier question was still in flight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Uia,
    Ia2,
    Caret,
    MsaaCaret,
    Pointer,
    PointerBusy,
}

impl Source {
    /// The source as the `placement:` log line names it. Return: the name.
    pub fn name(self) -> &'static str {
        match self {
            Source::Uia => "uia",
            Source::Ia2 => "ia2",
            Source::Caret => "caret",
            Source::MsaaCaret => "msaa-caret",
            Source::Pointer => "pointer",
            Source::PointerBusy => "pointer-busy",
        }
    }
}

/// The selection's place: its source, one rectangle per visual line in reading order (one for a caret or the pointer; never empty), and the work area and scale of the monitor its first line is on.
#[derive(Clone, Debug, PartialEq)]
pub struct Geometry {
    pub source: Source,
    pub lines: Vec<Rect>,
    pub work: Rect,
    pub scale: f32,
}

/// The lowest and highest a line of text may be, in dip: lower is a hairline or a collapsed range, higher is a paragraph, a page or a whole editor some apps report instead of the line.
const LINE_DIP: std::ops::RangeInclusive<f32> = 4.0..=200.0;

/// Whether a rectangle an app reported can be believed as a line of the selection: it has a size, it is 4 to 200 dip high at the scale of its monitor, and it lies wholly inside the target's top-level window (a rectangle elsewhere belongs to other text or is stale). Input: the rectangle, its monitor's scale and the window's rectangle. Return: the answer.
pub fn usable(line: &Rect, scale: f32, window: &Rect) -> bool {
    let high = (i64::from(line.bottom) - i64::from(line.top)) as f32 / scale.max(0.5);
    let inside = line.left >= window.left && line.top >= window.top && line.right <= window.right && line.bottom <= window.bottom;
    line.right > line.left && LINE_DIP.contains(&high) && inside
}

/// A caret as a line: only its position and height count, so a caret reported with no width becomes 1 px wide. Input: the caret's rectangle. Return: the line.
pub fn caret_line(caret: Rect) -> Rect {
    Rect { right: caret.left.saturating_add((caret.right.saturating_sub(caret.left)).max(1)), ..caret }
}

/// A box round a point, one line of ordinary text (20 dip) high and 24 dip wide with the point in its middle: the pointer is usually on the word, so a window keeps its gap from the word, not only from a point. Input: the point and the monitor's scale. Return: the box.
pub fn around(x: i32, y: i32, scale: f32) -> Rect {
    let px = |dip: f32| (dip * scale).round() as i32;
    Rect {
        left: x.saturating_sub(px(12.0)),
        top: y.saturating_sub(px(10.0)),
        right: x.saturating_add(px(12.0)),
        bottom: y.saturating_add(px(10.0)),
    }
}

/// Whether a character belongs to a visual line: its vertical middle lies within the line's top and bottom. Input: the line and the character. Return: the answer.
fn on_line(line: &Rect, c: &Rect) -> bool {
    let middle = (i64::from(c.top) + i64::from(c.bottom)) / 2;
    (i64::from(line.top)..i64::from(line.bottom)).contains(&middle)
}

/// The smallest rectangle holding both. Input: the rectangles. Return: their union.
fn union(a: &Rect, b: &Rect) -> Rect {
    Rect { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) }
}

/// A selection measured from its ends: its first and last visual lines, each complete (one line when it is all on one), and whether whole lines between them were not measured (`bridged` covers them).
#[derive(Clone, Debug, PartialEq)]
pub struct Ends {
    pub lines: Vec<Rect>,
    pub gap: bool,
}

/// The complete first and last visual lines of the selected characters `lo..hi`: characters are measured from `lo` forward until one lies on another line, then from `hi - 1` back until one does; each walk measures at most `cap` characters. `measure` gives a character's rectangle (None for one with no size) or breaks to give up (the budget ran out). Input: the offsets (`0 <= lo < hi`), the cap and the measure. Return: the ends; None when either line cannot be measured whole within `cap`, nothing on it has a size, or `measure` gave up.
pub fn boundary_lines(lo: i32, hi: i32, cap: usize, mut measure: impl FnMut(i32) -> ControlFlow<(), Option<Rect>>) -> Option<Ends> {
    let (first, next) = edge_line(lo..hi, cap, &mut measure)?;
    let Some(next) = next else { return Some(Ends { lines: vec![first], gap: false }) };
    let (last, before) = edge_line((next..hi).rev(), cap, &mut measure)?;
    Some(Ends { lines: vec![first, last], gap: before.is_some() })
}

/// One visual line measured from one end of a selection: the characters at `offsets` in order, at most `cap`, until one lies on another line. Input: the offsets, the cap and the measure. Return: the line and the offset of the first character found on another line (None when the offsets ran out); None when the cap was reached first, no character had a size or `measure` gave up.
fn edge_line(
    offsets: impl Iterator<Item = i32>,
    cap: usize,
    measure: &mut impl FnMut(i32) -> ControlFlow<(), Option<Rect>>,
) -> Option<(Rect, Option<i32>)> {
    let mut line: Option<Rect> = None;
    for (n, offset) in offsets.enumerate() {
        if n == cap {
            return None;
        }
        let ControlFlow::Continue(c) = measure(offset) else { return None };
        let Some(c) = c.filter(|c| c.right > c.left && c.bottom > c.top) else { continue };
        match line {
            Some(l) if !on_line(&l, &c) => return Some((l, Some(offset))),
            Some(l) => line = Some(union(&l, &c)),
            None => line = Some(c),
        }
    }
    line.map(|l| (l, None))
}

/// The lines of `ends` as an anchor: with a gap, a block from under the first line to over the last, as wide as the target's window (an unmeasured middle line can be wider than both ends, but every usable line lies inside the window), is put between them, so no window covers the selected lines that were not measured; it starts under the first line and ends over the last so the first line stays the topmost and the last the lowest (the Card's notch and the strip use those). Input: the ends and the target's window rectangle. Return: the lines in reading order.
pub fn bridged(ends: Ends, window: &Rect) -> Vec<Rect> {
    let [first, last] = ends.lines[..] else { return ends.lines };
    let block = Rect { left: window.left, top: first.bottom, right: window.right, bottom: last.top };
    if !ends.gap || block.bottom <= block.top {
        return vec![first, last];
    }
    vec![first, block, last]
}

#[cfg(test)]
mod tests {
    use super::{around, boundary_lines, bridged, caret_line, usable, Ends, Rect};
    use proptest::prelude::*;
    use std::ops::ControlFlow;

    /// A rectangle from its edges.
    fn r(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect { left, top, right, bottom }
    }

    /// A line inside the window at a sane height is kept; one partly or wholly outside the window, an empty one, a hairline and one taller than 200 dip are dropped; the height is judged in dip at the monitor's scale.
    #[test]
    fn only_a_line_high_rectangle_inside_the_window_is_usable() {
        let window = r(-1920, 0, 0, 1080);
        assert!(usable(&r(-1800, 100, -1700, 120), 1.0, &window));
        assert!(!usable(&r(-10, 100, 20, 120), 1.0, &window));
        assert!(!usable(&r(100, 100, 200, 120), 1.0, &window));
        assert!(!usable(&r(-1800, 100, -1800, 120), 1.0, &window));
        assert!(!usable(&r(-1800, 100, -1700, 103), 1.0, &window));
        assert!(!usable(&r(-1800, 100, -1700, 106), 2.0, &window));
        assert!(usable(&r(-1800, 100, -1700, 108), 2.0, &window));
        assert!(!usable(&r(-1800, 0, -1700, 201), 1.0, &window));
        assert!(usable(&r(-1800, 0, -1700, 400), 2.0, &window));
        let all = r(i32::MIN, i32::MIN, i32::MAX, i32::MAX);
        assert!(!usable(&r(0, i32::MIN, 10, i32::MAX), 1.0, &all));
        assert!(!usable(&r(0, i32::MAX, 10, i32::MIN), 1.0, &all));
    }

    /// A caret keeps its place and height and gets at least 1 px of width; the pointer's box is 24 by 20 dip round the point.
    #[test]
    fn a_caret_is_a_thin_line_and_the_pointer_a_line_high_box() {
        assert_eq!(caret_line(r(50, 10, 50, 30)), r(50, 10, 51, 30));
        assert_eq!(caret_line(r(50, 10, 52, 30)), r(50, 10, 52, 30));
        assert_eq!(around(100, 100, 1.5), r(82, 85, 118, 115));
        assert_eq!(around(i32::MAX, i32::MIN, 1.0), r(i32::MAX - 12, i32::MIN, i32::MAX, i32::MIN + 10));
    }

    /// Characters with no size (line breaks, hidden text) are skipped, and extreme coordinates neither overflow nor split a line.
    #[test]
    fn empty_and_extreme_characters_are_handled() {
        let chars = [r(10, 100, 18, 120), r(18, 100, 18, 120), r(0, 122, 8, 142)];
        let ends = boundary_lines(0, 3, 400, |o| ControlFlow::Continue(chars.get(o as usize).copied()));
        assert_eq!(ends, Some(Ends { lines: vec![r(10, 100, 18, 120), r(0, 122, 8, 142)], gap: false }));
        let huge = [r(0, i32::MIN, 5, i32::MAX), r(5, i32::MAX - 1, 9, i32::MAX)];
        let ends = boundary_lines(0, 2, 400, |o| ControlFlow::Continue(huge.get(o as usize).copied()));
        assert_eq!(ends, Some(Ends { lines: vec![r(0, i32::MIN, 9, i32::MAX)], gap: false }));
    }

    /// One row of `count` 10 px characters from x `from` on row `n` (rows 20 px high, 24 apart).
    fn row(n: i32, from: i32, count: i32) -> Vec<Rect> {
        (0..count).map(|i| r(from + 10 * i, 24 * n, from + 10 * (i + 1), 24 * n + 20)).collect()
    }

    /// Measures from a list of characters, counting the calls.
    fn walk(chars: &[Rect], cap: usize, calls: &mut usize) -> Option<Ends> {
        boundary_lines(0, chars.len() as i32, cap, |o| {
            *calls += 1;
            ControlFlow::Continue(chars.get(o as usize).copied())
        })
    }

    /// One row is one line; two rows are both lines with nothing between; a long paragraph gives its whole first and last rows with a gap between, measuring only those rows (plus the one character that ends each).
    #[test]
    fn the_ends_of_a_selection_are_its_whole_first_and_last_lines() {
        let mut calls = 0;
        assert_eq!(walk(&row(0, 50, 7), 400, &mut calls), Some(Ends { lines: vec![r(50, 0, 120, 20)], gap: false }));
        let two = [row(0, 50, 5), row(1, 0, 3)].concat();
        assert_eq!(walk(&two, 400, &mut 0), Some(Ends { lines: vec![r(50, 0, 100, 20), r(0, 24, 30, 44)], gap: false }));
        let long = [row(0, 500, 100), row(1, 0, 150), row(2, 0, 150), row(3, 0, 30)].concat();
        calls = 0;
        let ends = walk(&long, 400, &mut calls).expect("measured");
        assert_eq!(ends, Ends { lines: vec![r(500, 0, 1500, 20), r(0, 72, 300, 92)], gap: true });
        assert_eq!(calls, 101 + 31);
    }

    /// A first or last line longer than the cap, a selection with nothing measurable and a walk that runs out of time give nothing, never a part of a line.
    #[test]
    fn a_line_that_cannot_be_measured_whole_gives_nothing() {
        assert_eq!(walk(&[row(0, 0, 50), row(1, 0, 5)].concat(), 40, &mut 0), None);
        assert_eq!(walk(&[row(0, 0, 5), row(1, 0, 50)].concat(), 40, &mut 0), None);
        assert_eq!(boundary_lines(0, 10, 400, |_| ControlFlow::Continue(None)), None);
        let chars = row(0, 0, 10);
        assert_eq!(
            boundary_lines(0, 10, 400, |o| if o < 5 { ControlFlow::Continue(Some(chars[o as usize])) } else { ControlFlow::Break(()) }),
            None
        );
    }

    /// With a gap a block fills the room between the first and last lines, as wide as the window; without one, or with no room between them, there is no block.
    #[test]
    fn the_block_fills_only_the_gap() {
        let (first, last, window) = (r(500, 0, 1500, 20), r(0, 72, 300, 92), r(-8, -8, 1928, 1048));
        assert_eq!(bridged(Ends { lines: vec![first, last], gap: true }, &window), [first, r(-8, 20, 1928, 72), last]);
        assert_eq!(bridged(Ends { lines: vec![first, last], gap: false }, &window), [first, last]);
        assert_eq!(bridged(Ends { lines: vec![first, r(0, 10, 9, 20)], gap: true }, &window), [first, r(0, 10, 9, 20)]);
        assert_eq!(bridged(Ends { lines: vec![first], gap: false }, &window), [first]);
    }

    proptest! {
        /// Characters laid out on rows of a wrapped paragraph, in text order, give exactly its first and last rows, with a gap when rows lie between them.
        #[test]
        fn wrapped_characters_give_their_first_and_last_rows(widths in proptest::collection::vec(proptest::collection::vec(1i32..30, 1..20), 1..8), height in 8i32..60, gap in 0i32..10) {
            let mut chars = Vec::new();
            let mut rows = Vec::new();
            for (row, cells) in widths.iter().enumerate() {
                let top = row as i32 * (height + gap);
                let mut x = 0;
                for w in cells {
                    chars.push(r(x, top, x + w, top + height));
                    x += w;
                }
                rows.push(r(0, top, x, top + height));
            }
            let ends = boundary_lines(0, chars.len() as i32, 400, |o| ControlFlow::Continue(chars.get(o as usize).copied())).expect("measured");
            let want = if rows.len() == 1 { vec![rows[0]] } else { vec![rows[0], rows[rows.len() - 1]] };
            prop_assert_eq!(ends, Ends { lines: want, gap: rows.len() > 2 });
        }
    }
}
