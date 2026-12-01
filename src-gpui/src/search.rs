//! File: search.rs
//! Purpose: The Search window in GPUI, after `src/lookup/LookupApp.tsx`: 360 by 360 dip on the surface (radius 14), the field (the kit's Input) with its hairline, then the recent words or up to five prefix matches with a preview of the highlighted one, the full entry in the Card's layout after Enter or a click, and the footer of keys. The keys are `nav`'s rules, bound like Zed's picker above the field's own bindings; Escape steps back from an entry, then closes; a click on the margin, or the window losing the keyboard once it held it (ADR 0023), closes it. Searches and entries are read off the GPUI thread on the window's kept Book (dropped with the window).
//! Contents: actions Up / Down / Confirm / Back and bind — its keys; Found — a query's answer; SearchView — the view; new; activation — the close on a lost keyboard; querying / matches / rows / words / no_match — what is listed; typed / searched / key / pick / apply / define / opened — the handlers. Drawing is `search_ui`.

use std::sync::Arc;
use std::time::Instant;

use cue_lib::host::dictionary::{self as dict, Book, Entry, Hit, Recent};
use cue_lib::host::{self};
use gpui_kit::base::input::{InputEditorStyle, InputEvent, InputState};
use gpui_kit::{App, AppContext, Context, Entity, FocusHandle, KeyBinding, ScrollHandle, Subscription, Window};

use crate::events::{send, Event};
use crate::nav::{Effect, Key, Nav, Stage};
use crate::theme::{palette, Palette};

gpui_kit::actions!(lookup, [Up, Down, Confirm, Back]);

/// The window's key context; the field's own is "Input".
pub const CONTEXT: &str = "Lookup";
/// The longest query the field keeps, in characters (`book::MAX_QUERY`).
const MAX_QUERY: usize = 48;

/// Binds the window's keys above the field's own (as Zed's picker binds "Picker > Editor"), and Escape on the entry page. Input: the app.
pub fn bind(cx: &mut App) {
    let field = "Lookup > Input";
    cx.bind_keys([
        KeyBinding::new("up", Up, Some(field)),
        KeyBinding::new("down", Down, Some(field)),
        KeyBinding::new("enter", Confirm, Some(field)),
        KeyBinding::new("escape", Back, Some(field)),
        KeyBinding::new("escape", Back, Some(CONTEXT)),
    ]);
}

/// What the matches of a query were: the query they answer, the matches, and why there are none when a pack could not be read.
#[derive(Default)]
pub struct Found {
    pub query: String,
    pub hits: Vec<Hit>,
    pub problem: String,
}

/// The Search window's state.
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
    pub page: FocusHandle,
    pub shown: bool,
    held: bool,
    pressed: Instant,
    _subs: Vec<Subscription>,
}

impl SearchView {
    /// A Search window with an empty field that has the keyboard. Input: its number, the recent words, whether a pack is installed and the window's Book, the moment of the press, the window and the context. Return: the view.
    pub fn new(
        id: u64,
        (recent, pack, book): (Vec<Recent>, bool, Arc<Book>),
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
            page,
            shown: false,
            held: false,
            pressed,
            _subs: subs,
        }
    }

    /// The window took or lost the keyboard: a loss after it held it closes it (ADR 0023). Input: the window and the context.
    fn activation(&mut self, window: &mut Window, _: &mut Context<Self>) {
        if window.is_window_active() {
            if !self.held {
                host::note(&format!("dictionary: search window has the keyboard at {} ms", self.pressed.elapsed().as_millis()));
            }
            self.held = true;
        } else if self.held {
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

    /// The field changed: the rules start again on the first row and the prefix is searched on the Book off this thread (an answer the user has typed past is dropped). Input: the window and the context.
    fn typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self.input.read(cx).value().to_string();
        if value.chars().count() > MAX_QUERY {
            let cut: String = value.chars().take(MAX_QUERY).collect();
            self.input.update(cx, |state, cx| state.set_value(cut, window, cx));
            return;
        }
        self.nav = Nav::typed(value.clone());
        cx.notify();
        if !self.querying() {
            return;
        }
        let book = self.book.clone();
        let task = cx.background_spawn(async move { dict::search(&book, &value).map(|hits| (value, hits)) });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            let _ = this.update(cx, |this, cx| this.searched(found, cx));
        })
        .detach();
    }

    /// Stores a search's answer when it is for the query on screen. Input: the answer (the query and its matches, or why the pack could not be read) and the context.
    fn searched(&mut self, found: Result<(String, Vec<Hit>), String>, cx: &mut Context<Self>) {
        self.found = match found {
            Ok((query, hits)) if query == self.nav.query => Found { query, hits, problem: String::new() },
            Ok(_) => return,
            Err(problem) => Found { query: self.nav.query.clone(), hits: Vec::new(), problem },
        };
        cx.notify();
    }

    /// A key the rules handle, then what it does: open an entry, close, or nothing. Input: the key, the window and the context.
    pub fn key(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        let was = self.nav.stage;
        let effect = self.nav.press(key, &self.words());
        self.apply(effect, was, window, cx);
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

    /// Reads a word's entry off this thread and shows it on the entry page, which takes the keyboard; it goes to Looked Up once shown. Input: the word, the window and the context.
    fn define(&mut self, word: String, window: &mut Window, cx: &mut Context<Self>) {
        self.entry = None;
        self.failed = None;
        self.scroll = ScrollHandle::new();
        window.focus(&self.page, cx);
        let book = self.book.clone();
        let task = cx.background_spawn(async move { dict::define(&book, &word) });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            let _ = this.update(cx, |this, cx| this.opened(found, cx));
        })
        .detach();
    }

    /// Shows a read entry while its page is still open, and records it in Looked Up. Input: the reading and the context.
    fn opened(&mut self, found: Result<Option<Entry>, String>, cx: &mut Context<Self>) {
        if self.nav.stage != Stage::Entry {
            return;
        }
        match found {
            Ok(Some(entry)) => {
                dict::record(&entry);
                self.entry = Some(entry);
            }
            Ok(None) => self.failed = Some("No pack has this word.".into()),
            Err(why) => self.failed = Some(why),
        }
        cx.notify();
    }
}
