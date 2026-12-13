//! File: crates/cue-app/src/platform/mod.rs
//! Purpose: The few Win32 calls GPUI does not make for cue-gpui's windows and process that cue_platform and cue_lib do not already make (those are called with `handle`); every other OS call of cue-gpui lives here. Windows is the only backend: cue-gpui runs on Windows alone; tests, whose windows have no Win32 handle, get `win`'s twin `stub`.
//! Contents: the public face of `win` or, in tests, `stub` (borderless, disable, fade, frame, handle, no_activate, on_work_area, opaque, show) and of `instance` (Ask, Instance, claim, ask, listen: one process per session).

#[cfg(windows)]
mod instance;
#[cfg(test)]
pub mod stub;
#[cfg(all(windows, not(test)))]
mod win;
#[cfg(windows)]
pub use instance::{ask, claim, listen, Ask, Instance};
#[cfg(test)]
pub use stub::{borderless, disable, fade, frame, handle, no_activate, on_work_area, opaque, show};
#[cfg(all(windows, not(test)))]
pub use win::{borderless, disable, fade, frame, handle, no_activate, on_work_area, opaque, show};
