//! File: crates/cue-runtime/src/lib.rs
//! Purpose: cue-runtime, the thread and logging primitives both hosts (the Tauri app's `cue_lib` and the GPUI port) run on: no Tauri, no GPUI.
//! Contents: lock — the poison-tolerant lock and wait policy; log — the activity log (`cue.log`) writer; guard — the panic hook, caught named threads and busy-flag release.

pub mod guard;
pub mod lock;
pub mod log;
