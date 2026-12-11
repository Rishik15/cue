//! File: crates/cue-ui/src/dictionary/entry.rs
//! Purpose: A word's entry as `src/ui/DictCard.tsx` lays it out, in the approved sizes (dip), shared by the Card and the Search window's entry page: a title pinned at the top ("Dictionary", or "<Language> - English"; 16/24, ink softened toward muted) with a 1.5 hairline through the middle of its capitals, then the scrolling entry (`LookupScroll.tsx`): each word 16/24 semibold with its part of speech beside it (12 muted italic), meanings 14/20 behind a 20 indent with their number (12 muted, only when there are several), examples 12/16 italic muted. Gaps: title 16 top and 12 under, its hairline 8 after it, 4 after a head, 4 before an example, 12 after each meaning, 8 more before a further part of speech; paddings 20 sides and bottom. A 2 dip thumb 7 in from the right edge, drawn only while the entry overflows, 40 a wheel notch, and 28 fades of the card colour at an edge with more text beyond it, whose corners follow the surface's rounded corner where the entry meets it (GPUI clips children to a rectangle only).
//! Contents: Entry / Block / Sense — the entry as the view takes it; title — the title for a pack's language; entry — the title and the scrolling entry; INTER_DROP / level — two sizes of text on one baseline; head — a section's head; sense — one numbered meaning; NOTCH / scroll_by — the fixed scroll step; FADE / GUTTER / beyond / band_corners / band — a band's visibility, corners and quad; fades — the 28 dip bands, painted from this frame's layout; wheel — the fixed step a wheel notch; TRACK_CUT / Track — the scroll as the shorter track sees it; INSET / scrollbar — the kit's thumb in the native card's look; tests.

use gpui_kit::base::{h_flex, v_flex, Scrollbar, ScrollbarHandle, ScrollbarMode};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    canvas, div, fill, linear_color_stop, linear_gradient, point, px, size, AnyElement, Bounds, Corners, DispatchPhase, Div, FontWeight,
    Hsla, InteractiveElement, IntoElement, PaintQuad, ParentElement, Pixels, Point, ScrollDelta, ScrollEvent, ScrollHandle, Size,
    StatefulInteractiveElement, Styled,
};

use crate::theme::Palette;

/// A word's entry as the view draws it: the language of the pack that has it and its blocks, one per part of speech.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub language: String,
    pub blocks: Vec<Block>,
}

/// One part of speech of one word: the word, the part of speech and its meanings.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub word: String,
    pub pos: String,
    pub senses: Vec<Sense>,
}

/// One meaning and its example, if any.
#[derive(Clone, Debug, PartialEq)]
pub struct Sense {
    pub gloss: String,
    pub example: Option<String>,
}

/// The title of a pack's language: "Dictionary" for English, else "<Language> - English". Input: the language. Return: the title.
fn title(language: &str) -> String {
    if language.eq_ignore_ascii_case("english") {
        "Dictionary".into()
    } else {
        format!("{language} - English")
    }
}

/// The title row and the scrolling entry, in a column that is as tall as its content and shrinks to the room it is given (the entry then scrolls). Input: the palette, the entry, the scroll handle the view keeps and the radius of the surface corner under the entry's bottom-left (the Card's radius when the entry ends at the Card's edge, 0 above another row). Return: the elements.
pub fn entry(p: &Palette, e: &Entry, scroll: &ScrollHandle, corner: f32) -> Div {
    let heading = h_flex()
        .flex_none()
        .items_center()
        .px(px(20.0))
        .pt(px(16.0))
        .pb(px(12.0))
        .child(div().text_size(px(16.0)).line_height(px(24.0)).text_color(p.title).child(title(&e.language)))
        .child(div().ml(px(8.0)).h(px(1.5)).min_w_0().flex_1().bg(p.title_rule));
    let blocks = e.blocks.iter().enumerate().map(|(i, block)| {
        let word = (i == 0 || e.blocks[i - 1].word != block.word).then_some(block.word.as_str());
        let many = block.senses.len() > 1;
        v_flex()
            .when(i > 0, |d| d.mt(px(8.0)))
            .child(head(p, word, block))
            .children(block.senses.iter().enumerate().map(|(n, s)| sense(p, many.then_some(n + 1), s)))
    });
    let area = div()
        .id("entry-scroll")
        .flex_auto()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(scroll)
        .child(v_flex().pl(px(20.0)).pr(px(20.0)).pb(px(20.0)).children(blocks));
    let frame = v_flex()
        .relative()
        .flex_auto()
        .min_h_0()
        .child(area)
        .child(fades(p.card, scroll, corner))
        .child(wheel(scroll, NOTCH))
        .child(scrollbar(p, scroll));
    v_flex().flex_auto().min_h_0().child(heading).child(frame)
}

/// How far Inter's baseline sits below the middle of its line, per dip of font size: (ascent - descent) / 2 from the bundled fonts' metrics (1984 and 494 of 2048 units), as GPUI centres the ascent plus descent in the line height.
const INTER_DROP: f32 = (1984.0 - 494.0) / 2048.0 / 2.0;

/// The line height that puts smaller text on the baseline of the text beside it when both lines' tops are aligned: the other's line, taller by the difference in drops. Input: the text's size, and the size and line height of the text beside it. Return: the line height in dip.
pub(crate) fn level(size: f32, (beside, line): (f32, f32)) -> f32 {
    line + 2.0 * INTER_DROP * (beside - size)
}

/// A section's head: the word with its part of speech beside it on its baseline (wrapped out of the 24 dip line, so hidden, when it does not fit), or the part of speech alone (12/16), in muted italic. Input: the palette, the word (None for a further part of speech of the same word) and the block. Return: the element.
fn head(p: &Palette, word: Option<&str>, block: &Block) -> AnyElement {
    let pos = div().text_size(px(12.0)).italic().text_color(p.muted).child(block.pos.clone());
    let Some(word) = word else {
        return pos.mb(px(4.0)).line_height(px(16.0)).truncate().into_any_element();
    };
    h_flex()
        .mb(px(4.0))
        .h(px(24.0))
        .flex_wrap()
        .items_start()
        .gap_x(px(8.0))
        .overflow_hidden()
        .child(
            div()
                .max_w_full()
                .truncate()
                .text_size(px(16.0))
                .line_height(px(24.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.ink)
                .child(word.to_owned()),
        )
        .child(pos.line_height(px(level(12.0, (16.0, 24.0)))))
        .into_any_element()
}

/// One meaning: its number centred in the 20 dip indent on the gloss's first baseline (none when it is the only one), the gloss in 14/20 and the example under it in 12/16 italic muted. Input: the palette, the number and the sense. Return: the element.
fn sense(p: &Palette, number: Option<usize>, s: &Sense) -> Div {
    let number = div()
        .w(px(20.0))
        .h(px(20.0))
        .flex_none()
        .text_center()
        .text_size(px(12.0))
        .line_height(px(level(12.0, (14.0, 20.0))))
        .text_color(p.muted)
        .child(number.map(|n| n.to_string()).unwrap_or_default());
    let example = s
        .example
        .as_ref()
        .map(|x| div().mt(px(4.0)).text_size(px(12.0)).line_height(px(16.0)).italic().text_color(p.muted).child(x.clone()));
    let gloss =
        v_flex().flex_1().min_w_0().text_size(px(14.0)).line_height(px(20.0)).text_color(p.gloss).child(s.gloss.clone()).children(example);
    h_flex().mb(px(12.0)).items_start().child(number).child(gloss)
}

/// Dip scrolled by one wheel notch or one arrow key on an entry: two lines of text, as the native card (`DictCard.tsx` NOTCH).
pub const NOTCH: f32 = 40.0;

/// Scrolls an entry by `dy` dip (positive shows the text above), kept within its content. Input: the scroll handle and the distance.
pub fn scroll_by(scroll: &ScrollHandle, dy: f32) {
    let (at, max) = (scroll.offset(), scroll.max_offset().y);
    scroll.set_offset(point(at.x, (at.y + px(dy)).clamp(-max, px(0.0))));
}

/// How tall a fade band is, in dip (`.lookup-frame`).
pub(crate) const FADE: f32 = 28.0;
/// How far the entry's bands stop short of the right edge, where the thumb runs, in dip.
const GUTTER: f32 = 12.0;

/// Whether there is more content beyond each edge of a scroll area, past half a dip of rounding. Input: how far it is scrolled down and how far it can be (both dip, at least 0). Return: (more above, more below).
pub(crate) fn beyond(offset: f32, max: f32) -> (bool, bool) {
    (offset > 0.5, offset < max - 0.5)
}

/// The radii of a band's two corners on a surface edge: the left one takes the surface's own radius (the band starts at the surface's side), the right one, `gutter` dip in from the other side, the rest of that radius, so its end stays inside the same rounded corner. Input: the surface corner's radius and the gap to the right side. Return: (left, right) in dip.
pub(crate) fn band_corners(radius: f32, gutter: f32) -> (f32, f32) {
    (radius, (radius - gutter).max(0.0))
}

/// A band of `colour` fading in toward one edge of `bounds`, `width` wide from its left, its corners on that edge rounded to `corner` (left, right). Input: the bounds, the width, whether it is the top band, the colour and the corners. Return: the quad.
pub(crate) fn band(bounds: Bounds<Pixels>, width: Pixels, top: bool, colour: Hsla, (left, right): (f32, f32)) -> PaintQuad {
    let (a, b) = if top { (colour, colour.opacity(0.0)) } else { (colour.opacity(0.0), colour) };
    let y = if top { bounds.top() } else { bounds.bottom() - px(FADE) };
    let (left, right) = (px(left), px(right));
    let corners = if top {
        Corners { top_left: left, top_right: right, ..Corners::default() }
    } else {
        Corners { bottom_left: left, bottom_right: right, ..Corners::default() }
    };
    fill(
        Bounds::new(point(bounds.left(), y), size(width, px(FADE))),
        linear_gradient(180.0, linear_color_stop(a, 0.0), linear_color_stop(b, 1.0)),
    )
    .corner_radii(corners)
}

/// The frame's overlay: the 28 dip bands of the card colour over the text at an edge with more text beyond it, left clear of the 12 dip right edge where the thumb runs (`.lookup-frame`). The bottom band's corners follow the surface corner under it (`corner`); the top band always sits under the title row, so its corners stay square. The bands are decided when they are painted, from the scroll area laid out in this same frame (it is laid out before this overlay), so they are right on the very first frame and as it scrolls. Input: the card colour, the scroll handle and the bottom-left surface radius. Return: the overlay.
fn fades(card: Hsla, scroll: &ScrollHandle, corner: f32) -> impl IntoElement {
    let scroll = scroll.clone();
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let (above, below) = beyond(-f32::from(scroll.offset().y), f32::from(scroll.max_offset().y));
            let width = bounds.size.width - px(GUTTER);
            if above {
                window.paint_quad(band(bounds, width, true, card, (0.0, 0.0)));
            }
            if below {
                window.paint_quad(band(bounds, width, false, card, band_corners(corner, GUTTER)));
            }
        },
    )
    .absolute()
    .inset_0()
}

/// An overlay that scrolls the area under it `notch` dip a wheel notch, as the webview does (a touchpad's exact distance is left to the scroll area). Input: the area's scroll handle and the notch. Return: the overlay, to lay over the area.
pub(crate) fn wheel(scroll: &ScrollHandle, notch: f32) -> impl IntoElement {
    let scroll = scroll.clone();
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            window.on_mouse_event(move |e: &ScrollEvent, phase, window, cx| {
                if let (DispatchPhase::Capture, ScrollDelta::Lines(lines), true) = (phase, e.delta, bounds.contains(&e.position)) {
                    scroll_by(&scroll, lines.y / 3.0 * notch);
                    window.refresh();
                    cx.stop_propagation();
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

/// How far the scrollbar's track stops above the scroll area's bottom, in dip (its thumb then runs to 15 above it).
const TRACK_CUT: f32 = 8.0;

/// How far the thumb is in from the right edge and from its track's ends, in dip.
const INSET: f32 = 7.0;

/// The entry's scroll as its scrollbar sees it: the track is `TRACK_CUT` shorter than the scroll area, so the content and the viewport are both counted that much shorter. The kit hides the bar when the content is no taller than its track; counted whole, content that fits (as tall as the area) would still be taller than the shorter track and the bar would show.
#[derive(Clone)]
struct Track(ScrollHandle);

impl ScrollbarHandle for Track {
    /// The scroll area's bounds less the cut at the bottom. Return: the bounds.
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        let mut bounds = self.0.bounds();
        bounds.size.height -= px(TRACK_CUT);
        bounds
    }

    /// The scroll offset. Return: the offset.
    fn offset(&self) -> Point<Pixels> {
        self.0.offset()
    }

    /// Scrolls to an offset. Input: the offset.
    fn set_offset(&self, offset: Point<Pixels>) {
        self.0.set_offset(offset);
    }

    /// The content's size less the cut, read live from this frame's layout. Return: the size.
    fn content_size(&self) -> Size<Pixels> {
        let (view, max) = (self.0.bounds().size, self.0.max_offset());
        size(view.width + max.x, view.height + max.y - px(TRACK_CUT))
    }
}

/// The kit's vertical scrollbar in the native card's look: a 2 dip thumb of the muted colour over the card, `INSET` in from the right edge, at least 24 tall, running 7 dip under the title to 15 dip above the bottom (`.lookup-scroll` track margin), shown only while the entry is taller than its area (as the webview's `overflow-y: auto`; no track or thumb when it fits). The kit takes the inset off both ends of the thumb after its minimum, so the minimum is 24 plus both insets and the track reaches 7 dip past each painted end. Input: the palette and the scroll handle. Return: the overlay.
fn scrollbar(p: &Palette, scroll: &ScrollHandle) -> Div {
    let thumb = p.thumb;
    div().absolute().top_0().bottom(px(TRACK_CUT)).left_0().right_0().child(
        Scrollbar::vertical(&Track(scroll.clone())).id("entry-scrollbar").mode(ScrollbarMode::Always).viewport_from_layout().styles(
            move |s| {
                s.track(|t| t.width(px(16.0)))
                    .thumb(move |t| t.bg(thumb).width(px(2.0)).inset(px(INSET)).radius(px(0.0)).min_length(px(24.0 + 2.0 * INSET)))
            },
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::{band_corners, beyond, level, title, INTER_DROP};

    /// A band shows only at an edge with more than half a dip of content beyond it; content that fits shows none.
    #[test]
    fn bands_show_only_where_content_continues() {
        assert_eq!(beyond(0.0, 0.0), (false, false));
        assert_eq!(beyond(0.0, 120.0), (false, true));
        assert_eq!(beyond(60.0, 120.0), (true, true));
        assert_eq!(beyond(119.8, 120.0), (true, false));
    }

    /// On the Card's 20 dip corner the band's left corner takes 20 and its right end, 12 dip in, the remaining 8, which keeps it inside the rounded corner; above another row both stay square.
    #[test]
    fn band_corners_follow_the_surface_corner() {
        assert_eq!(band_corners(20.0, 12.0), (20.0, 8.0));
        assert_eq!(band_corners(0.0, 12.0), (0.0, 0.0));
        assert_eq!(band_corners(20.0, 0.0), (20.0, 20.0));
    }

    /// Small text beside larger text meets its baseline: half its own line plus its drop is as far down as the larger text's.
    #[test]
    fn level_text_shares_one_baseline() {
        for (size, beside, line) in [(12.0, 14.0, 20.0), (12.0, 16.0, 24.0), (12.0, 20.0, 28.0)] {
            let down = |size: f32, line: f32| line / 2.0 + INTER_DROP * size;
            assert!((down(size, level(size, (beside, line))) - down(beside, line)).abs() < 1e-4);
        }
    }

    /// The title is "Dictionary" for English, in any case, and names any other language.
    #[test]
    fn title_names_the_language() {
        assert_eq!(title("English"), "Dictionary");
        assert_eq!(title("french"), "french - English");
    }
}
