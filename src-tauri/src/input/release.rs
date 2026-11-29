//! File: input/release.rs
//! Purpose: The reducer's part of a press's end: each started shortcut gets a numbered `Press`, and at the hook edge where the last key of its chord goes up (the main key and every modifier held at the press) the press is marked released on the board; an edge that leaves no modifier down is marked too, and a reset forgets every press. The AltGr phantom Ctrl, invisible to routing, counts as a chord key here (`phantom`). The board is in `Shared`, so a worker waits on it without asking the input thread.
//! Contents: the Core methods begin_press, after_up, phantom_edge and forget_presses.

use super::core::Core;
use super::key::Mods;
use super::ledger::Slot;
use super::press::Press;

/// Presses whose chord is still held, at most this many (an old one beyond it is dropped unreleased; its worker gives up at the hold limit).
const HOLDING: usize = 16;

impl Core {
    /// Numbers a press of shortcut `idx` that just started and remembers its chord: its main key and the modifiers down now, the AltGr phantom Ctrl included. Input: the shortcut. Return: the press for its feature.
    pub(super) fn begin_press(&mut self, idx: u8) -> Press {
        self.presses += 1;
        let press = self.shared.board.press(self.presses, self.now);
        let key = self.bindings.get(idx as usize).and_then(|b| b.chord.key);
        if self.holding.len() == HOLDING {
            self.holding.remove(0);
        }
        self.holding.push((press.id, key, self.ledger.held_mods().with(self.phantom)));
        press
    }

    /// After a physical or AltGr phantom key-up: marks every press whose chord keys are all up as released, and an edge that left no modifier down (the phantom Ctrl included) as all-up, with the modifier it released. Input: the slot that went up.
    pub(super) fn after_up(&mut self, slot: Slot) {
        let held = self.ledger.held_mods().with(self.phantom);
        if let (Slot::Mod(m), true) = (slot, held.is_empty()) {
            self.shared.board.all_up(m);
        }
        let (ledger, board, now) = (&mut self.ledger, &self.shared.board, self.now);
        self.holding.retain(|&(id, key, mods)| {
            let up = !held.any(mods) && key.is_none_or(|k| !ledger.is_down(Slot::Key(k)));
            if up {
                board.released(id, now);
            }
            !up
        });
    }

    /// An AltGr phantom Ctrl edge: invisible to routing and matching, but part of the chord's release (ticket: the last key up includes it). Input: the edge's slot and direction.
    pub(super) fn phantom_edge(&mut self, slot: Slot, down: bool) {
        let Slot::Mod(m) = slot else { return };
        if down {
            self.phantom = self.phantom.with(m);
        } else {
            self.phantom = self.phantom.without(m);
            self.after_up(slot);
        }
    }

    /// The key state was reset: no held press is ever released, and their waits end as a reset.
    pub(super) fn forget_presses(&mut self) {
        self.holding.clear();
        self.phantom = Mods::NONE;
        self.shared.board.reset();
    }
}
