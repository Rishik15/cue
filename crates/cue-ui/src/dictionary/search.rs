//! File: crates/cue-ui/src/dictionary/search.rs
//! Purpose: How the Search window draws, after `LookupField.tsx`, `LookupRows.tsx`, `DictPreview.tsx`, `LookupNote.tsx` and `LookupFooter.tsx`, from typed view data (`Search`), in the approved design's sizes (dip); a row's pointer and click come back as an `Intent`. The field is a recessed well inset 8 from the top and sides, its corners concentric with the window's. Under it everything keeps a 12 gutter: row fills and hairlines run x = 12..398, every text starts at x = 20 and the part of speech and the footer's last key end at x = 390, and the list's 4 wide thumb is centred in the right gutter. The "Recent" label and 36 high rows scroll 100 a wheel notch, with 28 fades of the card colour at an edge with more rows beyond it; the highlighted match's preview stands under the list; then the 40 high footer with its first action in ink.
//! Contents: Intent / OnIntent — what a row reports; Row / Preview / Results / Page / Search — the view data; WELL / GUTTER / PAD / TEXT — the insets; THUMB / THUMB_IN — the list's thumb; search — the surface content; field; body; list_fade; scrollbar — the results' scrollbar; reveal / revealed — a highlighted row kept whole and clear of the fades; RESULTS_NOTCH / results; rows; row; pos; preview; note; hairline; footer; cap; tests.

use std::rc::Rc;

use gpui_kit::base::input::{Input, InputState};
use gpui_kit::base::{h_flex, v_flex, Scrollbar, ScrollbarMode};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    canvas, div, point, px, AnyElement, App, Div, Entity, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement,
    ScrollHandle, StatefulInteractiveElement, Styled, Window,
};

use super::entry::{band, beyond, entry, level, wheel, Entry, FADE};
use super::surface::{MARGIN, RADIUS, SEARCH};
use crate::glyphs::{icon, magnifier, Icon};
use crate::kit::shadow;
use crate::motion::{animate, ROW};
use crate::theme::Palette;

/// What the pointer did to a listed row: moved over it, or clicked it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    Hover(usize),
    Pick(usize),
}

/// The view's handler of a row's intent, called on the GPUI thread.
pub type OnIntent = Rc<dyn Fn(Intent, &mut Window, &mut App)>;

/// One listed row: the word, its part of speech and how many of its leading characters the query matched (drawn bold).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub word: String,
    pub pos: String,
    pub bold: usize,
}

/// The highlighted match's preview: its word, part of speech and first meaning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preview<'a> {
    pub word: &'a str,
    pub pos: &'a str,
    pub gloss: &'a str,
}

/// The results stage: the no-pack note, the no-match note for a query, a blank while the first answer is out, the prompt to type, why a pack could not be read, or the rows (under the "Recent" label for recent words) with the highlighted one and a match's preview.
pub enum Results<'a> {
    NoPack,
    NoMatch(&'a str),
    Waiting,
    Prompt,
    Problem(&'a str),
    Rows { recent: bool, rows: Vec<Row>, sel: usize, preview: Option<Preview<'a>> },
}

/// What the window shows under the field: the results, or the entry page (the entry, why it could not be opened, or nothing while it is read).
pub enum Page<'a> {
    Results(Results<'a>),
    Entry(&'a Entry),
    Failed(&'a str),
    Opening,
}

/// The Search window's view data: the palette, the field's state, the page, and the scroll handles of the entry page (`scroll`) and the results (`list`).
pub struct Search<'a> {
    pub palette: &'a Palette,
    pub input: &'a Entity<InputState>,
    pub page: Page<'a>,
    pub scroll: &'a ScrollHandle,
    pub list: &'a ScrollHandle,
}

/// How far the search well is in from the window's top and sides and from the list under it (dip).
const WELL: f32 = 8.0;
/// How far a row's fill and the hairlines are in from the window's sides (dip).
const GUTTER: f32 = 12.0;
/// A row's inner padding on each side, and its corner radius (dip).
const PAD: f32 = 8.0;
/// Where every text starts, and how far in from the right the last one ends (dip).
const TEXT: f32 = GUTTER + PAD;
/// How wide the list's thumb is, and how far in from the right edge: centred in the gutter (dip).
const THUMB: f32 = 4.0;
const THUMB_IN: f32 = (GUTTER - THUMB) / 2.0;

/// The surface's content, `SEARCH` square or what the placed window has inside its margin when the screen had no room for that (`LookupSurface.tsx` `size`; the page then shrinks, not the footer): the field (not on the entry page), the page and the footer; a press inside it does not reach the margin under it. Input: the view data, the rows' intent handler, the window and the app. Return: the element.
pub fn search(s: Search, on: OnIntent, window: &mut Window, cx: &mut App) -> Div {
    let p = s.palette;
    let entry_page = !matches!(s.page, Page::Results(_));
    let room = window.viewport_size().map(|side| (side - px(2.0 * MARGIN)).min(px(SEARCH)));
    v_flex()
        .w(room.width)
        .h(room.height)
        .text_color(p.ink)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .when(!entry_page, |d| d.child(field(p, s.input)))
        .child(body(p, s.page, (s.scroll, s.list), on, window, cx))
        .child(footer(p, entry_page))
}

/// The field: a 36 high recessed well with the magnifier on the text column and the kit's Input in 16/24. GPUI's blur is the shadow's sigma, so the design's 2 is 1. Input: the palette and the field's state. Return: the element.
fn field(p: &Palette, input: &Entity<InputState>) -> Div {
    h_flex()
        .h(px(36.0))
        .flex_none()
        .m(px(WELL))
        .px(px(TEXT - WELL))
        .gap(px(12.0))
        .rounded(px(RADIUS - WELL))
        .bg(p.well)
        .shadow(vec![shadow(p.line, 0.0, 0.0, 1.0, true), shadow(p.well_shadow, 1.0, 1.0, 0.0, true)])
        .text_size(px(16.0))
        .line_height(px(24.0))
        .child(magnifier(p.muted))
        .child(div().debug_selector(|| "field-text".into()).flex_1().min_w_0().child(Input::new(input)))
}

/// The stage under the field: the entry page (its bottom sits on the footer, so its fade keeps square corners), or the results in a column that scrolls on `list` with its fades, the wheel overlay and its scrollbar, over the highlighted match's preview. Input: the palette, the page, the entry page's and the results' scroll handles, the intent handler, the window and the app. Return: the element.
fn body(
    p: &Palette,
    page: Page,
    (scroll, list): (&ScrollHandle, &ScrollHandle),
    on: OnIntent,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let stage = v_flex().flex_1().min_h_0();
    let results = match page {
        Page::Results(results) => results,
        Page::Entry(e) => return stage.child(entry(p, e, scroll, 0.0)).into_any_element(),
        Page::Failed(why) => return stage.child(note(p, Some("Could not open the entry"), why)).into_any_element(),
        Page::Opening => return stage.into_any_element(),
    };
    let under = match &results {
        Results::Rows { preview: Some(v), .. } => Some(preview(p, *v)),
        _ => None,
    };
    let items = self::results(p, results, on, window, cx);
    let column = div().id("results").size_full().flex().flex_col().overflow_y_scroll().track_scroll(list).children(items);
    let listed = div()
        .relative()
        .flex_1()
        .min_h_0()
        .child(column)
        .child(list_fade(p.card, list))
        .child(wheel(list, RESULTS_NOTCH))
        .child(scrollbar(p, list));
    stage.child(listed).children(under).into_any_element()
}

/// The 28 dip fades of the card colour over the results' edges with more rows beyond them (none when they fit), across the whole width and under the scrollbar; square, since the footer is below. Decided when painted, from this frame's layout. Input: the card colour and the results' scroll handle. Return: the overlay.
pub(crate) fn list_fade(card: Hsla, list: &ScrollHandle) -> impl IntoElement {
    let list = list.clone();
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let (above, below) = beyond(-f32::from(list.offset().y), f32::from(list.max_offset().y));
            for (at_top, shown) in [(true, above), (false, below)] {
                if shown {
                    window.paint_quad(band(bounds, bounds.size.width, at_top, card, (0.0, 0.0)));
                }
            }
        },
    )
    .absolute()
    .inset_0()
}

/// The results' scrollbar: a round thumb `THUMB` wide, `THUMB_IN` from the right edge and from each end, shown only while the results are taller than their area (the kit hides it when they fit, as `overflow-y: auto`). Input: the palette and the results' scroll handle. Return: the overlay.
fn scrollbar(p: &Palette, list: &ScrollHandle) -> Div {
    let thumb = p.thumb;
    div().absolute().inset_0().child(
        Scrollbar::vertical(list).id("results-scrollbar").mode(ScrollbarMode::Always).viewport_from_layout().styles(move |s| {
            s.track(|t| t.width(px(GUTTER))).thumb(move |t| t.bg(thumb).width(px(THUMB)).inset(px(THUMB_IN)).radius(px(THUMB / 2.0)))
        }),
    )
}

/// Scrolls the results the least that shows one of their items whole and clear of both fades (at least `FADE` from the area's top and bottom), from the last frame's layout; nothing before the first layout. Input: the results' scroll handle and the item's index among the column's children. Return: none.
pub fn reveal(list: &ScrollHandle, item: usize) {
    let (Some(row), area) = (list.bounds_for_item(item), list.bounds()) else { return };
    let top = f32::from(row.top() - area.top());
    let at = -f32::from(list.offset().y);
    let to = revealed(at, (top, top + f32::from(row.size.height)), f32::from(area.size.height), f32::from(list.max_offset().y));
    list.set_offset(point(list.offset().x, px(-to)));
}

/// The scroll that moves least from `at` and keeps a row whole at least `FADE` from the area's top and bottom (the top wins when it cannot fit), within 0..=`max`. Input: the scroll now, the row's top and bottom in the content, the area's height and the furthest scroll (all dip). Return: the scroll in dip.
fn revealed(at: f32, (top, bottom): (f32, f32), height: f32, max: f32) -> f32 {
    at.max(bottom + FADE - height).min(top - FADE).clamp(0.0, max.max(0.0))
}

/// Dip scrolled by one wheel notch on the results: Chromium's 100 a notch, as the webview's list scrolls.
const RESULTS_NOTCH: f32 = 100.0;

/// The results' items, laid out as children of the scrolling column so each row is one of its items (the app scrolls the highlighted one into view by its index): a note, nothing while the first answer is out, or the rows. Input: the palette, the results, the intent handler, the window and the app. Return: the elements.
fn results(p: &Palette, results: Results, on: OnIntent, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let text = match results {
        Results::Rows { recent, rows, sel, .. } => return self::rows(p, (recent, &rows, sel), on, window, cx),
        Results::Waiting => return Vec::new(),
        Results::NoPack => "No dictionary is installed yet. Download one in Cue's settings.",
        Results::Prompt => "Type a word to look it up.",
        Results::Problem(why) => why,
        Results::NoMatch(query) => {
            let title = format!("No entry for \u{201c}{query}\u{201d}");
            return vec![note(p, Some(&title), "Check the spelling, or try fewer letters.").into_any_element()];
        }
    };
    vec![note(p, None, text).into_any_element()]
}

/// The "Recent" label (for recent words: 12/16, 12 dip above and 4 below, so it reads with its rows), the rows (4 dip above the first when there is no label), their highlight moving over 80 ms, and an 8 dip spacer (a child, since GPUI measures the scroll extent from its children's border boxes and a last margin would add none). Input: the palette, whether the words are recent with the rows and the highlighted index, the intent handler, the window and the app. Return: the elements.
fn rows(p: &Palette, (recent, rows, sel): (bool, &[Row], usize), on: OnIntent, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let label = recent.then(|| {
        div()
            .flex_none()
            .px(px(TEXT))
            .pt(px(12.0))
            .pb(px(4.0))
            .text_size(px(12.0))
            .line_height(px(16.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.muted)
            .child("Recent")
            .into_any_element()
    });
    let rows = rows.iter().enumerate().map(|(i, r)| {
        let lit = animate(("row-lit", i), f32::from(u8::from(i == sel)), ROW, window, cx);
        row(p, i, r, (lit, i == 0 && !recent), on.clone()).into_any_element()
    });
    let tail = div().flex_none().h(px(8.0)).into_any_element();
    label.into_iter().chain(rows).chain([tail]).collect()
}

/// One row: 36 dip, `GUTTER` in from each side (4 above it when it opens the list), padded `PAD` inside: the word in 14/20 with the matched letters bold, its part of speech at the right in 12 dip muted italic on the same baseline; filled as far as it is highlighted; the pointer reports it as hovered and a click as picked. Input: the palette, its index, the row, how far it is highlighted (0 to 1) and whether it opens the list, and the intent handler. Return: the element.
fn row(p: &Palette, i: usize, r: &Row, (lit, first): (f32, bool), on: OnIntent) -> impl IntoElement {
    let split = r.word.char_indices().nth(r.bold).map_or(r.word.len(), |(at, _)| at);
    let (head, tail) = r.word.split_at(split);
    let hover = on.clone();
    h_flex()
        .id(("row", i))
        .h(px(36.0))
        .flex_none()
        .items_start()
        .justify_between()
        .gap(px(8.0))
        .mx(px(GUTTER))
        .when(first, |d| d.mt(px(4.0)))
        .px(px(PAD))
        .pt(px(8.0))
        .rounded(px(PAD))
        .text_size(px(14.0))
        .line_height(px(20.0))
        .bg(p.sel.opacity(lit))
        .on_mouse_move(move |_, window, cx| hover(Intent::Hover(i), window, cx))
        .on_click(move |_, window, cx| on(Intent::Pick(i), window, cx))
        .child(
            h_flex()
                .debug_selector(|| format!("word-{i}"))
                .min_w_0()
                .overflow_hidden()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(head.to_owned()))
                .child(div().truncate().child(tail.to_owned())),
        )
        .child(pos(p, &r.pos, (14.0, 20.0)).debug_selector(|| format!("pos-{i}")))
}

/// A part of speech in 12 dip muted italic on the baseline of the word beside it. Input: the palette, the part of speech, and the word's size and line height. Return: the element.
fn pos(p: &Palette, pos: &str, word: (f32, f32)) -> Div {
    div().flex_none().text_size(px(12.0)).line_height(px(level(12.0, word))).italic().text_color(p.muted).child(pos.to_owned())
}

/// The highlighted match under the list, 16 dip below a hairline of 1: the 20/28 headword with its part of speech on its baseline, and its first meaning in 14/20, cut after two lines. Input: the palette and the preview. Return: the element.
fn preview(p: &Palette, v: Preview) -> Div {
    let word = div().truncate().text_size(px(20.0)).line_height(px(28.0)).font_weight(FontWeight::SEMIBOLD).child(v.word.to_owned());
    v_flex()
        .relative()
        .flex_none()
        .px(px(TEXT))
        .pt(px(17.0))
        .pb(px(16.0))
        .child(hairline(p))
        .child(h_flex().h(px(28.0)).items_start().gap(px(8.0)).child(word).child(pos(p, v.pos, (20.0, 28.0))))
        .child(
            div()
                .mt(px(4.0))
                .text_size(px(14.0))
                .line_height(px(20.0))
                .text_color(p.gloss)
                .line_clamp(2)
                .text_ellipsis()
                .child(v.gloss.to_owned()),
        )
}

/// A quiet state in 14/20: an optional medium line in ink and a muted text under it. Input: the palette, the first line and the text. Return: the element.
fn note(p: &Palette, title: Option<&str>, text: &str) -> Div {
    let title = title.map(|t| div().mb(px(4.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t.to_owned()));
    v_flex()
        .flex_1()
        .px(px(TEXT))
        .pt(px(16.0))
        .text_size(px(14.0))
        .line_height(px(20.0))
        .text_color(p.muted)
        .children(title)
        .child(text.to_owned())
}

/// A hairline across the top of a relative element, from fill edge to fill edge. Input: the palette. Return: the overlay.
fn hairline(p: &Palette) -> Div {
    div().absolute().top_0().left(px(GUTTER)).right(px(GUTTER)).h(px(1.0)).bg(p.line)
}

/// The 40 dip footer under a hairline, its keys at the right ending on the rows' text edge, the first action in ink: Enter opens and Esc closes on the results, Esc goes back on an entry. Input: the palette and whether an entry is open. Return: the element.
fn footer(p: &Palette, entry: bool) -> Div {
    let keys: &[(Option<&str>, &str)] = if entry { &[(Some("Esc"), "Back")] } else { &[(None, "Open"), (Some("Esc"), "Close")] };
    h_flex()
        .relative()
        .h(px(40.0))
        .flex_none()
        .justify_end()
        .gap(px(12.0))
        .px(px(TEXT))
        .text_size(px(12.0))
        .text_color(p.muted)
        .child(hairline(p))
        .children(keys.iter().enumerate().map(|(i, (key, action))| {
            let label = div().when(i == 0, |d| d.text_color(p.ink).font_weight(FontWeight::MEDIUM)).child(*action);
            h_flex().gap(px(8.0)).child(cap(p, *key)).child(label)
        }))
}

/// One key cap: 20 dip high, at least 20 wide, 4 dip sides, radius 6, a 1 dip border, its text in 11/18. Input: the palette and the key, None for the Enter glyph. Return: the element.
fn cap(p: &Palette, key: Option<&str>) -> Div {
    let cap = h_flex()
        .h(px(20.0))
        .min_w(px(20.0))
        .justify_center()
        .px(px(4.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(p.cap_line)
        .text_size(px(11.0))
        .line_height(px(18.0));
    match key {
        Some(key) => cap.child(key.to_owned()),
        None => cap.child(icon(Icon::Enter, p.muted)),
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use gpui_kit::base::input::InputState;
    use gpui_kit::{
        px, size, AppContext, Background, Context, Entity, Hsla, IntoElement, Render, ScrollHandle, TestAppContext, VisualTestContext,
        Window, WindowOptions,
    };

    use super::super::surface::framed;
    use super::{revealed, search, Page, Results, Row, Search};
    use crate::theme::{palette, Palette};

    /// A window holding the Search window's content over twenty recent words, more than fit, the second one highlighted.
    struct Probe {
        p: Palette,
        input: Entity<InputState>,
        scroll: ScrollHandle,
        list: ScrollHandle,
    }

    impl Render for Probe {
        /// The production content in its production frame, fully shown.
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let rows = (0..20).map(|i| Row { word: format!("word {i}"), pos: "noun".into(), bold: 0 }).collect();
            let page = Page::Results(Results::Rows { recent: true, rows, sel: 1, preview: None });
            let view = Search { palette: &self.p, input: &self.input, page, scroll: &self.scroll, list: &self.list };
            let content = search(view, Rc::new(|_, _, _| {}), window, cx);
            framed(&self.p, None, content, (1.0, 0.0))
        }
    }

    /// Lays the content out in a window of `side` dip square. Inputs: the context and the side. Return: the window's context and the palette.
    fn laid_out(cx: &mut TestAppContext, side: f32) -> (VisualTestContext, Palette) {
        let p = palette("Light", "default", false);
        let opened = cx.update(|cx| {
            gpui_kit::base::init(cx);
            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                let input = cx.new(|cx| InputState::new(window, cx).placeholder("Look up a word"));
                cx.new(|_| Probe { p, input, scroll: ScrollHandle::new(), list: ScrollHandle::new() })
            })
        });
        let mut cx = VisualTestContext::from_window(opened.expect("a test window").0, cx);
        cx.simulate_resize(size(px(side), px(side)));
        for _ in 0..2 {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        }
        (cx, p)
    }

    /// The shapes painted in a colour (GPUI paints a rounded one as a square inside and rounded strips round it, all with the whole shape's bounds, so those are one here), in dip from the surface's own top left corner (the window's less its 16 margin). Inputs: the window's context and the colour. Return: each one's left, top, right, bottom and corner radius, in paint order.
    fn painted(cx: &mut VisualTestContext, colour: Hsla) -> Vec<[f32; 5]> {
        cx.update(|window, _| {
            let dip = |v: gpui_kit::ScaledPixels| v.as_f32() / window.scale_factor();
            let of = |q: &gpui_kit::Quad| {
                let (from, to) = (q.bounds.origin, q.bounds.bottom_right());
                [dip(from.x) - 16.0, dip(from.y) - 16.0, dip(to.x) - 16.0, dip(to.y) - 16.0, dip(q.corner_radii.top_left)]
            };
            let mut shapes: Vec<[f32; 5]> = Vec::new();
            for shape in window.painted_quads().iter().filter(|q| q.background == Background::from(colour)).map(of) {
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
        (f32::from(b.left()) - 16.0, f32::from(b.right()) - 16.0)
    }

    /// As painted on the 410 dip surface: the well is 8 in from the top and sides and its corners, 12, are concentric with the surface's 20; the highlight runs x = 12..398 with corners of 8; a word starts at x = 20 and its part of speech ends at 390; the 4 dip thumb is at x = 402..406.
    #[gpui_kit::test]
    fn the_painted_surface_stands_on_the_grid(cx: &mut TestAppContext) {
        let (mut cx, p) = laid_out(cx, 442.0);
        assert_eq!(painted(&mut cx, p.card)[0], [0.0, 0.0, 410.0, 410.0, 20.0]);
        assert_eq!(painted(&mut cx, p.well), [[8.0, 8.0, 402.0, 44.0, 12.0]]);
        let [left, top, right, bottom, radius] = painted(&mut cx, p.sel)[0];
        assert_eq!((left, right, bottom - top, radius), (12.0, 398.0, 36.0, 8.0));
        assert_eq!((across(&mut cx, "word-1").0, across(&mut cx, "pos-1").1), (20.0, 390.0));
        assert_eq!(across(&mut cx, "field-text"), (48.0, 390.0));
        let thumb = painted(&mut cx, p.thumb)[0];
        assert_eq!((thumb[0], thumb[2], thumb[4]), (402.0, 406.0, 2.0));
    }

    /// Where the screen leaves the surface 384 dip (1920 by 800 at 200%), it is 384 square with its footer, 40 high, inside it, and the columns keep their distance from its right edge.
    #[gpui_kit::test]
    fn a_small_screen_shrinks_the_surface_and_keeps_the_footer(cx: &mut TestAppContext) {
        let (mut cx, p) = laid_out(cx, 416.0);
        assert_eq!(painted(&mut cx, p.card)[0], [0.0, 0.0, 384.0, 384.0, 20.0]);
        assert_eq!(painted(&mut cx, p.line).last(), Some(&[12.0, 344.0, 372.0, 345.0, 0.0]));
        assert_eq!(across(&mut cx, "pos-1").1, 364.0);
    }

    /// In a 318 dip area that scrolls to 10 (eight 36 dip rows under the label, the user's Recent list): a row already clear stays put; a row under the bottom fade scrolls up exactly to clear it, the last one clamped to the end, where the fade is gone; a row above the top scrolls down to clear the top fade; the first row clamps at 0.
    #[test]
    fn reveal_scrolls_least_to_clear_the_fades() {
        let (height, max) = (318.0, 10.0);
        assert_eq!(revealed(0.0, (104.0, 140.0), height, max), 0.0);
        assert_eq!(revealed(0.0, (270.0, 306.0), height, 100.0), 16.0);
        assert_eq!(revealed(0.0, (284.0, 320.0), height, max), max);
        assert_eq!(revealed(60.0, (68.0, 104.0), height, 100.0), 40.0);
        assert_eq!(revealed(10.0, (4.0, 40.0), height, max), 0.0);
        assert_eq!(revealed(5.0, (0.0, 400.0), height, 500.0), 0.0);
        assert_eq!(revealed(0.0, (0.0, 36.0), 100.0, -1.0), 0.0);
    }
}
