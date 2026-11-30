//! File: geometry.rs
//! Purpose: Where the selection is on the screen, as the platform answers it (`selection_geometry`): the source that answered and one rectangle per visual line of the selection (or the caret, or a box round the pointer at the press), in physical pixels, with the work area and scale of its monitor. The rules here are pure, so they are tested without the OS.
//! Contents: Source — which source answered (with `name` for the log); Geometry — the answer; usable — the check every rectangle passes (solid, 4 to 200 dip high, inside the target's window); caret_line — a caret as a one-line rectangle; around — the pointer's box; group_lines — character rectangles joined into one rectangle per visual line.

use super::Rect;

/// Which source gave the selection's place, best first: UI Automation's selected range, IAccessible2's selected characters (Gecko), the caret of the target's GUI thread, the MSAA caret object, the pointer at the press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Uia,
    Ia2,
    Caret,
    MsaaCaret,
    Pointer,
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
    let high = (line.bottom - line.top) as f32 / scale.max(0.5);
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
    Rect { left: x - px(12.0), top: y - px(10.0), right: x + px(12.0), bottom: y + px(10.0) }
}

/// Character rectangles in text order joined into one rectangle per visual line: a character whose vertical middle lies within the current line's top and bottom joins it, any other starts a new line; characters with no size (line breaks, hidden text) are skipped. Never one union over wrapped lines, which would cover text that is not selected. Input: the characters. Return: the lines in text order.
pub fn group_lines(chars: &[Rect]) -> Vec<Rect> {
    let mut lines: Vec<Rect> = Vec::new();
    for c in chars.iter().filter(|c| c.right > c.left && c.bottom > c.top) {
        let middle = c.top + (c.bottom - c.top) / 2;
        match lines.last_mut() {
            Some(line) if (line.top..line.bottom).contains(&middle) => {
                *line = Rect {
                    left: line.left.min(c.left),
                    top: line.top.min(c.top),
                    right: line.right.max(c.right),
                    bottom: line.bottom.max(c.bottom),
                };
            }
            _ => lines.push(*c),
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::{around, caret_line, group_lines, usable, Rect};
    use proptest::prelude::*;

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
    }

    /// A caret keeps its place and height and gets at least 1 px of width; the pointer's box is 24 by 20 dip round the point.
    #[test]
    fn a_caret_is_a_thin_line_and_the_pointer_a_line_high_box() {
        assert_eq!(caret_line(r(50, 10, 50, 30)), r(50, 10, 51, 30));
        assert_eq!(caret_line(r(50, 10, 52, 30)), r(50, 10, 52, 30));
        assert_eq!(around(100, 100, 1.5), r(82, 85, 118, 115));
    }

    /// Characters of one row join, a row break starts a new line, empty characters are skipped.
    #[test]
    fn characters_join_per_visual_line() {
        let chars = [r(10, 100, 18, 120), r(18, 100, 26, 120), r(26, 100, 26, 120), r(0, 122, 8, 142), r(8, 122, 16, 142)];
        assert_eq!(group_lines(&chars), [r(10, 100, 26, 120), r(0, 122, 16, 142)]);
        assert!(group_lines(&[]).is_empty());
    }

    proptest! {
        /// Characters laid out on `rows` rows of a wrapped paragraph, in text order, give one line per row, each holding every character of its row and no other row.
        #[test]
        fn wrapped_characters_give_one_line_per_row(widths in proptest::collection::vec(proptest::collection::vec(1i32..30, 1..20), 1..8), height in 8i32..60, gap in 0i32..10) {
            let mut chars = Vec::new();
            for (row, cells) in widths.iter().enumerate() {
                let top = row as i32 * (height + gap);
                let mut x = 0;
                for w in cells {
                    chars.push(r(x, top, x + w, top + height));
                    x += w;
                }
            }
            let lines = group_lines(&chars);
            prop_assert_eq!(lines.len(), widths.len());
            for c in &chars {
                prop_assert_eq!(lines.iter().filter(|l| l.left <= c.left && l.right >= c.right && l.top <= c.top && l.bottom >= c.bottom).count(), 1);
            }
        }
    }
}
