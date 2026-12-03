//! File: rules/mod.rs
//! Purpose: The pure part of the rules that route text events through exact actions: the rule shape, the match tests and the evaluation. No OS, no files; holding, storing and running the saved rules is `cue_lib`'s `rules`.
//! Contents: model — the rule shape; condition — the match tests; engine — compile and evaluate rules against a text event.

pub mod condition;
pub mod engine;
pub mod model;
