//! File: crates/cue-app/src/settings/place.rs
//! Purpose: Where the Settings window opens and what it remembers (rules R1, R2, R3 and R5 of `.scratch/research/gpui-windowing.md`): its saved normal bounds on the monitor that holds their centre, at that monitor's scale and clamped into its work area; with none, a bad value or that monitor gone, `W` by `H` dip fitted to the work area and centred on the monitor of the window in front, else the pointer's. It reads its normal bounds (never minimized, maximized or snapped) for Cue to save, and after a display change pulls a window left outside its work area back in. The arithmetic is `cue_domain::bounds`, the OS calls cue_platform's and cue_lib's.
//! Contents: target — the monitor and saved bounds to open on; least — the minimum size there; opening — the bounds to open at; frame — the invisible resize border round the drawn area; remembered — the bounds to save; refit — the window back inside its work area (after a display or work-area change); centre — a rectangle's middle.

use cue_domain::bounds::{self, Saved};
use cue_domain::geometry::Rect;
use cue_lib::host;
use cue_ui::settings::grid::{H, W};
use serde_json::Value;

/// A rectangle's middle. Input: the rectangle. Return: its centre point.
fn centre(r: Rect) -> (i32, i32) {
    (((i64::from(r.left) + i64::from(r.right)) / 2) as i32, ((i64::from(r.top) + i64::from(r.bottom)) / 2) as i32)
}

/// Where the window opens: its saved bounds, when the monitor that holds their centre is still there, and that monitor's work area and scale; else nothing saved and the work area of the monitor of the window in front (the taskbar for a tray click, the app for a shortcut or a launch) or of the pointer. Input: the saved value, if any. Return: the three, None when Windows names no monitor.
pub fn target(saved: Option<&Value>) -> Option<(Option<Saved>, Rect, f32)> {
    let restored = saved.and_then(bounds::read).and_then(|s| {
        let (x, y) = centre(s.rect);
        cue_platform::display_at(x, y).map(|(work, scale)| (Some(s), work, scale))
    });
    restored.or_else(|| {
        let (work, scale) = cue_platform::work_area_of(host::foreground_window()).or_else(|| cue_platform::work_area_of(0))?;
        Some((None, work, scale))
    })
}

/// The window's least drawn size where it opens: `MIN`, smaller on a work area that cannot hold it (`bounds::least`). Inputs: the target and the minimum in dip. Return: width and height in dip, the minimum when there is no target.
pub fn least(target: Option<&(Option<Saved>, Rect, f32)>, min: (f32, f32)) -> (f32, f32) {
    let Some(&(_, work, scale)) = target else { return min };
    let (w, h) = bounds::least((f64::from(min.0), f64::from(min.1)), work, f64::from(scale));
    (w as f32, h as f32)
}

/// Where the window opens, in physical pixels (its window rectangle, which holds Windows' invisible resize border round the drawn `W` by `H`): the saved bounds on their monitor, else centred on the target's work area. Input: the target and the resize border's total width and height in dip. Return: the rectangle.
pub fn opening((saved, work, scale): (Option<Saved>, Rect, f32), (frame_w, frame_h): (f64, f64)) -> Rect {
    match saved {
        Some(s) => bounds::restored(s, work, f64::from(scale)),
        None => bounds::centred((f64::from(W) + frame_w, f64::from(H) + frame_h), work, f64::from(scale)),
    }
}

/// The width and height Windows' invisible resize border adds round a window's drawn area, in dip: its window rectangle less its content. Input: the window's handle, its content size in dip and its scale. Return: the two, nothing added when Windows cannot say.
pub fn frame(handle: isize, (w, h): (f32, f32), scale: f32) -> (f64, f64) {
    let Some((r, _)) = cue_platform::normal_bounds(handle) else { return (0.0, 0.0) };
    let extra = |px: i32, dip: f32| (f64::from(px) / f64::from(scale) - f64::from(dip)).max(0.0);
    (extra(r.right - r.left, w), extra(r.bottom - r.top, h))
}

/// The window's normal bounds and its monitor's scale, as the settings keep them. Input: the window's handle. Return: the value, None when Windows cannot say.
pub fn remembered(handle: isize) -> Option<Value> {
    let (rect, _) = cue_platform::normal_bounds(handle)?;
    let (x, y) = centre(rect);
    let (_, scale) = cue_platform::display_at(x, y).or_else(|| cue_platform::work_area_of(handle))?;
    serde_json::to_value(Saved { rect, scale }).ok()
}

/// After a display change (a monitor unplugged, its resolution or scale changed) or a work-area change (the taskbar moved, shown or resized), moves the window back inside the work area of the monitor it is on, when it is where it is drawn (not minimized, maximized or snapped) and any of it is outside. Input: the window's handle.
pub fn refit(handle: isize) {
    let (Some((now, true)), Some((work, _))) = (cue_platform::normal_bounds(handle), cue_platform::work_area_of(handle)) else {
        return;
    };
    let fitted = bounds::clamp(now, work);
    if fitted != now {
        cue_platform::move_window(handle, fitted);
    }
}
