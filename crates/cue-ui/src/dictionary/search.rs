//! File: crates/cue-ui/src/dictionary/search.rs
//! Purpose: How the Search window draws, after `LookupField.tsx`, `LookupRows.tsx`, `DictPreview.tsx`, `LookupNote.tsx` and `LookupFooter.tsx`, from typed view data (`Search`), in the approved design's sizes (dip); a row's pointer and click come back as an `Intent`. Every edge stands on the grid of `surface.rs` (W = 360): the field is a recessed well `WELL` in from the top and sides, its corners concentric with the window's; row fills and hairlines run `GUTTER..W - GUTTER` (12..348); the typed query starts on `SIDE` (20), the column every row word, "Recent", the preview and the notes share, and the magnifier ends on `W - SIDE` (324..340), the edge the part of speech and the footer's last item end on; the list carries the kit's one scrollbar. The "Recent" label and 36 high rows scroll 100 a wheel notch, with 28 fades of the card colour at an edge with more rows beyond it (the eight recent words fit without either); the highlighted match's preview stands under the list; then the `FOOTER_H` footer with its primary action in ink.
//! Contents: Intent / OnIntent — what a row reports; Row / Preview / Results / Page / Search — the view data; search — the surface content; field; body; reveal / revealed — a highlighted row kept whole and clear of the fades; RESULTS_NOTCH / results; rows; row; pos; preview; note; hairline; FOOTER_H / KEY_H / KEY_PAD / KEY_R — the footer's sizes; footer; action; cap; tests.

use std::rc::Rc;

use gpui_kit::base::input::{Input, InputState};
use gpui_kit::base::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    div, point, px, size, AnyElement, App, Div, Entity, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    ScrollHandle, StatefulInteractiveElement, Styled, Window,
};

use super::entry::{entry, fades, level, wheel, Entry, FADE};
use super::surface::{GUTTER, ICON_GAP, ICON_W, MARGIN, PAD, RADIUS, SEARCH_H, SEARCH_W, SIDE, WELL};
use crate::glyphs::{icon, Icon};
use crate::kit::{scrollbar, shadow};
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

/// The surface's content, `SEARCH_W` by `SEARCH_H` or what the placed window has inside its margin when the screen had no room for that (`LookupSurface.tsx` `size`; the page then shrinks, not the footer): the field (not on the entry page), the page and the footer; a press inside it does not reach the margin under it. Input: the view data, the rows' intent handler, the window and the app. Return: the element.
pub fn search(s: Search, on: OnIntent, window: &mut Window, cx: &mut App) -> Div {
    let p = s.palette;
    let entry_page = !matches!(s.page, Page::Results(_));
    let room = (window.viewport_size() - size(px(2.0 * MARGIN), px(2.0 * MARGIN))).min(&size(px(SEARCH_W), px(SEARCH_H)));
    v_flex()
        .w(room.width)
        .h(room.height)
        .text_color(p.ink)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .when(!entry_page, |d| d.child(field(p, s.input)))
        .child(body(p, s.page, (s.scroll, s.list), on, window, cx))
        .child(footer(p, entry_page))
}

/// The field: a 36 high recessed well with the kit's Input in 16/24 from `SIDE` (the well's `WELL` plus its padding) and the magnifier in its `ICON_W` box ending on `W - SIDE`, `ICON_GAP` after the query. GPUI's blur is the shadow's sigma, so the design's 2 is 1, and it paints the first shadow lowest (CSS the last). Input: the palette and the field's state. Return: the element.
fn field(p: &Palette, input: &Entity<InputState>) -> Div {
    h_flex()
        .h(px(36.0))
        .flex_none()
        .m(px(WELL))
        .px(px(SIDE - WELL))
        .gap(px(ICON_GAP))
        .rounded(px(RADIUS - WELL))
        .bg(p.well)
        .shadow(vec![shadow(p.well_shadow, 1.0, 1.0, 0.0, true), shadow(p.line, 0.0, 0.0, 1.0, true)])
        .text_size(px(16.0))
        .line_height(px(24.0))
        .child(div().debug_selector(|| "field-text".into()).flex_1().min_w_0().child(Input::new(input)))
        .child(div().flex_none().w(px(ICON_W)).child(icon(Icon::Magnifier, p.muted)))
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
        .child(fades(p.card, list, 0.0))
        .child(wheel(list, RESULTS_NOTCH))
        .child(scrollbar("results-scrollbar", list, p.thumb));
    stage.child(listed).children(under).into_any_element()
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

/// The "Recent" label (for recent words: 12/16 medium muted on `SIDE`, `WELL` above it, 16 under the well with the field's margin, and 4 below, so it reads with its rows and the eight recent words fit the list unscrolled), the rows (4 dip above the first when there is no label), their highlight moving over 80 ms, and an 8 dip spacer (a child, since GPUI measures the scroll extent from its children's border boxes and a last margin would add none). Input: the palette, whether the words are recent with the rows and the highlighted index, the intent handler, the window and the app. Return: the elements.
fn rows(p: &Palette, (recent, rows, sel): (bool, &[Row], usize), on: OnIntent, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let label = recent.then(|| {
        div()
            .flex_none()
            .debug_selector(|| "recent".into())
            .ml(px(SIDE))
            .pt(px(WELL))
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

/// One row: 36 dip, `GUTTER` in from each side (4 above it when it opens the list), padded `PAD` inside so the word in 14/20 stands on `SIDE` with the matched letters bold; its part of speech ends on `W - SIDE` in 12 dip muted italic on the same baseline; filled as far as it is highlighted; the pointer reports it as hovered and a click as picked. Input: the palette, its index, the row, how far it is highlighted (0 to 1) and whether it opens the list, and the intent handler. Return: the element.
fn row(p: &Palette, i: usize, r: &Row, (lit, first): (f32, bool), on: OnIntent) -> impl IntoElement {
    let split = r.word.char_indices().nth(r.bold).map_or(r.word.len(), |(at, _)| at);
    let (head, tail) = r.word.split_at(split);
    let hover = on.clone();
    h_flex()
        .id(("row", i))
        .h(px(36.0))
        .flex_none()
        .items_start()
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
                .mr(px(8.0))
                .flex_1()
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

/// The highlighted match under the list on `SIDE` to `W - SIDE`, 16 dip below a hairline of 1: the headword in the Entry's head style (16/24 semibold) with its part of speech on its baseline, and its first meaning in 14/20, cut after two lines. Input: the palette and the preview. Return: the element.
fn preview(p: &Palette, v: Preview) -> Div {
    let word = div()
        .debug_selector(|| "preview-word".into())
        .truncate()
        .text_size(px(16.0))
        .line_height(px(24.0))
        .font_weight(FontWeight::SEMIBOLD)
        .child(v.word.to_owned());
    v_flex()
        .relative()
        .flex_none()
        .px(px(SIDE))
        .pt(px(17.0))
        .pb(px(16.0))
        .child(hairline(p))
        .child(h_flex().h(px(24.0)).items_start().gap(px(8.0)).child(word).child(pos(p, v.pos, (16.0, 24.0))))
        .child(
            div()
                .debug_selector(|| "preview-gloss".into())
                .mt(px(4.0))
                .text_size(px(14.0))
                .line_height(px(20.0))
                .text_color(p.gloss)
                .line_clamp(2)
                .text_ellipsis()
                .child(v.gloss.to_owned()),
        )
}

/// A quiet state in 14/20 from `SIDE` to `W - SIDE`: an optional medium line in ink and a muted text under it. Input: the palette, the first line and the text. Return: the element.
fn note(p: &Palette, title: Option<&str>, text: &str) -> Div {
    let title = title.map(|t| div().mb(px(4.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t.to_owned()));
    v_flex()
        .flex_1()
        .px(px(SIDE))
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

/// The footer's height, a key's height and side padding, and a key's radius (the radius scale's key caps), in dip.
const FOOTER_H: f32 = 32.0;
const KEY_H: f32 = 20.0;
const KEY_PAD: f32 = 6.0;
const KEY_R: f32 = 6.0;

/// The `FOOTER_H` footer, a band one step off the card under a full-width hairline laid over it (so the keys centre on whole dip, 6 from its top and bottom), laid out like HeroUI Pro's command palette: the action on the left starting on `SIDE` (Enter opens on the results) and Esc on the right ending on `W - SIDE` (Close, or Back on an entry); all text 12, the primary action (Open, or Back on an entry) medium ink and Close regular muted; the band takes the window's bottom corners. Input: the palette and whether an entry is open. Return: the element.
fn footer(p: &Palette, entry: bool) -> Div {
    let open = (!entry).then(|| action(p, None, "Open", true));
    h_flex()
        .debug_selector(|| "footer".into())
        .h(px(FOOTER_H))
        .flex_none()
        .items_center()
        .justify_between()
        .px(px(SIDE))
        .relative()
        .bg(p.band)
        .rounded_bl(px(RADIUS))
        .rounded_br(px(RADIUS))
        .text_size(px(12.0))
        .line_height(px(16.0))
        .text_color(p.muted)
        .child(div().absolute().top_0().left_0().right_0().h(px(1.0)).bg(p.line))
        .child(div().children(open))
        .child(action(p, Some("Esc"), if entry { "Back" } else { "Close" }, entry))
}

/// One footer action: its key, then 8 dip on its label, medium ink when it is the primary one. Input: the palette, the key (None for Enter), the label and whether it is primary. Return: the element.
fn action(p: &Palette, key: Option<&str>, label: &str, primary: bool) -> Div {
    let label = div().when(primary, |d| d.font_weight(FontWeight::MEDIUM).text_color(p.ink)).child(label.to_owned());
    h_flex().gap(px(8.0)).child(cap(p, key)).child(label)
}

/// One key as HeroUI's `Kbd` draws it (packages/styles/components/kbd.css), scaled to the footer: `KEY_H` high, `KEY_PAD` sides, radius `KEY_R`, the theme's neutral fill and no border, its content in 12 medium muted, upright. The Enter key is HeroUI's `Kbd.Abbr` glyph (the shared 12 dip Enter icon, its arrow 8 dip across), drawn as a path because the bundled Inter subset has no "↵"; other keys are `Kbd.Content` text. Input: the palette and the key, None for the Enter glyph. Return: the element.
fn cap(p: &Palette, key: Option<&str>) -> Div {
    let cap = h_flex()
        .debug_selector(|| format!("key-{}", key.unwrap_or("enter")))
        .h(px(KEY_H))
        .justify_center()
        .px(px(KEY_PAD))
        .rounded(px(KEY_R))
        .bg(p.sel)
        .font_weight(FontWeight::MEDIUM)
        .line_height(px(KEY_H));
    match key {
        Some(key) => cap.child(key.to_owned()),
        None => cap.child(icon(Icon::Enter, p.muted)),
    }
}

#[cfg(test)]
mod tests {
    use super::revealed;

    /// In a 318 dip area that scrolls to 10 (a list 10 dip taller than its area): a row already clear stays put; a row under the bottom fade scrolls up exactly to clear it, the last one clamped to the end, where the fade is gone; a row above the top scrolls down to clear the top fade; the first row clamps at 0.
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
