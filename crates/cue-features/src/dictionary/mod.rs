//! File: crates/cue-features/src/dictionary/mod.rs
//! Purpose: The dictionary feature's public face: what reaches the app from other threads (`events`), the one open in flight, the Lookup threads (`lookup`), the Search window's keyboard rules (`nav`) and its state (`search`). Typed commands go in (a press, a key, a typed query, an answer), typed effects and listings come out; no GPUI types.
//! Contents: the modules and their re-exports.

mod events;
mod lookup;
mod nav;
mod search;

pub use events::{begin, busy, cancel, finish, hooks, install, on_leave, send, set_card_up, Event};
pub use lookup::{open_search, start};
pub use nav::{matched, Effect, Key, Nav, Stage};
pub use search::{clip, Listing, SearchState};
