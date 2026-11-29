//! File: placement/display.rs
//! Purpose: The anchor (the pointer's box) cut to its monitor's work area.
//! Contents: at_pointer — the pointer's box, monitor and scale a window opens with; clip_lines — the lines cut to a work area.

use super::rect::{height, intersect, narrow, solid, width};
use crate::platform::Rect;

/// Where a window at the pointer opens (the Card, the Search window and the Transform Text strip alike): the pointer's box cut to the work area of the monitor the pointer is on (`platform::pointer_box` finds it from the pointer point, so a pointer on a taskbar at a monitor seam stays on its own monitor; a box wholly off that work area is moved onto its edge), with that work area and scale. Without a pointer there is no box (the window is centred) on `fallback`, the monitor of the shortcut's window. Input: the pointer's box with its monitor's work area and scale (read once, at open) and the fallback monitor. Return: the box, the work area and the scale; None when no monitor is known.
pub fn at_pointer(pointer: Option<(Rect, Rect, f32)>, fallback: Option<(Rect, f32)>) -> Option<(Option<Rect>, Rect, f32)> {
    let on = pointer.and_then(|(at, work, scale)| clip_lines(&[at], work).first().map(|&at| (Some(at), work, scale)));
    on.or_else(|| fallback.map(|(work, scale)| (None, work, scale)))
}

/// The anchor's lines cut to a work area, empty and invalid lines dropped. A box wholly outside the work area (a pointer on the taskbar) becomes its first line moved onto the nearest edge, so there is always something to anchor on. Input: the lines and the work area. Return: the visible lines; empty only for an empty work area or no valid line.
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
