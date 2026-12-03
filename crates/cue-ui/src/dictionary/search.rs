//! File: crates/cue-ui/src/dictionary/search.rs
//! Purpose: How the Search window draws, after `LookupField.tsx`, `LookupRows.tsx`, `DictPreview.tsx`, `LookupNote.tsx` and `LookupFooter.tsx`, from typed view data (`Search`); a row's pointer and click come back as an `Intent`. Spacing on the 4 dip grid (DESIGN.md): the 44 dip field row (16 dip magnifier, 15 dip text, 12 gap) over a hairline inset 8 dip from each side, so its ends stay clear of the 16 dip corners; the "Recent" label and 32 dip rows scrolling under it at 100 dip a wheel notch with the page's 4 dip scrollbar only while they overflow (radius 8, the surface's 16 less the 8 dip inset, filling x = 8..344 so it ends 8 dip before the thumb at x = 352..356, its text padded 8 dip inside so the word starts at x = 16 and the part of speech ends at x = 336; the typed letters bold, the part of speech muted italic, the highlighted row filled); a 28 dip fade of the card colour at the list's bottom while more rows are below; the preview of the highlighted match (22/28 headword, fading out at the bottom); the quiet notes; the entry page in the Card's layout; the 32 dip footer over a hairline inset 8 dip from each side, its keys ending at x = 336. One text column for the window: the field, "Recent", the preview and the rows' words start at x = 16; the part of speech and the footer's last key end at x = 336.
//! Contents: Intent / OnIntent — what a row reports; Row / Preview / Results / Page / Search — the view data; PAD / RIGHT — the row geometry's insets; search — the surface content; field; body; list_fade; scrollbar — the results' scrollbar; EDGE / reveal / revealed — a highlighted row kept whole and clear of the fade; RESULTS_NOTCH / results; rows; row; preview; note; footer; cap; tests.

use std::rc::Rc;

use gpui_kit::base::input::{Input, InputState};
use gpui_kit::base::{h_flex, v_flex, Scrollbar, ScrollbarMode};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    canvas, div, linear_color_stop, linear_gradient, point, px, relative, AnyElement, App, Div, Entity, FontWeight, Hsla,
    InteractiveElement, IntoElement, MouseButton, ParentElement, ScrollHandle, StatefulInteractiveElement, Styled, Window,
};

use super::entry::{band, beyond, entry, wheel, Entry, FADE};
use super::surface::{RADIUS, SEARCH};
use crate::glyphs;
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

/// 8 dip: the highlight's left inset, the row's inner padding on each side, and the footer hairline's inset.
const PAD: f32 = 8.0;

/// How far in from the surface's right side the highlight ends (dip): 8 dip before the 4 dip thumb, which sits 4 dip in; the footer's content ends this far inside its hairline, on the rows' text edge.
const RIGHT: f32 = 16.0;

/// The surface's content: 360 by 360 dip, the field (not on the entry page), the page and the footer; a press inside it does not reach the margin under it. Input: the view data and the rows' intent handler. Return: the element.
pub fn search(s: Search, on: OnIntent) -> Div {
    let p = s.palette;
    let entry_page = !matches!(s.page, Page::Results(_));
    v_flex()
        .w(px(SEARCH))
        .h(px(SEARCH))
        .text_color(p.ink)
        .font_weight(FontWeight(p.w_strong.min(470.0)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .when(!entry_page, |d| d.child(field(p, s.input)))
        .child(body(p, s.page, (s.scroll, s.list), on))
        .child(footer(p, entry_page))
}

/// The field row: the magnifier and the kit's Input, 44 dip high, its hairline inset 8 dip from each side (the content stays 16 in). Input: the palette and the field's state. Return: the element.
fn field(p: &Palette, input: &Entity<InputState>) -> Div {
    h_flex()
        .h(px(44.0))
        .flex_none()
        .gap(px(12.0))
        .mx(px(8.0))
        .px(px(8.0))
        .border_b_1()
        .border_color(p.line)
        .text_size(px(15.0))
        .child(glyphs::magnifier(p.muted))
        .child(div().flex_1().min_w_0().child(Input::new(input)))
}

/// The stage under the field: the entry page (its bottom sits on the footer, so its fade keeps square corners), or the results in a column that scrolls on `list` with its bottom fade, the wheel overlay and its scrollbar. Input: the palette, the page, the entry page's and the results' scroll handles and the intent handler. Return: the element.
fn body(p: &Palette, page: Page, (scroll, list): (&ScrollHandle, &ScrollHandle), on: OnIntent) -> AnyElement {
    let results = match page {
        Page::Results(results) => results,
        Page::Entry(e) => return v_flex().flex_1().min_h_0().child(entry(p, e, scroll, 0.0)).into_any_element(),
        Page::Failed(why) => return v_flex().flex_1().min_h_0().child(note(p, Some("Could not open the entry"), why)).into_any_element(),
        Page::Opening => return div().flex_1().min_h_0().into_any_element(),
    };
    let column =
        div().id("results").size_full().flex().flex_col().overflow_y_scroll().track_scroll(list).children(self::results(p, results, on));
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .child(column)
        .child(list_fade(p.card, list, false))
        .child(wheel(list, RESULTS_NOTCH))
        .child(scrollbar(p, list))
        .into_any_element()
}

/// The 28 dip fades of the card colour over the results' edges with more rows beyond them (none when they fit; the top one only when `top`, and the bottom one is cut at the end), across the whole width and under the scrollbar; square, since the footer is below. Decided when painted, from this frame's layout. Input: the card colour, the results' scroll handle and whether the top edge fades too. Return: the overlay.
pub(crate) fn list_fade(card: Hsla, list: &ScrollHandle, top: bool) -> impl IntoElement {
    let list = list.clone();
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let (above, below) = beyond(-f32::from(list.offset().y), f32::from(list.max_offset().y));
            for (at_top, shown) in [(true, top && above), (false, below)] {
                if shown {
                    window.paint_quad(band(bounds, bounds.size.width, at_top, card, (0.0, 0.0)));
                }
            }
        },
    )
    .absolute()
    .inset_0()
}

/// The results' scrollbar as the webview's page scrollbar draws it (`::-webkit-scrollbar` in `styles.css`, on the 4 dip grid): a 4 dip round thumb of `--selected`, 4 dip in from the right edge and from each end, shown only while the results are taller than their area (the kit hides it when they fit, as `overflow-y: auto`). Input: the palette and the results' scroll handle. Return: the overlay.
fn scrollbar(p: &Palette, list: &ScrollHandle) -> Div {
    let thumb = p.selected;
    div().absolute().inset_0().child(
        Scrollbar::vertical(list)
            .id("results-scrollbar")
            .mode(ScrollbarMode::Always)
            .viewport_from_layout()
            .styles(move |s| s.track(|t| t.width(px(12.0))).thumb(move |t| t.bg(thumb).width(px(4.0)).inset(px(4.0)).radius(px(2.0)))),
    )
}

/// How far below the results' top edge a revealed row keeps its fill, in dip.
const EDGE: f32 = 4.0;

/// Scrolls the results the least that shows one of their items whole and clear of the bottom fade (its top at least `EDGE` below the area's top, its bottom at least `FADE` above its bottom), from the last frame's layout; nothing before the first layout. Input: the results' scroll handle and the item's index among the column's children. Return: none.
pub fn reveal(list: &ScrollHandle, item: usize) {
    let (Some(row), area) = (list.bounds_for_item(item), list.bounds()) else { return };
    let top = f32::from(row.top() - area.top());
    let at = -f32::from(list.offset().y);
    let to = revealed(at, (top, top + f32::from(row.size.height)), f32::from(area.size.height), f32::from(list.max_offset().y));
    list.set_offset(point(list.offset().x, px(-to)));
}

/// The scroll that moves least from `at` and keeps a row whole between `EDGE` below the area's top and `FADE` above its bottom (the top wins when it cannot fit), within 0..=`max`. Input: the scroll now, the row's top and bottom in the content, the area's height and the furthest scroll (all dip). Return: the scroll in dip.
fn revealed(at: f32, (top, bottom): (f32, f32), height: f32, max: f32) -> f32 {
    at.max(bottom + FADE - height).min(top - EDGE).clamp(0.0, max.max(0.0))
}

/// Dip scrolled by one wheel notch on the results: Chromium's 100 a notch, as the webview's list scrolls.
const RESULTS_NOTCH: f32 = 100.0;

/// The results stage, laid out as children of the scrolling column so each row is one of its items (the app scrolls the highlighted one into view by its index): a note, nothing while the first answer is out, or the rows. Input: the palette, the results and the intent handler. Return: the elements.
fn results(p: &Palette, results: Results, on: OnIntent) -> Vec<AnyElement> {
    let text = match results {
        Results::Rows { recent, rows, sel, preview } => return self::rows(p, (recent, &rows, sel), preview, on),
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

/// The "Recent" label (for recent words: 12/16, 12 dip under the field's hairline and 4 above its rows, so it reads with them), the rows (4 dip above the first when there is no label), an 8 dip spacer (a child, since GPUI measures the scroll extent from its children's border boxes and a last margin would add none), then the preview taking the room left. Input: the palette, whether the words are recent with the rows and the highlighted index, the preview and the intent handler. Return: the elements.
fn rows(p: &Palette, (recent, rows, sel): (bool, &[Row], usize), preview: Option<Preview>, on: OnIntent) -> Vec<AnyElement> {
    let label = recent.then(|| {
        div()
            .flex_none()
            .px(px(16.0))
            .pt(px(12.0))
            .pb(px(4.0))
            .text_size(px(12.0))
            .line_height(px(16.0))
            .text_color(p.muted)
            .child("Recent")
    });
    let rows = rows.iter().enumerate().map(|(i, r)| row(p, i, r, (i == sel, i == 0 && !recent), on.clone()).into_any_element());
    let tail = div().flex_none().h(px(8.0));
    label
        .map(IntoElement::into_any_element)
        .into_iter()
        .chain(rows)
        .chain([tail.into_any_element()])
        .chain(preview.map(|v| self::preview(p, v).into_any_element()))
        .collect()
}

/// One row: 32 dip, radius `RADIUS - PAD` (8, nested in the surface's corner), `PAD` in from the list's left and `RIGHT` from the surface's right (4 above it when it opens the list), padded `PAD` inside on each side: the word with the matched letters bold, its part of speech at the right in 12 dip muted italic; filled when highlighted; the pointer reports it as hovered and a click as picked. Input: the palette, its index, the row, whether it is highlighted and whether it opens the list, and the intent handler. Return: the element.
fn row(p: &Palette, i: usize, r: &Row, (highlighted, first): (bool, bool), on: OnIntent) -> impl IntoElement {
    let split = r.word.char_indices().nth(r.bold).map_or(r.word.len(), |(at, _)| at);
    let (head, tail) = r.word.split_at(split);
    let hover = on.clone();
    h_flex()
        .id(("row", i))
        .h(px(32.0))
        .flex_none()
        .justify_between()
        .gap(px(8.0))
        .ml(px(PAD))
        .mr(px(RIGHT))
        .when(first, |d| d.mt(px(EDGE)))
        .px(px(PAD))
        .rounded(px(RADIUS - PAD))
        .text_size(px(13.0))
        .line_height(px(18.0))
        .when(highlighted, |d| d.bg(p.sel))
        .on_mouse_move(move |_, window, cx| hover(Intent::Hover(i), window, cx))
        .on_click(move |_, window, cx| on(Intent::Pick(i), window, cx))
        .child(
            h_flex()
                .min_w_0()
                .overflow_hidden()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(head.to_owned()))
                .child(div().truncate().child(tail.to_owned())),
        )
        .child(div().flex_none().text_size(px(12.0)).italic().text_color(p.muted).child(r.pos.clone()))
}

/// The highlighted match under the list: the 22/28 headword, its part of speech in 12 dip muted italic and its first meaning, fading out over the last 30 percent. Input: the palette and the preview. Return: the element.
fn preview(p: &Palette, v: Preview) -> Div {
    let fade = div().absolute().left_0().right_0().bottom_0().h(relative(0.3)).bg(linear_gradient(
        180.0,
        linear_color_stop(p.card.opacity(0.0), 0.0),
        linear_color_stop(p.card, 1.0),
    ));
    v_flex()
        .relative()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .border_t_1()
        .border_color(p.line)
        .px(px(16.0))
        .py(px(12.0))
        .text_size(px(13.0))
        .line_height(px(18.0))
        .child(div().text_size(px(22.0)).line_height(px(28.0)).font_weight(FontWeight::SEMIBOLD).child(v.word.to_owned()))
        .child(div().text_size(px(12.0)).italic().text_color(p.muted).child(v.pos.to_owned()))
        .child(div().mt(px(8.0)).child(v.gloss.to_owned()))
        .child(fade)
}

/// A quiet state: an optional bold line in ink and a muted line under it. Input: the palette, the bold line and the text. Return: the element.
fn note(p: &Palette, title: Option<&str>, text: &str) -> Div {
    let title = title.map(|t| div().mb(px(4.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t.to_owned()));
    v_flex()
        .flex_1()
        .px(px(16.0))
        .py(px(28.0))
        .text_size(px(13.0))
        .line_height(px(18.0))
        .text_color(p.muted)
        .children(title)
        .child(text.to_owned())
}

/// The 32 dip footer over a hairline inset `PAD` from each side, its keys at the right ending `RIGHT` inside it, on the rows' text edge: Enter opens and Esc closes on the results, Esc goes back on an entry. Input: the palette and whether an entry is open. Return: the element.
fn footer(p: &Palette, entry: bool) -> Div {
    let keys: &[(&str, &str)] = if entry { &[("Esc", "Back")] } else { &[("\u{21b5}", "Open"), ("Esc", "Close")] };
    h_flex()
        .h(px(32.0))
        .flex_none()
        .justify_end()
        .gap(px(16.0))
        .mx(px(PAD))
        .pl(px(PAD))
        .pr(px(RIGHT))
        .border_t_1()
        .border_color(p.line)
        .text_size(px(12.0))
        .text_color(p.muted)
        .children(keys.iter().map(|(k, action)| h_flex().child(cap(p, k)).child(*action)))
}

/// One key cap: 20 dip high, at least 20 wide, 4 dip sides, radius 5, a hairline, its text in 11/18 or the Enter glyph, 4 dip before its action. Input: the palette and the key. Return: the element.
fn cap(p: &Palette, key: &str) -> Div {
    let cap = h_flex()
        .h(px(20.0))
        .min_w(px(20.0))
        .justify_center()
        .mr(px(4.0))
        .px(px(4.0))
        .rounded(px(5.0))
        .border_1()
        .border_color(p.line)
        .text_size(px(11.0))
        .line_height(px(18.0));
    if key == "\u{21b5}" {
        cap.child(glyphs::enter(p.muted))
    } else {
        cap.child(key.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::{revealed, PAD, RADIUS, RIGHT, SEARCH};

    /// On the 360 dip surface the highlight fills x = 8..344, the row text runs x = 16..336 (the field's and "Recent"'s 16 dip start), the 4 dip thumb sits 4 dip in at x = 352..356, and the footer's content ends on the text edge at x = 336; the fill's radius nests in the 16 dip surface corner at 8.
    #[test]
    fn rows_and_footer_end_before_the_thumb() {
        let fill = (PAD, SEARCH - RIGHT);
        let text = (fill.0 + PAD, fill.1 - PAD);
        let thumb = (SEARCH - 4.0 - 4.0, SEARCH - 4.0);
        assert_eq!(fill, (8.0, 344.0));
        assert_eq!(text, (16.0, 336.0));
        assert_eq!(thumb, (352.0, 356.0));
        assert_eq!(SEARCH - PAD - RIGHT, 336.0);
        assert_eq!(RADIUS - PAD, 8.0);
    }

    /// In a 284 dip area that scrolls to 12 (eight 32 dip rows under the label, the user's Recent list): a row already clear stays put; the last row, under the bottom fade, scrolls up exactly to clear it (clamped to the end, so the fade is gone); a row above the top scrolls down to 4 dip under it; the first row clamps at 0.
    #[test]
    fn reveal_scrolls_least_to_clear_the_fade() {
        let (height, max) = (284.0, 12.0);
        assert_eq!(revealed(0.0, (100.0, 132.0), height, max), 0.0);
        assert_eq!(revealed(0.0, (240.0, 272.0), height, 100.0), 16.0);
        assert_eq!(revealed(0.0, (256.0, 288.0), height, max), max);
        assert_eq!(revealed(60.0, (40.0, 72.0), height, 100.0), 36.0);
        assert_eq!(revealed(12.0, (4.0, 36.0), height, max), 0.0);
        assert_eq!(revealed(5.0, (0.0, 400.0), height, 500.0), 0.0);
        assert_eq!(revealed(0.0, (0.0, 32.0), 100.0, -1.0), 0.0);
    }
}
