//! File: crates/cue-app/src/platform/mod.rs
//! Purpose: The few Win32 calls GPUI does not make for the dictionary windows; every OS call of cue-gpui lives here. `win` is the only backend: the experiment runs on Windows alone.
//! Contents: the public face of `win` (borderless, in_front, no_activate, raise, set_bounds).

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::{borderless, in_front, no_activate, raise, set_bounds};
