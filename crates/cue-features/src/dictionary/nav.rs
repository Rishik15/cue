//! File: crates/cue-features/src/dictionary/nav.rs
//! Purpose: The Search window's keyboard and stage rules as pure functions, ported from `src/lookup/nav.ts` so both windows behave alike: which row is highlighted, when Enter opens an entry, what Escape does at each stage, and how many letters of a word the query matched (for the bold letters).
//! Contents: Key — the keys the rules see; Stage; Nav — the state; Effect; Nav::typed — the query changed; Nav::pick — a row chosen by the pointer; Nav::press — a key at a stage; Nav::answers — whether an entry's reply is for the page open; matched — the letters a query covers; tests.

use cue_data::dictionary::book::fold_query;

/// The keys the rules handle; every other key is the field's or the entry's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Enter,
    Escape,
}

/// The window's two stages: the field with its results, and one word's full entry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Typing,
    Entry,
}

/// What the rules keep: the query (kept while an entry is open, so Escape returns to it), the highlighted row, the stage, and the number of the last entry asked for (never reused, so a late reply for an earlier entry is known).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Nav {
    pub query: String,
    pub sel: usize,
    pub stage: Stage,
    pub asked: u64,
}

/// What the window does after a key: nothing, open a word's entry, or close.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    Define(String),
    Close,
}

impl Nav {
    /// The query changed (typed, pasted, cleared): back to the results on the first row. Input: the new text.
    pub fn typed(&mut self, query: String) {
        *self = Nav { query, sel: 0, stage: Stage::Typing, asked: self.asked };
    }

    /// A row chosen with the pointer opens its word as a new entry number (`asked`). Input: the row and the listed words. Return: the effect; nothing for a row that is not listed.
    pub fn pick(&mut self, row: usize, rows: &[String]) -> Effect {
        let Some(word) = rows.get(row) else {
            return Effect::None;
        };
        self.sel = row;
        self.stage = Stage::Entry;
        self.asked += 1;
        Effect::Define(word.clone())
    }

    /// Whether the reply for entry number `asked` is for the entry page open now (not one stepped back from or replaced). Input: the number. Return: the answer.
    pub fn answers(&self, asked: u64) -> bool {
        self.stage == Stage::Entry && self.asked == asked
    }

    /// What a key does: Down and Up move the highlight in the results, Enter opens the highlighted word's entry, Escape goes back from an entry to the results and from the results closes. Input: the key and the listed words (recent words or matches). Return: the effect.
    pub fn press(&mut self, key: Key, rows: &[String]) -> Effect {
        match (key, self.stage) {
            (Key::Escape, Stage::Entry) => self.stage = Stage::Typing,
            (Key::Escape, Stage::Typing) => return Effect::Close,
            (_, Stage::Entry) => {}
            (Key::Down, _) => self.sel = (self.sel + 1).min(rows.len().saturating_sub(1)),
            (Key::Up, _) => self.sel = self.sel.saturating_sub(1),
            (Key::Enter, _) => return self.pick(self.sel, rows),
        }
        Effect::None
    }
}

/// How many leading characters of a word as written the query covers, folded as the search folds (case, curly apostrophes, runs of white space), so the bold letters are the match the search made. Input: the word and the query. Return: the count, 0 when the word does not start with the query.
pub fn matched(word: &str, query: &str) -> usize {
    let prefix = fold_query(query);
    if prefix.is_empty() {
        return 0;
    }
    let mut head = String::new();
    for (i, c) in word.chars().enumerate() {
        head.push(c);
        let folded = fold_query(&head);
        if folded == prefix {
            return i + 1;
        }
        if !prefix.starts_with(&folded) {
            return 0;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::{matched, Effect, Key, Nav, Stage};

    /// Two listed words.
    fn rows() -> Vec<String> {
        vec!["serene".into(), "serenity".into()]
    }

    /// The rules with `query` typed. Input: the query. Return: the state.
    fn typed(query: &str) -> Nav {
        let mut nav = Nav::default();
        nav.typed(query.into());
        nav
    }

    /// Down and Up move the highlight and stop at the ends; Enter opens the highlighted word.
    #[test]
    fn arrows_move_and_enter_opens() {
        let mut nav = typed("ser");
        assert_eq!(nav.press(Key::Up, &rows()), Effect::None);
        assert_eq!(nav.sel, 0);
        nav.press(Key::Down, &rows());
        nav.press(Key::Down, &rows());
        assert_eq!(nav.sel, 1);
        assert_eq!(nav.press(Key::Enter, &rows()), Effect::Define("serenity".into()));
        assert_eq!(nav.stage, Stage::Entry);
    }

    /// Escape goes back from an entry with the query kept, then closes; keys do nothing on an entry and Enter with no rows opens nothing.
    #[test]
    fn escape_steps_back_then_closes() {
        let mut nav = typed("ser");
        nav.pick(0, &rows());
        assert_eq!(nav.press(Key::Down, &rows()), Effect::None);
        assert_eq!(nav.press(Key::Escape, &rows()), Effect::None);
        assert_eq!((nav.stage, nav.query.as_str()), (Stage::Typing, "ser"));
        assert_eq!(nav.press(Key::Escape, &rows()), Effect::Close);
        assert_eq!(typed("x").press(Key::Enter, &[]), Effect::None);
    }

    /// Open A, step back, type, open B: A's late reply is not for B's page, B's is; after stepping back from B neither is.
    #[test]
    fn late_entry_reply_is_refused() {
        let mut nav = typed("ser");
        nav.pick(0, &rows());
        let a = nav.asked;
        nav.press(Key::Escape, &rows());
        nav.typed("seren".into());
        nav.pick(1, &rows());
        let b = nav.asked;
        assert!(!nav.answers(a));
        assert!(nav.answers(b));
        nav.press(Key::Escape, &rows());
        assert!(!nav.answers(b));
    }

    /// The bold letters follow the search's folding: case, curly apostrophes and white space runs; a word the query does not start is not bold.
    #[test]
    fn matched_letters_fold_like_the_search() {
        assert_eq!(matched("Serene", "ser"), 3);
        assert_eq!(matched("don't", "don\u{2019}"), 4);
        assert_eq!(matched("ice  cream", "ice c"), 6);
        assert_eq!(matched("calm", "ser"), 0);
        assert_eq!(matched("calm", ""), 0);
    }
}
