//! File: dictionary/picked.rs
//! Purpose: What the selection read at a press of the Dictionary shortcut means for a Lookup: the selected text, the knowledge that nothing is selected (the Search window opens then), or a flow that ended, with the pill it shows.
//! Contents: UNSURE — the pill for a read that could not tell; Picked — a selection, nothing selected, or a flow that ended; meaning — what a read means for a lookup; tests.

use crate::selection::{Read, Refusal};

/// The pill for a read that ended without telling what was selected (the clipboard was busy or changed by someone else, the focus moved, the copy keys failed, the copy was too long or not provably the app's).
const UNSURE: &str = "Cue could not tell what was selected";

/// What reading the press found.
#[derive(Debug, PartialEq, Eq)]
pub enum Picked {
    /// The selected text, as copied.
    Word(String),
    /// Nothing is selected: the search window opens.
    Nothing,
    /// The flow ended: it was cancelled or refused, and any pill was already shown.
    Stop,
}

/// What a read means for a lookup, and the pill it shows. A copied text is the word (`decide` cleans it, and a blank one opens the search window); no copy is nothing selected; an administrator app says so; a password field stops silently; any other refusal says Cue could not tell; a cancel stops silently. Input: the read. Return: what was found and the pill, None for none.
pub fn meaning(read: Read) -> (Picked, Option<&'static str>) {
    match read {
        Read::Text { text, .. } => (Picked::Word(text), None),
        Read::Nothing => (Picked::Nothing, None),
        Read::Refused(Refusal::Elevated) => (Picked::Stop, Some("This app runs as administrator, so Cue cannot read it")),
        Read::Refused(Refusal::Password) => (Picked::Stop, None),
        Read::Refused(_) => (Picked::Stop, Some(UNSURE)),
        Read::Cancelled(_) => (Picked::Stop, None),
    }
}

#[cfg(test)]
mod tests {
    use super::{meaning, Picked, UNSURE};
    use crate::selection::{Read, Refusal, Stop, Target};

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

    /// A cancel stops: Escape, a second press and a reset show nothing.
    #[test]
    fn a_cancel_stops() {
        for stop in [Stop::Escape, Stop::Repress, Stop::Reset] {
            assert_eq!(meaning(Read::Cancelled(stop)), (Picked::Stop, None));
        }
    }
}
