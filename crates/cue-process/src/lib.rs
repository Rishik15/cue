//! File: crates/cue-process/src/lib.rs
//! Purpose: cue-process, how Cue runs a part of itself as a disposable child process (ADR 0002, ADR 0034): the pieces the speech worker and the window processes share, and the surface protocol of the windows. No Tauri, no GPUI.
//! Contents: child — a started, tied child and its end; frame — length-prefixed blocks with a size cap; queue — the bounded queue to a pipe's writer thread; surface — one window in its own process, both sides.

pub mod child;
pub mod frame;
pub mod queue;
pub mod surface;
