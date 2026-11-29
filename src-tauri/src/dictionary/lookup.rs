//! File: dictionary/lookup.rs
//! Purpose: What the dictionary shortcut finds at the press: the selected text, or the knowledge that nothing is selected (the search window opens then). It reads through the one selection read Transform Text uses (`platform::read`).
//! Contents: Picked — a selection, nothing selected, or a flow that ended; UNSURE — the pill for a read that could not tell; pick — read it, bound to the window the shortcut was pressed in; meaning — what a read means for a lookup; notice — a short message pill.

use crate::input::{Press, Stop};
use crate::platform::{self, overlay, Grace, Read, Refusal, Target, Trigger};
use crate::prefs::Prefs;

/// The pill for a read that ended without telling what was selected (the clipboard was busy or changed by someone else, the focus moved, the copy keys failed, the copy was too long or not provably the app's).
const UNSURE: &str = "Cue could not tell what was selected";

/// What reading the press found.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Picked {
    /// The selected text, as copied.
    Word(String),
    /// Nothing is selected: the search window opens.
    Nothing,
    /// The flow ended: it was cancelled or refused, and any pill was already shown.
    Stop,
}

/// Shows a short message on the pill. Input: the sentence; it never carries the user's word into the log.
pub(super) fn notice(text: &str) {
    crate::log::note("dictionary: notice shown");
    let prefs = Prefs::load();
    overlay::notice(text, prefs.overlay_top, prefs.theme());
}

/// Reads the selection of the window the shortcut was pressed in with the one selection read (`platform::read`: once the shortcut's keys are up, a proved copy within its deadline), shows the pill `meaning` gives and logs the read's `text: read` line (the read writes it). Input: the window-level token taken at the press (with `menu_open` set), the press and the cancel (atomics only). Return: what was found and the read's `Grace`, which the caller drops once the window is open (it waits up to 1 s more for a late copy, to put the user's clipboard back over it).
pub(super) fn pick<'a>(target: &'a Target, press: Press, cancel: &'a dyn Fn() -> Option<Stop>) -> (Picked, Grace<'a>) {
    let (read, grace) = platform::read(target, Trigger::Press(press), cancel);
    let (picked, line) = meaning(read);
    if let Some(line) = line {
        notice(line);
    }
    (picked, grace)
}

/// What a read means for a lookup, and the pill it shows. A copied text is the word (`decide` cleans it, and a blank one opens the search window); no copy is nothing selected; an administrator app says so; a password field stops silently; any other refusal says Cue could not tell; a cancel stops, with "Let go of the shortcut to use it" for keys held past the limit. Input: the read. Return: what was found and the pill, None for none.
pub(super) fn meaning(read: Read) -> (Picked, Option<&'static str>) {
    match read {
        Read::Text { text, .. } => (Picked::Word(text), None),
        Read::Nothing => (Picked::Nothing, None),
        Read::Refused(Refusal::Elevated) => (Picked::Stop, Some("This app runs as administrator, so Cue cannot read it")),
        Read::Refused(Refusal::Password) => (Picked::Stop, None),
        Read::Refused(_) => (Picked::Stop, Some(UNSURE)),
        Read::Cancelled(Stop::Held) => (Picked::Stop, Some("Let go of the shortcut to use it")),
        Read::Cancelled(_) => (Picked::Stop, None),
    }
}

#[cfg(test)]
mod tests {
    use super::{meaning, Picked, UNSURE};
    use crate::input::Stop;
    use crate::platform::{Read, Refusal, Target};

    /// A proved copy is the word, its text as copied (with its HTML dropped); no copy within the deadline opens the search window; neither shows a pill.
    #[test]
    fn a_copy_is_the_word_and_no_copy_is_the_search() {
        let read = Read::Text { text: " serene ".into(), html: Some("<b>serene</b>".into()), target: Target::default() };
        assert_eq!(meaning(read), (Picked::Word(" serene ".into()), None));
        assert_eq!(meaning(Read::Nothing), (Picked::Nothing, None));
    }

    /// An administrator app stops with its own sentence, a password field stops with no pill, and every other refusal stops with "Cue could not tell what was selected".
    #[test]
    fn a_refusal_stops_with_its_pill() {
        let elevated = Refusal::Elevated.sentence();
        assert_eq!(meaning(Read::Refused(Refusal::Elevated)), (Picked::Stop, elevated));
        assert_eq!(meaning(Read::Refused(Refusal::Password)), (Picked::Stop, None));
        let others = [
            Refusal::Busy,
            Refusal::Borrow("The clipboard is in use.".into()),
            Refusal::ForeignBeforeSend,
            Refusal::FocusMoved,
            Refusal::SendFailed,
            Refusal::Unproved,
            Refusal::TooLong,
            Refusal::Failed("Windows said no.".into()),
        ];
        for refusal in others {
            assert_eq!(meaning(Read::Refused(refusal)), (Picked::Stop, Some(UNSURE)));
        }
    }

    /// A cancel stops: Escape, a second press and a reset show nothing, keys held past the limit say "Let go of the shortcut to use it".
    #[test]
    fn a_cancel_stops() {
        for stop in [Stop::Escape, Stop::Repress, Stop::Reset] {
            assert_eq!(meaning(Read::Cancelled(stop)), (Picked::Stop, None));
        }
        assert_eq!(meaning(Read::Cancelled(Stop::Held)), (Picked::Stop, Some("Let go of the shortcut to use it")));
    }
}
