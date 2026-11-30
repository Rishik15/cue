//! File: strip/tests.rs
//! Purpose: Protect where the strip's window goes, through the path `strip_place` takes (`State::place`: the page's measured card in dip, the window in physical pixels): at the pointer's box near every edge and corner of a monitor with a negative origin at every common scale, flipped left at the right edge, the card never moving while the views change, below the last line of a wrapped selection (above its first without room) and never over a line, centred without an anchor, a bad size refused; and the session state (the open event sent exactly once, another session's command finding nothing, cancel renewing the epoch, the first good placement showing, Paste delivering Rust's text of the run it names, a late run never replacing the accepted one, results left out for a long text, the app window to return to outliving the session, and handing the foreground back only from the strip in front to the same app window, process and thread).
//! Contents: tests of `State::place` (with `bounds`) and the rest of `state`.

use std::time::Instant;

use super::bounds::{Card, Frame, MARGIN};
use super::state::{hands_back, rows as open_rows, Session, State, EXACT_LIMIT};
use crate::palette::{Group, Item};
use crate::placement::Anchor;
use crate::platform::{Geometry, Rect, Source, Target};
use crate::window_guard::Focus;

/// A work area at (100, 50), 1000 by 800 physical pixels.
const WORK: Rect = Rect { left: 100, top: 50, right: 1100, bottom: 850 };

/// A rectangle from its four sides.
const fn r(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
    Rect { left, top, right, bottom }
}

/// The card sizes in dip one open asks for as the views go strip, list, result, list, strip: each new card after the larger of it and the one before (the window while the card eases).
const VIEWS: [(f64, f64); 9] = [
    (300.0, 36.0),
    (380.0, 360.0),
    (380.0, 360.0),
    (380.0, 360.0),
    (380.0, 200.0),
    (380.0, 360.0),
    (380.0, 360.0),
    (380.0, 360.0),
    (300.0, 36.0),
];

/// The card inside a placed window, as the page draws it: `MARGIN` from the window's left, and from its top below the text or its bottom above it. Input: the window, what the page learned and the card's size in physical pixels. Return: the card.
fn card_in(win: Rect, frame: &Frame, (w, h): (i32, i32), m: i32) -> Rect {
    let top = if frame.side == "above" { win.bottom - m - h } else { win.top + m };
    r(win.left + m, top, win.left + m + w, top + h)
}

/// One open on a 1920 by 1080 dip monitor left of and above the primary at `scale`, the pointer `(x, y)` dip from its corner (None: unknown), replaying `VIEWS` through `State::place`. Input: the pointer and the scale. Return: the work area, the pointer's box and each request's window, what the page learned and the card (cut to the room the page is told, as its CSS does) in physical pixels.
fn replay(at: Option<(f64, f64)>, scale: f32) -> (Rect, Option<Rect>, Vec<(Rect, Frame, Rect)>) {
    let px = |v: f64| (v * f64::from(scale)).round() as i32;
    let work = r(-px(1920.0), -px(100.0), 0, px(980.0));
    let found = at.map(|(x, y)| {
        let (cx, cy) = (px(x - 1920.0), px(y - 100.0));
        let lines = vec![r(cx - px(12.0), cy - px(10.0), cx + px(12.0), cy + px(10.0))];
        Geometry { source: Source::Pointer, lines, work, scale }
    });
    let anchor = crate::placement::anchor(found, 0, Some((work, scale))).expect("a monitor");
    let pointer = anchor.lines.first().copied();
    let placed = views(anchor, scale);
    (work, pointer, placed)
}

/// `VIEWS` replayed through `State::place` for one open on `anchor`. Input: the anchor and the scale. Return: each request's window, what the page learned and the card (cut to the room the page is told, as its CSS does) in physical pixels.
fn views(anchor: Anchor, scale: f32) -> Vec<(Rect, Frame, Rect)> {
    let px = |v: f64| (v * f64::from(scale)).round() as i32;
    let mut s = State::CLOSED;
    s.store(Session { anchor, ..session(1, &[], "a") });
    VIEWS
        .iter()
        .map(|&(w, h)| {
            let (win, frame, _, _) = s.place(1, Card { w, h }).expect("placed");
            let card = card_in(win, &frame, (px(w), px(h.min(frame.tall))), px(MARGIN));
            (win, frame, card)
        })
        .collect()
}

/// At the pointer in the middle, near and at each edge and in each corner of a monitor with a negative origin, at every common scale, through the whole view sequence: the window keeps its corner and the card its edge next to the pointer (it never moves), the card stays inside the work area's 8 dip margin and off the pointer's box, it is below the pointer unless the pointer is at the bottom edge (then above), and its left edge is the pointer box's start, or, with no room on the right, the planned 380 dip card ends at the box (flipped, as the Search window).
#[test]
fn the_strip_opens_at_the_pointer_near_every_edge_and_corner() {
    for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0] {
        let px = |v: f64| (v * f64::from(scale)).round() as i32;
        for (x, y) in [5.0, 960.0, 1800.0, 1915.0].into_iter().flat_map(|x| [5.0, 540.0, 1075.0].map(|y| (x, y))) {
            let (work, pointer, placed) = replay(Some((x, y)), scale);
            let at = pointer.expect("the box");
            let area = r(work.left + px(8.0), work.top + px(8.0), work.right - px(8.0), work.bottom - px(8.0));
            let (first, frame, card) = placed[0];
            let case = format!("{x},{y} at {scale}");
            assert_eq!(frame.side, if y > 1000.0 { "above" } else { "below" }, "{case}");
            let start = if x > 1500.0 { at.right.min(area.right) - px(380.0) } else { at.left.max(area.left) };
            assert_eq!(card.left, start, "{case}");
            for (win, f, c) in &placed {
                assert_eq!((win.left, win.top, f.side), (first.left, first.top, frame.side), "{case}");
                assert_eq!(
                    if f.side == "above" { c.bottom } else { c.top },
                    if f.side == "above" { card.bottom } else { card.top },
                    "{case}"
                );
                let inside = c.left >= area.left && c.top >= area.top && c.right <= area.right && c.bottom <= area.bottom;
                let over = c.left < at.right && at.left < c.right && c.top < at.bottom && at.top < c.bottom;
                assert!(inside && !over, "{case} {c:?} {at:?}");
            }
        }
    }
}

/// A wrapped selection of two lines puts the strip below its last line from that line's start, and above its first line when the last is near the bottom; through every view the card never covers a selected line and never moves.
#[test]
fn a_wrapped_selection_puts_the_strip_below_its_last_line_and_never_over_it() {
    for scale in [1.0_f32, 1.5, 2.0] {
        let px = |v: f64| (v * f64::from(scale)).round() as i32;
        let work = r(0, 0, px(1920.0), px(1040.0));
        for (top, side) in [(300.0, "below"), (900.0, "above")] {
            let lines = vec![r(px(600.0), px(top), px(1400.0), px(top + 24.0)), r(px(200.0), px(top + 24.0), px(700.0), px(top + 48.0))];
            let anchor = Anchor { lines: lines.clone(), work, scale, source: "uia", ms: 0 };
            let placed = views(anchor, scale);
            let (_, frame, card) = placed[0];
            let case = format!("{top} at {scale}");
            assert_eq!(frame.side, side, "{case}");
            assert_eq!(card.left, if side == "below" { px(200.0) } else { px(600.0) }, "{case}");
            for (_, _, c) in &placed {
                assert_eq!(
                    (c.left, if side == "below" { c.top } else { c.bottom }),
                    (card.left, if side == "below" { card.top } else { card.bottom }),
                    "{case}"
                );
                assert!(
                    lines.iter().all(|l| !(c.left < l.right && l.left < c.right && c.top < l.bottom && l.top < c.bottom)),
                    "{case} {c:?}"
                );
            }
        }
    }
}

/// Without an anchor the strip, as first measured, is in the middle of the work area at every scale, and later views grow down from it without moving it.
#[test]
fn without_an_anchor_the_strip_is_centred() {
    for scale in [1.0_f32, 1.5, 2.0] {
        let (work, _, placed) = replay(None, scale);
        let (_, frame, card) = placed[0];
        let middle = |a: i32, b: i32| (i64::from(a) + i64::from(b)) / 2;
        assert!((middle(card.left, card.right) - middle(work.left, work.right)).abs() <= 1, "{scale} {card:?}");
        assert!((middle(card.top, card.bottom) - middle(work.top, work.bottom)).abs() <= 1, "{scale} {card:?}");
        assert_eq!(frame.side, "below");
        assert!(placed.iter().all(|(_, _, c)| (c.left, c.top) == (card.left, card.top)), "{scale}");
    }
}

/// A card wider than planned moves the card left just enough to stay on the work area, and never back to the right.
#[test]
fn a_wider_card_moves_left_only_as_far_as_it_must() {
    let work = r(0, 0, 1920, 1080);
    let mut s = State::CLOSED;
    let anchor = Anchor { lines: vec![r(1400, 300, 1424, 320)], work, scale: 1.0, source: "pointer", ms: 0 };
    s.store(Session { anchor, ..session(2, &[], "a") });
    let left = |s: &mut State, w: f64| s.place(2, Card { w, h: 36.0 }).expect("placed").0.left + 16;
    assert_eq!(left(&mut s, 300.0), 1400);
    assert_eq!(left(&mut s, 600.0), 1912 - 600);
    assert_eq!(left(&mut s, 300.0), 1912 - 600);
}

/// A session numbered `id` over rows with these (id, exact result) pairs.
fn session(id: u64, rows: &[(&str, Option<&str>)], text: &str) -> Session {
    let items = rows
        .iter()
        .map(|(row, result)| Item {
            id: row.to_string(),
            name: row.to_string(),
            hint: String::new(),
            group: Group::Clean,
            model: result.is_none(),
            diff: false,
            result: result.map(str::to_string),
        })
        .collect();
    Session {
        id,
        epoch: id,
        items,
        chips: Vec::new(),
        text: text.to_string(),
        raw: text.to_string(),
        program: String::new(),
        target: Target::default(),
        anchor: Anchor { lines: Vec::new(), work: WORK, scale: 1.0, source: "none", ms: 0 },
        frame: None,
        results: Vec::new(),
        pressed: Instant::now(),
        shown: false,
    }
}

/// The open event is claimed exactly once whichever side comes first, again after a failed send, and again for a new session.
#[test]
fn the_open_event_goes_out_exactly_once() {
    let mut page_first = State::CLOSED;
    assert!(!page_first.page_ready());
    assert!(page_first.store(session(1, &[], "a")));
    assert!(!page_first.page_ready());
    let mut text_first = State::CLOSED;
    assert!(!text_first.store(session(1, &[], "a")));
    assert!(text_first.page_ready());
    assert!(!text_first.page_ready());
    text_first.unsent();
    assert!(text_first.page_ready());
    assert!(text_first.store(session(2, &[], "a")));
}

/// The app window a session came from stays the one to return to after the session is taken (a close takes it before the page's fade ends) and after a watchdog retires it, until a new session names its own.
#[test]
fn the_window_to_return_to_outlives_the_session() {
    let mut s = State::CLOSED;
    assert_eq!(s.back, Target::default());
    s.store(Session { target: app(0x2a), ..session(1, &[], "a") });
    s.session.take();
    assert!(s.retire(0));
    assert_eq!(s.back, app(0x2a));
    s.store(Session { target: Target { runtime_id: Some(vec![1]), key: "k".into(), ..app(0x3b) }, ..session(2, &[], "a") });
    assert_eq!(s.back, app(0x3b), "only the window, process and thread are kept");
}

/// An app window `window` of process 7, thread 9.
fn app(window: isize) -> Target {
    Target { window, pid: 7, thread: 9, ..Target::default() }
}

/// The foreground is handed back only by the strip window being destroyed, while that very window is in front: an older strip's close never raises its app over a newer strip in front, and a strip with no handle hands nothing.
#[test]
fn only_the_strip_in_front_hands_back() {
    let back = app(0x2a);
    assert!(hands_back(0x10, 0x10, &back, &app(0x2a)));
    assert!(!hands_back(0x10, 0x20, &back, &app(0x2a)), "a newer strip is in front");
    assert!(!hands_back(0, 0, &back, &app(0x2a)), "no handle for the strip");
}

/// The app window is raised only while the handle still names that window of that process and thread: a closed window or a handle reused by another process or thread is left alone, and a session with no window or owner hands nothing.
#[test]
fn a_gone_or_reused_app_window_is_not_raised() {
    let back = app(0x2a);
    assert!(!hands_back(0x10, 0x10, &back, &Target::window_only(0x2a)), "the window is gone");
    assert!(!hands_back(0x10, 0x10, &back, &Target { pid: 8, ..app(0x2a) }), "reused by another process");
    assert!(!hands_back(0x10, 0x10, &back, &Target { thread: 3, ..app(0x2a) }), "reused by another thread");
    assert!(!hands_back(0x10, 0x10, &Target::default(), &Target::default()), "no app window");
    assert!(!hands_back(0x10, 0x10, &Target::window_only(0x2a), &Target::window_only(0x2a)), "owner unknown");
}

/// A command of another session finds nothing: no run, no place, no cancel, no result.
#[test]
fn another_sessions_command_finds_nothing() {
    let mut s = State::CLOSED;
    s.store(session(7, &[("action:a", Some("A"))], "a"));
    assert!(s.session(8).is_none());
    assert!(!s.renew(8, 99));
    assert!(s.place(8, Card { w: 40.0, h: 40.0 }).is_none());
    assert_eq!(s.session(7).map(|x| x.epoch), Some(7));
    assert_eq!(s.session(7).and_then(|x| x.result_of("action:a", 0)), Some("A".into()));
    assert!(s.session(7).is_some_and(|x| !x.has_row("action:other")));
}

/// Cancel moves the session's later model runs to the new palette session.
#[test]
fn cancel_renews_the_epoch() {
    let mut s = State::CLOSED;
    s.store(session(3, &[], "a"));
    assert!(s.renew(3, 40));
    assert_eq!(s.session(3).map(|x| x.epoch), Some(40));
}

/// Only the first good placement shows the window; a card size that is not a finite length of at least 1 dip is refused and does not use it up.
#[test]
fn only_the_first_good_placement_shows() {
    let mut s = State::CLOSED;
    s.store(session(5, &[], "a"));
    for bad in [f64::NAN, f64::INFINITY, 0.0, -4.0] {
        assert!(s.place(5, Card { w: bad, h: 40.0 }).is_none(), "{bad}");
        assert!(s.place(5, Card { w: 40.0, h: bad }).is_none(), "{bad}");
    }
    assert!(s.place(5, Card { w: 40.0, h: 40.0 }).is_some_and(|(_, _, first, _)| first));
    assert!(s.place(5, Card { w: 40.0, h: 40.0 }).is_some_and(|(_, _, first, _)| !first));
}

/// A model result is kept per row and run, Paste finds only the run it names, and an exact result wins over it.
#[test]
fn paste_delivers_what_rust_holds() {
    let mut x = session(1, &[("action:exact", Some("E")), ("action:model", None)], "a");
    assert_eq!(x.result_of("action:model", 1), None);
    assert!(x.publish("action:model".into(), 1, 1, true, "one".into()));
    assert!(x.publish("action:model".into(), 1, 2, true, "two".into()));
    assert_eq!(x.result_of("action:model", 2), Some("two".into()));
    assert_eq!(x.result_of("action:model", 1), None);
    assert!(x.publish("action:exact".into(), 1, 3, true, "other".into()));
    assert_eq!(x.result_of("action:exact", 3), Some("E".into()));
}

/// Run A finishes after a cancel and run B: its late publication is refused, so the row keeps B and Paste naming A finds nothing.
#[test]
fn a_late_run_never_replaces_the_accepted_one() {
    let mut s = State::CLOSED;
    s.store(session(4, &[("action:model", None)], "a"));
    assert!(s.renew(4, 9));
    let x = s.session(4).expect("open");
    assert!(x.publish("action:model".into(), 9, 2, true, "B".into()));
    assert!(!x.publish("action:model".into(), 4, 1, true, "A".into()), "a cancelled epoch is refused");
    assert!(!x.publish("action:model".into(), 9, 1, false, "A".into()), "an older request of the same epoch is refused");
    assert_eq!(x.result_of("action:model", 2), Some("B".into()));
    assert_eq!(x.result_of("action:model", 1), None);
}

/// Exact results travel with the open event only for a text under the limit.
#[test]
fn a_long_text_sends_no_results() {
    let items = session(1, &[("action:a", Some("A"))], "").items;
    let short = serde_json::to_value(open_rows(&items, "short")).unwrap();
    assert_eq!(short[0]["result"], "A");
    assert_eq!(short[0]["diff"], false);
    let long = serde_json::to_value(open_rows(&items, &"x".repeat(EXACT_LIMIT + 1))).unwrap();
    assert!(long[0]["result"].is_null());
    assert_eq!(serde_json::to_value(open_rows(&items, &"x".repeat(EXACT_LIMIT))).unwrap()[0]["result"], "A");
}

/// A window's watchdog names its window: once a newer window is built (a new number, or the closed state's 0) an expiry for the old number owns nothing, so it cannot dismiss the replacement.
#[test]
fn an_old_windows_expiry_owns_nothing() {
    let mut s = State::CLOSED;
    s.window = 1;
    assert!(s.owns(1));
    s.window = 2;
    assert!(s.owns(2));
    assert!(!s.owns(1));
    s = State::CLOSED;
    assert!(!s.owns(2));
}

/// An expiry that validated window 1 retires its session; once window 2 is built, a late retire for 1 keeps window 2's session and tells the caller not to close anything.
#[test]
fn a_late_retire_keeps_the_replacements_session() {
    let mut s = State::CLOSED;
    s.window = 1;
    s.session = Some(session(1, &[], ""));
    assert!(s.retire(1));
    assert!(s.session.is_none());
    s.window = 2;
    s.session = Some(session(2, &[], ""));
    assert!(!s.retire(1));
    assert!(s.session.is_some());
}

/// Paste takes the session and retires its window's number once: an empty result changes nothing, and after the Paste a second Paste, a run, a placement, a cancel and the old window's watchdog all find nothing.
#[test]
fn paste_retires_the_session_once() {
    let mut s = State::CLOSED;
    s.window = 3;
    s.store(Session { target: app(0x2a), ..session(1, &[("action:a", Some("A")), ("action:blank", Some("  "))], "a") });
    assert_eq!(s.paste(1, "action:blank", 0).err(), Some("There is no result to paste."));
    assert!(s.session(1).is_some(), "an empty result keeps the strip");
    let (taken, text, owner) = s.paste(1, "action:a", 0).expect("pasted");
    assert_eq!((taken.id, text.as_str(), owner), (1, "A", 3));
    assert_eq!(taken.target, app(0x2a), "the press-time target travels with the Paste");
    assert!(s.paste(1, "action:a", 0).is_err(), "a second Paste finds nothing");
    assert!(s.session(1).is_none());
    assert!(s.place(1, Card { w: 40.0, h: 40.0 }).is_none());
    assert!(!s.renew(1, 9));
    assert!(!s.owns(3) && !s.retire(3), "the old window's watchdog owns nothing");
    assert!(!s.live(), "a close from the pasted strip's page is ignored");
}

/// The pasted strip loses the keyboard when its app takes the foreground back: that blur names the retired number, so it closes nothing.
#[test]
fn a_late_blur_of_the_pasted_strip_closes_nothing() {
    let focus = Focus::new();
    let mut s = State::CLOSED;
    s.window = 3;
    s.store(session(1, &[("action:a", Some("A"))], "a"));
    focus.gained(s.window);
    assert!(s.paste(1, "action:a", 0).is_ok());
    assert!(!focus.lost(s.window, false));
}

/// A strip built while the pasted one is still delivering keeps its own session and window: the old session's commands and the old window's watchdog change nothing.
#[test]
fn a_strip_opened_during_delivery_keeps_its_own_state() {
    let mut s = State::CLOSED;
    s.window = 3;
    s.store(session(1, &[("action:a", Some("A"))], "a"));
    assert!(s.paste(1, "action:a", 0).is_ok());
    s.window = 4;
    s.store(session(2, &[("action:a", Some("B"))], "b"));
    assert!(s.paste(1, "action:a", 0).is_err());
    assert!(!s.retire(3));
    assert!(s.live() && s.owns(4));
    assert_eq!(s.session(2).and_then(|x| x.result_of("action:a", 0)), Some("B".into()));
}
