//! File: crates/cue-domain/src/lib.rs
//! Purpose: cue-domain, Cue's pure rules shared by both hosts (the Tauri app's `cue_lib` and the GPUI port): no Tauri, no GPUI, no OS calls, no files.
//! Contents: actions — the exact text actions and the model actions' tasks (the model run itself is injected, `set_runner`); blur — the blur rule of ADR 0023 and which window has held the keyboard; bounds — where a resizable window opens: centred, or its saved bounds clamped into a work area; dictionary — the dictionary window's lifecycle and what a selection read means for a Lookup; geometry — the selection's place on the screen as values and its pure checks (`Rect`, `Geometry`, `Source`); placement — where a window opens beside its anchor; rules — the rule shape, match tests and evaluation; sanitize — removing characters that carry hidden meaning; selection — where a selection is, what reading it found and why it found nothing (`Target`, `Read`, `Refusal`, `Stop`).

pub mod actions;
pub mod blur;
pub mod bounds;
pub mod dictionary;
pub mod geometry;
pub mod placement;
pub mod rules;
pub mod sanitize;
pub mod selection;
