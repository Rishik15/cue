//! File: crates/cue-process/src/lib.rs
//! Purpose: cue-process, how Cue runs a part of itself as a child process (the disposable speech worker, ADR 0002, and the warm window process): the pieces both share, and the surface protocol of the windows. No Tauri, no GPUI.
//! Contents: child — a started, tied child and its end; frame — length-prefixed blocks with a size cap; queue — the bounded queue to a pipe's writer thread; surface — the window process and its windows, both sides.

pub mod child;
pub mod frame;
pub mod queue;
pub mod surface;
