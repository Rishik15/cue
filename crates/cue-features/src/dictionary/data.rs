//! File: crates/cue-features/src/dictionary/data.rs
//! Purpose: The dictionary's questions to the stored data, over the data folders given at start: the installed packs, the Search window's matches, a word's entry and Looked Up. Every read of a pack holds the gate's reading side (`cue_data::dictionary::catalog`); all of it waits on the disk.
//! Contents: DIRS / set_dirs — the data folders; book — the installed packs; search — the Search window's prefix matches; define — a word's entry; record — add a shown Entry to Looked Up; recent — the newest Looked Up words; tests.

use std::sync::OnceLock;

use cue_data::dictionary::book::{Book, Entry, Hit, HITS};
use cue_data::dictionary::catalog::{installed_in, reading};
use cue_data::dictionary::looked_up::{recent_with, record_with, words_conn_in, Recent, RECENT};
use cue_lib::host::Dirs;

/// The folders given at start; set once.
static DIRS: OnceLock<Dirs> = OnceLock::new();

/// Sets the data folders, once, before any Lookup. Input: the folders (`host::start`'s).
pub fn set_dirs(dirs: Dirs) {
    let _ = DIRS.set(dirs);
}

/// The installed packs as one Book, read under the pack gate's reading side. Return: the Book; empty before `set_dirs`.
pub fn book() -> Book {
    let _read = reading();
    Book::new(DIRS.get().map(|d| installed_in(&d.local)).unwrap_or_default())
}

/// The prefix matches of a typed query on a Search window's kept Book. Input: the Book and the query (untrusted: `Book::search` bounds it). Return: up to `HITS` matches; Err when a pack cannot be read.
pub fn search(book: &Book, query: &str) -> Result<Vec<Hit>, String> {
    let _read = reading();
    book.search(query, HITS)
}

/// The full entry of a word the user opened. Input: the Book and the word. Return: the entry, None when no pack has it; Err for a damaged pack.
pub fn define(book: &Book, word: &str) -> Result<Option<Entry>, String> {
    let _read = reading();
    book.lookup(word)
}

/// Adds an Entry the user was shown to Looked Up (a failure is logged). Input: the entry.
pub fn record(entry: &Entry) {
    let Some(dirs) = DIRS.get() else { return };
    record_with(|| words_conn_in(&dirs.data), entry);
}

/// The newest Looked Up words for the Search window. Return: the words, newest first; empty when none or unreadable.
pub fn recent() -> Vec<Recent> {
    let conn = DIRS.get().ok_or_else(|| String::from("no data folder")).and_then(|d| words_conn_in(&d.data));
    recent_with(conn, RECENT)
}

#[cfg(test)]
mod tests {
    use cue_data::dictionary::catalog::{root_in, DATABASE, PACKS};
    use cue_data::dictionary::pack::{Block, Sense};

    use super::{book, recent, record, set_dirs, Dirs, Entry, Recent};

    /// Before the folders are given there is no pack and no word; after, the packs are read from the local folder and Looked Up is kept in the data folder.
    #[test]
    fn packs_come_from_the_local_folder_and_words_from_the_data_folder() {
        let root = tempfile::tempdir().expect("dir");
        let (data, local) = (root.path().join("data"), root.path().join("local"));
        assert!(book().is_empty() && recent().is_empty());
        let pack = root_in(&local).join(PACKS[0].id);
        std::fs::create_dir_all(&pack).expect("folder");
        std::fs::write(pack.join(DATABASE), "").expect("database");
        set_dirs(Dirs { data: data.clone(), local: local.clone() });
        assert!(!book().is_empty());
        let senses = vec![Sense { gloss: "quiet".into(), example: None }];
        let block = Block { word: "calm".into(), pos: "adjective".into(), senses, synonyms: Vec::new() };
        record(&Entry { key: "calm".into(), language: "English".into(), pack: PACKS[0].id, blocks: vec![block] });
        assert_eq!(recent(), [Recent { word: "calm".into(), pos: "adjective".into() }]);
        assert!(data.join("words.db").is_file() && !local.join("words.db").exists());
    }
}
