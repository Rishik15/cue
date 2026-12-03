//! File: crates/cue-ui/src/dictionary/mod.rs
//! Purpose: The dictionary views' public face: the window frame and surface sizes, the entry's view data and scroll step, the Card's content and the Search window's content with its view data and row intents.
//! Contents: the modules and their re-exports.

mod card;
mod entry;
mod search;
mod surface;

pub use card::card;
#[cfg(test)]
pub(crate) use entry::beyond;
pub use entry::{scroll_by, Block, Entry, Sense, NOTCH};
pub(crate) use search::list_fade;
pub use search::{reveal, search, Intent, OnIntent, Page, Preview, Results, Row, Search};
pub use surface::{fade_in, framed, Edge, CARD_MAX_H, CARD_W, MARGIN, SEARCH};
