//! File: placement/tests.rs
//! Purpose: Protect placement with the cases of the placement research (physical coordinates, negative origins, scales, tiny and huge input, right to left, tall anchors, each-side resize), the Card on the first selected line and the strip below the last, the Card, the Search window and the strip at the pointer's box near every edge and corner of a monitor (a taskbar seam included), a caret anchor, and property tests that a window is always inside the work area and never over a selected line.
//! Contents: tests of `to_px`, `anchor` (a taskbar seam and the fallback included), `place` (a Card pointing at the middle of its first line, the Search window beside it and the strip only above or below; IAccessible2's measured ends with their window-wide block), `centred`, `resize`, `regrow` (a placed window growing toward a later line), `clip_lines`, `is_rtl`, `Placed::arrow` and `line`.

use proptest::prelude::*;

use super::display::clip_lines;
use super::{anchor, centred, is_rtl, line, place, regrow, resize, to_px, Anchor, Kind, Placed, Request, Side, ARROW_INSET, ARROW_OFFSET};
use crate::platform::geometry::{boundary_lines, bridged, Ends};
use crate::platform::{Geometry, Rect, Source};
use std::ops::ControlFlow;

/// A rectangle from its four sides.
const fn r(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
    Rect { left, top, right, bottom }
}

const WORK: Rect = r(0, 0, 1920, 1080);

/// A Card request for a 300 by 200 card on the standard work area at scale 1.
fn ask(lines: &[Rect]) -> Request<'_> {
    Request { lines, kind: Kind::Card, work: WORK, size: (300, 200), scale: 1.0, rtl: false }
}

/// Whether `inner` lies inside `outer`.
fn inside(inner: &Rect, outer: &Rect) -> bool {
    inner.left >= outer.left && inner.top >= outer.top && inner.right <= outer.right && inner.bottom <= outer.bottom
}

/// Whether two rectangles share area.
fn overlap(a: &Rect, b: &Rect) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

/// With room everywhere the card is below the line, 11 px away, its arrow 36 px from its left edge on the line's middle.
#[test]
fn a_single_line_with_room_gets_the_card_below_at_the_gap() {
    let line = r(500, 300, 560, 320);
    let got = place(&ask(&[line])).expect("placed");
    assert_eq!((got.side, got.rect), (Side::Below, r(494, 331, 794, 531)));
    assert_eq!(got.target, Some(530));
}

/// Near the bottom edge the card goes above, its bottom 11 px over the line.
#[test]
fn a_line_at_the_bottom_edge_gets_the_card_above() {
    let got = place(&ask(&[r(500, 1050, 560, 1070)])).expect("placed");
    assert_eq!((got.side, got.rect.bottom), (Side::Above, 1039));
}

/// With no vertical room the card goes beside the line: right when it fits there, left when the line is at the right edge.
#[test]
fn without_vertical_room_the_card_goes_to_a_side() {
    let work = r(0, 0, 1920, 260);
    let at = |line: Rect| place(&Request { work, ..ask(&[line]) }).expect("placed");
    assert_eq!(at(r(500, 100, 560, 120)).side, Side::Right);
    let left = at(r(1800, 100, 1860, 120));
    assert_eq!(left.side, Side::Left);
    assert!(left.rect.right <= 1789);
}

/// When nothing fits cleanly the card is still inside the work area, off the line when it can be, and the same input always gives the same answer.
#[test]
fn a_cramped_work_area_still_gets_a_card_inside_it() {
    let work = r(0, 0, 400, 260);
    let line = r(20, 100, 60, 120);
    let lines = [line];
    let req = Request { work, ..ask(&lines) };
    let first = place(&req).expect("placed");
    assert!(inside(&first.rect, &work));
    assert!(!overlap(&first.rect, &line));
    assert_eq!(place(&req), Some(first));
}

/// A card larger than the work area shrinks to it (inside its margin) and stays positive.
#[test]
fn a_card_larger_than_the_work_area_shrinks_to_it() {
    let got = place(&Request { size: (3000, 3000), ..ask(&[r(500, 300, 560, 320)]) }).expect("placed");
    assert_eq!(got.rect, r(8, 8, 1912, 1072));
    let tiny = r(0, 0, 100, 80);
    let got = place(&Request { work: tiny, ..ask(&[r(10, 10, 50, 30)]) }).expect("placed");
    assert!(inside(&got.rect, &tiny) && got.rect.right > got.rect.left && got.rect.bottom > got.rect.top);
}

/// A Card on a wrapped selection points at the middle of its first line and, since below that line is the second, goes above it; the strip goes below the last line from that line's start; neither covers a line.
#[test]
fn a_wrapped_selection_puts_the_card_at_its_first_line_and_the_strip_below_its_last() {
    let lines = [r(400, 500, 800, 520), r(300, 520, 700, 540)];
    let card = place(&ask(&lines)).expect("card");
    assert_eq!((card.side, card.rect.bottom, card.target), (Side::Above, 489, Some(600)));
    let strip = place(&Request { kind: Kind::Strip, size: (380, 360), ..ask(&lines) }).expect("strip");
    assert_eq!((strip.side, strip.rect.left, strip.rect.top), (Side::Below, 300, 544));
    assert!(lines.iter().all(|l| !overlap(l, &card.rect) && !overlap(l, &strip.rect)));
}

/// Two distant paragraphs: the Card sits at the first line and the strip below the last, never at the middle of their union.
#[test]
fn distant_paragraphs_anchor_on_a_line_not_on_their_union() {
    let lines = [r(100, 100, 200, 120), r(100, 700, 200, 720)];
    let got = place(&ask(&lines)).expect("placed");
    assert_eq!((got.side, got.rect.top), (Side::Below, 131));
    let strip = place(&Request { kind: Kind::Strip, size: (380, 300), ..ask(&lines) }).expect("strip");
    assert_eq!((strip.side, strip.rect.top), (Side::Below, 724));
}

/// A Card whose first line is near the top of the screen, with the next line under it, would cover a line below and has no room above: it goes beside the first line instead, still off every line.
#[test]
fn a_card_never_covers_a_selected_line_even_without_room_above() {
    let lines = [r(100, 100, 500, 120), r(100, 120, 300, 140)];
    let got = place(&ask(&lines)).expect("placed");
    assert_eq!(got.side, Side::Right);
    assert!(lines.iter().all(|l| !overlap(l, &got.rect)));
}

/// A caret is a 1 px line: the Card's notch points at it and the strip starts at it.
#[test]
fn a_caret_anchors_the_notch_and_the_strip_on_its_x() {
    let caret = [r(700, 400, 701, 420)];
    let card = place(&ask(&caret)).expect("card");
    assert_eq!((card.side, card.rect.left + card.arrow(34).expect("notch")), (Side::Below, 700));
    let strip = place(&Request { kind: Kind::Strip, size: (380, 360), ..ask(&caret) }).expect("strip");
    assert_eq!((strip.side, strip.rect.left, strip.rect.top), (Side::Below, 700, 424));
}

/// Right to left aligns a notchless window's right edge with the anchor's end and puts a Card's arrow 36 px from its right edge, and the first strong letter tells the direction.
#[test]
fn right_to_left_aligns_the_right_edge() {
    let plain = place(&Request { rtl: true, kind: Kind::Search, ..ask(&[r(900, 300, 1000, 320)]) }).expect("placed");
    assert_eq!((plain.side, plain.rect.right), (Side::Below, 1000));
    let selection = place(&Request { rtl: true, ..ask(&[r(900, 300, 1000, 320)]) }).expect("placed");
    assert_eq!((selection.rect.right, selection.arrow(34)), (986, Some(264)));
    assert!(is_rtl("\u{5e9}\u{5dc}\u{5d5}\u{5dd} world") && is_rtl("123 \u{627}\u{644}") && !is_rtl("hello \u{5e9}") && !is_rtl("123"));
}

/// Lines partly off a work area are clipped to it, and lines wholly off it are moved onto its nearest edge.
#[test]
fn lines_are_clipped_to_the_work_area() {
    let works = [r(-1920, 0, 0, 1080), r(0, 0, 1920, 1080)];
    assert_eq!(clip_lines(&[r(-100, 100, 50, 120)], works[1]), [r(0, 100, 50, 120)]);
    let moved = clip_lines(&[r(5000, 100, 5100, 120)], works[1]);
    assert_eq!(moved, [r(1820, 100, 1920, 120)]);
    assert!(clip_lines(&[r(0, 0, 0, 0)], works[1]).is_empty());
}

/// A work area with a negative origin and the taskbar cut out is never left, and the card stays on its own monitor.
#[test]
fn a_negative_origin_and_a_taskbar_are_respected() {
    for work in [r(-1920, 0, 0, 1040), r(-1920, 40, 0, 1080), r(-1880, 0, 0, 1080), r(0, 0, 1880, 1080)] {
        let line = r(work.left + 400, work.bottom - 30, work.left + 460, work.bottom - 10);
        let got = place(&Request { work, ..ask(&[line]) }).expect("placed");
        assert!(inside(&got.rect, &work), "{work:?} {got:?}");
        assert!(!overlap(&got.rect, &line));
    }
}

/// The scale changes the gap and the margin in physical pixels and nothing else: a 200 percent monitor puts the card 22 px away.
#[test]
fn the_scale_sets_the_gap_in_physical_pixels() {
    let line = r(500, 300, 560, 320);
    let at = |scale: f64| place(&Request { scale, ..ask(&[line]) }).expect("placed").rect.top;
    assert_eq!([at(1.0), at(1.5), at(2.0), at(3.0)], [331, 337, 342, 353]);
    assert_eq!(at(f64::NAN), 331);
    assert_eq!(at(1e9), 331);
}

/// A card that is too small for the work area stays inside it at every common scale, and its anchor edge is fixed when it grows.
#[test]
fn a_tiny_work_area_shrinks_the_card_and_resizing_keeps_its_anchor_edge() {
    let work = r(0, 0, 200, 150);
    let line = r(20, 20, 60, 40);
    let lines = [line];
    let req = Request { work, scale: 2.0, ..ask(&lines) };
    let first = place(&req).expect("placed");
    assert!(inside(&first.rect, &work));
    let grown = resize(&first, (900, 900), work, 2.0).expect("resized");
    assert!(inside(&grown.rect, &work));
    assert_eq!(grown.side, first.side);
}

/// A tall selection (a large font) that leaves no room above or below puts the card beside it, its arrow 36 px from its top on the first line's middle.
#[test]
fn a_tall_selection_gets_the_card_beside_it() {
    let line = r(800, 100, 900, 1000);
    let got = place(&ask(&[line])).expect("placed");
    assert_eq!((got.side, got.rect.left, got.rect.top), (Side::Right, 911, 514));
    assert_eq!(got.target, Some(550));
}

/// The Search window gets a tighter gap and no arrow; a Card at the same anchor gets the arrow.
#[test]
fn the_search_window_has_a_tight_gap_and_no_arrow() {
    let line = r(500, 300, 560, 320);
    let got = place(&Request { kind: Kind::Search, ..ask(&[line]) }).expect("placed");
    assert_eq!((got.rect.top, got.target, got.arrow(12)), (324, None, None));
    assert!(place(&ask(&[line])).expect("placed").arrow(12).is_some());
}

/// Hostile input gives nothing or a card inside the area, never a panic or an overflow.
#[test]
fn extreme_and_empty_input_is_refused_or_contained() {
    assert!(place(&ask(&[])).is_none());
    assert!(place(&ask(&[r(5, 5, 5, 9), r(9, 9, 2, 2)])).is_none());
    assert!(place(&Request { work: r(0, 0, 0, 0), ..ask(&[r(1, 1, 5, 5)]) }).is_none());
    let huge = r(i32::MIN, i32::MIN, i32::MAX, i32::MAX);
    let got = place(&Request { work: huge, size: (i32::MAX, i32::MAX), ..ask(&[huge]) }).expect("placed");
    assert!(got.rect.right >= got.rect.left && got.rect.bottom >= got.rect.top);
    let got = place(&Request { size: (i32::MIN, -4), ..ask(&[r(1, 1, 5, 5)]) }).expect("placed");
    assert!(inside(&got.rect, &WORK) && got.rect.right > got.rect.left);
    assert!(centred(r(0, 0, 0, 0), (1, 1), 1.0).is_none());
}

/// Resizing moves only the far edge: below keeps its top, above its bottom, right its left, left its right; a size the room cannot hold is cut, not pushed over the text.
#[test]
fn resizing_keeps_the_edge_next_to_the_selection() {
    let at = |side, rect| Placed { rect, side, target: Some(100), rtl: false };
    let size = (360, 300);
    let below = resize(&at(Side::Below, r(500, 330, 800, 530)), size, WORK, 1.0).expect("below");
    assert_eq!((below.rect.left, below.rect.top, below.rect.bottom), (500, 330, 630));
    let above = resize(&at(Side::Above, r(500, 700, 800, 900)), size, WORK, 1.0).expect("above");
    assert_eq!((above.rect.left, above.rect.bottom, above.rect.top), (500, 900, 600));
    let right = resize(&at(Side::Right, r(910, 100, 1210, 300)), size, WORK, 1.0).expect("right");
    assert_eq!((right.rect.left, right.rect.top, right.rect.right), (910, 100, 1270));
    let left = resize(&at(Side::Left, r(500, 100, 800, 300)), size, WORK, 1.0).expect("left");
    assert_eq!((left.rect.right, left.rect.top, left.rect.left), (800, 100, 440));
    let cut = resize(&at(Side::Below, r(500, 900, 800, 1000)), (300, 900), WORK, 1.0).expect("cut");
    assert_eq!((cut.rect.top, cut.rect.bottom), (900, 1072));
    let rtl = resize(&Placed { rtl: true, ..at(Side::Below, r(700, 330, 1000, 530)) }, (400, 200), WORK, 1.0).expect("rtl");
    assert_eq!((rtl.rect.right, rtl.rect.left), (1000, 600));
}

/// The search window's size in px at scale 1 (`SIZES.search` in `ui/LookupSurface.tsx`).
const SEARCH: (i32, i32) = (360, 360);

/// The box `geometry::around` gives round a pointer at (x, y) on a scale 1 monitor: 24 by 20, the pointer in its middle.
const fn pointer(x: i32, y: i32) -> Rect {
    r(x - 12, y - 10, x + 12, y + 10)
}

/// A search window anchored at the pointer on `work`.
fn search_at(at: Rect, work: Rect) -> Placed {
    place(&Request { lines: &[at], kind: Kind::Search, work, size: SEARCH, scale: 1.0, rtl: false }).expect("placed")
}

/// With room, the search window opens below and to the right of the pointer, 4 px under its box, with no arrow.
#[test]
fn the_search_window_opens_below_right_of_the_pointer() {
    let got = search_at(pointer(800, 400), WORK);
    assert_eq!((got.side, got.rect, got.arrow(12)), (Side::Below, r(788, 414, 1148, 774), None));
}

/// Near the right edge the search window flips to the pointer's left (its right edge at the pointer's box) instead of sliding under it, and keeps that edge when it is resized.
#[test]
fn the_search_window_flips_left_near_the_right_edge() {
    let got = search_at(pointer(1800, 400), WORK);
    assert_eq!((got.side, got.rect), (Side::Below, r(1452, 414, 1812, 774)));
    assert_eq!(resize(&got, (300, 420), WORK, 1.0).expect("resized").rect.right, 1812);
}

/// Near the bottom edge the search window flips above the pointer, 4 px over its box.
#[test]
fn the_search_window_flips_above_near_the_bottom_edge() {
    let got = search_at(pointer(800, 1000), WORK);
    assert_eq!((got.side, got.rect), (Side::Above, r(788, 626, 1148, 986)));
}

/// On a monitor left of the primary (negative origin), in its bottom right corner, the window flips above and left and stays inside that work area.
#[test]
fn the_search_window_stays_on_the_pointers_monitor_with_a_negative_origin() {
    let work = r(-1920, 0, 0, 1040);
    let got = search_at(clip_lines(&[pointer(-100, 1000)], work)[0], work);
    assert_eq!((got.side, got.rect), (Side::Above, r(-448, 626, -88, 986)));
    assert!(inside(&got.rect, &work));
}

/// Without the pointer the search window falls back to the middle of the work area, shrunk to a small one, with no arrow.
#[test]
fn the_search_window_is_centred() {
    let got = centred(WORK, (392, 512), 1.0).expect("centred");
    assert_eq!((got.side, got.rect, got.arrow(12)), (Side::Centre, r(764, 284, 1156, 796), None));
    let small = centred(r(0, 0, 300, 300), (392, 512), 1.0).expect("small");
    assert_eq!(small.rect, r(8, 8, 292, 292));
}

/// The arrow stays 12 px from the corners, and where the selection is when that is further in.
#[test]
fn the_arrow_keeps_clear_of_the_corners() {
    let card = |target| Placed { rect: r(500, 330, 800, 530), side: Side::Below, target: Some(target), rtl: false };
    assert_eq!(card(520).arrow(12), Some(20));
    assert_eq!(card(100).arrow(12), Some(12));
    assert_eq!(card(5000).arrow(12), Some(288));
}

proptest! {
    /// Whatever the lines, area, size and scale, a placed card is inside the work area (or is the whole area), positive in size, and never panics.
    #[test]
    fn a_placed_card_is_always_inside_the_work_area(
        lines in prop::collection::vec((any::<i32>(), any::<i32>(), any::<i32>(), any::<i32>()), 0..5),
        work in (-3000i32..3000, -3000i32..3000, 1i32..4000, 1i32..4000),
        size in (any::<i32>(), any::<i32>()),
        scale in prop::num::f64::ANY,
        rtl in any::<bool>(),
    ) {
        let lines: Vec<Rect> = lines.into_iter().map(|(a, b, c, d)| r(a, b, c, d)).collect();
        let work = r(work.0, work.1, work.0 + work.2, work.1 + work.3);
        if let Some(got) = place(&Request { lines: &lines, kind: Kind::Card, work, size, scale, rtl }) {
            prop_assert!(inside(&got.rect, &work));
            prop_assert!(got.rect.right > got.rect.left && got.rect.bottom > got.rect.top);
            let again = resize(&got, size, work, scale).expect("resize");
            prop_assert!(inside(&again.rect, &work));
        }
    }
}

/// A card taller than any limit the page may ask for is cut to the limit (placement then shrinks it to the room and the page scrolls); a size that is not a length is refused.
#[test]
fn a_very_tall_card_is_cut_not_refused() {
    assert_eq!(to_px(2400.0, 1.0), Some(1600));
    assert_eq!(to_px(2400.0, 1.5), Some(2400));
    assert_eq!(to_px(300.0, 1.25), Some(375));
    for bad in [0.0, 0.5, -3.0, f64::NAN, f64::INFINITY] {
        assert_eq!(to_px(bad, 1.0), None, "{bad}");
    }
    let tall = to_px(2400.0, 1.0).unwrap();
    let placed = place(&Request { size: (300, tall), ..ask(&[r(100, 100, 160, 120)]) }).expect("placed");
    assert!(inside(&placed.rect, &WORK));
}

/// A one-line selection placed on `side` at `scale`: the work area and line (in dip, scaled to physical pixels) that leave only that side free. Input: the side and the scale. Return: the work area and the line in physical pixels.
fn only_room_on(side: Side, scale: f64) -> (Rect, Rect) {
    let px = |v: f64| (v * scale).round() as i32;
    let (work_h, left, top) = match side {
        Side::Below => (1080.0, 500.0, 300.0),
        Side::Above => (1080.0, 500.0, 1040.0),
        Side::Right => (320.0, 500.0, 120.0),
        _ => (320.0, 1840.0, 120.0),
    };
    (r(0, 0, px(1920.0), px(work_h)), r(px(left), px(top), px(left + 60.0), px(top + 20.0)))
}

/// On every side at 100, 150 and 200 percent, left to right and right to left, the arrow's middle is at the middle of the selected line (within half a pixel), 36 dip from the card's start edge (its right edge for a right-to-left card below or above), and the card's edge is the 11 dip gap from the line.
#[test]
fn the_arrow_points_at_the_middle_of_the_line_on_every_side_and_scale() {
    for (scale, rtl) in [1.0, 1.5, 2.0].into_iter().flat_map(|s| [(s, false), (s, true)]) {
        let px = |v: f64| (v * scale).round() as i32;
        for side in [Side::Below, Side::Above, Side::Right, Side::Left] {
            let (work, line) = only_room_on(side, scale);
            let req = Request { lines: &[line], kind: Kind::Card, work, size: (px(300.0), px(200.0)), scale, rtl };
            let got = place(&req).expect("placed");
            assert_eq!(got.side, side, "{scale}");
            let arrow = got.arrow(px(ARROW_INSET)).expect("arrow");
            let c = got.rect;
            let (start, middle, length, gap) = match side {
                Side::Below => (c.left, (line.left + line.right) / 2, c.right - c.left, c.top - line.bottom),
                Side::Above => (c.left, (line.left + line.right) / 2, c.right - c.left, line.top - c.bottom),
                Side::Right => (c.top, (line.top + line.bottom) / 2, c.bottom - c.top, c.left - line.right),
                _ => (c.top, (line.top + line.bottom) / 2, c.bottom - c.top, line.left - c.right),
            };
            assert_eq!(start + arrow, middle, "{scale} {side:?} {c:?}");
            let exact = match side {
                Side::Below | Side::Above => (f64::from(line.left) + f64::from(line.right)) / 2.0 - f64::from(start + arrow),
                _ => (f64::from(line.top) + f64::from(line.bottom)) / 2.0 - f64::from(start + arrow),
            };
            assert!(exact.abs() <= 0.5, "{scale} {side:?}");
            let from_start = if rtl && matches!(side, Side::Below | Side::Above) { length - arrow } else { arrow };
            assert_eq!(from_start, px(ARROW_OFFSET), "{scale} {side:?} {rtl}");
            assert_eq!(gap, px(11.0), "{scale} {side:?}");
        }
    }
}

/// A card pushed by the screen's edge keeps its arrow the inset from its corner at every scale: a word at the very left edge gets the arrow 34 dip in, as near the word as the rounding allows.
#[test]
fn a_card_pushed_by_the_screen_edge_keeps_its_arrow_off_the_corner() {
    for scale in [1.0, 1.5, 2.0] {
        let px = |v: f64| (v * scale).round() as i32;
        let line = r(0, px(300.0), px(20.0), px(320.0));
        let req = Request {
            lines: &[line],
            kind: Kind::Card,
            work: r(0, 0, px(1920.0), px(1080.0)),
            size: (px(300.0), px(200.0)),
            scale,
            rtl: false,
        };
        let got = place(&req).expect("placed");
        assert_eq!((got.side, got.rect.left), (Side::Below, px(8.0)), "{scale}");
        assert_eq!(got.arrow(px(ARROW_INSET)), Some(px(34.0)), "{scale}");
    }
}

/// A card pushed in by the right screen edge slides left and its arrow slides along its edge, the tip still on the word, at every scale.
#[test]
fn a_card_pushed_by_the_right_edge_slides_its_arrow_to_stay_on_the_word() {
    for scale in [1.0, 1.5, 2.0] {
        let px = |v: f64| (v * scale).round() as i32;
        let line = r(px(1690.0), px(300.0), px(1710.0), px(320.0));
        let req = Request {
            lines: &[line],
            kind: Kind::Card,
            work: r(0, 0, px(1920.0), px(1080.0)),
            size: (px(300.0), px(200.0)),
            scale,
            rtl: false,
        };
        let got = place(&req).expect("placed");
        let arrow = got.arrow(px(ARROW_INSET)).expect("arrow");
        assert_eq!((got.side, got.rect.right), (Side::Below, px(1912.0)), "{scale}");
        assert_eq!(got.rect.left + arrow, (line.left + line.right) / 2, "{scale}");
        assert!(arrow > px(ARROW_OFFSET), "{scale}");
    }
}

/// A right-to-left card below a word near the left screen edge, and a card beside a word near the bottom edge, are pushed in and their arrows slide along their edge with the tip still on the word, at every scale.
#[test]
fn a_pushed_right_to_left_or_side_card_slides_its_arrow_to_stay_on_the_word() {
    for scale in [1.0, 1.5, 2.0] {
        let px = |v: f64| (v * scale).round() as i32;
        let rtl_line = r(px(120.0), px(300.0), px(140.0), px(320.0));
        let req = Request {
            lines: &[rtl_line],
            kind: Kind::Card,
            work: r(0, 0, px(1920.0), px(1080.0)),
            size: (px(300.0), px(200.0)),
            scale,
            rtl: true,
        };
        let got = place(&req).expect("rtl");
        let arrow = got.arrow(px(ARROW_INSET)).expect("arrow");
        assert_eq!((got.side, got.rect.left), (Side::Below, px(8.0)), "{scale}");
        assert_eq!(got.rect.left + arrow, (rtl_line.left + rtl_line.right) / 2, "{scale}");
        let side_line = r(px(500.0), px(200.0), px(560.0), px(220.0));
        let req = Request {
            lines: &[side_line],
            kind: Kind::Card,
            work: r(0, 0, px(1920.0), px(320.0)),
            size: (px(300.0), px(200.0)),
            scale,
            rtl: false,
        };
        let got = place(&req).expect("side");
        let arrow = got.arrow(px(ARROW_INSET)).expect("arrow");
        assert_eq!((got.side, got.rect.bottom), (Side::Right, px(312.0)), "{scale}");
        assert_eq!(got.rect.top + arrow, (side_line.top + side_line.bottom) / 2, "{scale}");
        assert!(arrow > px(ARROW_OFFSET), "{scale}");
    }
}

/// A 1920 by 1080 dip monitor at `scale` left of and above the primary (a negative origin): its work area and scale, as `platform::selection_geometry` returns them with the pointer's box. Input: the scale. Return: both.
fn left_monitor(scale: f64) -> (Rect, f32) {
    let px = |v: f64| (v * scale).round() as i32;
    (r(-px(1920.0), -px(100.0), 0, px(980.0)), scale as f32)
}

/// What `platform::selection_geometry` gives for a pointer `(x, y)` dip from the left monitor's top-left at `scale` when the app gives no selection: a 24 by 20 dip box round it with that monitor. Input: the point in dip and the scale. Return: the place, and the pointer in physical pixels.
fn pointer_on_left(x: f64, y: f64, scale: f64) -> (Geometry, (i32, i32)) {
    let px = |v: f64| (v * scale).round() as i32;
    let (cx, cy) = (px(x - 1920.0), px(y - 100.0));
    let (work, s) = left_monitor(scale);
    (
        Geometry { source: Source::Pointer, lines: vec![r(cx - px(12.0), cy - px(10.0), cx + px(12.0), cy + px(10.0))], work, scale: s },
        (cx, cy),
    )
}

/// The anchor of a place found 0 ms after the press, with no fallback. Input: the place. Return: the anchor.
fn found(at: Geometry) -> Anchor {
    anchor(Some(at), 0, None).expect("a monitor")
}

/// One window of `kind` and `size` (dip) at the pointer `(x, y)` on the left monitor at `scale`, checked: on the pointer's monitor and inside its margin, never over the pointer's box, below it unless the pointer is at the bottom edge; the Search window and the strip start at the box or, with no room on the right, end at it; the Card's notch is at the box's middle, slid along the edge only as far as the corner inset allows. Input: the window, its size, the pointer and the scale.
fn check_at_pointer(kind: Kind, size: (f64, f64), (x, y): (f64, f64), scale: f64) {
    let px = |v: f64| (v * scale).round() as i32;
    let (pointer, _) = pointer_on_left(x, y, scale);
    let Anchor { lines, work, scale: s, .. } = found(pointer);
    let at = lines[0];
    let case = format!("{kind:?} at {x},{y} scale {scale}");
    assert_eq!((work, s), left_monitor(scale), "{case}");
    let area = r(work.left + px(8.0), work.top + px(8.0), work.right - px(8.0), work.bottom - px(8.0));
    let got = place(&Request { lines: &[at], kind, work, size: (px(size.0), px(size.1)), scale, rtl: false }).expect("placed");
    assert!(inside(&got.rect, &area) && !overlap(&got.rect, &at), "{case} {got:?}");
    assert_eq!(got.side, if y > 1000.0 { Side::Above } else { Side::Below }, "{case}");
    let middle = (at.left + at.right) / 2;
    match kind {
        Kind::Card => {
            let inset = px(ARROW_INSET);
            let tip = got.rect.left + got.arrow(inset).expect("a notch");
            assert_eq!(tip, middle.clamp(got.rect.left + inset, got.rect.right - inset), "{case}");
        }
        _ if x > 1500.0 => assert_eq!(got.rect.right, at.right.min(area.right), "{case}"),
        _ => assert_eq!(got.rect.left, at.left.max(area.left), "{case}"),
    }
}

/// The Card, the Search window and the strip's planned card open at the pointer with it in the middle, near and at each edge and in each corner of a monitor with a negative origin, at 100, 150 and 200 percent (see `check_at_pointer`).
#[test]
fn every_window_opens_at_the_pointer_near_every_edge_and_corner() {
    for scale in [1.0, 1.5, 2.0] {
        for at in [5.0, 960.0, 1800.0, 1915.0].into_iter().flat_map(|x| [5.0, 540.0, 1075.0].map(|y| (x, y))) {
            check_at_pointer(Kind::Card, (300.0, 200.0), at, scale);
            check_at_pointer(Kind::Search, (360.0, 360.0), at, scale);
            check_at_pointer(Kind::Strip, (380.0, 360.0), at, scale);
        }
    }
}

/// With the pointer in the open, the Card's notch tip is on the pointer itself at every scale.
#[test]
fn the_cards_notch_points_at_the_pointer() {
    for scale in [1.0, 1.5, 2.0] {
        let (pointer, (cx, _)) = pointer_on_left(700.0, 400.0, scale);
        let Anchor { lines, work, .. } = found(pointer);
        let size = ((300.0 * scale).round() as i32, (200.0 * scale).round() as i32);
        let got = place(&Request { lines: &lines, kind: Kind::Card, work, size, scale, rtl: false }).expect("placed");
        assert_eq!(got.rect.left + got.arrow((ARROW_INSET * scale).round() as i32).expect("a notch"), cx, "{scale}");
    }
}

/// A pointer on the taskbar of an upper monitor, just above the seam with a lower monitor whose work area starts right under it, stays on its own monitor (the one `platform::selection_geometry` found under the point): its box, which only touches the lower work area, is moved onto the upper work area's bottom edge, and the window opens above it there at that monitor's scale.
#[test]
fn a_pointer_on_the_taskbar_at_a_monitor_seam_stays_on_its_monitor() {
    let upper = r(0, 0, 1920, 1040);
    let pointer = Geometry { source: Source::Pointer, lines: vec![r(788, 1068, 812, 1088)], work: upper, scale: 1.0 };
    let got = anchor(Some(pointer), 7, Some((r(0, 1080, 1920, 2120), 2.0))).expect("a monitor");
    assert_eq!(got, Anchor { lines: vec![r(788, 1020, 812, 1040)], work: upper, scale: 1.0, source: "pointer", ms: 7 });
    let work = upper;
    for kind in [Kind::Card, Kind::Search, Kind::Strip] {
        let got =
            place(&Request { lines: &[r(788, 1020, 812, 1040)], kind, work, size: (360, 360), scale: 1.0, rtl: false }).expect("placed");
        assert!(got.side == Side::Above && inside(&got.rect, &upper), "{kind:?} {got:?}");
    }
}

/// With no place found the window has no anchor (it is centred) on the shortcut's monitor, logged as source "none"; a place on an empty work area counts as none; with no monitor at all nothing opens.
#[test]
fn without_a_place_the_window_is_centred_on_the_shortcuts_monitor() {
    let fallback = (r(0, 0, 800, 600), 1.25);
    let none = Anchor { lines: Vec::new(), work: fallback.0, scale: fallback.1, source: "none", ms: 150 };
    assert_eq!(anchor(None, 150, Some(fallback)), Some(none.clone()));
    let empty = Geometry { source: Source::Uia, lines: vec![r(1, 1, 20, 20)], work: r(0, 0, 0, 0), scale: 1.0 };
    assert_eq!(anchor(Some(empty), 150, Some(fallback)), Some(none));
    assert_eq!(anchor(None, 0, None), None);
    let got = centred(fallback.0, (360, 360), 1.25).expect("centred");
    assert_eq!((got.side, got.rect), (Side::Centre, r(220, 120, 580, 480)));
}

/// The strip opens below the pointer when its tallest view fits there, above when it fits only there, and otherwise on the roomier side with its height cut to the room (its edge keeps the gap, never pushed over the pointer); it never goes beside the pointer, and has no notch.
#[test]
fn the_strip_takes_the_room_above_or_below_and_never_a_side() {
    let strip = |top: i32, work: Rect| {
        let at = r(500, top, 524, top + 20);
        place(&Request { lines: &[at], kind: Kind::Strip, work, size: (380, 360), scale: 1.0, rtl: false }).expect("placed")
    };
    let below = strip(300, WORK);
    assert_eq!((below.side, below.rect, below.target), (Side::Below, r(500, 324, 880, 684), None));
    assert_eq!((strip(900, WORK).side, strip(900, WORK).rect.bottom), (Side::Above, 896));
    let short = r(0, 0, 1920, 600);
    let low = strip(330, short);
    assert_eq!((low.side, low.rect), (Side::Above, r(500, 8, 880, 326)));
    let high = strip(240, short);
    assert_eq!((high.side, high.rect), (Side::Below, r(500, 264, 880, 592)));
}

proptest! {
    /// Whatever one to three selected lines in the middle of the screen, the Card and the strip never cover any of them.
    #[test]
    fn the_card_and_the_strip_never_cover_a_selected_line(
        lines in prop::collection::vec((300i32..1500, 300i32..700, 1i32..400, 8i32..40), 1..4),
        scale in prop::sample::select(vec![1.0, 1.25, 1.5]),
    ) {
        let lines: Vec<Rect> = lines.into_iter().map(|(x, y, w, h)| r(x, y, x + w, y + h)).collect();
        for (kind, size) in [(Kind::Card, (300, 200)), (Kind::Strip, (380, 360))] {
            let got = place(&Request { lines: &lines, kind, work: WORK, size, scale, rtl: false }).expect("placed");
            prop_assert!(lines.iter().all(|l| !overlap(l, &got.rect)), "{kind:?} {got:?} {lines:?}");
        }
    }
}

/// A selection on a 150 percent monitor beside a 100 percent one is placed at its own monitor's scale: the Card's gap is 11 dip there and its notch is on the word's middle.
#[test]
fn a_selection_on_a_scaled_monitor_uses_that_monitors_scale() {
    let work = r(1920, 0, 1920 + 2880, 1620);
    let word = Geometry { source: Source::Uia, lines: vec![r(2400, 600, 2490, 630)], work, scale: 1.5 };
    let at = anchor(Some(word), 40, Some((WORK, 1.0))).expect("a monitor");
    let got =
        place(&Request { lines: &at.lines, kind: Kind::Card, work: at.work, size: (450, 300), scale: f64::from(at.scale), rtl: false })
            .expect("placed");
    assert_eq!((got.side, got.rect.top, got.rect.left + got.arrow(51).expect("notch")), (Side::Below, 647, 2445));
}

/// The log line names the window, the source, the line count, the anchor's bounds, the work area, the scale, the size, the result, the side and the time, and nothing else.
#[test]
fn the_log_line_has_every_field() {
    let at = Anchor { lines: vec![r(10, 20, 50, 40), r(0, 40, 30, 60)], work: WORK, scale: 1.5, source: "uia", ms: 42 };
    let placed = Placed { rect: r(0, 64, 380, 424), side: Side::Below, target: None, rtl: false };
    assert_eq!(
        line("strip", true, &at, (380, 360), &placed),
        "placement: strip place, source uia, lines 2, anchor (0,20)-(50,60), work (0,0)-(1920,1080), scale 1.5, size 380x360, rect (0,64)-(380,424), side Below, geometry 42 ms"
    );
    let none = Anchor { lines: Vec::new(), ..at };
    assert!(line("card", false, &none, (1, 1), &placed).starts_with("placement: card re-place, source uia, lines 0, anchor none,"));
}

/// The review's sequence: a 300 by 200 Card below the first of two lines, then grown to 500 high, which `resize` alone would put over the second line; the growth is cut at that line instead, the card staying where it was, its notch unmoved.
#[test]
fn a_growing_card_stops_at_the_next_selected_line() {
    let lines = [r(500, 300, 560, 320), r(500, 600, 700, 620)];
    let first = place(&ask(&lines)).expect("placed");
    assert_eq!((first.side, first.rect), (Side::Below, r(494, 331, 794, 531)));
    assert_eq!(resize(&first, (300, 500), WORK, 1.0).expect("resized").rect, r(494, 331, 794, 831));
    let grown = regrow(&first, &Request { size: (300, 500), ..ask(&lines) }).expect("regrown");
    assert_eq!((grown.side, grown.rect, grown.target), (Side::Below, r(494, 331, 794, 600), first.target));
    assert!(lines.iter().all(|l| !overlap(l, &grown.rect)));
    let back = regrow(&grown, &Request { size: (300, 150), ..ask(&lines) }).expect("shrunk");
    assert_eq!(back.rect, r(494, 331, 794, 481));
}

/// A line beside the card's edge next to the text cannot be cleared by cutting its far edge, so the card is placed afresh at the new size, off every line.
#[test]
fn a_card_that_a_cut_cannot_clear_is_placed_afresh() {
    let lines = [r(500, 300, 560, 320)];
    let first = place(&ask(&lines)).expect("placed");
    let wide = [lines[0], r(900, 330, 1000, 350)];
    let got = regrow(&first, &Request { size: (600, 200), ..ask(&wide) }).expect("placed afresh");
    assert!(wide.iter().all(|l| !overlap(l, &got.rect)));
}

/// Characters of a wrapped paragraph: a 100-character first line from x 500 to 1500, `middle` full rows from x 100, and a 30-character last row; 10 px per character, rows 20 px high and 24 px apart.
fn paragraph(middle: usize) -> Vec<Rect> {
    let row = |n: usize, from: i32, count: i32| {
        (0..count).map(move |i| r(from + 10 * i, 300 + 24 * n as i32, from + 10 * (i + 1), 320 + 24 * n as i32))
    };
    let mut chars: Vec<Rect> = row(0, 500, 100).collect();
    (1..=middle).for_each(|n| chars.extend(row(n, 100, 140)));
    chars.extend(row(middle + 1, 100, 30));
    chars
}

/// IAccessible2 measures a long first line whole, so the Card's notch is on its middle (x 1000), not on a sample of its first characters.
#[test]
fn a_long_first_line_is_measured_whole_and_the_notch_centred() {
    let chars = paragraph(3);
    let ends = boundary_lines(0, chars.len() as i32, 400, |o| ControlFlow::Continue(Some(chars[o as usize]))).expect("measured");
    assert_eq!(ends.lines[0], r(500, 300, 1500, 320));
    let got = place(&ask(&bridged(ends, &WORK))).expect("placed");
    assert_eq!(got.target, Some(1000));
}

/// The rows between the measured first and last lines are covered by the block, so neither the Card nor the strip lands on them, though they were never measured.
#[test]
fn skipped_middle_lines_are_covered_by_the_block() {
    let chars = paragraph(4);
    let ends = boundary_lines(0, chars.len() as i32, 400, |o| ControlFlow::Continue(Some(chars[o as usize]))).expect("measured");
    assert!(ends.gap);
    let lines = bridged(ends, &WORK);
    assert_eq!(lines.len(), 3);
    let middle_rows: Vec<Rect> = (1..=4).map(|n| r(100, 300 + 24 * n, 1500, 320 + 24 * n)).collect();
    assert!(middle_rows.iter().all(|m| inside(m, &lines[1])));
    for kind in [Kind::Card, Kind::Search, Kind::Strip] {
        let got = place(&Request { kind, ..ask(&lines) }).expect("placed");
        assert!(middle_rows.iter().all(|m| !overlap(m, &got.rect)), "{kind:?} at {:?}", got.rect);
    }
}

/// A middle row wider than both measured ends is still covered, because the block spans the whole window: the Search window does not land on it.
#[test]
fn a_middle_row_wider_than_the_ends_is_covered() {
    let work = r(0, 0, 1920, 1040);
    let ends = Ends { lines: vec![r(500, 20, 560, 40), r(500, 300, 560, 320)], gap: true };
    let lines = bridged(ends, &work);
    let middle = r(100, 44, 1000, 64);
    let got = place(&Request { lines: &lines, kind: Kind::Search, work, size: (360, 360), scale: 1.0, rtl: false }).expect("placed");
    assert!(!overlap(&middle, &got.rect), "Search at {:?}", got.rect);
}

proptest! {
    /// A Card placed off its lines and then resized any number of times to any size stays off them whenever its placement found a side that avoids them.
    #[test]
    fn a_resized_card_never_covers_a_selected_line(
        tops in proptest::collection::vec(0i32..1000, 1..4),
        lefts in proptest::collection::vec(0i32..1700, 3),
        sizes in proptest::collection::vec((50i32..900, 50i32..1100), 1..5),
    ) {
        let lines: Vec<Rect> = tops.iter().zip(&lefts).map(|(&t, &l)| r(l, t, l + 200, t + 20)).collect();
        let mut at = place(&ask(&lines)).expect("placed");
        prop_assume!(lines.iter().all(|l| !overlap(l, &at.rect)));
        for size in sizes {
            at = regrow(&at, &Request { size, ..ask(&lines) }).expect("regrown");
            prop_assert!(inside(&at.rect, &WORK));
            let fresh = place(&Request { size, ..ask(&lines) }).expect("placed");
            prop_assert!(lines.iter().all(|l| !overlap(l, &at.rect)) || lines.iter().any(|l| overlap(l, &fresh.rect)));
        }
    }
}
