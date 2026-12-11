//! File: dictionary/mod.rs
//! Purpose: The dictionary's pure rules, the same for both hosts: the window's lifecycle, how a window is named for its lookup and what a selection read means for a Lookup.
//! Contents: label — a window's label and the lookup it names; picked — what a read found (`Picked`, `meaning`); state — the lifecycle (`State`, `Session`, `Phase`, `Press`, `Mode`, `Download`).

pub mod label;
pub mod picked;
pub mod state;
