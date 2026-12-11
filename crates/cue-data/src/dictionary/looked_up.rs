//! File: dictionary/looked_up.rs
//! Purpose: Looked Up as both hosts use it: opening its file in the data folder, adding an Entry the user saw and the Recent words the Search window lists (the SQL is `words`).
//! Contents: RECENT — how many recent words the Search window lists; words_conn_in — open (and create) `words.db` in a data folder; row_of / record_with — add an Entry's first meaning; Recent / recent_with — the newest words; tests.

use std::path::Path;

use serde::Serialize;

use super::book::Entry;
use super::words;

/// How many recent words the empty search window lists.
pub const RECENT: usize = 8;

/// Opens the saved-words database in the data folder `dir`, creating the folder and the file on first use. Input: the folder. Return: the connection; Err says what could not be created.
pub fn words_conn_in(dir: &Path) -> Result<rusqlite::Connection, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Could not create the data folder: {e}"))?;
    words::open(&dir.join("words.db"))
}

/// The Looked Up row of an entry: its first meaning. Input: the entry and the time it was shown (Unix seconds). Return: the row, None when the entry has no meaning.
fn row_of(entry: &Entry, added: i64) -> Option<words::Saved> {
    let block = entry.blocks.first()?;
    let sense = block.senses.first()?;
    Some(words::Saved {
        id: 0,
        word: block.word.clone(),
        pos: block.pos.clone(),
        gloss: sense.gloss.clone(),
        example: sense.example.clone().unwrap_or_default(),
        language: entry.language.clone(),
        added,
    })
}

/// Writes a lookup to the Looked Up list (first meaning only) on the connection `open` gives; a failure is only logged. Input: what opens the connection (called only when the entry has a meaning) and the entry. Return: whether it was written.
pub fn record_with(open: impl FnOnce() -> Result<rusqlite::Connection, String>, entry: &Entry) -> bool {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let Some(row) = row_of(entry, now) else { return false };
    if let Err(e) = open().and_then(|mut conn| words::record(&mut conn, entry.pack, &entry.key, &row)) {
        cue_runtime::log::note(&format!("dictionary: {e}"));
        return false;
    }
    true
}

/// A word looked up before, as the search window lists it.
#[derive(Serialize, Debug, PartialEq)]
pub struct Recent {
    pub word: String,
    pub pos: String,
}

/// The newest looked-up words on a connection, newest first. Input: the connection (or why it could not be opened) and how many. Return: the words; empty when the list cannot be read.
pub fn recent_with(conn: Result<rusqlite::Connection, String>, limit: usize) -> Vec<Recent> {
    let Ok(rows) = conn.and_then(|conn| words::recent(&conn, limit)) else { return Vec::new() };
    rows.into_iter().map(|(word, pos)| Recent { word, pos }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An entry with only a key.
    fn entry(key: &str) -> Entry {
        Entry { key: key.into(), language: "en".into(), pack: "en", blocks: Vec::new() }
    }

    /// A row takes the first part of speech and first meaning of an entry and the given time; an entry with no meaning gives none.
    #[test]
    fn a_row_is_the_first_meaning_of_an_entry() {
        use crate::dictionary::pack::{Block, Sense};
        let sense = |gloss: &str, example: Option<&str>| Sense { gloss: gloss.into(), example: example.map(Into::into) };
        let block = |word: &str, senses| Block { word: word.into(), pos: "noun".into(), senses, synonyms: Vec::new() };
        let mut full = entry("calm");
        full.blocks =
            vec![block("calm", vec![sense("quiet", Some("a calm sea")), sense("still", None)]), block("calm", vec![sense("other", None)])];
        let row = row_of(&full, 42).expect("row");
        assert_eq!(
            (row.word.as_str(), row.gloss.as_str(), row.example.as_str(), row.language.as_str(), row.added),
            ("calm", "quiet", "a calm sea", "en", 42)
        );
        assert!(row_of(&entry("empty"), 1).is_none());
        full.blocks = vec![block("calm", Vec::new())];
        assert!(row_of(&full, 1).is_none());
    }
}
