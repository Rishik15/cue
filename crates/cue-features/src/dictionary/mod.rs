//! File: crates/cue-features/src/dictionary/mod.rs
//! Purpose: The dictionary feature's public face: what reaches the app from other threads (`events`), the one open in flight, the Lookup threads (`lookup`), the window as Cue knows it (`window`), and, for the process that shows it, the Search window's keyboard rules (`nav`) and its state (`search`). Typed commands go in (a press, a key, a typed query, an answer), typed effects and listings come out; no GPUI types.
//! Contents: the modules and their re-exports.

mod events;
mod lookup;
mod nav;
mod search;
mod window;

pub use events::{begin, cancel, finish, hooks, install, send, set_card_up, Event};
pub use lookup::{open_search, start};
pub use nav::{matched, Effect, Key, Nav, Stage};
pub use search::{clip, Listing, SearchState};
pub use window::Window;
