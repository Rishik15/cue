//! File: dictionary/lookup.rs
//! Purpose: Reads what the dictionary shortcut finds at the press and shows its pill; what the read means is `cue_domain::dictionary::picked`'s. It reads through the one selection read Transform Text uses (`platform::read`).
//! Contents: notice — a short message pill; pick — read it, bound to the window the shortcut was pressed in.

use crate::input::{Press, Stop};
use crate::platform::{self, Grace, Target};
use cue_domain::dictionary::picked::{meaning, Picked};

/// Shows a short message on the pill. Input: the sentence; it never carries the user's word into the log.
pub fn notice(text: &str) {
    crate::log::note("dictionary: notice shown");
    crate::status::show_pill(text);
}

/// Reads the selection of the window the shortcut was pressed in with the one selection read (`platform::read`: at the press, a proved copy within its deadline), shows the pill `meaning` gives and logs the read's `text: read` line (the read writes it). Input: the window-level token taken at the press (with `menu_open` set), the press and the cancel (atomics only). Return: what was found and the read's `Grace`, which the caller drops once the window is open (it waits up to 1 s more for a late copy, to put the user's clipboard back over it).
pub(super) fn pick<'a>(target: &'a Target, press: Press, cancel: &'a dyn Fn() -> Option<Stop>) -> (Picked, Grace<'a>) {
    let (read, grace) = platform::read(target, press, cancel);
    let (picked, line) = meaning(read);
    if let Some(line) = line {
        notice(line);
    }
    (picked, grace)
}
