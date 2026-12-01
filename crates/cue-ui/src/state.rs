//! File: crates/cue-ui/src/state.rs
//! Purpose: The kit's behaviour with no drawing: which option a select highlights as keys move it. The component reads these values; the feature that uses it owns them.
//! Contents: Menu / Key / Outcome — a select's open state and keys; tests.

/// A key a select reacts to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Down,
    Up,
    Enter,
    Escape,
}

/// What a key did to a select.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Nothing,
    Opened,
    Closed,
    Picked(usize),
}

/// A select's state: whether its popup is open and which option the keys or pointer highlight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Menu {
    pub open: bool,
    pub hi: usize,
}

impl Menu {
    /// Opens or closes the popup; opening highlights the chosen option and an empty list never opens. Input: the chosen option and the number of options.
    pub fn toggle(&mut self, chosen: usize, len: usize) {
        self.open = !self.open && len > 0;
        self.hi = chosen.min(len.saturating_sub(1));
    }

    /// One key: Down and Up step the highlight round the list (the first press opens the popup and steps from the chosen option), Escape closes an open popup and Enter picks the highlighted option of an open one. Indices outside the list are pulled back into it and an empty list never opens or picks. Input: the key, the number of options and the chosen option. Return: what happened.
    pub fn key(&mut self, key: Key, len: usize, chosen: usize) -> Outcome {
        if len == 0 {
            return if self.open && matches!(key, Key::Escape | Key::Enter) { self.close() } else { Outcome::Nothing };
        }
        let (last, chosen) = (len - 1, chosen.min(len - 1));
        self.hi = self.hi.min(last);
        match key {
            Key::Escape if self.open => self.close(),
            Key::Down | Key::Up => {
                let opened = !self.open;
                let from = if opened { chosen } else { self.hi };
                self.hi = if key == Key::Down { (from + 1) % len } else { (from + last) % len };
                self.open = true;
                if opened {
                    Outcome::Opened
                } else {
                    Outcome::Nothing
                }
            }
            Key::Enter if self.open => {
                self.open = false;
                Outcome::Picked(self.hi)
            }
            _ => Outcome::Nothing,
        }
    }

    /// Closes the popup. Return: Closed.
    fn close(&mut self) -> Outcome {
        self.open = false;
        Outcome::Closed
    }
}

#[cfg(test)]
mod tests {
    use super::{Key, Menu, Outcome};

    /// The first Down opens the popup one past the chosen option, then Down and Up step round, Enter picks the highlight and closes, Escape closes without a pick.
    #[test]
    fn a_menu_opens_steps_picks_and_closes() {
        let mut m = Menu::default();
        assert_eq!(m.key(Key::Down, 3, 1), Outcome::Opened);
        assert_eq!((m.open, m.hi), (true, 2));
        assert_eq!(m.key(Key::Down, 3, 1), Outcome::Nothing);
        assert_eq!(m.hi, 0);
        assert_eq!(m.key(Key::Up, 3, 1), Outcome::Nothing);
        assert_eq!(m.hi, 2);
        assert_eq!(m.key(Key::Enter, 3, 1), Outcome::Picked(2));
        assert!(!m.open);
        m.toggle(0, 3);
        assert_eq!(m.key(Key::Escape, 3, 0), Outcome::Closed);
        assert_eq!(m.key(Key::Enter, 3, 0), Outcome::Nothing);
    }

    /// The first Down from option zero highlights option one, and the first Up from it wraps to the last.
    #[test]
    fn the_first_arrow_steps_from_the_chosen_option() {
        let mut m = Menu::default();
        m.key(Key::Down, 3, 0);
        assert_eq!(m.hi, 1);
        let mut m = Menu::default();
        m.key(Key::Up, 3, 0);
        assert_eq!(m.hi, 2);
    }

    /// An empty list never opens, never picks, and a popup open when the list empties closes on Enter or Escape without a pick.
    #[test]
    fn an_empty_list_never_opens_or_picks() {
        let mut m = Menu::default();
        assert_eq!(m.key(Key::Down, 0, 0), Outcome::Nothing);
        assert_eq!(m.key(Key::Enter, 0, 0), Outcome::Nothing);
        m.toggle(0, 0);
        assert!(!m.open);
        m.toggle(0, 2);
        assert_eq!(m.key(Key::Enter, 0, 5), Outcome::Closed);
        assert!(!m.open);
    }

    /// A stale chosen option or highlight past the end of a shortened list is pulled back, so a pick is always a real index.
    #[test]
    fn indices_past_the_list_are_pulled_back() {
        let mut m = Menu { open: true, hi: 7 };
        assert_eq!(m.key(Key::Enter, 2, 9), Outcome::Picked(1));
        let mut m = Menu::default();
        m.toggle(9, 2);
        assert_eq!(m.hi, 1);
        let mut m = Menu::default();
        assert_eq!(m.key(Key::Down, 2, 9), Outcome::Opened);
        assert_eq!(m.hi, 0);
    }
}
