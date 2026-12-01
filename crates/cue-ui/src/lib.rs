//! File: crates/cue-ui/src/lib.rs
//! Purpose: cue-ui, the GPUI port's presentation: Cue's theme as typed colours and the dictionary views drawn from typed view data. Views take values and emit intents through callbacks; they never read files or settings, call cue_lib or Win32, or send app events.
//! Contents: theme — the Palette of a saved theme; dictionary — the surface, entry, Card and Search views; glyphs — the Search window's line icons (private).

pub mod dictionary;
mod glyphs;
pub mod theme;
