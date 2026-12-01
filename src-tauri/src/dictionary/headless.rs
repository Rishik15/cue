//! File: dictionary/headless.rs
//! Purpose: The dictionary for an executable with no Tauri app (the GPUI experiment `cue-gpui`): one Lookup from a press to what it shows, through the same selection read, decision (`decide`) and anchor (`anchor`, `placement`) as `flow`, and the Search window's questions, over the data folders given at start. It opens no window and shows no pill: the caller draws what it is handed and logs a Notice.
//! Contents: the re-exports (Book, Entry, Hit, fold_query, Block, Sense, Recent); Dirs / DIRS / set_dirs — the data folders; Shown — what a Lookup shows; Asked / capture — what is taken at the press, on the input thread; lookup — run one; open_search — the Search window at the pointer (the tray's Open Search), handing what it shows to the caller before the read's grace ends; anchored — what a decision shows on the anchor; book — the installed packs; HITS / search — the Search window's prefix matches; define — a word's entry; record — add a shown Entry to Looked Up; recent — the newest Looked Up words.

use std::path::PathBuf;
use std::sync::OnceLock;

use super::decide::{decide, Decision};
use super::lookup::{meaning, Picked};
use crate::input::{Press, Stop};
use crate::placement::{is_rtl, Anchor};
use crate::platform::{self, Target};

pub use super::book::{fold_query, Book, Entry, Hit};
pub use super::pack::{Block, Sense};
pub use super::saved::Recent;

/// The data folders: `data` holds the settings, the log and Looked Up (Cue's roaming app data folder), `local` the packs (its local app data folder).
pub struct Dirs {
    pub data: PathBuf,
    pub local: PathBuf,
}

/// The folders given at start; set once.
static DIRS: OnceLock<Dirs> = OnceLock::new();

/// How many matches the Search window lists, as `commands::HITS`.
pub const HITS: usize = 5;

/// Sets the data folders, once, before any Lookup. Input: the folders.
pub fn set_dirs(dirs: Dirs) {
    let _ = DIRS.set(dirs);
}

/// What a Lookup shows: the Card of a selected word on its anchor (with the reading direction of the selection), the Search window on its anchor (with the recent words and whether a pack is installed), a Notice, or nothing (cancelled, refused silently, or the user moved on). `source` is the window the shortcut was pressed in (0 for none, as the tray's Open Search): the caller checks it is still in front right before it shows a window, and a Card's click-away watch follows it.
pub enum Shown {
    Card { entry: Entry, anchor: Anchor, rtl: bool, source: isize },
    Search { anchor: Anchor, recent: Vec<Recent>, pack: bool, source: isize },
    Notice(String),
    Nothing,
}

/// What is taken at a press, on the input thread before any other work is queued (as `dictionary::on_press`): the press, the window in front then and the question where its selection is.
pub struct Asked {
    pub press: Press,
    target: Target,
    place: crate::anchor::Pending,
}

/// Takes the press target and starts the anchor question at once, so a switch to another app while the press waits in a queue does not change what is read. Call it on the input thread at the press. Input: the press. Return: what was taken.
pub fn capture(press: Press) -> Asked {
    let target = platform::press_target();
    let place = crate::anchor::start(&target, press.at);
    Asked { press, target, place }
}

/// Runs one Lookup on the calling thread (a worker: the read waits for the app): reads the selection of the window captured at the press, and decides what it shows unless it was cancelled or that window left the front. `show` gets the outcome before the read's grace ends (that wait, up to 1 s, puts the user's clipboard back over a late copy). Input: what was taken at the press, the cancel (atomics only) and what to do with the outcome.
pub fn lookup(asked: Asked, cancel: &dyn Fn() -> Option<Stop>, show: impl FnOnce(Shown)) {
    let Asked { press, target, place } = asked;
    let target = Target { menu_open: platform::menu_open_at_press(&press), ..target };
    let (read, grace) = platform::read(&target, press, cancel);
    let shown = match meaning(read) {
        (_, Some(pill)) => Shown::Notice(pill.into()),
        (Picked::Stop, None) => Shown::Nothing,
        (_, None) if cancel().is_some() || !platform::in_front(target.window) => Shown::Nothing,
        (Picked::Word(text), None) => anchored(decide(Some(text), &book()), place, target.window),
        (Picked::Nothing, None) => anchored(decide(None::<String>, &book()), place, target.window),
    };
    show(shown);
    drop(grace);
}

/// The Search window beside the pointer, with no selection read (the tray's Open Search). Return: the outcome; a Notice when no monitor is known.
pub fn open_search() -> Shown {
    let place = crate::placement::anchor(platform::pointer_geometry(), 0, None);
    place.map_or_else(
        || Shown::Notice("Could not find the screen".into()),
        |anchor| Shown::Search { anchor, recent: recent(), pack: !book().is_empty(), source: 0 },
    )
}

/// What a decision shows on the anchor asked at the press. Input: the decision, the anchor question and the window the shortcut was pressed in. Return: the outcome; a Notice when no monitor is known.
fn anchored(decision: Decision<String>, place: crate::anchor::Pending, source: isize) -> Shown {
    let screen = || Shown::Notice("Could not find the screen".into());
    match decision {
        Decision::Card(text, entry) => place.take().map_or_else(screen, |anchor| Shown::Card { entry, anchor, rtl: is_rtl(&text), source }),
        Decision::Search => {
            place.take().map_or_else(screen, |anchor| Shown::Search { anchor, recent: recent(), pack: !book().is_empty(), source })
        }
        Decision::Notice(text) | Decision::Failed(text) => Shown::Notice(text),
    }
}

/// The installed packs as one Book, read under the pack gate's reading side. Return: the Book; empty before `set_dirs`.
pub fn book() -> Book {
    let _read = super::catalog::reading();
    Book::new(DIRS.get().map(|d| super::catalog::installed_in(&d.local)).unwrap_or_default())
}

/// The prefix matches of a typed query on a Search window's kept Book. Input: the Book and the query (untrusted: `Book::search` bounds it). Return: up to `HITS` matches; Err when a pack cannot be read.
pub fn search(book: &Book, query: &str) -> Result<Vec<Hit>, String> {
    let _read = super::catalog::reading();
    book.search(query, HITS)
}

/// The full entry of a word the user opened. Input: the Book and the word. Return: the entry, None when no pack has it; Err for a damaged pack.
pub fn define(book: &Book, word: &str) -> Result<Option<Entry>, String> {
    let _read = super::catalog::reading();
    book.lookup(word)
}

/// Adds an Entry the user was shown to Looked Up (a failure is logged). Input: the entry.
pub fn record(entry: &Entry) {
    let Some(dirs) = DIRS.get() else { return };
    super::saved::record_with(|| super::saved::words_conn_in(&dirs.data), entry);
}

/// The newest Looked Up words for the Search window. Return: the words, newest first; empty when none or unreadable.
fn recent() -> Vec<Recent> {
    let conn = DIRS.get().ok_or_else(|| String::from("no data folder")).and_then(|d| super::saved::words_conn_in(&d.data));
    super::saved::recent_with(conn, super::open::RECENT)
}
