//! File: crates/cue-app/src/platform/mod.rs
//! Purpose: The few Win32 calls GPUI does not make for cue-gpui's windows and process; every OS call of cue-gpui lives here. Windows is the only backend: cue-gpui runs on Windows alone.
//! Contents: the public face of `win` (borderless, in_front, no_activate, raise, set_bounds, show) and of `instance` (Ask, Instance, claim, ask_quit, listen: one process per session).

#[cfg(windows)]
mod instance;
#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use instance::{ask_quit, claim, listen, Ask, Instance};
#[cfg(windows)]
pub use win::{borderless, in_front, no_activate, raise, set_bounds, show};
