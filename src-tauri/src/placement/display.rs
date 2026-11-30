//! File: placement/display.rs
//! Purpose: The anchor a window opens on: the selection's place from the platform, cut to its monitor's work area, or no anchor on the shortcut window's monitor.
//! Contents: anchor — the anchor of one open; clip_lines — the lines cut to a work area.

use super::rect::{height, intersect, narrow, solid, width};
use super::Anchor;
use crate::platform::{Geometry, Rect};

/// The anchor of one open (the Card, the Search window and the Transform Text strip alike): the selection's lines (`platform::selection_geometry`: the selected lines, a caret or the pointer's box at the press) cut to the work area of their monitor; when the platform found nothing, or nothing of it is on that work area, no lines (the window is centred) on `fallback`, the monitor of the shortcut's window. Input: what the platform found, how long it took from the press in ms, and the fallback monitor. Return: the anchor; None when no monitor is known.
pub fn anchor(found: Option<Geometry>, ms: u128, fallback: Option<(Rect, f32)>) -> Option<Anchor> {
    let on = found.and_then(|g| {
        let lines = clip_lines(&g.lines, g.work);
        (!lines.is_empty()).then(|| Anchor { lines, work: g.work, scale: g.scale, source: g.source.name(), ms })
    });
    on.or_else(|| fallback.map(|(work, scale)| Anchor { lines: Vec::new(), work, scale, source: "none", ms }))
}

/// The anchor's lines cut to a work area, empty and invalid lines dropped. When no line touches the work area (a pointer on the taskbar), the first valid line is moved onto the nearest edge, so there is always something to anchor on. Input: the lines and the work area. Return: the visible lines; empty only for an empty work area or no valid line.
pub fn clip_lines(lines: &[Rect], work: Rect) -> Vec<Rect> {
    let clipped: Vec<Rect> = lines.iter().filter_map(|l| intersect(l, &work)).collect();
    if !clipped.is_empty() || !solid(&work) {
        return clipped;
    }
    let Some(line) = lines.iter().find(|l| solid(l)) else { return clipped };
    let (w, h) = (width(line).min(width(&work)), height(line).min(height(&work)));
    let left = i64::from(line.left).clamp(i64::from(work.left), i64::from(work.right) - w);
    let top = i64::from(line.top).clamp(i64::from(work.top), i64::from(work.bottom) - h);
    vec![Rect { left: narrow(left), top: narrow(top), right: narrow(left + w), bottom: narrow(top + h) }]
}
