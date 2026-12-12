//! File: crates/cue-features/src/settings/nav.rs
//! Purpose: The settings window's page history behind the header's back and forward arrows, as the Tauri window keeps it (`src/nav.ts`): opening a page drops whatever was ahead of the current one, back and forward move through it, and opening the page already open adds nothing. shortcut: a page's sub-view (the rule editor, `openDetail` / `closeDetail`) is not ported yet, as no GPUI page has one; port it with the first page that does.
//! Contents: History — the pages visited and where the window is among them; tests.

/// The pages visited, in order, and the index of the one open; it always holds at least the first page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct History {
    stack: Vec<&'static str>,
    at: usize,
}

impl History {
    /// A history that holds only the first page. Input: its id. Return: the history.
    pub fn new(first: &'static str) -> Self {
        History { stack: vec![first], at: 0 }
    }

    /// The open page's id. Return: it.
    pub fn current(&self) -> &'static str {
        self.stack[self.at]
    }

    /// Whether back leads anywhere. Return: the answer.
    pub fn can_back(&self) -> bool {
        self.at > 0
    }

    /// Whether forward leads anywhere. Return: the answer.
    pub fn can_forward(&self) -> bool {
        self.at + 1 < self.stack.len()
    }

    /// Opens a page unless it is already the open one, dropping the pages ahead of the current one. Input: the page's id.
    pub fn go(&mut self, page: &'static str) {
        if self.current() == page {
            return;
        }
        self.stack.truncate(self.at + 1);
        self.stack.push(page);
        self.at += 1;
    }

    /// Goes one page back, if there is one.
    pub fn back(&mut self) {
        self.at = self.at.saturating_sub(1);
    }

    /// Goes one page forward, if there is one.
    pub fn forward(&mut self) {
        if self.can_forward() {
            self.at += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::History;

    /// A new history goes nowhere; opening pages makes back lead to them in turn; back then forward returns; opening a page after going back drops the pages ahead; opening the open page adds nothing.
    #[test]
    fn history_moves_as_the_tauri_window_does() {
        let mut h = History::new("general");
        assert!(!h.can_back() && !h.can_forward());
        h.go("general");
        assert!(!h.can_back());
        h.go("models");
        h.go("about");
        h.back();
        assert_eq!((h.current(), h.can_back(), h.can_forward()), ("models", true, true));
        h.forward();
        h.forward();
        assert_eq!(h.current(), "about");
        h.back();
        h.go("notes");
        assert_eq!((h.current(), h.can_forward()), ("notes", false));
        h.back();
        h.back();
        h.back();
        assert_eq!((h.current(), h.can_back()), ("general", false));
    }
}
