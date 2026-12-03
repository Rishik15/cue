//! File: crates/cue-domain/src/lib.rs
//! Purpose: cue-domain, Cue's pure rules shared by both hosts (the Tauri app's `cue_lib` and the GPUI port): no Tauri, no GPUI, no OS calls, no files.
//! Contents: actions — the exact text actions and the model actions' tasks (the model run itself is injected, `set_runner`); blur — the blur rule of ADR 0023 and which window has held the keyboard; geometry — the selection's place on the screen as values and its pure checks (`Rect`, `Geometry`, `Source`); placement — where a window opens beside its anchor; rules — the rule shape, match tests and evaluation; sanitize — removing characters that carry hidden meaning.

pub mod actions;
pub mod blur;
pub mod geometry;
pub mod placement;
pub mod rules;
pub mod sanitize;
