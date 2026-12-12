//! File: crates/cue-ui/src/kit/mod.rs
//! Purpose: The kit's public face: the components of the approved design (Artifact v19), each a GPUI element built from the typed tokens and the motion table, so a feature draws a button or a footer by naming it and never sets a size or colour of its own.
//! Contents: the modules and their re-exports.

mod button;
mod footer;
pub mod interact;
mod keycap;
mod layout;
mod notice;
mod popover;
mod recorder;
mod reset;
mod scroll;
mod search;
mod select;
mod shortcut;
mod style;
mod toggle;

pub use crate::glyphs::Icon;
pub use button::{Button, Kind};
pub use footer::{Action, Footer};
pub use interact::{click, emit, Click, Look, On};
pub use keycap::{Cap, Legend, Size};
pub use layout::{group, inline, list_row, page, rows, section, Row, LIST_HEIGHT};
pub use notice::Notice;
pub use recorder::Recorder;
pub use reset::Reset;
pub(crate) use scroll::scrollbar;
pub use scroll::{ScrollArea, SCROLLBAR_INSET, SCROLLBAR_W};
pub use search::search_well;
pub(crate) use select::{event_of, scrim};
pub use select::{Event as SelectEvent, Item, Select};
pub use shortcut::{Event as ShortcutEvent, Shortcut};
pub use style::{floating, BODY, HINT_WIDTH, SMALL, TITLE};
pub(crate) use style::{ring, shadow};
pub use toggle::Toggle;
