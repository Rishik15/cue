//! File: crates/cue-features/src/dictionary/flow.rs
//! Purpose: One Lookup from a press to what it shows, through Cue's own selection read and anchor (`cue_lib::host`) and the read's meaning and decision both hosts share (`cue_domain::dictionary::picked`, `cue_data::dictionary::decide`). It opens no window: the caller opens it (in its own process, which reads the packs and Looked Up itself), and shows a Notice with `notice` while the Lookup is still wanted.
//! Contents: Shown — what a Lookup shows; Asked / capture — what is taken at the press, on the input thread; lookup — run one, handing what it shows to the caller before the read's grace ends; open_search — the Search window at the pointer (the tray's Open Search); anchored — what a decision shows on the anchor; notice — the message pill; tests.

use cue_data::dictionary::decide::{decide, Decision};
use cue_domain::dictionary::picked::{meaning, Picked};
use cue_domain::placement::{anchor, is_rtl, Anchor};
use cue_domain::selection::{Stop, Target};
use cue_lib::host::{self, Pending, Press};
use cue_runtime::log::note;

use super::data::book;

/// What a Lookup shows: the Card of a selected word (by the key its Entry is under) on its anchor (with the reading direction of the selection), the Search window on its anchor, a Notice, or nothing (cancelled, refused silently, or the user moved on). `source` is the window the shortcut was pressed in (0 for none, as the tray's Open Search): the caller checks it is still in front right before it shows a window, and a Card's click-away watch follows it.
pub enum Shown {
    Card { word: String, anchor: Anchor, rtl: bool, source: isize },
    Search { anchor: Anchor, source: isize },
    Notice(String),
    Nothing,
}

/// What is taken at a press, on the input thread before any other work is queued (as Tauri's `dictionary::on_press`): the press, the window in front then and the question where its selection is.
pub struct Asked {
    pub press: Press,
    target: Target,
    place: Pending,
}

/// Takes the press target and starts the anchor question at once, so a switch to another app while the press waits in a queue does not change what is read. Call it on the input thread at the press. Input: the press. Return: what was taken.
pub fn capture(press: Press) -> Asked {
    let target = host::press_target();
    let place = host::ask_anchor(&target, press.at);
    Asked { press, target, place }
}

/// Runs one Lookup on the calling thread (a worker: the read waits for the app): reads the selection of the window captured at the press, and decides what it shows unless it was cancelled or that window left the front. `show` gets the outcome before the read's grace ends (that wait, up to 1 s, puts the user's clipboard back over a late copy). Input: what was taken at the press, the cancel (atomics only) and what to do with the outcome.
pub fn lookup(asked: Asked, cancel: &dyn Fn() -> Option<Stop>, show: impl FnOnce(Shown)) {
    let Asked { press, target, place } = asked;
    let target = Target { menu_open: host::menu_open_at_press(&press), ..target };
    let (read, grace) = host::read(&target, press, cancel);
    let shown = match meaning(read) {
        (_, Some(pill)) => Shown::Notice(pill.into()),
        (Picked::Stop, None) => Shown::Nothing,
        (_, None) if cancel().is_some() || !cue_platform::in_front(target.window) => Shown::Nothing,
        (Picked::Word(text), None) => anchored(decide(Some(text), &book()), place, target.window),
        (Picked::Nothing, None) => anchored(decide(None::<String>, &book()), place, target.window),
    };
    show(shown);
    drop(grace);
}

/// The Search window beside the pointer, with no selection read (the tray's Open Search). Return: the outcome; a Notice when no monitor is known.
pub fn open_search() -> Shown {
    let place = anchor(host::pointer_geometry(), 0, None);
    place.map_or_else(|| Shown::Notice("Could not find the screen".into()), |anchor| Shown::Search { anchor, source: 0 })
}

/// What a decision shows on the anchor asked at the press; a failure is logged and shown by its first sentence, as `status::report` does (which also sets Tauri's tray tooltip). Input: the decision, the anchor question and the window the shortcut was pressed in. Return: the outcome; a Notice when no monitor is known.
fn anchored(decision: Decision<String>, place: Pending, source: isize) -> Shown {
    let screen = || Shown::Notice("Could not find the screen".into());
    match decision {
        Decision::Card(text, entry) => {
            place.take().map_or_else(screen, |anchor| Shown::Card { word: entry.key, anchor, rtl: is_rtl(&text), source })
        }
        Decision::Search => place.take().map_or_else(screen, |anchor| Shown::Search { anchor, source }),
        Decision::Notice(text) => Shown::Notice(text),
        Decision::Failed(why) => {
            note(&format!("problem: {why}"));
            Shown::Notice(host::headline(&why).into())
        }
    }
}

/// Shows a short message on Cue's pill. Input: the sentence; it never carries the user's word into the log.
pub fn notice(text: &str) {
    note("dictionary: notice shown");
    host::show_pill(text);
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::{anchored, host, Decision, Shown, Target};

    /// A Pack that cannot be read is a Notice with the pill's wording of `status::report`: the first sentence, without its full stop.
    #[test]
    fn a_failure_is_a_notice_of_its_first_sentence() {
        let place = host::ask_anchor(&Target::default(), Instant::now());
        let shown = anchored(Decision::Failed("The dictionary file is damaged (column 3). Try again.".into()), place, 0);
        assert!(matches!(shown, Shown::Notice(text) if text == "The dictionary file is damaged (column 3)"));
    }
}
