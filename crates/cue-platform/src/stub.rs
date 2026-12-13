//! File: stub.rs
//! Purpose: Placeholder backend for non-Windows targets (macOS comes later); every call is a harmless no-op, except the child process and pipe twins (`stub/`), which work so cue-process is tested on Linux too.
//! Contents: the same surface as `win`: work_area_of / display_at / normal_bounds, FrontWatch / in_front / roots / class_and_owner / watch_front, system_uses_dark_theme / watch_dark_theme, animations_on, float_window / place_window / move_window / hide_window / allow_foreground, end_with_parent / TiedChild / ProcessExit / end_self (`stub/process.rs`), PipeServer / PipeEnd (`stub/pipe.rs`).

mod pipe;
mod process;

pub use pipe::{PipeEnd, PipeServer};
pub use process::{end_self, end_with_parent, ProcessExit, TiedChild};

use cue_domain::geometry::Rect;

/// Twin of the Windows `work_area_of`: no monitor is known here.
pub fn work_area_of(_handle: isize) -> Option<(Rect, f32)> {
    None
}

/// Twin of the Windows `display_at`: no monitor is known here.
pub fn display_at(_x: i32, _y: i32) -> Option<(Rect, f32)> {
    None
}

/// Twin of the Windows `normal_bounds`: there is no window to read.
pub fn normal_bounds(_window: isize) -> Option<(Rect, bool)> {
    None
}

/// Twin of the Windows `FrontWatch`: holds nothing.
pub struct FrontWatch;

/// Twin of the Windows `in_front`: there is no foreground to lose, so the word's window always counts as in front.
pub fn in_front(_window: isize) -> bool {
    true
}

/// Twin of the Windows `roots`: no window has a root, so both are 0.
pub fn roots(_window: isize) -> (isize, isize) {
    (0, 0)
}

/// Twin of the Windows `class_and_owner`: no window has a class or an owner.
pub fn class_and_owner(_window: isize) -> (String, bool) {
    (String::new(), false)
}

/// Twin of the Windows `watch_front`: nothing is watched, so no window may be shown.
pub fn watch_front(_id: u64, _bounds: Rect, _source: isize, _on_leave: fn(u64)) -> Option<FrontWatch> {
    None
}

/// Twin of the Windows `system_uses_dark_theme`: false.
pub fn system_uses_dark_theme() -> bool {
    false
}

/// Twin of the Windows `animations_on`: true.
pub fn animations_on() -> bool {
    true
}

/// Twin of the Windows `watch_dark_theme`: nothing changes here, so it never calls back.
pub fn watch_dark_theme(_on_change: fn()) {}

/// Twin of the Windows `float_window`: the window is left alone.
pub fn float_window(_window: isize) {}

/// Twin of the Windows `place_window`: the window is left alone.
pub fn place_window(_window: isize, _bounds: Rect) {}

/// Twin of the Windows `move_window`: the window is left alone.
pub fn move_window(_window: isize, _bounds: Rect) {}

/// Twin of the Windows `hide_window`: the window is left alone.
pub fn hide_window(_window: isize) {}

/// Twin of the Windows `allow_foreground`: there is no foreground to give.
pub fn allow_foreground(_pid: u32) -> Result<(), String> {
    Ok(())
}
