//! File: crates/cue-ui/src/lib.rs
//! Purpose: cue-ui, the GPUI port's presentation: Cue's theme as typed colours and the dictionary views drawn from typed view data. Views take values and emit intents through callbacks; they never read files or settings, call cue_lib or Win32, or send app events.
//! Contents: theme — the Palette of a saved theme; tokens — every kit colour; motion — the kit's durations and curves; state — the kit's behaviour with no drawing; kit — the components; settings — the Settings window's grid, skin, shell and controls; dictionary — the surface, entry, Card and Search views; glyphs — the line icons (private).

pub mod dictionary;
mod glyphs;
pub mod kit;
pub mod motion;
pub mod settings;
pub mod state;
pub mod theme;
pub mod tokens;
