//! File: crates/cue-app/src/views.rs
//! Purpose: The adapter between the dictionary's data and its views: cue_data's entry and the Search state's listing become the view data `cue_ui` draws (cue_ui never sees cue_lib or cue_data).
//! Contents: entry — an entry as the views take it; results — what the Search state lists, as the results stage draws it; tests.

use cue_data::dictionary::{book, pack};
use cue_features::dictionary::{matched, Listing, SearchState};
use cue_ui::dictionary::{Block, Entry, Preview, Results, Row, Sense};

/// A word's entry as the views draw it: its language and blocks with their meanings (key, pack and synonyms are not drawn). Input: the entry. Return: the view data.
pub fn entry(e: &book::Entry) -> Entry {
    let sense = |s: &pack::Sense| Sense { gloss: s.gloss.clone(), example: s.example.clone() };
    let block = |b: &pack::Block| Block { word: b.word.clone(), pos: b.pos.clone(), senses: b.senses.iter().map(sense).collect() };
    Entry { language: e.language.clone(), blocks: e.blocks.iter().map(block).collect() }
}

/// What the results stage draws for the Search state: its listing, and for rows each word with its part of speech and matched letters, the highlighted one and a match's preview (the "Recent" label when nothing is typed). Input: the state. Return: the view data.
pub fn results(s: &SearchState) -> Results<'_> {
    match s.listing() {
        Listing::NoPack => Results::NoPack,
        Listing::NoMatch(query) => Results::NoMatch(query),
        Listing::Waiting => Results::Waiting,
        Listing::Prompt => Results::Prompt,
        Listing::Problem(why) => Results::Problem(why),
        Listing::Rows => {
            let query = if s.querying() { s.nav.query.as_str() } else { "" };
            let rows = s.rows().into_iter().map(|(word, pos)| Row { bold: matched(&word, query), word, pos }).collect();
            let preview = s.preview().map(|h| Preview { word: &h.word, pos: &h.pos, gloss: &h.gloss });
            Results::Rows { recent: !s.querying(), rows, sel: s.nav.sel, preview }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::results;
    use cue_data::dictionary::book::Hit;
    use cue_data::dictionary::looked_up::Recent;
    use cue_features::dictionary::SearchState;
    use cue_ui::dictionary::{Results, Row};

    /// Recent words list under the label with nothing bold; typed matches show their matched letters bold and the highlighted match's preview.
    #[test]
    fn rows_carry_label_bold_letters_and_preview() {
        let mut s = SearchState::new(vec![Recent { word: "calm".into(), pos: "adjective".into() }], true);
        let Results::Rows { recent, rows, preview, .. } = results(&s) else { panic!("rows expected") };
        assert_eq!((recent, rows, preview), (true, vec![Row { word: "calm".into(), pos: "adjective".into(), bold: 0 }], None));
        s.typed("Se".into());
        s.searched("Se".into(), Ok(vec![Hit { key: "serene".into(), word: "serene".into(), pos: "adj".into(), gloss: "calm".into() }]));
        let Results::Rows { recent, rows, preview, .. } = results(&s) else { panic!("rows expected") };
        assert_eq!((recent, rows[0].bold, preview.map(|p| p.gloss)), (false, 2, Some("calm")));
    }
}
