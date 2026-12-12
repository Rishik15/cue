//! File: crates/cue-features/src/settings/find.rs
//! Purpose: The sidebar's search as the Tauri window runs it (`src/ui/Sidebar.tsx`): the query, the highlighted result (back to the first whenever the query changes), the arrows that move it within the results without wrapping, Enter that opens it and empties the search, and Escape that empties it.
//! Contents: Key — a key the search reads; Outcome — what a key did; Pick — a result to open; Find — the query and the highlight; tests.

use super::index::{picks, search, Group, Page};

/// A key the search field reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Enter,
    Escape,
}

/// A result to open: its page and, for a setting, its row's id.
pub type Pick = (&'static str, Option<&'static str>);

/// What a key did: nothing for the owner, empty the field, or open a result (the field is emptied too).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Nothing,
    Clear,
    Open(Pick),
}

/// The query and the highlighted result's index.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Find {
    pub query: String,
    pub at: usize,
}

impl Find {
    /// The field changed: the new query, the first result highlighted. Input: the query.
    pub fn typed(&mut self, query: String) {
        self.query = query;
        self.at = 0;
    }

    /// Whether the results show in place of the page list: there is a query. Return: the answer.
    pub fn querying(&self) -> bool {
        !self.query.trim().is_empty()
    }

    /// The results over the pages there are. Input: the pages. Return: the groups.
    pub fn groups(&self, pages: &[Page]) -> Vec<Group> {
        search(&self.query, pages)
    }

    /// One key: Up and Down move the highlight within the results, Enter opens the highlighted one and Escape empties the field; either empties the search. Inputs: the key and the pages. Return: what it did.
    pub fn key(&mut self, key: Key, pages: &[Page]) -> Outcome {
        let picks = picks(&self.groups(pages));
        match key {
            Key::Up => self.at = self.at.saturating_sub(1),
            Key::Down => self.at = (self.at + 1).min(picks.len().saturating_sub(1)),
            Key::Enter => return picks.get(self.at).map_or(Outcome::Nothing, |pick| self.open(*pick)),
            Key::Escape => {
                self.typed(String::new());
                return Outcome::Clear;
            }
        }
        Outcome::Nothing
    }

    /// A result was chosen: the search empties and it opens. Input: the result. Return: the outcome.
    pub fn open(&mut self, pick: Pick) -> Outcome {
        self.typed(String::new());
        Outcome::Open(pick)
    }
}

#[cfg(test)]
mod tests {
    use super::{Find, Key, Outcome};
    use crate::settings::index::Page;

    const PAGES: &[Page] = &[Page { id: "general", label: "General" }];

    /// The arrows stop at the ends, typing goes back to the first result, Enter opens the highlighted one and empties the search, Escape empties it, and Enter with nothing found does nothing.
    #[test]
    fn keys_walk_and_open_the_results() {
        let mut f = Find::default();
        f.typed("mo".into());
        f.key(Key::Up, PAGES);
        assert_eq!(f.at, 0);
        for _ in 0..5 {
            f.key(Key::Down, PAGES);
        }
        assert_eq!(f.at, 2);
        f.typed("mod".into());
        assert_eq!(f.at, 0);
        f.key(Key::Down, PAGES);
        assert_eq!(f.key(Key::Enter, PAGES), Outcome::Open(("general", Some("appearance-mode"))));
        assert!(!f.querying());
        f.typed("zzz".into());
        assert_eq!(f.key(Key::Enter, PAGES), Outcome::Nothing);
        assert_eq!((f.key(Key::Escape, PAGES), f.query.as_str()), (Outcome::Clear, ""));
    }
}
