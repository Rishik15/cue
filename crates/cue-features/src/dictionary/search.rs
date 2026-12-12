//! File: crates/cue-features/src/dictionary/search.rs
//! Purpose: The Search window's state without GPUI: the keyboard rules (`nav`), the recent words, whether a pack is installed and the last search answer, kept only for the query on screen; what the results stage lists follows from it (`listing`). The app owns the field, the scroll and the threads, and feeds this state what was typed and what came back.
//! Contents: MAX_QUERY / clip — the query cut to its longest; Found / answer — a query's answer, kept only for the query on screen; Listing — what the results stage shows; SearchState — new, typed, searched, querying, matches, rows, words, no_match, listing, preview, item; tests.

use cue_data::dictionary::book::{fold_query, Hit};
use cue_data::dictionary::looked_up::Recent;

use super::nav::Nav;

/// The longest query the field keeps, in characters (`book::MAX_QUERY`).
const MAX_QUERY: usize = 48;

/// The query cut to its longest (`MAX_QUERY` characters). Input: the field's text. Return: the cut text, None when it fits.
pub fn clip(value: &str) -> Option<String> {
    (value.chars().count() > MAX_QUERY).then(|| value.chars().take(MAX_QUERY).collect())
}

/// What the matches of a query were: the query they answer, the matches, and why there are none when a pack could not be read.
#[derive(Default)]
struct Found {
    query: String,
    hits: Vec<Hit>,
    problem: String,
}

/// A search's answer as kept: only when it is for the query on screen, success or failure alike, so a late answer for older text never replaces the newer one. Input: the query on screen, the query searched and its result. Return: what to keep, None for a late answer.
fn answer(on_screen: &str, query: String, result: Result<Vec<Hit>, String>) -> Option<Found> {
    if query != on_screen {
        return None;
    }
    Some(match result {
        Ok(hits) => Found { query, hits, problem: String::new() },
        Err(problem) => Found { query, hits: Vec::new(), problem },
    })
}

/// What the results stage shows: the no-pack note, the no-match note for the trimmed query, a blank while the first answer is out, the prompt to type, why a pack could not be read, or the rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listing<'a> {
    NoPack,
    NoMatch(&'a str),
    Waiting,
    Prompt,
    Problem(&'a str),
    Rows,
}

/// The Search window's state: the rules, the recent words, whether a pack is installed and the answer kept for the query on screen.
pub struct SearchState {
    pub nav: Nav,
    pub recent: Vec<Recent>,
    pub pack: bool,
    found: Found,
}

impl SearchState {
    /// An empty field over the recent words. Input: the recent words and whether a pack is installed. Return: the state.
    pub fn new(recent: Vec<Recent>, pack: bool) -> Self {
        SearchState { nav: Nav::default(), recent, pack, found: Found::default() }
    }

    /// The field's text changed: the rules start again on the first row. Input: the text (already clipped).
    pub fn typed(&mut self, value: String) {
        self.nav.typed(value);
    }

    /// Keeps a search's answer when it is for the query on screen. Input: the query searched and its matches or why the pack could not be read. Return: whether it was kept.
    pub fn searched(&mut self, query: String, result: Result<Vec<Hit>, String>) -> bool {
        let Some(found) = answer(&self.nav.query, query, result) else {
            return false;
        };
        self.found = found;
        true
    }

    /// Whether something is typed. Return: the answer.
    pub fn querying(&self) -> bool {
        !self.nav.query.trim().is_empty()
    }

    /// The matches to show for the query on screen: the answer when it is for this query, else the previous answer's matches this query still starts, so typing on never blanks the list. Return: the matches.
    pub fn matches(&self) -> Vec<&Hit> {
        if !self.querying() {
            return Vec::new();
        }
        let prefix = fold_query(&self.nav.query);
        let same = self.found.query == self.nav.query;
        self.found.hits.iter().filter(|h| same || h.key.starts_with(&prefix)).collect()
    }

    /// The listed rows as word and part of speech: the matches while something is typed, else the recent words. Return: the rows.
    pub fn rows(&self) -> Vec<(String, String)> {
        if self.querying() {
            return self.matches().into_iter().map(|h| (h.word.clone(), h.pos.clone())).collect();
        }
        self.recent.iter().map(|r| (r.word.clone(), r.pos.clone())).collect()
    }

    /// What each listed row opens, for the rules: a match's pack key (as `useLookup.ts` lists `h.key`), a recent word as written. Return: the words.
    pub fn words(&self) -> Vec<String> {
        if self.querying() {
            return self.matches().into_iter().map(|h| h.key.clone()).collect();
        }
        self.recent.iter().map(|r| r.word.clone()).collect()
    }

    /// Whether the answer for the query on screen came back empty. Return: the answer.
    fn no_match(&self) -> bool {
        self.querying() && self.found.query == self.nav.query && self.found.hits.is_empty() && self.found.problem.is_empty()
    }

    /// What the results stage shows, in order: no pack, no match, a blank while the first answer is out, the prompt (or why a pack could not be read) when nothing is listed, else the rows. Return: the listing.
    pub fn listing(&self) -> Listing<'_> {
        if !self.pack {
            return Listing::NoPack;
        }
        if self.no_match() {
            return Listing::NoMatch(self.nav.query.trim());
        }
        if !self.rows().is_empty() {
            return Listing::Rows;
        }
        if self.querying() && self.found.query != self.nav.query {
            return Listing::Waiting;
        }
        if self.found.problem.is_empty() {
            Listing::Prompt
        } else {
            Listing::Problem(&self.found.problem)
        }
    }

    /// The highlighted match, previewed under the rows while something is typed. Return: the match, None on the recent words.
    pub fn preview(&self) -> Option<&Hit> {
        self.matches().get(self.nav.sel).copied()
    }

    /// The highlighted row's item in the results column, which holds the "Recent" label first when the recent words are listed. Return: the index.
    pub fn item(&self) -> usize {
        self.nav.sel + usize::from(!self.querying())
    }
}

#[cfg(test)]
mod tests {
    use super::{answer, clip, Hit, Listing, Recent, SearchState, MAX_QUERY};

    /// A match for a word.
    fn hit(word: &str) -> Hit {
        Hit { key: word.into(), word: word.into(), pos: "noun".into(), gloss: "a meaning".into() }
    }

    /// A newer query's matches arrive, then an older query's failure: the failure is dropped and the matches stay; the failure of the query on screen is kept with that query.
    #[test]
    fn late_failure_keeps_newer_matches() {
        let kept = answer("sere", "sere".into(), Ok(Vec::new()));
        assert_eq!(kept.as_ref().map(|f| f.query.as_str()), Some("sere"));
        assert!(answer("sere", "s\u{0}".into(), Err("bad query".into())).is_none());
        assert!(answer("sere", "ser".into(), Ok(Vec::new())).is_none());
        let failed = answer("sere", "sere".into(), Err("damaged pack".into()));
        assert_eq!(failed.map(|f| (f.query, f.problem)), Some(("sere".into(), "damaged pack".into())));
    }

    /// A paste past the longest query is cut to it by characters (not bytes), and text that fits is left alone.
    #[test]
    fn long_paste_is_cut_by_characters() {
        let long = "é".repeat(MAX_QUERY + 5);
        assert_eq!(clip(&long).map(|c| c.chars().count()), Some(MAX_QUERY));
        assert_eq!(clip(&"a".repeat(MAX_QUERY)), None);
    }

    /// The listing follows the state: no pack first; the prompt with nothing typed or recent; a blank while the first answer is out; the rows, kept while typing on; no match for an empty answer; a failure's reason.
    #[test]
    fn listing_follows_the_state() {
        assert_eq!(SearchState::new(Vec::new(), false).listing(), Listing::NoPack);
        let mut s = SearchState::new(Vec::new(), true);
        assert_eq!(s.listing(), Listing::Prompt);
        s.typed("ser".into());
        assert_eq!(s.listing(), Listing::Waiting);
        assert!(s.searched("ser".into(), Ok(vec![hit("serene")])));
        assert_eq!((s.listing(), s.preview().map(|h| h.word.as_str())), (Listing::Rows, Some("serene")));
        s.typed("sere".into());
        assert_eq!(s.listing(), Listing::Rows);
        s.typed("serx ".into());
        s.searched("serx ".into(), Ok(Vec::new()));
        assert_eq!(s.listing(), Listing::NoMatch("serx"));
        s.searched("serx ".into(), Err("damaged pack".into()));
        assert_eq!(s.listing(), Listing::Problem("damaged pack"));
    }

    /// On the recent words the "Recent" label is the column's first item, so the highlighted row is one further down; while typing it is not.
    #[test]
    fn the_recent_label_shifts_the_row_item() {
        let mut s = SearchState::new(vec![Recent { word: "calm".into(), pos: "adjective".into() }], true);
        assert_eq!((s.item(), s.listing(), s.preview().is_none()), (1, Listing::Rows, true));
        s.typed("c".into());
        assert_eq!(s.item(), 0);
    }

    /// A listed match opens by its pack key, as Tauri's rows do: query "a" lists "A & A" and Enter on it asks for "a & a"; recent words open as written.
    #[test]
    fn a_match_opens_by_its_key() {
        let mut s = SearchState::new(vec![Recent { word: "Calm".into(), pos: "adjective".into() }], true);
        assert_eq!(s.words(), ["Calm"]);
        s.typed("a".into());
        let amp = Hit { key: "a & a".into(), word: "A & A".into(), pos: "noun".into(), gloss: "a meaning".into() };
        s.searched("a".into(), Ok(vec![hit("a"), amp]));
        assert_eq!((s.rows()[1].0.as_str(), s.words()), ("A & A", vec!["a".to_string(), "a & a".into()]));
    }
}
