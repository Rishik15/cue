//! File: crates/cue-app/src/search.rs
//! Purpose: The Search window's GPUI view, after `src/lookup/LookupApp.tsx`: it holds the field (the kit's Input), the scrolls and the window's kept Book (dropped with the window) around the feature's Search state (`SearchState`), and draws with `cue_ui::dictionary::search`. The keys are the state's rules, bound like Zed's picker above the field's own bindings; Escape steps back from an entry, then closes; a click on the margin or anywhere outside the card (cue_platform's click-away watch, started once it has the keyboard), or the window losing the keyboard once it held it (ADR 0023, decided by the WindowHost), closes it. From the moment it closes it acts on nothing: no key, click or answer still under way changes it or reaches Looked Up while it fades. Searches and entries are read off the GPUI thread on the Book.
//! Contents: actions Up / Down / Confirm / Back and bind — its keys; SearchView — the view; style / field — its search field; new; repaint — follow the theme; follow — the click-away watch; activation / answer — a keyboard change, and the host's answer to it or to the focus request (the watch, or a close); typed / searched / key / reveal / intent / apply / define / opened — the handlers; page — what the view draws under the field; Render; tests.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use cue_data::dictionary::book::{Book, Entry};
use cue_data::dictionary::looked_up::Recent;
use cue_domain::geometry::Rect;
use cue_features::dictionary::{self as dict, clip, Effect, Key, SearchState, Stage};
use cue_process::surface::Told;
use cue_runtime::log::note;
use cue_ui::dictionary::{framed, reveal, scroll_by, search, Intent, Page, Search, NOTCH};
use cue_ui::theme::Palette;
use gpui_kit::base::input::{InputEditorStyle, InputEvent, InputState};
use gpui_kit::{
    App, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement, KeyBinding, KeyDownEvent, MouseButton, MouseDownEvent,
    Render, ScrollHandle, Subscription, Task, Window,
};

use crate::child::{self, Look};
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

/// The search field's colours. Input: the palette. Return: the field's style.
fn style(p: &Palette) -> InputEditorStyle {
    InputEditorStyle { foreground: p.ink, muted_foreground: p.muted, caret: p.ink, selection: p.mark, ..Default::default() }
}

/// The empty search field in the window's colours, given the keyboard. Inputs: the palette, the window and the context. Return: its state.
fn field(p: &Palette, window: &mut Window, cx: &mut Context<SearchView>) -> Entity<InputState> {
    let input = cx.new(|cx| {
        let mut state = InputState::new(window, cx).placeholder("Look up a word");
        state.set_editor_style(style(p));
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
        let p = cx.global::<Look>().palette();
        let input = field(&p, window, cx);
        let subs = vec![
            cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.typed(window, cx);
                }
            }),
            cx.observe_window_activation(window, |this, window, cx| this.activation(window, cx)),
            cx.observe_global::<Look>(Self::repaint),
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

    /// The theme changed: the window and its field take the new colours. Input: the context.
    fn repaint(&mut self, cx: &mut Context<Self>) {
        self.p = cx.global::<Look>().palette();
        self.input.update(cx, |state, cx| {
            state.set_editor_style(style(&self.p));
            cx.notify();
        });
        cx.notify();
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
            Focus::Close => child::dismiss(cx, self.id),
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
                if !window_host::leaving(cx, this.id) && this.state.searched(query, result) {
                    cx.notify();
                }
            });
        }));
    }

    /// A key the rules handle, then what it does: open an entry, close, or nothing; on the entry page Up and Down scroll it a notch. Nothing once the window is closing. Input: the key, the window and the context.
    fn key(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        if window_host::leaving(cx, self.id) {
            return;
        }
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

    /// Scrolls the results the least that shows the highlighted row whole and clear of the fades (`reveal` in `LookupRows.tsx`); the first row brings back the "Recent" label above it. Input: none.
    fn reveal(&self) {
        reveal(&self.list, if self.state.nav.sel == 0 { 0 } else { self.state.item() });
    }

    /// What the pointer did to a row: a hover highlights it, a click opens its word's entry. Nothing once the window is closing. Input: the intent, the window and the context.
    fn intent(&mut self, intent: Intent, window: &mut Window, cx: &mut Context<Self>) {
        if window_host::leaving(cx, self.id) {
            return;
        }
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
            Effect::Close => child::dismiss(cx, self.id),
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

    /// Shows a read entry when it is for the entry page open now, and records it in Looked Up off this thread (the write waits on the database); an answer that comes once the window is closing is dropped, as the user never sees it. Input: the entry's number, the reading and the context.
    fn opened(&mut self, asked: u64, found: Result<Option<Entry>, String>, cx: &mut Context<Self>) {
        if window_host::leaving(cx, self.id) || !self.state.nav.answers(asked) {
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
        let below = crate::popup::appear(id, self.shown, window, cx);
        let listener = cx.listener(|this, intent: &Intent, window, cx| this.intent(*intent, window, cx));
        let content = search(
            Search { palette: &self.p, input: &self.input, page: self.page(), scroll: &self.scroll, list: &self.list },
            Rc::new(move |intent, window, cx| listener(&intent, window, cx)),
            window,
            cx,
        );
        framed(&self.p, None, content, below)
            .key_context(CONTEXT)
            .track_focus(&self.page)
            .capture_any_mouse_down(cx.listener(|this, _: &MouseDownEvent, window, cx| this.activation(window, cx)))
            .capture_key_down(cx.listener(|this, _: &KeyDownEvent, window, cx| this.activation(window, cx)))
            .on_action(cx.listener(|this, _: &Up, window, cx| this.key(Key::Up, window, cx)))
            .on_action(cx.listener(|this, _: &Down, window, cx| this.key(Key::Down, window, cx)))
            .on_action(cx.listener(|this, _: &Confirm, window, cx| this.key(Key::Enter, window, cx)))
            .on_action(cx.listener(|this, _: &Back, window, cx| this.key(Key::Escape, window, cx)))
            .on_mouse_down(MouseButton::Left, move |_, _, cx| child::dismiss(cx, id))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::path::Path;
    use std::rc::Rc;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use cue_data::dictionary::book::Book;
    use cue_data::dictionary::looked_up::{words_conn_in, Recent};
    use cue_domain::geometry::Rect;
    use cue_features::dictionary::Listing;
    use gpui_kit::{point, px, AppContext, Entity, Modifiers, TestAppContext, VisualTestContext, WindowOptions};

    use super::{bind, child, dict, window_host, Focus, Intent, Key, SearchView, Stage};

    /// Opens Search window 3 on the screen over two recent words. Inputs: the context and the Book; with no pack an entry's answer is "No pack has this word.". Return: the view, its window's context and the log of `child::tests::process`.
    fn open(cx: &mut TestAppContext, book: Book) -> (Entity<SearchView>, VisualTestContext, child::tests::Log) {
        crate::child::light(cx);
        let log = child::tests::process(cx);
        let recent = ["serene", "serif"].map(|word| Recent { word: word.into(), pos: "noun".into() });
        let words = (Vec::from(recent), Arc::new(book));
        let none = Rect { left: 0, top: 0, right: 0, bottom: 0 };
        let opened = cx.update(|cx| {
            gpui_kit::base::init(cx);
            bind(cx);
            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| SearchView::new(3, words, (none, 0), Instant::now(), window, cx))
            })
        });
        let (window, view) = opened.expect("a test window");
        child::tests::show(cx, 3, window);
        cx.run_until_parked();
        (view, VisualTestContext::from_window(window, cx), log)
    }

    /// A Book with no pack.
    fn no_pack() -> Book {
        Book::new(Vec::new())
    }

    /// A Book over one real pack file of "calm", "serene" and "serif". Input: the folder it is made in.
    fn pack(dir: &Path) -> Book {
        let path = dir.join("en.db");
        let conn = rusqlite::Connection::open(&path).expect("pack");
        conn.execute_batch("CREATE TABLE meta (k TEXT, v TEXT); CREATE TABLE entries (key TEXT PRIMARY KEY, data TEXT NOT NULL)")
            .expect("schema");
        for word in ["calm", "serene", "serif"] {
            let data = format!(r#"[{{"w":"{word}","p":"noun","s":[{{"g":"a meaning"}}]}}]"#);
            conn.execute("INSERT INTO entries VALUES (?1, ?2)", [word, data.as_str()]).expect("entry");
        }
        Book::new(vec![("en", "English", path)])
    }

    /// What the view holds: the query, the stage, the highlighted row, and whether it got an answer for an entry. Inputs: the view and its context. Return: the four.
    fn state(view: &Entity<SearchView>, cx: &mut VisualTestContext) -> (String, Stage, usize, bool) {
        view.update(cx, |v, _| (v.state.nav.query.clone(), v.state.nav.stage, v.state.nav.sel, v.entry.is_some() || v.failed.is_some()))
    }

    /// An open window takes text, arrows and Enter, and gets its entry's answer (so the tests below would see any of them).
    #[gpui_kit::test]
    fn an_open_window_acts_on_its_input(cx: &mut TestAppContext) {
        let (view, mut cx, _) = open(cx, no_pack());
        cx.simulate_keystrokes("down");
        assert_eq!(state(&view, &mut cx), (String::new(), Stage::Typing, 1, false));
        cx.simulate_keystrokes("enter");
        assert_eq!(state(&view, &mut cx), (String::new(), Stage::Entry, 1, true));
        cx.simulate_keystrokes("escape");
        cx.simulate_input("s");
        assert_eq!(state(&view, &mut cx).0, "s");
    }

    /// Cue hears of a close before any of the fade has passed, while the window is still there to fade. Inputs: the context and what closes the window.
    fn tells_cue_at_once(cx: &mut TestAppContext, close: impl FnOnce(&Entity<SearchView>, &mut VisualTestContext)) {
        let (view, mut cx, log) = open(cx, no_pack());
        assert!(log.borrow().is_empty());
        close(&view, &mut cx);
        cx.run_until_parked();
        assert_eq!(*log.borrow(), ["3 Closed"]);
        assert!(cx.windows().len() == 1 && cx.update(|_, cx| window_host::leaving(cx, 3)));
    }

    /// Escape tells Cue at once.
    #[gpui_kit::test]
    fn escape_tells_cue_at_once(cx: &mut TestAppContext) {
        tells_cue_at_once(cx, |_, cx| cx.simulate_keystrokes("escape"));
    }

    /// A click on the margin tells Cue at once.
    #[gpui_kit::test]
    fn a_margin_click_tells_cue_at_once(cx: &mut TestAppContext) {
        tells_cue_at_once(cx, |_, cx| cx.simulate_click(point(px(2.0), px(2.0)), Modifiers::none()));
    }

    /// The host's answer to a lost keyboard (decided in `slot`) tells Cue at once.
    #[gpui_kit::test]
    fn a_lost_keyboard_tells_cue_at_once(cx: &mut TestAppContext) {
        tells_cue_at_once(cx, |view, cx| view.update(cx, |v, cx| v.answer(Focus::Close, cx)));
    }

    /// Draws the next frame 16 ms on. Inputs: the window's context. Return: the opacity window 3 is drawn at.
    fn frame(cx: &mut VisualTestContext) -> f32 {
        cx.executor().advance_clock(Duration::from_millis(16));
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
        cx.update(|_, cx| window_host::opacity(cx, 3))
    }

    /// The window fades in from nothing and only ever up; closed half way it fades from where it is and only ever down, and is destroyed only after a frame was drawn at nothing.
    #[gpui_kit::test]
    fn the_fade_is_drawn_to_its_end_before_the_window_goes(cx: &mut TestAppContext) {
        let (_, mut cx, log) = open(cx, no_pack());
        let mut seen = vec![cx.update(|_, cx| window_host::opacity(cx, 3))];
        seen.extend((0..3).map(|_| frame(&mut cx)));
        assert!(seen[0] == 0.0 && seen[3] > 0.0 && seen[3] < 1.0 && seen.is_sorted(), "{seen:?}");
        cx.update(|_, cx| child::dismiss(cx, 3));
        cx.run_until_parked();
        let mut last = seen[3];
        while last > 0.0 {
            let now = frame(&mut cx);
            assert!(now <= last && cx.windows().len() == 1, "{now} after {last}");
            last = now;
        }
        assert_eq!(*log.borrow(), ["3 Closed"]);
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
        assert_eq!(*log.borrow(), ["3 Closed", "destroyed"]);
    }

    /// A window Windows refuses to fade comes up opaque and, with nothing to fade, is destroyed as it closes.
    #[gpui_kit::test]
    fn a_fade_refused_at_open_shows_the_window_opaque(cx: &mut TestAppContext) {
        crate::platform::stub::refuse_fade();
        let (_, mut cx, log) = open(cx, no_pack());
        assert_eq!((frame(&mut cx), cx.windows().len()), (1.0, 1));
        cx.update(|_, cx| child::dismiss(cx, 3));
        cx.run_until_parked();
        assert_eq!(*log.borrow(), ["3 Closed", "destroyed"]);
    }

    /// A window Windows refuses to fade on its way out is destroyed on that frame, not left on the screen.
    #[gpui_kit::test]
    fn a_fade_refused_at_close_ends_the_window(cx: &mut TestAppContext) {
        let (_, mut cx, log) = open(cx, no_pack());
        while frame(&mut cx) < 1.0 {}
        cx.update(|_, cx| child::dismiss(cx, 3));
        cx.run_until_parked();
        assert_eq!(*log.borrow(), ["3 Closed"]);
        crate::platform::stub::refuse_fade();
        cx.executor().advance_clock(Duration::from_millis(16));
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
        assert_eq!(*log.borrow(), ["3 Closed", "destroyed"]);
    }

    /// With Windows' animations off the window is there at once and gone at once.
    #[gpui_kit::test]
    fn reduced_motion_shows_and_closes_at_once(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_reduce_motion(true));
        let (_, mut cx, _) = open(cx, no_pack());
        assert_eq!(frame(&mut cx), 1.0);
        cx.update(|_, cx| child::dismiss(cx, 3));
        cx.run_until_parked();
        assert_eq!(cx.update(|_, cx| window_host::opacity(cx, 3)), 0.0);
    }

    /// After Escape the window is still there to fade, but text, arrows, Enter and a click on a row do nothing.
    #[gpui_kit::test]
    fn escape_ends_its_input_at_once(cx: &mut TestAppContext) {
        let (view, mut cx, _) = open(cx, no_pack());
        cx.simulate_keystrokes("escape");
        assert_eq!(cx.windows().len(), 1);
        cx.simulate_input("s");
        cx.simulate_keystrokes("down enter");
        cx.update(|window, cx| view.update(cx, |v, cx| v.intent(Intent::Pick(1), window, cx)));
        cx.run_until_parked();
        assert_eq!(state(&view, &mut cx), (String::new(), Stage::Typing, 0, false));
        assert!(cx.update(|window, cx| window.focused(cx).is_none()));
    }

    /// The matches of a search still under way when the window closes are dropped; while it is open they are listed.
    #[gpui_kit::test]
    fn a_pending_search_is_dropped_on_close(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().expect("dir");
        let (view, mut cx, _) = open(cx, pack(dir.path()));
        cx.simulate_input("ser");
        assert_eq!(view.update(&mut cx, |v, _| v.state.words()), ["serene", "serif"]);
        cx.update(|window, cx| {
            view.update(cx, |v, cx| {
                v.input.update(cx, |state, cx| state.set_value("c", window, cx));
                v.typed(window, cx);
            });
            child::dismiss(cx, 3);
        });
        cx.run_until_parked();
        assert_eq!(state(&view, &mut cx).0, "c");
        view.update(&mut cx, |v, _| assert_eq!(v.state.listing(), Listing::Waiting));
    }

    /// An entry shown while the window is open is written to Looked Up exactly once; one that is found only after the window closed is neither shown nor written. Every write is counted by a trigger, as a word written twice keeps one row.
    #[gpui_kit::test]
    fn only_an_entry_the_user_sees_is_recorded_and_once(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().expect("dir");
        let data = dir.path().join("data");
        let conn = words_conn_in(&data).expect("Looked Up");
        conn.execute_batch(
            "CREATE TABLE writes (word TEXT); CREATE TRIGGER count AFTER INSERT ON words BEGIN INSERT INTO writes VALUES (new.word); END",
        )
        .expect("trigger");
        let written = || {
            child::finish_writes();
            conn.query_row("SELECT coalesce(group_concat(word), '') FROM writes", [], |r| r.get::<_, String>(0)).expect("writes")
        };
        dict::set_dirs(cue_lib::host::Dirs { data, local: dir.path().join("local") });
        let (view, mut cx, _) = open(cx, pack(dir.path()));
        cx.simulate_keystrokes("enter");
        assert!(view.update(&mut cx, |v, _| v.entry.is_some()));
        assert_eq!(written(), "serene");
        cx.simulate_keystrokes("escape down");
        cx.update(|window, cx| {
            view.update(cx, |v, cx| v.key(Key::Enter, window, cx));
            child::dismiss(cx, 3);
        });
        cx.run_until_parked();
        assert_eq!(state(&view, &mut cx), (String::new(), Stage::Entry, 1, false));
        assert_eq!(written(), "serene");
    }

    /// A theme Cue sends repaints the window up in the host, and the next window is built in it.
    #[gpui_kit::test]
    fn a_theme_reaches_the_open_window_and_the_next(cx: &mut TestAppContext) {
        crate::child::light(cx);
        let at = Rect { left: 0, top: 0, right: 360, bottom: 360 };
        let words = || (Vec::new(), Arc::new(Book::new(Vec::new())));
        let up = cx.add_window(|window, cx| SearchView::new(7, words(), (at, 0), Instant::now(), window, cx));
        cx.update(|cx| window_host::keep(cx, 7, up.into()));
        let view = up.root(cx).expect("the window");
        assert!(!view.read_with(cx, |view, _| view.p.dark));
        cx.run_until_parked();
        let repaints = Rc::new(Cell::new(0));
        let counted = repaints.clone();
        let _seen = cx.update(|cx| cx.observe(&view, move |_, _| counted.set(counted.get() + 1)));
        crate::child::darken(cx);
        assert!(view.read_with(cx, |view, _| view.p.dark) && repaints.get() == 1);
        let next = cx.add_window(|window, cx| SearchView::new(8, words(), (at, 0), Instant::now(), window, cx));
        assert!(next.root(cx).expect("the window").read_with(cx, |view, _| view.p.dark));
    }
}
