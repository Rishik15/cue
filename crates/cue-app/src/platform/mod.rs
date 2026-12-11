//! File: crates/cue-app/src/platform/mod.rs
//! Purpose: The few Win32 calls GPUI does not make for cue-gpui's windows and process that cue_platform and cue_lib do not already make (those are called with `handle`); every other OS call of cue-gpui lives here. Windows is the only backend: cue-gpui runs on Windows alone.
//! Contents: the public face of `win` (borderless, disable, fade, handle, no_activate, show) and of `instance` (Ask, Instance, claim, ask, listen: one process per session).

#[cfg(windows)]
mod instance;
#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use instance::{ask, claim, listen, Ask, Instance};
#[cfg(windows)]
pub use win::{borderless, disable, fade, handle, no_activate, show};
