//! File: placement/mod.rs
//! Purpose: Where a window opens beside the selected text: the dictionary Card and Search window, and the Transform Text strip's planned card (ADR 0022), as pure geometry in physical virtual-screen pixels: no Tauri, no Windows. The anchor is the selection's line rectangles from `platform::selection_geometry` (a caret is one thin line, the pointer at the press a line-high box); negative origins, any monitor scale and hostile numbers are handled here, so the window code only converts once at its boundary and sets the result.
//! Contents: Side / Kind / Request / Placed / Anchor — the vocabulary; ARROW_OFFSET / ARROW_INSET — where the arrow sits; to_px — a page's size in pixels; is_rtl — whether a text reads right to left; the public face of `display` (anchor), `geometry` (place, centred, resize, regrow, `Placed::arrow`), `note` (the `placement:` log line) and `rect` (grown).
//! Candidates are scored in order: the window covers no anchor line, it keeps its gap from the anchor without being pushed (fits), more of it is on screen, it moves less toward or away from the anchor, then the fixed order below, above, right, left. A window larger than the work area shrinks to it and its page scrolls.

mod display;
mod geometry;
mod note;
mod rect;
#[cfg(test)]
mod tests;

use crate::platform::Rect;

pub use display::anchor;
pub use geometry::{centred, place, regrow, resize};
pub use note::line;
pub use rect::grown;

/// Which side of the anchor the window is on; `Centre` is a window with no anchor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Below,
    Above,
    Right,
    Left,
    Centre,
}

/// Which window is placed: a Card (a gap and a notch pointing at the middle of the selection's first line, below or above that line), the Search window (the Card's anchor, a tighter gap, no notch; its left edge on the line's start, flipped to end at it when there is no room on the right) or the Transform Text strip's planned card (a tighter gap, below the last line or above the first, its left edge on that line's start, its height cut to the room there).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Card,
    Search,
    Strip,
}

/// What `place` needs: the anchor's line rectangles (never their union; a caret or the pointer's box is one line), the window placed, the work area of their monitor, the window's wanted size, the monitor's scale and the reading direction.
pub struct Request<'a> {
    pub lines: &'a [Rect],
    pub kind: Kind,
    pub work: Rect,
    pub size: (i32, i32),
    pub scale: f64,
    pub rtl: bool,
}

/// Where a window is: its rectangle, its side, the coordinate (x for below and above, y for right and left) of the anchor point its arrow points at, and the reading direction its alignment used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub rect: Rect,
    pub side: Side,
    pub target: Option<i32>,
    pub rtl: bool,
}

/// Where a window is anchored, fixed once per open: the selection's visible lines cut to the work area (empty: the window is centred), the work area and scale of their monitor, the source that gave them (`platform::Source::name`, or "none") and how long getting them took from the press, for the log.
#[derive(Clone, Debug, PartialEq)]
pub struct Anchor {
    pub lines: Vec<Rect>,
    pub work: Rect,
    pub scale: f32,
    pub source: &'static str,
    pub ms: u128,
}

/// `dip` as physical pixels at `scale`, for a size a page asks for: a side longer than `MAX_SIDE` is cut to it (placement then shrinks it to the work area), a value that is not a finite length of at least 1 dip is refused. Input: the dip length and the scale. Return: the pixels, or None.
pub fn to_px(dip: f64, scale: f64) -> Option<i32> {
    (dip.is_finite() && dip >= 1.0).then(|| (dip.min(MAX_SIDE) * scale).round() as i32)
}

/// Whether a text reads right to left: its first strong character is Hebrew, Arabic or one of their presentation forms. Input: the text. Return: the answer.
pub fn is_rtl(text: &str) -> bool {
    let strong = text.chars().find(|c| c.is_alphabetic());
    strong.is_some_and(|c| matches!(c, '\u{590}'..='\u{8FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}'))
}

/// Where the arrow's middle sits from the card's start edge, in dip, as `design.html` draws the card (its notch 36 dip from the left edge): from the left edge for a card below or above the text (the right edge right to left), from the top edge for a card beside it. The card is placed so the arrow's tip is on the middle of the line and the card extends away from there.
pub const ARROW_OFFSET: f64 = 36.0;
/// How far the arrow's middle keeps from a card's corners, in dip: the card's 16 dip corner radius and the 18 dip half width of the notch with its shoulders, so the notch always stands on the straight edge.
pub const ARROW_INSET: f64 = 34.0;

/// The longest side the page may ask for, in dip: the search window is 360 by 360 and a card is 300 wide, so more than this is a card taller than any screen, which is cut to the work area and scrolls.
const MAX_SIDE: f64 = 1600.0;
