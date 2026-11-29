//! File: screen.rs
//! Purpose: Where the mouse pointer is, as the anchor a window opens beside (the dictionary Card and Search window, the Transform Text strip; see `placement`).
//! Contents: pointer_box — a line-high box round the pointer with the work area and scale of the monitor the pointer is on, in physical pixels; around — that box round a point.

use windows::Win32::Foundation::POINT;
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

use super::monitor::at_point;
use crate::platform::Rect;

/// Where the pointer is, as a box about a line of text high at the scale of the monitor under it (the pointer is usually on the word, so a window keeps a gap from the word, not only from a point), with that monitor's work area and scale: the monitor is the one holding the pointer point itself, so a pointer on a taskbar at a monitor seam, whose box reaches into the next monitor, stays on its own. Read once at open, no wait. Return: the box, the work area and the scale, or None when Windows cannot say. Safety: `at` is a correctly sized out-parameter.
pub fn pointer_box() -> Option<(Rect, Rect, f32)> {
    let mut at = POINT::default();
    unsafe { GetCursorPos(&mut at) }.ok()?;
    let display = at_point(at.x, at.y)?;
    Some((around(at.x, at.y, display.scale), display.work, display.scale))
}

/// A box in physical pixels around a point, one line of ordinary text (20 dip) high and 24 dip wide with the point in its middle. Input: the point and the monitor scale. Return: the box.
fn around(x: i32, y: i32, scale: f32) -> Rect {
    let px = |dip: f32| (dip * scale).round() as i32;
    Rect { left: x - px(12.0), top: y - px(10.0), right: x + px(12.0), bottom: y + px(10.0) }
}
