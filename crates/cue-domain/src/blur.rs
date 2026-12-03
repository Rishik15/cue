//! File: crates/cue-domain/src/blur.rs
//! Purpose: The one blur rule of ADR 0023, shared by the Tauri windows (`window_guard`) and the GPUI WindowHost: losing the keyboard closes a window only when it had held it and is no longer in front, with the mark of which window has held it.
//! Contents: leaves_on_blur — the blur rule; Focus — which window has held the keyboard.

use std::sync::atomic::{AtomicU64, Ordering};

/// The one rule of ADR 0023: losing the keyboard closes a window only when it had held it and is no longer in front. A loss while it is still in front is the keyboard moving between the window and its web page, not the user leaving. Input: whether the window held the keyboard and whether it is in front. Return: the answer.
pub fn leaves_on_blur(held: bool, in_front: bool) -> bool {
    held && !in_front
}

/// The owner number of the window that has held the keyboard, 0 for none, so a click away closes a window only after that. Keyed by owner: a new window starts without it and an older window's events cannot touch it.
pub struct Focus(AtomicU64);

impl Default for Focus {
    /// No window has held the keyboard.
    fn default() -> Self {
        Self::new()
    }
}

impl Focus {
    /// No window has held the keyboard.
    pub const fn new() -> Self {
        Self(AtomicU64::new(0))
    }

    /// Window `owner` gained the keyboard. Input: its owner number.
    pub fn gained(&self, owner: u64) {
        self.0.store(owner, Ordering::Release);
    }

    /// Whether window `owner` has held the keyboard. Input: its owner number. Return: the answer, false for 0.
    pub fn held(&self, owner: u64) -> bool {
        owner != 0 && self.0.load(Ordering::Acquire) == owner
    }

    /// Window `owner` lost the keyboard. Input: its owner number and whether it is still in front. Return: whether it must close; the mark clears only then, so a loss while in front keeps it.
    pub fn lost(&self, owner: u64, in_front: bool) -> bool {
        let leave = leaves_on_blur(self.held(owner), in_front);
        if leave {
            let _ = self.0.compare_exchange(owner, 0, Ordering::AcqRel, Ordering::Acquire);
        }
        leave
    }
}

#[cfg(test)]
mod tests {
    use super::{leaves_on_blur, Focus};

    /// Only a window that held the keyboard and is no longer in front leaves.
    #[test]
    fn the_blur_rule_truth_table() {
        assert!(leaves_on_blur(true, false));
        assert!(!leaves_on_blur(true, true));
        assert!(!leaves_on_blur(false, false));
        assert!(!leaves_on_blur(false, true));
    }

    /// A loss while still in front keeps the mark, so a later real loss closes; a loss with no gain never closes; a new owner starts unmarked and an older owner's loss closes nothing.
    #[test]
    fn a_loss_in_front_keeps_the_focus_mark() {
        let focus = Focus::new();
        assert!(!focus.lost(1, false));
        focus.gained(1);
        assert!(focus.held(1));
        assert!(!focus.lost(1, true));
        assert!(focus.lost(1, false));
        assert!(!focus.lost(1, false));
        focus.gained(1);
        assert!(!focus.held(2));
        assert!(!focus.lost(2, false));
        focus.gained(2);
        assert!(!focus.lost(1, false));
        assert!(focus.held(2));
        assert!(!focus.held(0));
    }
}
