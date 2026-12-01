//! File: search.rs
//! Purpose: The Search window in GPUI, after `src/lookup/LookupApp.tsx`: 360 by 360 dip on the surface (radius 14), the field (the kit's Input) with its hairline, then the recent words or up to five prefix matches with a preview of the highlighted one, the full entry in the Card's layout after Enter or a click, and the footer of keys. The keys are `nav`'s rules, bound like Zed's picker above the field's own bindings; Escape steps back from an entry, then closes; a click on the margin or anywhere outside the card (cue_lib's click-away watch, started once it has the keyboard), or the window losing the keyboard once it held it (ADR 0023), closes it. Searches and entries are read off the GPUI thread on the window's kept Book (dropped with the window).
//! Contents: actions Up / Down / Confirm / Back and bind — its keys; Found / answer — a query's answer, kept only for the query on screen; clip — the query cut to its longest; SearchView — the view; new; follow — the click-away watch; activation — the watch once it has the keyboard, the close on a lost keyboard; querying / matches / rows / words / no_match — what is listed; typed / searched / key / reveal / pick / apply / define / opened — the handlers. Drawing is `search_ui`.

use std::sync::Arc;
use std::time::Instant;

use cue_lib::host::dictionary::{self as dict, Book, Entry, Hit, Recent};
use cue_lib::host::{self, Rect};
use gpui_kit::base::input::{InputEditorStyle, InputEvent, InputState};
use gpui_kit::{App, AppContext, Context, Entity, FocusHandle, KeyBinding, ScrollHandle, Subscription, Window};

use crate::events::{on_leave, send, Event};
use crate::nav::{Effect, Key, Nav, Stage};
use crate::theme::{palette, Palette};

gpui_kit::actions!(lookup, [Up, Down, Confirm, Back]);

/// The window's key context; the field's own is "Input".
pub const CONTEXT: &str = "Lookup";
/// The longest query the field keeps, in characters (`book::MAX_QUERY`).
const MAX_QUERY: usize = 48;

/// Binds the window's keys above the field's own (as Zed's picker binds "Picker > Editor"), and Escape and the arrows (which scroll) on the entry page. Input: the app.
pub fn bind(cx: &mut App) {
    let field = "Lookup > Input";
    cx.bind_keys([
        KeyBinding::new("up", Up, Some(field)),
        KeyBinding::new("down", Down, Some(field)),
        KeyBinding::new("enter", Confirm, Some(field)),
        KeyBinding::new("escape", Back, Some(field)),
        KeyBinding::new("escape", Back, Some(CONTEXT)),
        KeyBinding::new("up", Up, Some(CONTEXT)),
        KeyBinding::new("down", Down, Some(CONTEXT)),
    ]);
}

/// What the matches of a query were: the query they answer, the matches, and why there are none when a pack could not be read.
#[derive(Default)]
pub struct Found {
    pub query: String,
    pub hits: Vec<Hit>,
    pub problem: String,
}

/// A search's answer as kept: only when it is for the query on screen, success or failure alike, so a late answer for older text never replaces the newer one. Input: the query on screen, the query searched and its result. Return: what to keep, None for a late answer.
fn answer(on_screen: &str, query: String, result: Result<Vec<Hit>, String>) -> Option<Found> {
    if query != on_screen {
        return None;
    }
    Some(match result {
        Ok(hits) => Found { query, hits, problem: String::new() },
        Err(problem) => Found { query, hits: Vec::new(), problem },
    })
}

/// The query cut to its longest (`MAX_QUERY` characters). Input: the field's text. Return: the cut text, None when it fits.
fn clip(value: &str) -> Option<String> {
    (value.chars().count() > MAX_QUERY).then(|| value.chars().take(MAX_QUERY).collect())
}

/// The Search window's state, with the entry page's scroll (`scroll`) and the results' (`list`), and the card's bounds with the window the shortcut was pressed in, for its click-away watch (`follow`).
pub struct SearchView {
    pub id: u64,
    pub p: Palette,
    pub book: Arc<Book>,
    pub recent: Vec<Recent>,
    pub pack: bool,
    pub input: Entity<InputState>,
    pub nav: Nav,
    pub found: Found,
    pub entry: Option<Entry>,
    pub failed: Option<String>,
    pub scroll: ScrollHandle,
    pub list: ScrollHandle,
    pub page: FocusHandle,
    pub shown: bool,
    held: bool,
    watched: (Rect, isize),
    pressed: Instant,
    _subs: Vec<Subscription>,
}

impl SearchView {
    /// A Search window with an empty field that has the keyboard. Input: its number, the recent words, whether a pack is installed and the window's Book, the card's physical bounds with the window the shortcut was pressed in, the moment of the press, the window and the context. Return: the view.
    pub fn new(
        id: u64,
        (recent, pack, book): (Vec<Recent>, bool, Arc<Book>),
        watched: (Rect, isize),
        pressed: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (mode, family, dark) = host::theme();
        let p = palette(&mode, &family, dark);
        let input = cx.new(|cx| {
            let mut state = InputState::new(window, cx).placeholder("Look up a word");
            state.set_editor_style(InputEditorStyle {
                foreground: p.ink,
                muted_foreground: p.muted,
                caret: p.ink,
                selection: p.mark,
                ..Default::default()
            });
            state
        });
        input.update(cx, |state, cx| state.focus(window, cx));
        let subs = vec![
            cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.typed(window, cx);
                }
            }),
            cx.observe_window_activation(window, |this, window, cx| this.activation(window, cx)),
        ];
        let page = cx.focus_handle();
        cx.on_next_frame(window, |this, _, cx| {
            this.shown = true;
            cx.notify();
        });
        SearchView {
            id,
            p,
            book,
            recent,
            pack,
            input,
            nav: Nav::default(),
            found: Found::default(),
            entry: None,
            failed: None,
            scroll: ScrollHandle::new(),
            list: ScrollHandle::new(),
            page,
            shown: false,
            held: false,
            watched,
            pressed,
            _subs: subs,
        }
    }

    /// Starts cue_lib's click-away watch on the card's bounds, as a Card's: a click anywhere else (the desktop, the taskbar, another window, Cue's own included) or another program coming to the front closes the window. Started once it has the keyboard, so the window in front is its own and not taken for the user leaving (opened from the tray, the taskbar is in front until then); without it the window still closes when it loses the keyboard. Input: the context.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let (bounds, source) = self.watched;
        let watch = host::watch_front(self.id, bounds, source, on_leave);
        if watch.is_none() {
            host::note("dictionary: search window not watched for clicks away");
        }
        if let Some(open) = cx.default_global::<crate::popup::Popup>().open.as_mut().filter(|o| o.id == self.id) {
            open.watch = watch;
        }
    }

    /// The window took or lost the keyboard: a loss after it held it closes it (ADR 0023), unless the window is still in front (a passing loss while Windows settles the raise, which Cue's webview window also sees and ignores). Input: the window and the context.
    fn activation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.is_window_active() {
            if !self.held {
                host::note(&format!("dictionary: search window has the keyboard at {} ms", self.pressed.elapsed().as_millis()));
                self.follow(cx);
            }
            self.held = true;
        } else if self.held && !crate::platform::in_front(window) {
            send(Event::Close(self.id));
        }
    }

    /// Whether something is typed. Return: the answer.
    pub fn querying(&self) -> bool {
        !self.nav.query.trim().is_empty()
    }

    /// The matches to show for the query on screen: the answer when it is for this query, else the previous answer's matches this query still starts, so typing on never blanks the list. Return: the matches.
    pub fn matches(&self) -> Vec<&Hit> {
        if !self.querying() {
            return Vec::new();
        }
        let prefix = dict::fold_query(&self.nav.query);
        let same = self.found.query == self.nav.query;
        self.found.hits.iter().filter(|h| same || h.key.starts_with(&prefix)).collect()
    }

    /// The listed rows as word and part of speech: the matches while something is typed, else the recent words. Return: the rows.
    pub fn rows(&self) -> Vec<(String, String)> {
        if self.querying() {
            return self.matches().into_iter().map(|h| (h.word.clone(), h.pos.clone())).collect();
        }
        self.recent.iter().map(|r| (r.word.clone(), r.pos.clone())).collect()
    }

    /// The words of the listed rows, for the rules. Return: the words.
    fn words(&self) -> Vec<String> {
        self.rows().into_iter().map(|(w, _)| w).collect()
    }

    /// Whether the answer for the query on screen came back empty. Return: the answer.
    pub fn no_match(&self) -> bool {
        self.querying() && self.found.query == self.nav.query && self.found.hits.is_empty() && self.found.problem.is_empty()
    }

    /// The field changed: text past the longest query is cut in the field (which raises no change event) and the cut text is used; the rules start again on the first row and the prefix is searched on the Book off this thread (an answer the user has typed past is dropped). Input: the window and the context.
    fn typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut value = self.input.read(cx).value().to_string();
        if let Some(cut) = clip(&value) {
            self.input.update(cx, |state, cx| state.set_value(cut.clone(), window, cx));
            value = cut;
        }
        self.nav.typed(value.clone());
        self.reveal();
        cx.notify();
        if !self.querying() {
            return;
        }
        let book = self.book.clone();
        let task = cx.background_spawn(async move {
            let result = dict::search(&book, &value);
            (value, result)
        });
        cx.spawn(async move |this, cx| {
            let (query, result) = task.await;
            let _ = this.update(cx, |this, cx| this.searched(query, result, cx));
        })
        .detach();
    }

    /// Stores a search's answer when it is for the query on screen. Input: the query searched, its matches or why the pack could not be read, and the context.
    fn searched(&mut self, query: String, result: Result<Vec<Hit>, String>, cx: &mut Context<Self>) {
        if let Some(found) = answer(&self.nav.query, query, result) {
            self.found = found;
            cx.notify();
        }
    }

    /// A key the rules handle, then what it does: open an entry, close, or nothing; on the entry page Up and Down scroll it a notch. Input: the key, the window and the context.
    pub fn key(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        if self.nav.stage == Stage::Entry && matches!(key, Key::Up | Key::Down) {
            crate::entry::scroll_by(&self.scroll, if key == Key::Up { crate::entry::NOTCH } else { -crate::entry::NOTCH });
            return cx.notify();
        }
        let was = self.nav.stage;
        let effect = self.nav.press(key, &self.words());
        if matches!(key, Key::Up | Key::Down) {
            self.reveal();
        }
        self.apply(effect, was, window, cx);
    }

    /// Scrolls the results the least that shows the highlighted row whole (`reveal` in `LookupRows.tsx`); the row is an item of the results column after the "Recent" label when it is shown. Input: none.
    fn reveal(&self) {
        self.list.scroll_to_item(self.nav.sel + usize::from(!self.querying()));
    }

    /// A row clicked: its word's entry opens. Input: the row, the window and the context.
    pub fn pick(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        let was = self.nav.stage;
        let effect = self.nav.pick(row, &self.words());
        self.apply(effect, was, window, cx);
    }

    /// Carries out an effect of the rules; back on the results the field takes the keyboard again. Input: the effect, the stage before it, the window and the context.
    fn apply(&mut self, effect: Effect, was: Stage, window: &mut Window, cx: &mut Context<Self>) {
        match effect {
            Effect::Close => send(Event::Close(self.id)),
            Effect::Define(word) => self.define(word, window, cx),
            Effect::None if was == Stage::Entry && self.nav.stage == Stage::Typing => {
                self.entry = None;
                self.failed = None;
                self.input.update(cx, |state, cx| state.focus(window, cx));
            }
            Effect::None => {}
        }
        cx.notify();
    }

    /// Reads a word's entry off this thread and shows it on the entry page, which takes the keyboard; the reply carries the entry's number, so only the page that asked shows it. Input: the word, the window and the context.
    fn define(&mut self, word: String, window: &mut Window, cx: &mut Context<Self>) {
        self.entry = None;
        self.failed = None;
        self.scroll = ScrollHandle::new();
        window.focus(&self.page, cx);
        let book = self.book.clone();
        let asked = self.nav.asked;
        let task = cx.background_spawn(async move { dict::define(&book, &word) });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            let _ = this.update(cx, |this, cx| this.opened(asked, found, cx));
        })
        .detach();
    }

    /// Shows a read entry when it is for the entry page open now, and records it in Looked Up off this thread (the write waits on the database). Input: the entry's number, the reading and the context.
    fn opened(&mut self, asked: u64, found: Result<Option<Entry>, String>, cx: &mut Context<Self>) {
        if !self.nav.answers(asked) {
            return;
        }
        match found {
            Ok(Some(entry)) => {
                let shown = entry.clone();
                cx.background_spawn(async move { dict::record(&shown) }).detach();
                self.entry = Some(entry);
            }
            Ok(None) => self.failed = Some("No pack has this word.".into()),
            Err(why) => self.failed = Some(why),
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{answer, clip, MAX_QUERY};

    /// A newer query's matches arrive, then an older query's failure: the failure is dropped and the matches stay; the failure of the query on screen is kept with that query.
    #[test]
    fn late_failure_keeps_newer_matches() {
        let kept = answer("sere", "sere".into(), Ok(Vec::new()));
        assert_eq!(kept.as_ref().map(|f| f.query.as_str()), Some("sere"));
        assert!(answer("sere", "s\u{0}".into(), Err("bad query".into())).is_none());
        assert!(answer("sere", "ser".into(), Ok(Vec::new())).is_none());
        let failed = answer("sere", "sere".into(), Err("damaged pack".into()));
        assert_eq!(failed.map(|f| (f.query, f.problem)), Some(("sere".into(), "damaged pack".into())));
    }

    /// A paste past the longest query is cut to it by characters (not bytes), and text that fits is left alone.
    #[test]
    fn long_paste_is_cut_by_characters() {
        let long = "é".repeat(MAX_QUERY + 5);
        assert_eq!(clip(&long).map(|c| c.chars().count()), Some(MAX_QUERY));
        assert_eq!(clip(&"a".repeat(MAX_QUERY)), None);
    }
}
