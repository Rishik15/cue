//! File: search_ui.rs
//! Purpose: How the Search window draws, after `LookupField.tsx`, `LookupRows.tsx`, `DictPreview.tsx`, `LookupNote.tsx` and `LookupFooter.tsx`: spacing on the 4 dip grid (DESIGN.md); the 44 dip field row (16 dip magnifier, 15 dip text, 16 sides, 12 gap) over a hairline; the "Recent" label and 32 dip rows scrolling under it at 100 dip a wheel notch with the page's 4 dip scrollbar only while they overflow (radius 6, the typed letters bold, the part of speech muted italic, the highlighted row filled); the preview of the highlighted match (22/28 headword, fading out at the bottom); the quiet notes; the entry page in the Card's layout; the 32 dip footer (16 sides, 16 gap) with its key caps.
//! Contents: Render for SearchView; field; body; scrollbar — the results' scrollbar; RESULTS_NOTCH / results; row; preview; note; footer; cap.

use gpui_kit::base::input::Input;
use gpui_kit::base::{h_flex, v_flex, Scrollbar, ScrollbarMode};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    div, linear_color_stop, linear_gradient, px, relative, AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Render, StatefulInteractiveElement, Styled, Window,
};

use crate::events::{send, Event};
use crate::glyphs;
use crate::nav::{matched, Key, Stage};
use crate::search::{Back, Confirm, Down, SearchView, Up, CONTEXT};
use crate::surface::{surface, MARGIN, SEARCH};
use crate::theme::Palette;

impl Render for SearchView {
    /// The margin (a click there closes the window), then the surface fading in, holding the field or nothing on the entry page, the stage and the footer.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown =
            gpui_kit::base::motion::transition("search-in", if self.shown { 1.0_f32 } else { 0.0 }, crate::card::fade_in(), window, cx);
        let entry = self.nav.stage == Stage::Entry;
        let content = v_flex()
            .w(px(SEARCH))
            .h(px(SEARCH))
            .text_color(self.p.ink)
            .font_weight(FontWeight(self.p.w_strong.min(470.0)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .when(!entry, |d| d.child(field(self)))
            .child(body(self, cx))
            .child(footer(&self.p, entry));
        let id = self.id;
        div()
            .size_full()
            .p(px(MARGIN))
            .font_family("Inter")
            .key_context(CONTEXT)
            .track_focus(&self.page)
            .on_action(cx.listener(|this, _: &Up, window, cx| this.key(Key::Up, window, cx)))
            .on_action(cx.listener(|this, _: &Down, window, cx| this.key(Key::Down, window, cx)))
            .on_action(cx.listener(|this, _: &Confirm, window, cx| this.key(Key::Enter, window, cx)))
            .on_action(cx.listener(|this, _: &Back, window, cx| this.key(Key::Escape, window, cx)))
            .on_mouse_down(MouseButton::Left, move |_, _, _| send(Event::Close(id)))
            .child(surface(&self.p, false, None, content).opacity(shown).mt(px((1.0 - shown) * 3.0)))
    }
}

/// The field row: the magnifier and the kit's Input, 44 dip high with a hairline under it. Input: the view. Return: the element.
fn field(s: &SearchView) -> Div {
    h_flex()
        .h(px(44.0))
        .flex_none()
        .gap(px(12.0))
        .px(px(16.0))
        .border_b_1()
        .border_color(s.p.line)
        .text_size(px(15.0))
        .child(glyphs::magnifier(s.p.muted))
        .child(div().flex_1().min_w_0().child(Input::new(&s.input)))
}

/// The stage under the field: the entry page, or the results in a column that scrolls on `SearchView::list` with the wheel overlay and its scrollbar. Input: the view and the context. Return: the element.
fn body(s: &SearchView, cx: &mut Context<SearchView>) -> AnyElement {
    if s.nav.stage == Stage::Entry {
        let page = match (&s.entry, &s.failed) {
            (Some(e), _) => crate::entry::entry(&s.p, e, &s.scroll),
            (None, Some(why)) => note(&s.p, Some("Could not open the entry"), why),
            (None, None) => div(),
        };
        return v_flex().flex_1().min_h_0().child(page).into_any_element();
    }
    let list = div().id("results").size_full().flex().flex_col().overflow_y_scroll().track_scroll(&s.list).children(results(s, cx));
    let wheel = crate::entry::wheel(&s.list, RESULTS_NOTCH);
    div().relative().flex_1().min_h_0().child(list).child(wheel).child(scrollbar(&s.p, &s.list)).into_any_element()
}

/// The results' scrollbar as the webview's page scrollbar draws it (`::-webkit-scrollbar` in `styles.css`, on the 4 dip grid): a 4 dip round thumb of `--selected`, 4 dip in from the right edge and from each end, shown only while the results are taller than their area (the kit hides it when they fit, as `overflow-y: auto`). Input: the palette and the results' scroll handle. Return: the overlay.
fn scrollbar(p: &Palette, list: &gpui_kit::ScrollHandle) -> Div {
    let thumb = p.selected;
    div().absolute().inset_0().child(
        Scrollbar::vertical(list).id("results-scrollbar").mode(ScrollbarMode::Always).viewport_from_layout().styles(move |s| {
            s.track(|t| t.width(px(12.0))).thumb(move |t| t.bg(thumb).width(px(4.0)).inset(px(4.0)).radius(px(2.0)))
        }),
    )
}

/// Dip scrolled by one wheel notch on the results: Chromium's 100 a notch, as the webview's list scrolls.
const RESULTS_NOTCH: f32 = 100.0;

/// The results stage, laid out as children of the scrolling column so each row is one of its items (`SearchView::reveal`): the no-pack note, the no-match note, a blank while the first answer is out, the empty note, or the "Recent" label or nothing, the rows (8 dip in from the sides, 4 above the first, then an 8 dip spacer: a child, since GPUI measures the scroll extent from its children's border boxes and a last margin would add none), then the preview taking the room left. Input: the view and the context. Return: the elements.
fn results(s: &SearchView, cx: &mut Context<SearchView>) -> Vec<AnyElement> {
    let rows = s.rows();
    if !s.pack {
        return vec![note(&s.p, None, "No dictionary is installed yet. Download one in Cue's settings.").into_any_element()];
    }
    if s.no_match() {
        let title = format!("No entry for \u{201c}{}\u{201d}", s.nav.query.trim());
        return vec![note(&s.p, Some(&title), "Check the spelling, or try fewer letters.").into_any_element()];
    }
    if rows.is_empty() && s.querying() && s.found.query != s.nav.query {
        return Vec::new();
    }
    if rows.is_empty() {
        let text = if s.found.problem.is_empty() { "Type a word to look it up." } else { &s.found.problem };
        return vec![note(&s.p, None, text).into_any_element()];
    }
    let query = if s.querying() { s.nav.query.clone() } else { String::new() };
    let label = (!s.querying())
        .then(|| div().flex_none().px(px(16.0)).pt(px(8.0)).pb(px(4.0)).text_size(px(12.0)).text_color(s.p.muted).child("Recent"));
    let preview = s.matches().get(s.nav.sel).map(|h| preview(&s.p, &h.word, &h.pos, &h.gloss));
    let rows = rows.iter().enumerate().map(|(i, r)| row(s, i, r, &query, cx).into_any_element()).collect::<Vec<_>>();
    let tail = div().flex_none().h(px(8.0)).into_any_element();
    label
        .map(IntoElement::into_any_element)
        .into_iter()
        .chain(rows)
        .chain([tail])
        .chain(preview.map(IntoElement::into_any_element))
        .collect()
}

/// One row: 32 dip, 8 dip in from the list's sides (4 above the first), radius 6, the word with the letters the query matched in bold, its part of speech on the right in 12 dip muted italic; filled when highlighted; the pointer highlights it and a click opens it. Input: the view, its index, the word and part of speech, the query and the context. Return: the element.
fn row(s: &SearchView, i: usize, (word, pos): &(String, String), query: &str, cx: &mut Context<SearchView>) -> impl IntoElement {
    let bold = matched(word, query);
    let split = word.char_indices().nth(bold).map_or(word.len(), |(at, _)| at);
    let (head, tail) = word.split_at(split);
    h_flex()
        .id(("row", i))
        .h(px(32.0))
        .flex_none()
        .justify_between()
        .gap(px(8.0))
        .mx(px(8.0))
        .when(i == 0, |d| d.mt(px(4.0)))
        .px(px(12.0))
        .rounded(px(6.0))
        .text_size(px(13.0))
        .line_height(px(18.0))
        .when(i == s.nav.sel, |d| d.bg(s.p.sel))
        .on_mouse_move(cx.listener(move |this, _, _, cx| {
            if this.nav.sel != i {
                this.nav.sel = i;
                cx.notify();
            }
        }))
        .on_click(cx.listener(move |this, _, window, cx| this.pick(i, window, cx)))
        .child(
            h_flex()
                .min_w_0()
                .overflow_hidden()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(head.to_owned()))
                .child(div().truncate().child(tail.to_owned())),
        )
        .child(div().flex_none().text_size(px(12.0)).italic().text_color(s.p.muted).child(pos.clone()))
}

/// The highlighted match under the list: the 22/28 headword, its part of speech in 12 dip muted italic and its first meaning, fading out over the last 30 percent. Input: the palette and the match's word, part of speech and meaning. Return: the element.
fn preview(p: &Palette, word: &str, pos: &str, gloss: &str) -> Div {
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
        .child(div().text_size(px(22.0)).line_height(px(28.0)).font_weight(FontWeight::SEMIBOLD).child(word.to_owned()))
        .child(div().text_size(px(12.0)).italic().text_color(p.muted).child(pos.to_owned()))
        .child(div().mt(px(8.0)).child(gloss.to_owned()))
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

/// The 32 dip footer over a hairline, its keys at the right: Enter opens and Esc closes on the results, Esc goes back on an entry. Input: the palette and whether an entry is open. Return: the element.
fn footer(p: &Palette, entry: bool) -> Div {
    let keys: &[(&str, &str)] = if entry { &[("Esc", "Back")] } else { &[("\u{21b5}", "Open"), ("Esc", "Close")] };
    h_flex()
        .h(px(32.0))
        .flex_none()
        .justify_end()
        .gap(px(16.0))
        .px(px(16.0))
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
