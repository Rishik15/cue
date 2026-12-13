//! File: win/mod.rs
//! Purpose: Windows backend for `cue_platform`.
//! Contents: `monitor` (the monitor under a point, a window or the pointer, `work_area_of`, `display_at` and a window's `normal_bounds`), `theme` (system_uses_dark_theme, watch_dark_theme, animations_on), `topmost` (float_window / place_window / move_window / hide_window / allow_foreground), `front_watch` (in_front, watch_front, FrontWatch, roots, class_and_owner), `process` (end_with_parent, TiedChild, process_parents, ProcessExit, end_self), `pipe` (PipeServer, PipeEnd).

mod front_watch;
pub mod monitor;
mod pipe;
mod process;
mod theme;
mod topmost;

pub use front_watch::{class_and_owner, in_front, roots, watch as watch_front, FrontWatch};
pub use monitor::{display_at, normal_bounds, work_area_of};
pub use pipe::{PipeEnd, PipeServer};
pub use process::{end_self, end_with_parent, process_parents, ProcessExit, TiedChild};
pub use theme::{animations_on, system_uses_dark_theme, watch_dark_theme};
pub use topmost::{allow_foreground, float_window, hide_window, move_window, place_window};
