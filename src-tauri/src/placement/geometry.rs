//! File: placement/geometry.rs
//! Purpose: Choosing a side and a position for a window beside its anchor, centring a window with no anchor, resizing a placed card and locating its arrow.
//! Contents: GAP_CARD / GAP_SEARCH — the gap in dip; Candidate / ends / ideal / candidate / vertical / flipped — the scoring of the sides; place — the best side (below the last line when every side of the first covers a line); centred — the window with no anchor; resize — a new size that keeps the edge next to the anchor fixed; regrow / room — a Card or Search window's new size, cut or placed afresh so it covers no selected line; `Placed::arrow` — where the arrow sits on the card's edge.

use super::rect::{fitted, height, inner, narrow, sane, shared, solid, width};
use super::{Kind, Placed, Request, Side, ARROW_OFFSET};
use crate::platform::Rect;

/// The gap between the anchor and a Card in dip, with the arrow in it: the native card's 8 dip arrow and the 3 dip left between its tip and the line.
const GAP_CARD: f64 = 11.0;
/// The gap between the anchor and the Search window or the strip in dip.
const GAP_SEARCH: f64 = 4.0;

/// One candidate: its side, ideal top-left, the card moved into the area, and how it scores (larger is better).
struct Candidate {
    side: Side,
    rect: Rect,
    target: i64,
    score: (bool, bool, i64, i64, i64),
}

/// The first line (top, then left) and the last line (greatest bottom, then left) of an anchor.
fn ends(lines: &[Rect]) -> Option<(Rect, Rect)> {
    let first = lines.iter().min_by_key(|l| (l.top, l.left))?;
    let last = lines.iter().max_by_key(|l| (l.bottom, l.left))?;
    Some((*first, *last))
}

/// The ideal top-left of the card on `side`: below the last of `ends` (the Card and the Search window pass their first line as both ends, so they sit below or above the first line), above the first, or beside the first. A Card (`offset` is the arrow's place in px) puts its arrow on the line's middle at that offset from its start edge (left, or right when right to left, for below and above; top beside), so it extends away from the arrow; the Search window (no arrow) has its left edge on the line's start (its right edge on the line's end when right to left) and its top on the line's top. Input: the side, the first and last lines, the card's size, the gap, the arrow's offset (None without an arrow) and the direction. Return: the corner and the arrow's coordinate on the anchor.
fn ideal(side: Side, (first, last): (Rect, Rect), size: (i64, i64), gap: i64, offset: Option<i64>, rtl: bool) -> (i64, i64, i64) {
    let line = if side == Side::Below { last } else { first };
    let centre_x = (i64::from(line.left) + i64::from(line.right)) / 2;
    let centre_y = (i64::from(line.top) + i64::from(line.bottom)) / 2;
    let across = match (offset, rtl) {
        (Some(off), true) => centre_x + off - size.0,
        (Some(off), false) => centre_x - off,
        (None, true) => i64::from(line.right) - size.0,
        (None, false) => i64::from(line.left),
    };
    let down = offset.map_or(i64::from(line.top), |off| centre_y - off);
    match side {
        Side::Below => (across, i64::from(line.bottom) + gap, centre_x),
        Side::Above => (across, i64::from(line.top) - gap - size.1, centre_x),
        Side::Right => (i64::from(line.right) + gap, down, centre_y),
        _ => (i64::from(line.left) - gap - size.0, down, centre_y),
    }
}

/// Scores one side: moves the ideal corner into `area` and compares. Covering a selected line loses to anything that does not; only a move toward or away from the anchor counts against it; sliding along the anchor (a card near the screen's edge, whose arrow then slides along its edge) is free, as on the native card. Input: the side's order, the side, the request, the usable area, the first and last lines it is anchored on and the size. Return: the candidate.
fn candidate(order: i64, side: Side, req: &Request, area: &Rect, ends: (Rect, Rect), size: (i64, i64)) -> Candidate {
    let card = req.kind == Kind::Card;
    let scale = sane(req.scale);
    let gap = (if card { GAP_CARD } else { GAP_SEARCH } * scale).round() as i64;
    let offset = card.then(|| (ARROW_OFFSET * scale).round() as i64);
    let (x, y, target) = ideal(side, ends, size, gap, offset, req.rtl);
    let left = x.clamp(i64::from(area.left), i64::from(area.right) - size.0);
    let (top, h) = vertical(req.kind, side, y, size.1, area);
    let rect = Rect { left: narrow(left), top: narrow(top), right: narrow(left + size.0), bottom: narrow(top + h) };
    let pushed = match side {
        Side::Above => top + h - (y + size.1),
        Side::Below => top - y,
        _ => left - x,
    };
    let covers = req.lines.iter().any(|l| shared(l, &rect) > 0);
    Candidate { side, rect, target, score: (!covers, pushed == 0 && h == size.1, shared(&rect, area), -pushed.abs(), -order) }
}

/// The top and height of a window on `side` whose ideal top is `y`: a Card or the Search window keeps its height and is moved into the area; the strip keeps its edge next to the anchor and its height is cut to the room there (at least 1 px), so the roomier side wins when its tallest view fits on neither. Input: the window, the side, the ideal top, the height and the usable area. Return: the top and the height.
fn vertical(kind: Kind, side: Side, y: i64, h: i64, area: &Rect) -> (i64, i64) {
    let (lo, hi) = (i64::from(area.top), i64::from(area.bottom));
    match (kind, side) {
        (Kind::Strip, Side::Above) => {
            let bottom = (y + h).clamp(lo + 1, hi);
            let h = h.min(bottom - lo);
            (bottom - h, h)
        }
        (Kind::Strip, _) => {
            let top = y.clamp(lo, hi - 1);
            (top, h.min(hi - top))
        }
        _ => (y.clamp(lo, hi - h), h),
    }
}

/// Whether a window extends left of its anchor: the Search window and the strip start at the line's start and run right, unless the work area has no room for them there, when their right edge sits at the line's end instead (as a right-to-left window does). Input: the request, the first line, the usable area and the window's size. Return: the direction to align with.
fn flipped(req: &Request, first: &Rect, area: &Rect, size: (i64, i64)) -> bool {
    req.rtl || (req.kind != Kind::Card && i64::from(first.left) + size.0 > i64::from(area.right))
}

/// Places a Card, the Search window or the strip beside the selection's lines: the Card below its first line with the notch on that line's middle, the Search window below its first line from the line's start, the strip below its last line from that line's start; above (the first line), or (not the strip) right or left, when there is no room; when every side of the first line covers a selected line (a tall selection, or IAccessible2's window-wide block), the Card or Search window goes below the last line; never over a selected line when any of these avoids them. Input: the request. Return: None when the work area is empty or no line is valid; otherwise the best side, always inside the work area, never larger than it.
pub fn place(req: &Request) -> Option<Placed> {
    let area = inner(req.work, sane(req.scale))?;
    let valid: Vec<Rect> = req.lines.iter().copied().filter(solid).collect();
    let ends = ends(&valid)?;
    let size = fitted(req.size, &area);
    let req = Request { lines: &valid, rtl: flipped(req, &ends.0, &area, size), ..*req };
    let sides: &[Side] =
        if req.kind == Kind::Strip { &[Side::Below, Side::Above] } else { &[Side::Below, Side::Above, Side::Right, Side::Left] };
    let anchored = if req.kind == Kind::Strip { ends } else { (ends.0, ends.0) };
    let best = sides
        .iter()
        .enumerate()
        .map(|(order, &side)| candidate(order as i64, side, &req, &area, anchored, size))
        .max_by_key(|c| c.score)?;
    let under = (!best.score.0).then(|| candidate(0, Side::Below, &req, &area, ends, size)).filter(|c| c.score.0);
    let best = under.unwrap_or(best);
    Some(Placed { rect: best.rect, side: best.side, target: (req.kind == Kind::Card).then(|| narrow(best.target)), rtl: req.rtl })
}

/// Places a window with no anchor (no selection, caret or pointer was found) in the middle of the work area. Input: the work area, the wanted size and the scale. Return: None for an empty work area; the window is shrunk to the area when it is larger.
pub fn centred(work: Rect, size: (i32, i32), scale: f64) -> Option<Placed> {
    let area = inner(work, sane(scale))?;
    let (w, h) = fitted(size, &area);
    let left = i64::from(area.left) + (width(&area) - w) / 2;
    let top = i64::from(area.top) + (height(&area) - h) / 2;
    let rect = Rect { left: narrow(left), top: narrow(top), right: narrow(left + w), bottom: narrow(top + h) };
    Some(Placed { rect, side: Side::Centre, target: None, rtl: false })
}

/// A card of a new size: the edge next to the anchor stays where it is (below keeps its top, above its bottom, right its left, left its right), so the card grows away from the text; a size the room on that side cannot hold is cut to the room (its page scrolls). The other axis keeps its start edge (its end edge right to left) and moves only to stay in the work area. Input: the card as placed, the new size, the work area and the scale. Return: None for an empty work area.
pub fn resize(prev: &Placed, size: (i32, i32), work: Rect, scale: f64) -> Option<Placed> {
    let area = inner(work, sane(scale))?;
    let (mut w, mut h) = fitted(size, &area);
    let (r, side) = (&prev.rect, prev.side);
    let (near_left, near_top) = (i64::from(r.left), i64::from(r.top));
    match side {
        Side::Below | Side::Centre => h = h.min(i64::from(area.bottom) - near_top.max(i64::from(area.top))).max(1),
        Side::Above => h = h.min(i64::from(r.bottom) - i64::from(area.top)).max(1),
        Side::Right => w = w.min(i64::from(area.right) - near_left.max(i64::from(area.left))).max(1),
        Side::Left => w = w.min(i64::from(r.right) - i64::from(area.left)).max(1),
    }
    let along_end = prev.rtl && matches!(side, Side::Below | Side::Above);
    let mut left = match side {
        Side::Left => i64::from(r.right) - w,
        _ if along_end => i64::from(r.right) - w,
        _ => near_left,
    };
    let mut top = if side == Side::Above { i64::from(r.bottom) - h } else { near_top };
    left = left.clamp(i64::from(area.left), (i64::from(area.right) - w).max(i64::from(area.left)));
    top = top.clamp(i64::from(area.top), (i64::from(area.bottom) - h).max(i64::from(area.top)));
    let rect = Rect { left: narrow(left), top: narrow(top), right: narrow(left + w), bottom: narrow(top + h) };
    Some(Placed { rect, ..*prev })
}

/// A Card or Search window of a new size that still covers no selected line: `resize` keeps its edge next to the anchor, so it grows away from the text and may run into a later line (the first line of a selection is often above its others). Growth that would cover a line is cut to the room before the nearest such line on its side, so the window neither jumps nor moves its notch while the user reads it and its page scrolls; only when even the cut window covers a line (a line beside its edge next to the anchor) is it placed afresh at the new size (`place`, which tries every side). Input: the window as placed and the request at the new size (its lines, kind, work area, scale and direction). Return: None for an empty work area or no valid line to place afresh on.
pub fn regrow(prev: &Placed, req: &Request) -> Option<Placed> {
    let grown = resize(prev, req.size, req.work, req.scale)?;
    let covered = |p: &Placed| req.lines.iter().any(|l| shared(l, &p.rect) > 0);
    if !covered(&grown) {
        return Some(grown);
    }
    let cut = room(&grown, req.lines).and_then(|size| resize(prev, size, req.work, req.scale)).filter(|p| !covered(p));
    cut.or_else(|| place(req))
}

/// The size of `placed` cut so its far edge stops at the nearest line it overlaps on its side (the edge next to the anchor stays). Input: the window and the lines. Return: the cut size, None when a line overlaps it at its edge next to the anchor (no cut helps) or for a centred window.
fn room(placed: &Placed, lines: &[Rect]) -> Option<(i32, i32)> {
    let r = &placed.rect;
    let hit: Vec<&Rect> = lines.iter().filter(|l| shared(l, r) > 0).collect();
    let (w, h) = (width(r), height(r));
    let (w, h) = match placed.side {
        Side::Below => (w, hit.iter().map(|l| i64::from(l.top) - i64::from(r.top)).min()?),
        Side::Above => (w, hit.iter().map(|l| i64::from(r.bottom) - i64::from(l.bottom)).min()?),
        Side::Right => (hit.iter().map(|l| i64::from(l.left) - i64::from(r.left)).min()?, h),
        Side::Left => (hit.iter().map(|l| i64::from(r.right) - i64::from(l.right)).min()?, h),
        Side::Centre => return None,
    };
    (w > 0 && h > 0).then(|| (narrow(w), narrow(h)))
}

impl Placed {
    /// Where the arrow's middle sits on the card's edge next to the anchor, in physical pixels from the edge's start (left for below and above, top for right and left): at the anchor's middle (`ARROW_OFFSET` from the start edge unless a screen edge pushed the card, when it slides along the edge), kept `inset` from the corners so it clears their rounding. None for a window with no arrow (the Search window, a centred one).
    pub fn arrow(&self, inset: i32) -> Option<i32> {
        let target = i64::from(self.target?);
        let (start, len) = match self.side {
            Side::Below | Side::Above => (i64::from(self.rect.left), width(&self.rect)),
            Side::Right | Side::Left => (i64::from(self.rect.top), height(&self.rect)),
            Side::Centre => return None,
        };
        let inset = i64::from(inset).min(len / 2);
        Some(narrow((target - start).clamp(inset, len - inset)))
    }
}
