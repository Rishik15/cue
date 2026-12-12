//! File: crates/cue-ui/src/dictionary/grid.rs
//! Purpose: Tests that the dictionary windows, as painted and laid out, stand on the one grid of `surface.rs` and carry the kit's one scrollbar: the Search window over recent words and over an entry, and the Card.
//! Contents: Show / Probe — the surface under test in its production frame; long — an entry taller than its room; laid_out — a window of it; painted / across — painted shapes and element edges in surface dip; thumb_on — the one thumb's edges; entry_stands_on_the_grid — the Entry grid check; the grid tests.

use std::rc::Rc;

use gpui_kit::base::input::InputState;
use gpui_kit::{
    px, size, AppContext, Background, Context, Entity, Hsla, IntoElement, Render, ScrollHandle, TestAppContext, VisualTestContext, Window,
    WindowOptions,
};

use super::surface::{framed, CARD_W, GUTTER, ICON_GAP, ICON_W, MARGIN, NUMBER_W, RADIUS, SEARCH_W, SIDE, WELL};
use super::{card, search, Block, Entry, Page, Preview, Results, Row, Search, Sense};
use crate::kit::{SCROLLBAR_INSET, SCROLLBAR_W};
use crate::theme::{palette, Palette};

/// Which surface the probe draws: the Search window over twenty recent words, over the eight the app keeps, the Search window's entry page, or a Card.
#[derive(Clone, Copy)]
enum Show {
    Recent,
    Eight,
    EntryPage,
    Card,
}

/// A window holding one dictionary surface whose content is taller than its room.
struct Probe {
    show: Show,
    p: Palette,
    input: Entity<InputState>,
    scroll: ScrollHandle,
    list: ScrollHandle,
    entry: Entry,
}

impl Render for Probe {
    /// The production content in its production frame: twenty recent words with the second highlighted and previewed, eight with the fifth highlighted, the long entry on the entry page, or the long entry in a Card.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = &self.p;
        let page = match self.show {
            Show::Card => return framed(p, None, card(p, &self.entry, &self.scroll, |_, _, _| {}), 0.0),
            Show::EntryPage => Page::Entry(&self.entry),
            Show::Recent | Show::Eight => {
                let twenty = matches!(self.show, Show::Recent);
                let rows =
                    (0..if twenty { 20 } else { 8 }).map(|i| Row { word: format!("word {i}"), pos: "noun".into(), bold: 0 }).collect();
                let preview = twenty.then_some(Preview { word: "word 1", pos: "noun", gloss: "A unit of language." });
                Page::Results(Results::Rows { recent: true, rows, sel: if twenty { 1 } else { 4 }, preview })
            }
        };
        let view = Search { palette: p, input: &self.input, page, scroll: &self.scroll, list: &self.list };
        framed(p, None, search(view, Rc::new(|_, _, _| {}), window, cx), 0.0)
    }
}

/// An entry of one word with twenty numbered meanings, taller than any surface.
fn long() -> Entry {
    let senses = (0..20).map(|i| Sense { gloss: format!("Meaning {i}"), example: None }).collect();
    Entry { language: "English".into(), blocks: vec![Block { word: "word".into(), pos: "noun".into(), senses }] }
}

/// Lays a surface out in a window of the given size (dip), twice so the scroll extents are known. Inputs: the context, what to show and the size. Return: the window's context and the palette.
fn laid_out(cx: &mut TestAppContext, show: Show, (width, height): (f32, f32)) -> (VisualTestContext, Palette) {
    let p = palette("Light", "default", false);
    let opened = cx.update(|cx| {
        gpui_kit::base::init(cx);
        gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder("Look up a word"));
            cx.new(|_| Probe { show, p, input, scroll: ScrollHandle::new(), list: ScrollHandle::new(), entry: long() })
        })
    });
    let mut cx = VisualTestContext::from_window(opened.expect("a test window").0, cx);
    cx.simulate_resize(size(px(width), px(height)));
    for _ in 0..2 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    (cx, p)
}

/// The shapes painted in a colour, filled or outlined (GPUI paints a rounded one as a square inside and rounded strips round it, all with the whole shape's bounds, so those are one here), in dip from the surface's own top left corner. Inputs: the window's context and the colour. Return: each one's left, top, right, bottom and corner radius, in paint order.
fn painted(cx: &mut VisualTestContext, colour: Hsla) -> Vec<[f32; 5]> {
    cx.update(|window, _| {
        let dip = |v: gpui_kit::ScaledPixels| v.as_f32() / window.scale_factor();
        let of = |q: &gpui_kit::Quad| {
            let (from, to) = (q.bounds.origin, q.bounds.bottom_right());
            [dip(from.x) - MARGIN, dip(from.y) - MARGIN, dip(to.x) - MARGIN, dip(to.y) - MARGIN, dip(q.corner_radii.top_left)]
        };
        let mut shapes: Vec<[f32; 5]> = Vec::new();
        for shape in window.painted_quads().iter().filter(|q| q.background == Background::from(colour) || q.border_color == colour).map(of)
        {
            match shapes.iter_mut().find(|seen| seen[..4] == shape[..4]) {
                Some(seen) => seen[4] = seen[4].max(shape[4]),
                None => shapes.push(shape),
            }
        }
        shapes
    })
}

/// The left and right edge of a named element, in dip from the surface's left. Inputs: the window's context and the name. Return: the two.
fn across(cx: &mut VisualTestContext, name: &'static str) -> (f32, f32) {
    let b = cx.debug_bounds(name).expect(name);
    (f32::from(b.left()) - MARGIN, f32::from(b.right()) - MARGIN)
}

/// The one thumb's left and right edge on a surface `width` wide: `SCROLLBAR_W` wide, `SCROLLBAR_INSET` in from the right (W - 6..W - 4). Input: the width. Return: the two.
fn thumb_on(width: f32) -> (f32, f32) {
    (width - SCROLLBAR_INSET - SCROLLBAR_W, width - SCROLLBAR_INSET)
}

/// As painted on the 360 by 410 Search surface: the well is `WELL` in with corners concentric with the surface's; the highlight runs `GUTTER..W - GUTTER` with corners of 8; the typed query, "Recent", the row word and the preview's headword and gloss all start on `SIDE` (20); the part of speech and the magnifier end on 340, the query before it; the thumb is the one scrollbar, W - 6..W - 4, clear of the highlight; the footer is 32 high, each action its label then 8 then its outlined key (20 high, radius 6, no fill), Open starting on `SIDE` and the Esc key ending on `W - SIDE`.
#[gpui_kit::test]
fn the_search_window_stands_on_the_grid(cx: &mut TestAppContext) {
    let (mut cx, p) = laid_out(cx, Show::Recent, (392.0, 442.0));
    let (w, trailing) = (SEARCH_W, SEARCH_W - SIDE);
    let query_end = trailing - ICON_W - ICON_GAP;
    assert_eq!((SIDE, trailing, query_end), (20.0, 340.0, 312.0));
    assert_eq!(painted(&mut cx, p.card)[0], [0.0, 0.0, w, 410.0, RADIUS]);
    assert_eq!(painted(&mut cx, p.well), [[WELL, WELL, w - WELL, WELL + 36.0, RADIUS - WELL]]);
    let [left, top, right, bottom, radius] = painted(&mut cx, p.sel)[0];
    assert_eq!((left, right, bottom - top, radius), (GUTTER, w - GUTTER, 36.0, 8.0));
    assert_eq!(across(&mut cx, "field-text"), (SIDE, query_end));
    for name in ["recent", "word-1", "preview-word", "preview-gloss"] {
        assert_eq!(across(&mut cx, name).0, SIDE, "{name}");
    }
    assert_eq!(across(&mut cx, "pos-1").1, trailing);
    let thumb = painted(&mut cx, p.thumb)[0];
    assert_eq!((thumb[0], thumb[2], thumb[4]), (thumb_on(w).0, thumb_on(w).1, SCROLLBAR_W / 2.0));
    assert_eq!((thumb[0], thumb[2]), (w - 6.0, w - 4.0));
    assert!(thumb[0] > w - GUTTER, "the thumb sits right of the highlight");
    let footer = cx.debug_bounds("footer").expect("footer");
    assert_eq!(f32::from(footer.size.height), 32.0);
    for name in ["key-enter", "key-Esc"] {
        let key = cx.debug_bounds(name).expect(name);
        assert_eq!(f32::from(key.size.height), 20.0, "{name}");
        assert_eq!(f32::from(key.top()) - f32::from(footer.top()), 6.0, "{name} centred");
    }
    assert_eq!(across(&mut cx, "action-Open").0, SIDE);
    assert_eq!(across(&mut cx, "action-Open").1 + 8.0, across(&mut cx, "key-enter").0);
    assert_eq!(across(&mut cx, "action-Close").1 + 8.0, across(&mut cx, "key-Esc").0);
    assert_eq!(across(&mut cx, "key-Esc").1, trailing);
    const KEY: f32 = 20.0;
    let keys: Vec<[f32; 5]> = painted(&mut cx, p.key);
    assert_eq!(keys.iter().map(|k| (k[3] - k[1], k[4])).collect::<Vec<_>>(), [(20.0, 6.0), (20.0, 6.0)]);
    assert!(keys.iter().all(|k| k[2] - k[0] >= 20.0), "a key is at least as wide as high");
    assert!(painted(&mut cx, p.sel).iter().all(|f| f[3] - f[1] != KEY), "the keys are outlined, not filled");
}

/// The eight recent words the app keeps fit the list unscrolled: no thumb and no fade over "Recent", which stays on `SIDE`.
#[gpui_kit::test]
fn eight_recent_words_fit_unscrolled(cx: &mut TestAppContext) {
    let (mut cx, p) = laid_out(cx, Show::Eight, (392.0, 442.0));
    assert!(painted(&mut cx, p.thumb).is_empty(), "the eight rows overflow");
    assert_eq!(across(&mut cx, "recent").0, SIDE);
}

/// Where the screen leaves the surface 384 dip high (1920 by 800 at 200%), it is 360 by 384 with its footer, 32 high under a full-width hairline, inside it, and the columns keep their distance from its right edge.
#[gpui_kit::test]
fn a_small_screen_shrinks_the_surface_and_keeps_the_footer(cx: &mut TestAppContext) {
    let (mut cx, p) = laid_out(cx, Show::Recent, (392.0, 416.0));
    assert_eq!(painted(&mut cx, p.card)[0], [0.0, 0.0, SEARCH_W, 384.0, RADIUS]);
    let footer = cx.debug_bounds("footer").expect("footer");
    assert_eq!((f32::from(footer.top()) - MARGIN, f32::from(footer.bottom()) - MARGIN), (352.0, 384.0));
    assert!(painted(&mut cx, p.line).iter().any(|l| l[..4] == [0.0, 352.0, SEARCH_W, 353.0]), "the hairline over the footer");
    assert_eq!(across(&mut cx, "pos-1").1, SEARCH_W - SIDE);
}

/// The entry on a surface `w` wide puts the headword on `SIDE` (20), the gloss after the number column (40) up to `W - SIDE`, and carries the one thumb, W - 6..W - 4. Inputs: the context, what to show, the surface width and the window size.
fn entry_stands_on_the_grid(cx: &mut TestAppContext, show: Show, w: f32, window: (f32, f32)) {
    let (mut cx, p) = laid_out(cx, show, window);
    assert_eq!(across(&mut cx, "entry-word").0, SIDE);
    assert_eq!(across(&mut cx, "gloss"), (SIDE + NUMBER_W, w - SIDE));
    let thumb = painted(&mut cx, p.thumb)[0];
    assert_eq!((thumb[0], thumb[2]), thumb_on(w));
}

/// The Search window's entry page stands on the Entry grid.
#[gpui_kit::test]
fn the_entry_page_stands_on_the_grid(cx: &mut TestAppContext) {
    entry_stands_on_the_grid(cx, Show::EntryPage, SEARCH_W, (392.0, 442.0));
}

/// The Card stands on the Entry grid.
#[gpui_kit::test]
fn the_card_stands_on_the_grid(cx: &mut TestAppContext) {
    entry_stands_on_the_grid(cx, Show::Card, CARD_W, (332.0, 402.0));
}
