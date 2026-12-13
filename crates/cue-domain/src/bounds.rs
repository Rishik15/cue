//! File: crates/cue-domain/src/bounds.rs
//! Purpose: Where a resizable window opens (the GPUI Settings window), as pure arithmetic in physical virtual-screen pixels: its size fitted to a work area and centred in it, or its last normal bounds brought back onto the work area of the monitor they are on now, converted to that monitor's scale and clamped inside it. Negative origins are valid; edges are computed in 64 bits and saturated. Which monitor, its work area and scale, and the window's normal bounds are the OS side's (cue_platform).
//! Contents: edge — the edge under the pointer; least — a window's least size on a work area, in pixels; Saved — a window's last normal bounds and its monitor's scale, as the settings keep them; read — a stored value checked; fit_logical — a logical size shrunk to a work area; centred — a size centred in a work area; restored — saved bounds on a work area of some scale; clamp — a rectangle moved, and shrunk when larger, into a work area; tests.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::geometry::Rect;

/// A window's last normal bounds (never maximized, minimized or snapped) in physical pixels, and the scale of the monitor they were on.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Saved {
    pub rect: Rect,
    pub scale: f32,
}

/// The farthest a stored edge may be from the virtual screen's origin, in pixels: far beyond any real desktop, near enough that no sum overflows.
const REACH: i64 = 1_000_000;

/// A stored value as saved bounds, when it is one a window could have had: every edge within `REACH`, a positive size and a scale Windows reports (half to eight times). Input: the value. Return: the bounds, None for anything else.
pub fn read(value: &Value) -> Option<Saved> {
    let saved = Saved::deserialize(value).ok()?;
    let r = saved.rect;
    let near = [r.left, r.top, r.right, r.bottom].iter().all(|v| i64::from(*v).abs() <= REACH);
    let solid = r.right > r.left && r.bottom > r.top;
    (near && solid && (0.5..=8.0).contains(&saved.scale)).then_some(saved)
}

/// Shrinks a window's logical size so it fits a work area with `margin` logical pixels to spare on every side. Input: the wanted size, the work area in physical pixels, the monitor's scale and the margin. Return: the size, never larger than wanted and never below 1.
pub fn fit_logical(size: (f64, f64), area: Rect, scale: f64, margin: f64) -> (f64, f64) {
    let room = |lo: i32, hi: i32| (f64::from(hi - lo) / scale - 2.0 * margin).max(1.0);
    (size.0.min(room(area.left, area.right)), size.1.min(room(area.top, area.bottom)))
}

/// A logical size in physical pixels at a scale, fitted to a work area first (a work area smaller than the size gives the work area). Input: the size, the work area and the scale. Return: width and height in pixels.
fn physical(size: (f64, f64), work: Rect, scale: f64) -> (i64, i64) {
    let (w, h) = fit_logical(size, work, scale, 0.0);
    ((w * scale).round() as i64, (h * scale).round() as i64)
}

/// A window's least size on a work area, in pixels: its minimum (its window rectangle, resize border included), no larger than the work area and never below one pixel, so Windows never enlarges the window past the work area to meet it. Input: the minimum width and height and the work area. Return: the two.
pub fn least((w, h): (i32, i32), work: Rect) -> (i32, i32) {
    let span = |a: i32, b: i32| (i64::from(b) - i64::from(a)).clamp(1, i64::from(i32::MAX)) as i32;
    (w.min(span(work.left, work.right)).max(1), h.min(span(work.top, work.bottom)).max(1))
}

/// Which edge of a window the pointer is on. Inputs: the pointer and the window's rectangle in one space, and how far inside an edge still counts. Return: -1 (left or top), 0 (neither) or 1 (right or bottom) for each axis.
pub fn edge((x, y): (i32, i32), r: Rect, band: i32) -> (i8, i8) {
    let side = |p: i32, low: i32, high: i32| i8::from(p >= high.saturating_sub(band)) - i8::from(p < low.saturating_add(band));
    (side(x, r.left, r.right), side(y, r.top, r.bottom))
}

/// A window of a logical size centred in a work area. Input: the size in dip, the work area in pixels and its scale. Return: the window's rectangle in pixels.
pub fn centred(size: (f64, f64), work: Rect, scale: f64) -> Rect {
    let (w, h) = physical(size, work, scale);
    let left = i64::from(work.left) + (i64::from(work.right) - i64::from(work.left) - w) / 2;
    let top = i64::from(work.top) + (i64::from(work.bottom) - i64::from(work.top) - h) / 2;
    clamp(rect(left, top, w, h), work)
}

/// Saved bounds on the work area they are on now: the same logical size at this monitor's scale, fitted to its work area, from the same top-left, clamped inside it. Input: the saved bounds, the work area and its scale. Return: the window's rectangle in pixels.
pub fn restored(saved: Saved, work: Rect, scale: f64) -> Rect {
    let r = saved.rect;
    let from = f64::from(saved.scale);
    let size = ((f64::from(r.right) - f64::from(r.left)) / from, (f64::from(r.bottom) - f64::from(r.top)) / from);
    let (w, h) = physical(size, work, scale);
    clamp(rect(i64::from(r.left), i64::from(r.top), w, h), work)
}

/// A rectangle moved inside a work area, as little as it takes, and shrunk to it when larger. Input: the rectangle and the work area. Return: the rectangle.
pub fn clamp(r: Rect, work: Rect) -> Rect {
    let along = |lo: i32, hi: i32, at: i32, end: i32| {
        let (lo, hi) = (i64::from(lo), i64::from(hi).max(i64::from(lo)));
        let size = (i64::from(end) - i64::from(at)).clamp(0, hi - lo);
        (i64::from(at).clamp(lo, hi - size), size)
    };
    let (left, w) = along(work.left, work.right, r.left, r.right);
    let (top, h) = along(work.top, work.bottom, r.top, r.bottom);
    rect(left, top, w, h)
}

/// A rectangle from its top-left and size, saturated to i32. Input: left, top, width and height. Return: the rectangle.
fn rect(left: i64, top: i64, w: i64, h: i64) -> Rect {
    let narrow = |v: i64| v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    Rect { left: narrow(left), top: narrow(top), right: narrow(left + w), bottom: narrow(top + h) }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use serde_json::json;

    use super::{centred, clamp, edge, fit_logical, least, read, restored, Saved};
    use crate::geometry::Rect;

    /// A rectangle from its four sides.
    const fn r(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect { left, top, right, bottom }
    }

    /// One 1920 by 1080 monitor with the taskbar on each edge in turn.
    const TASKBAR: [Rect; 4] = [r(0, 0, 1920, 1032), r(0, 48, 1920, 1080), r(48, 0, 1920, 1080), r(0, 0, 1872, 1080)];

    /// The minimum stands on a roomy work area and shrinks to one smaller than it, at negative origins too, never below one pixel.
    #[test]
    fn edges_and_corners_resize_and_the_middle_does_not() {
        let r = Rect { left: -100, top: 0, right: 100, bottom: 200 };
        assert_eq!(edge((-100, 0), r, 6), (-1, -1));
        assert_eq!(edge((99, 100), r, 6), (1, 0));
        assert_eq!(edge((0, 194), r, 6), (0, 1));
        assert_eq!(edge((-94, 6), r, 6), (0, 0));
    }

    #[test]
    fn the_least_size_fits_the_work_area() {
        assert_eq!(least((1306, 866), r(0, 0, 2880, 1800)), (1306, 866));
        assert_eq!(least((1306, 866), r(0, 0, 1000, 700)), (1000, 700));
        assert_eq!(least((1306, 866), r(-800, 40, -790, 50)), (10, 10));
        assert_eq!(least((1306, 866), r(10, 10, 10, 5)), (1, 1));
        assert_eq!(least((1306, 866), r(i32::MIN, 0, i32::MAX, 1800)), (1306, 866));
    }

    /// A window shrinks to the work area (in logical pixels, with a margin) and never grows or vanishes.
    #[test]
    fn windows_shrink_to_fit_the_work_area_and_never_vanish() {
        let area = r(0, 0, 1920, 1040);
        assert_eq!(fit_logical((2000.0, 500.0), area, 1.5, 10.0), (1260.0, 500.0));
        let (w, h) = fit_logical((800.0, 900.0), area, 1.5, 10.0);
        assert_eq!(w, 800.0);
        assert!((h - 673.333).abs() < 0.01, "{h}");
        assert_eq!(fit_logical((300.0, 300.0), r(0, 0, 10, 10), 1.0, 20.0), (1.0, 1.0));
    }

    /// Settings opens centred in the work area, whichever edge the taskbar is on, at the monitor's scale.
    #[test]
    fn a_new_window_is_centred_in_the_work_area_beside_any_taskbar() {
        assert_eq!(centred((797.0, 565.0), TASKBAR[0], 1.0), r(561, 233, 1358, 798));
        assert_eq!(centred((797.0, 565.0), TASKBAR[1], 1.0), r(561, 281, 1358, 846));
        assert_eq!(centred((797.0, 565.0), TASKBAR[2], 1.0), r(585, 257, 1382, 822));
        assert_eq!(centred((797.0, 565.0), TASKBAR[3], 1.0), r(537, 257, 1334, 822));
        assert_eq!(centred((797.0, 565.0), r(-1920, -200, 0, 880), 1.5), r(-1558, -84, -362, 764));
    }

    /// A work area smaller than the window gives the window the work area, never anything outside it.
    #[test]
    fn a_tiny_work_area_holds_the_whole_window() {
        let tiny = r(-300, 10, 300, 410);
        assert_eq!(centred((797.0, 565.0), tiny, 1.0), tiny);
        let saved = Saved { rect: r(100, 100, 897, 665), scale: 1.0 };
        assert_eq!(restored(saved, tiny, 1.0), tiny);
    }

    /// Saved bounds keep their logical size on a monitor of another scale and are moved back inside its work area.
    #[test]
    fn saved_bounds_come_back_at_the_new_scale_inside_the_work_area() {
        let saved = Saved { rect: r(100, 100, 900, 700), scale: 1.0 };
        assert_eq!(restored(saved, r(0, 0, 2560, 1400), 1.5), r(100, 100, 1300, 1000));
        let half_off = Saved { rect: r(-2500, 900, -1700, 1500), scale: 2.0 };
        assert_eq!(restored(half_off, r(-2560, 0, 0, 1400), 2.0), r(-2500, 800, -1700, 1400));
        let left_bar = Saved { rect: r(0, 0, 797, 565), scale: 1.0 };
        assert_eq!(restored(left_bar, TASKBAR[2], 1.0), r(48, 0, 845, 565));
    }

    /// Only a value a window could have had is read back: a wrong shape, an empty rectangle, a far edge or a strange scale are refused.
    #[test]
    fn only_sane_saved_bounds_are_read() {
        let good = json!({"rect": {"left": -1900, "top": 20, "right": -1100, "bottom": 620}, "scale": 1.25});
        assert_eq!(read(&good), Some(Saved { rect: r(-1900, 20, -1100, 620), scale: 1.25 }));
        for bad in [
            json!("100,100"),
            json!({"rect": {"left": 10, "top": 0, "right": 10, "bottom": 600}, "scale": 1.0}),
            json!({"rect": {"left": 0, "top": 0, "right": 2_000_000, "bottom": 600}, "scale": 1.0}),
            json!({"rect": {"left": 0, "top": 0, "right": 800, "bottom": 600}, "scale": 0.0}),
            json!({"rect": {"left": 0, "top": 0, "right": 800, "bottom": 600}}),
        ] {
            assert_eq!(read(&bad), None, "{bad}");
        }
    }

    proptest! {
        /// Whatever the rectangle, a clamped one lies wholly inside a solid work area and never grows.
        #[test]
        fn a_clamped_rectangle_lies_inside_the_work_area(
            left in -5_000_000i32..5_000_000, top in -5_000_000i32..5_000_000, w in 0i32..10_000, h in 0i32..10_000,
            wl in -4000i32..4000, wt in -4000i32..4000, ww in 1i32..4000, wh in 1i32..4000,
        ) {
            let work = r(wl, wt, wl + ww, wt + wh);
            let c = clamp(r(left, top, left + w, top + h), work);
            prop_assert!(c.left >= work.left && c.top >= work.top && c.right <= work.right && c.bottom <= work.bottom);
            prop_assert!(c.right - c.left <= w && c.bottom - c.top <= h);
        }
    }
}
