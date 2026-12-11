//! File: crates/cue-app/src/search.rs
//! Purpose: The Search window's GPUI view, after `src/lookup/LookupApp.tsx`: it holds the field (the kit's Input), the scrolls and the window's kept Book (dropped with the window) around the feature's Search state (`SearchState`), and draws with `cue_ui::dictionary::search`. The keys are the state's rules, bound like Zed's picker above the field's own bindings; Escape steps back from an entry, then closes; a click on the margin or anywhere outside the card (cue_platform's click-away watch, started once it has the keyboard), or the window losing the keyboard once it held it (ADR 0023, decided by the WindowHost), closes it. Searches and entries are read off the GPUI thread on the Book.
//! Contents: actions Up / Down / Confirm / Back and bind — its keys; SearchView — the view; field — its search field; new; follow — the click-away watch; activation / answer — a keyboard change, and the host's answer to it or to the focus request (the watch, or a close); typed / searched / key / reveal / intent / apply / define / opened — the handlers; page — what the view draws under the field; Render.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use cue_data::dictionary::book::{Book, Entry};
use cue_data::dictionary::looked_up::Recent;
use cue_domain::geometry::Rect;
use cue_features::dictionary::{self as dict, clip, Effect, Key, SearchState, Stage};
use cue_lib::host;
use cue_process::surface::Told;
use cue_runtime::log::note;
use cue_ui::dictionary::{fade_in, framed, reveal, scroll_by, search, Intent, Page, Search, NOTCH};
use cue_ui::theme::{palette, Palette};
use gpui_kit::base::input::{InputEditorStyle, InputEvent, InputState};
use gpui_kit::{
    App, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement, KeyBinding, KeyDownEvent, MouseButton, MouseDownEvent,
    Render, ScrollHandle, Subscription, Task, Window,
};

use crate::child;
use crate::window_host::{self, Focus};

gpui_kit::actions!(lookup, [Up, Down, Confirm, Back]);

/// The window's key context; the field's own is "Input".
const CONTEXT: &str = "Lookup";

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

/// The Search window: its number, palette and Book, the feature's state, the field, the open entry (as drawn) or why it failed, the entry page's scroll (`scroll`) and the results' (`list`), the entry page's focus, whether it is shown, and the card's bounds with the window the shortcut was pressed in, for its click-away watch (`follow`), and the search and the entry being read (a newer one of its kind, or the window's end, drops it).
pub struct SearchView {
    id: u64,
    p: Palette,
    book: Arc<Book>,
    state: SearchState,
    input: Entity<InputState>,
    entry: Option<cue_ui::dictionary::Entry>,
    failed: Option<String>,
    scroll: ScrollHandle,
    list: ScrollHandle,
    page: FocusHandle,
    shown: bool,
    watched: (Rect, isize),
    pressed: Instant,
    searching: Option<Task<()>>,
    defining: Option<Task<()>>,
    _subs: Vec<Subscription>,
}

/// The empty search field in the window's colours, given the keyboard. Inputs: the palette, the window and the context. Return: its state.
fn field(p: &Palette, window: &mut Window, cx: &mut Context<SearchView>) -> Entity<InputState> {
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
    input
}

impl SearchView {
    /// A Search window with an empty field that has the keyboard. Input: its number, the recent words and the window's Book, the card's physical bounds with the window the shortcut was pressed in, the moment of the press, the window and the context. Return: the view.
    pub fn new(
        id: u64,
        (recent, book): (Vec<Recent>, Arc<Book>),
        watched: (Rect, isize),
        pressed: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (mode, family, dark) = host::theme();
        let p = palette(&mode, &family, dark);
        let input = field(&p, window, cx);
        let subs = vec![
            cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.typed(window, cx);
                }
            }),
            cx.observe_window_activation(window, |this, window, cx| this.activation(window, cx)),
        ];
        cx.on_next_frame(window, |this, _, cx| {
            this.shown = true;
            cx.notify();
        });
        SearchView {
            id,
            p,
            state: SearchState::new(recent, !book.is_empty()),
            book,
            input,
            entry: None,
            failed: None,
            scroll: ScrollHandle::new(),
            list: ScrollHandle::new(),
            page: cx.focus_handle(),
            shown: false,
            watched,
            pressed,
            searching: None,
            defining: None,
            _subs: subs,
        }
    }

    /// Starts cue_platform's click-away watch on the card's bounds, as a Card's, kept by the WindowHost: a click anywhere else (the desktop, the taskbar, another window, Cue's own included) or another program coming to the front closes the window. Started once it has the keyboard, so the window in front is its own and not taken for the user leaving (opened from the tray, the taskbar is in front until then); without it the window still closes when it loses the keyboard. Input: the context.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let (bounds, source) = self.watched;
        let kept =
            cue_platform::watch_front(self.id, bounds, source, child::close).is_some_and(|w| window_host::keep_watch(cx, self.id, w));
        if !kept {
            note("dictionary: search window not watched for clicks away");
        }
    }

    /// The window took or lost the keyboard; the WindowHost decides under its close policy: the first take in front starts the click-away watch, a loss after it held it closes it unless the window is still in front (ADR 0023; a passing loss while Windows settles the raise, which Cue's webview window also sees and ignores). A click or a key in the window asks again: after a refused raise it is already its thread's active window, so Windows may send no new activation when it really comes to the front. Input: the window and the context.
    fn activation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let in_front = crate::platform::handle(window).is_some_and(cue_platform::in_front);
        let answer = window_host::focus(cx, self.id, window.is_window_active(), in_front);
        self.answer(answer, cx);
    }

    /// Acts on the WindowHost's answer to a keyboard change or to its focus request: the first take tells Cue and starts the click-away watch, a close closes the window. Input: the answer and the context.
    pub fn answer(&mut self, answer: Focus, cx: &mut Context<Self>) {
        match answer {
            Focus::First => {
                note(&format!("dictionary: search window has the keyboard at {} ms", self.pressed.elapsed().as_millis()));
                child::tell(cx, self.id, &Told::Focused);
                self.follow(cx);
            }
            Focus::Close => child::close(self.id),
            Focus::Keep => {}
        }
    }

    /// The field changed: text past the longest query is cut in the field (which raises no change event) and the cut text is used; the rules start again on the first row and the prefix is searched on the Book off this thread (an answer the user has typed past is dropped). Input: the window and the context.
    fn typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut value = self.input.read(cx).value().to_string();
        if let Some(cut) = clip(&value) {
            self.input.update(cx, |state, cx| state.set_value(cut.clone(), window, cx));
            value = cut;
        }
        self.state.typed(value.clone());
        self.reveal();
        cx.notify();
        if !self.state.querying() {
            return;
        }
        let book = self.book.clone();
        let task = cx.background_spawn(async move {
            let result = dict::search(&book, &value);
            (value, result)
        });
        self.searching = Some(cx.spawn(async move |this, cx| {
            let (query, result) = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.state.searched(query, result) {
                    cx.notify();
                }
            });
        }));
    }

    /// A key the rules handle, then what it does: open an entry, close, or nothing; on the entry page Up and Down scroll it a notch. Input: the key, the window and the context.
    fn key(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.nav.stage == Stage::Entry && matches!(key, Key::Up | Key::Down) {
            scroll_by(&self.scroll, if key == Key::Up { NOTCH } else { -NOTCH });
            return cx.notify();
        }
        let was = self.state.nav.stage;
        let effect = self.state.nav.press(key, &self.state.words());
        if matches!(key, Key::Up | Key::Down) {
            self.reveal();
        }
        self.apply(effect, was, window, cx);
    }

    /// Scrolls the results the least that shows the highlighted row whole and clear of the bottom fade (`reveal` in `LookupRows.tsx`); the first row brings back the "Recent" label above it. Input: none.
    fn reveal(&self) {
        reveal(&self.list, if self.state.nav.sel == 0 { 0 } else { self.state.item() });
    }

    /// What the pointer did to a row: a hover highlights it, a click opens its word's entry. Input: the intent, the window and the context.
    fn intent(&mut self, intent: Intent, window: &mut Window, cx: &mut Context<Self>) {
        match intent {
            Intent::Hover(row) if self.state.nav.sel != row => {
                self.state.nav.sel = row;
                cx.notify();
            }
            Intent::Hover(_) => {}
            Intent::Pick(row) => {
                let was = self.state.nav.stage;
                let effect = self.state.nav.pick(row, &self.state.words());
                self.apply(effect, was, window, cx);
            }
        }
    }

    /// Carries out an effect of the rules; back on the results the field takes the keyboard again. Input: the effect, the stage before it, the window and the context.
    fn apply(&mut self, effect: Effect, was: Stage, window: &mut Window, cx: &mut Context<Self>) {
        match effect {
            Effect::Close => child::close(self.id),
            Effect::Define(word) => self.define(word, window, cx),
            Effect::None if was == Stage::Entry && self.state.nav.stage == Stage::Typing => {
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
        let asked = self.state.nav.asked;
        let task = cx.background_spawn(async move { dict::define(&book, &word) });
        self.defining = Some(cx.spawn(async move |this, cx| {
            let found = task.await;
            let _ = this.update(cx, |this, cx| this.opened(asked, found, cx));
        }));
    }

    /// Shows a read entry when it is for the entry page open now, and records it in Looked Up off this thread (the write waits on the database). Input: the entry's number, the reading and the context.
    fn opened(&mut self, asked: u64, found: Result<Option<Entry>, String>, cx: &mut Context<Self>) {
        if !self.state.nav.answers(asked) {
            return;
        }
        match found {
            Ok(Some(entry)) => {
                self.entry = Some(crate::views::entry(&entry));
                child::record(entry);
            }
            Ok(None) => self.failed = Some("No pack has this word.".into()),
            Err(why) => self.failed = Some(why),
        }
        cx.notify();
    }

    /// What the view draws under the field: the results on the typing stage, else the entry page. Return: the page.
    fn page(&self) -> Page<'_> {
        if self.state.nav.stage == Stage::Typing {
            return Page::Results(crate::views::results(&self.state));
        }
        match (&self.entry, &self.failed) {
            (Some(e), _) => Page::Entry(e),
            (None, Some(why)) => Page::Failed(why),
            (None, None) => Page::Opening,
        }
    }
}

impl Render for SearchView {
    /// The margin (a click there closes the window), holding the keys, then the surface fading in with the field, the page and the footer.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = self.id;
        let shown = gpui_kit::base::motion::transition("search-in", if self.shown { 1.0_f32 } else { 0.0 }, fade_in(), window, cx);
        let listener = cx.listener(|this, intent: &Intent, window, cx| this.intent(*intent, window, cx));
        let content = search(
            Search { palette: &self.p, input: &self.input, page: self.page(), scroll: &self.scroll, list: &self.list },
            Rc::new(move |intent, window, cx| listener(&intent, window, cx)),
        );
        framed(&self.p, false, None, content, shown)
            .key_context(CONTEXT)
            .track_focus(&self.page)
            .capture_any_mouse_down(cx.listener(|this, _: &MouseDownEvent, window, cx| this.activation(window, cx)))
            .capture_key_down(cx.listener(|this, _: &KeyDownEvent, window, cx| this.activation(window, cx)))
            .on_action(cx.listener(|this, _: &Up, window, cx| this.key(Key::Up, window, cx)))
            .on_action(cx.listener(|this, _: &Down, window, cx| this.key(Key::Down, window, cx)))
            .on_action(cx.listener(|this, _: &Confirm, window, cx| this.key(Key::Enter, window, cx)))
            .on_action(cx.listener(|this, _: &Back, window, cx| this.key(Key::Escape, window, cx)))
            .on_mouse_down(MouseButton::Left, move |_, _, _| child::close(id))
    }
}
