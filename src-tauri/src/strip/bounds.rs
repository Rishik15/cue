//! File: strip/bounds.rs
//! Purpose: Where the Transform Text strip's window goes, in physical pixels, from the card size the page measures: the card's place is fixed once per open by the one placement rule (`placement::place` with `Kind::Strip` beside the selection's lines, `placement::centred` without them), and each view's window is drawn from that place, so the card never moves while the views change. Pure, so it is tested without the OS.
//! Contents: MARGIN / PANEL / TALLEST — the page's sizes in dip; Card — a measured card; Frame — what the page learns; plan — the card's place for one open; widen — that place for a card wider than planned; window — the window round a card; frame — the Frame of a window.

use serde::{Deserialize, Serialize};

use crate::placement::{self, Kind, Placed, Request, Side};
use crate::platform::Rect;

/// The transparent margin round the card, in dip (`MARGIN` in `src/strip/place.ts`).
pub const MARGIN: f64 = 16.0;
/// The narrowest the list and result views are, in dip (`--panel`'s 380 in `src/ui/FloatingCard.tsx`): the card's place is planned for the wider of this and the strip.
const PANEL: f64 = 380.0;
/// The tallest view (the list or a long result), in dip (`--room`'s 360 in `src/ui/FloatingCard.tsx`): the strip opens below the selection when this fits there.
const TALLEST: f64 = 360.0;

/// The card the page measured, in dip.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Card {
    pub w: f64,
    pub h: f64,
}

/// What the page learns from a placement: the side of the selection the card is on ("below" or "above"; the card is pinned to the window's edge next to the text), the most height any view may take there, and the window's size, all in dip.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub side: &'static str,
    pub tall: f64,
    pub w: f64,
    pub h: f64,
}

/// `dip` in physical pixels at `scale`.
fn px(dip: f64, scale: f32) -> i32 {
    (dip * f64::from(scale)).round() as i32
}

/// The card's place for one open, from its first size: below the selection's last line (above its first when there is no room), its left edge on that line's start, planned as wide as the wider of the card and `PANEL` and as tall as `TALLEST` (cut to the room on its side), never over a selected line when a side avoids them; without lines the measured card is centred and later views grow down from there. Input: the selection's lines, the work area, the scale and the first card in pixels. Return: the place (its rectangle's left and top are the card's corner, its height the room), None for an empty work area.
pub fn plan(lines: &[Rect], work: Rect, scale: f32, first: (i32, i32)) -> Option<Placed> {
    let s = f64::from(scale);
    let placed = if lines.is_empty() {
        let centred = placement::centred(work, first, s)?;
        placement::resize(&centred, (first.0, px(TALLEST, scale)), work, s)?
    } else {
        let size = (first.0.max(px(PANEL, scale)), px(TALLEST, scale));
        placement::place(&Request { lines, kind: Kind::Strip, work, size, scale: s, rtl: false })?
    };
    Some(Placed { rtl: false, ..placed })
}

/// The place for a card `w` pixels wide: moved left just enough to keep it on the work area (`placement::resize`, which never moves it right: the place is on the work area already), its height unchanged. Input: the place, the card's width, the work area and the scale. Return: the place.
pub fn widen(at: &Placed, w: i32, work: Rect, scale: f32) -> Option<Placed> {
    let tall = at.rect.bottom - at.rect.top;
    let left = placement::resize(at, (w, tall), work, f64::from(scale))?.rect.left;
    Some(Placed { rect: Rect { left, right: left + w, ..at.rect }, ..*at })
}

/// The window round a card of `card` pixels at place `at`: `MARGIN` round the card; above the selection the window keeps the place's full height, so its top never moves (a window that grew upwards would move its top, and the webview would draw one frame at the old offset). Input: the place, the card and the scale. Return: the window.
pub fn window(at: &Placed, card: (i32, i32), scale: f32) -> Rect {
    let m = px(MARGIN, scale);
    let h = if at.side == Side::Above { at.rect.bottom - at.rect.top } else { card.1 };
    Rect { left: at.rect.left - m, top: at.rect.top - m, right: at.rect.left + card.0 + m, bottom: at.rect.top + h + m }
}

/// What the page learns about window `win` at place `at`. Input: both and the scale. Return: the frame.
pub fn frame(at: &Placed, win: Rect, scale: f32) -> Frame {
    let s = f64::from(scale);
    let dip = |v: i32| f64::from(v) / s;
    let side = if at.side == Side::Above { "above" } else { "below" };
    Frame { side, tall: dip(at.rect.bottom - at.rect.top), w: dip(win.right - win.left), h: dip(win.bottom - win.top) }
}
