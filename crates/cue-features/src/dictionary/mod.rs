//! File: crates/cue-features/src/dictionary/mod.rs
//! Purpose: The dictionary feature's public face: what reaches the app from other threads (`events`), the one open in flight, one Lookup from a press to what it shows (`flow`) and its threads (`lookup`), the stored data it and the windows read (`data`), the window as Cue knows it (`window`), and, for the process that shows it, the Search window's keyboard rules (`nav`) and its state (`search`). Typed commands go in (a press, a key, a typed query, an answer), typed effects and listings come out; no GPUI types.
//! Contents: the modules and their re-exports.

mod data;
mod events;
mod flow;
mod lookup;
mod nav;
mod search;
mod window;

pub use cue_domain::dictionary::state::Press as Action;
pub use data::{book, define, recent, record, search, set_dirs};
pub use events::{begin, cancel, finish, hooks, install, send, set_card_up, Event};
pub use flow::{capture, notice, Asked, Shown};
pub use lookup::{open_search, start};
pub use nav::{matched, Effect, Key, Nav, Stage};
pub use search::{clip, Listing, SearchState};
pub use window::Window;
