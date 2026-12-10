//! File: win/mod.rs
//! Purpose: Windows backend for `cue_platform`.
//! Contents: `monitor` (the monitor under a point, a window or the pointer, and `work_area_of`), `theme` (system_uses_dark_theme), `topmost` (float_window / place_window / hide_window), `front_watch` (in_front, watch_front, FrontWatch, roots, class_and_owner), `process` (end_with_parent, spawn_suspended, tie_and_resume, process_parents, ProcessExit, end_self), `pipe` (PipeServer, PipeEnd).

mod front_watch;
pub mod monitor;
mod pipe;
mod process;
mod theme;
mod topmost;

pub use front_watch::{class_and_owner, in_front, roots, watch as watch_front, FrontWatch};
pub use monitor::work_area_of;
pub use pipe::{PipeEnd, PipeServer};
pub use process::{end_self, end_with_parent, process_parents, spawn_suspended, tie_and_resume, ProcessExit};
pub use theme::system_uses_dark_theme;
pub use topmost::{float_window, hide_window, place_window};
