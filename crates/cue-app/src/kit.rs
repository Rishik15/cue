//! File: crates/cue-app/src/kit.rs
//! Purpose: The dev Kit window (`cue-gpui --kit` alone, `--open-kit` in the window process): one ordinary window showing every `cue_ui::kit` component as the design (Artifact v19) lays them out: a shortcut tray with Reset that cycles scripted states (rest, recording with live caps, a refused combination), two selects with floating popups, toggles, buttons, the error notice with Retry, the lookup list (search well, scroll area with its fade, footer). It exists to compare the kit with the design by screenshot; no setting is saved and no key is read: live capture is Cue's recorder, wired in ticket 10. Labels and the refusal text come from `cue_lib::host` (`Chord`, `admissible`).
//! Contents: Choice — a select's state; Stage / Script — the tray's scripted states and their data; KitView — the window's state; open — build the window; modes, mics — the selects' options; the sections (shortcut, dictation, app, lookups); at_bottom / part_way — the page's end boundary and the list's middle; Render — the page.

use cue_lib::host::{admissible, Chord, Key, Mods};
use cue_runtime::log::note;
use cue_ui::kit::{
    click, emit, group, inline, list_row, page, rows, search_well, section, Action, Button, Footer, Icon, Item, Kind, Legend, Notice,
    Recorder, Reset, Row, ScrollArea, Select, SelectEvent, Shortcut, ShortcutEvent, Toggle, LIST_HEIGHT,
};
use cue_ui::state::{Menu, Outcome};
use cue_ui::tokens::Tokens;
use gpui_kit::{
    px, size, AnyWindowHandle, App, AppContext, Bounds, Context, IntoElement, ParentElement, Render, ScrollHandle, SharedString,
    Subscription, TitlebarOptions, Window, WindowBounds, WindowOptions,
};

use crate::child::Look;

/// The window title's prefix; the state follows it (`Cue Kit - rest`), which the screenshot script reads to know what the window shows.
const TITLE: &str = "Cue Kit";
/// The window's size in dip.
const WINDOW: (f32, f32) = (640.0, 820.0);
/// A word of the recent-lookups list and when it was looked up.
const WORDS: [(&str, &str); 9] = [
    ("serene", "adjective"),
    ("calm", "adjective"),
    ("ephemeral", "adjective"),
    ("lucid", "adjective"),
    ("tranquil", "adjective"),
    ("solace", "noun"),
    ("halcyon", "adjective"),
    ("respite", "noun"),
    ("placid", "adjective"),
];

/// A select's chosen option and its open state.
#[derive(Default)]
struct Choice {
    chosen: usize,
    menu: Menu,
}

impl Choice {
    /// Applies what a select reported to the state. Input: the event and the number of options.
    fn apply(&mut self, event: SelectEvent, len: usize) {
        match event {
            SelectEvent::Toggle => self.menu.toggle(self.chosen, len),
            SelectEvent::Close => self.menu.open = false,
            SelectEvent::Hover(i) => self.menu.hi = i,
            SelectEvent::Pick(i) => self.pick(i),
            SelectEvent::Key(key) => {
                if let Outcome::Picked(i) = self.menu.key(key, len, self.chosen) {
                    self.chosen = i;
                }
            }
        }
    }

    /// Chooses an option and closes the popup. Input: the option's index.
    fn pick(&mut self, i: usize) {
        self.chosen = i;
        self.menu.open = false;
    }
}

/// Where the tray's script is: at rest, recording with live caps, or showing a refused combination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Rest,
    Recording,
    Refused,
}

impl Stage {
    /// The next scripted state after a click on the tray. Return: the stage.
    fn next(self) -> Stage {
        match self {
            Stage::Rest => Stage::Recording,
            Stage::Recording => Stage::Refused,
            Stage::Refused => Stage::Rest,
        }
    }
}

/// What the scripted states show, computed with Cue's own recorder rules: the shortcut, the caps held while recording and the refusal's text.
struct Script {
    keys: Vec<SharedString>,
    live: Vec<SharedString>,
    refusal: String,
}

/// The labels of a combination's keys as Cue shows them. Input: the combination. Return: the caps.
fn caps(chord: Option<Chord>) -> Vec<SharedString> {
    chord.map(|c| c.parts()).unwrap_or_default().into_iter().map(|p| SharedString::from(p.label)).collect()
}

/// The script from Cue's `Chord` and `admissible`: Ctrl + Space, Ctrl and Alt held, and the message Cue gives a bare Space. Return: the script.
fn script() -> Script {
    let ctrl = Mods::CTRL_L.with(Mods::CTRL_R);
    let alt = Mods::ALT_L.with(Mods::ALT_R);
    let refusal = Chord::new(Mods::NONE, Some(Key::Space)).and_then(|c| admissible(&c).err()).map(|e| e.to_string()).unwrap_or_default();
    Script { keys: caps(Chord::new(ctrl, Some(Key::Space))), live: caps(Chord::new(ctrl.with(alt), None)), refusal }
}

/// The window's state: the tokens, the tray's script and stage, the selects, the toggles, the list's scroll, the page's own scroll and what has it follow the theme.
pub struct KitView {
    t: Tokens,
    script: Script,
    stage: Stage,
    mode: Choice,
    mic: Choice,
    fillers: bool,
    startup: bool,
    scroll: ScrollHandle,
    page: ScrollHandle,
    _theme: Subscription,
}

/// Opens the Kit window. Input: the app. Return: it, None when it could not be built (logged).
pub fn open(cx: &mut App) -> Option<AnyWindowHandle> {
    let bounds = Bounds::centered(None, size(px(WINDOW.0), px(WINDOW.1)), cx);
    let titlebar = Some(TitlebarOptions { title: Some(TITLE.into()), ..TitlebarOptions::default() });
    let opts = WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), titlebar, ..WindowOptions::default() };
    let built = gpui_kit::open_window(opts, cx, |_, cx| cx.new(KitView::new));
    built.map_err(|e| note(&format!("gpui: the Kit window could not be built: {e}"))).ok().map(|(window, _)| window)
}

/// The modes of the Shortcut behavior select.
fn modes() -> Vec<Item> {
    [("Hold to talk", "Hold"), ("Press to start and stop", "Toggle")]
        .map(|(label, hint)| Item { label: label.into(), hint: hint.into(), mic: false })
        .to_vec()
}

/// The microphones of the Microphone select.
fn mics() -> Vec<Item> {
    ["Microphone Array (Intel® Smart Sound Technology)", "Headset Microphone (WH-1000XM5)", "Blue Yeti"]
        .map(|label| Item { label: label.into(), hint: "".into(), mic: true })
        .to_vec()
}

impl KitView {
    /// The window at rest, following the theme. Input: the context. Return: the view.
    fn new(cx: &mut Context<Self>) -> KitView {
        let _theme = cx.observe_global::<Look>(|view, cx| {
            view.t = cx.global::<Look>().tokens();
            cx.notify();
        });
        Self::at_rest(cx.global::<Look>().tokens(), _theme)
    }

    /// The window at rest. Inputs: the tokens and what has it follow the theme. Return: the view.
    fn at_rest(t: Tokens, _theme: Subscription) -> KitView {
        KitView {
            t,
            script: script(),
            stage: Stage::Rest,
            mode: Choice::default(),
            mic: Choice::default(),
            fillers: true,
            startup: false,
            scroll: ScrollHandle::new(),
            page: ScrollHandle::new(),
            _theme,
        }
    }

    /// What the tray shows at the current stage. Return: the display state.
    fn recorder(&self) -> Recorder {
        let mut r = Recorder::new(self.script.keys.clone());
        r.recording = self.stage != Stage::Rest;
        match self.stage {
            Stage::Rest => {}
            Stage::Recording => r.held = self.script.live.clone(),
            Stage::Refused => r.message = Some(self.script.refusal.clone()),
        }
        r
    }

    /// The shortcut tray with its Reset button beside it (disabled: the script never changes the shortcut). Input: the context. Return: the element.
    fn shortcut(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = &self.t;
        let reset = Reset::new("reset", "Reset to Ctrl + Space", *t).disabled(true);
        let on = emit(cx, |v: &mut Self, e, _, cx| {
            v.stage = if e == ShortcutEvent::Start { v.stage.next() } else { Stage::Rest };
            cx.notify();
        });
        Shortcut::new("shortcut", &self.recorder(), *t, on).reset(reset)
    }

    /// The dictation section: the shortcut with its Reset, the two selects and the filler toggle. Input: the context. Return: the section.
    fn dictation(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = &self.t;
        let shortcut = self.shortcut(cx);
        let mode = Select::new(
            "mode",
            modes(),
            (self.mode.chosen, self.mode.menu),
            *t,
            emit(cx, |v: &mut Self, e, _, cx| {
                v.mode.apply(e, 2);
                cx.notify();
            }),
        );
        let mic = Select::new(
            "mic",
            mics(),
            (self.mic.chosen, self.mic.menu),
            *t,
            emit(cx, |v: &mut Self, e, _, cx| {
                v.mic.apply(e, 3);
                cx.notify();
            }),
        );
        let fillers = Toggle::new("fillers", self.fillers, "Remove fillers", *t).on_flip(click(cx, |v: &mut Self, _, cx| {
            v.fillers = !v.fillers;
            cx.notify();
        }));
        section(
            t,
            "Dictation",
            rows(
                t,
                vec![
                    Row::new("Dictation shortcut", shortcut).hint("Hold to talk, release to insert.").fit(),
                    Row::new("Shortcut behavior", mode).hint("How the shortcut starts dictation."),
                    Row::new("Microphone", mic).hint("The device Cue listens to while you dictate."),
                    Row::new("Remove fillers", fillers)
                        .hint("Drops \"um\", \"uh\" and \"you know\" from dictated text before it is inserted."),
                ],
            ),
        )
    }

    /// The app section: the start-up toggle, the update button and the history buttons. Input: the context. Return: the section.
    fn app(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = &self.t;
        let startup = Toggle::new("startup", self.startup, "Start with Windows", *t).on_flip(click(cx, |v: &mut Self, _, cx| {
            v.startup = !v.startup;
            cx.notify();
        }));
        let restart = Button::new("restart", "Restart", *t).kind(Kind::Primary);
        let clear = inline([
            Button::new("cancel", "Cancel", *t),
            Button::new("clear", "Clear all", *t).danger(),
            Button::new("export", "Export", *t).disabled(true),
        ]);
        section(
            t,
            "App",
            rows(
                t,
                vec![
                    Row::new("Start with Windows", startup),
                    Row::new("Update ready", restart).hint("Cue 0.9.2 is downloaded and installs when you restart."),
                    Row::new("Lookup history", clear).fit().hint("Clears the words you looked up. Your dictionary is not touched."),
                ],
            ),
        )
    }

    /// The recent-lookups section as the design lays it out: the search well, the scroll area of words with its bottom fade, and the footer (Close, a divider, then the main Look up). Input: the context. Return: the section.
    fn lookups(&self, _: &mut Context<Self>) -> impl IntoElement {
        let t = &self.t;
        let words =
            WORDS.iter().fold(ScrollArea::new("lookups", &self.scroll, LIST_HEIGHT, *t), |a, (word, pos)| a.row(list_row(t, *word, *pos)));
        let footer = Footer::new(
            "footer",
            "Recent lookups",
            vec![Action::new("Close", Legend::Text("esc".into()), false), Action::new("Look up", Legend::Icon(Icon::Enter), true)],
            *t,
        )
        .divided();
        section(t, "Recent lookups", group(t).child(search_well(t, "Search your lookups")).child(words).child(footer))
    }
}

impl KitView {
    /// The state the window is in, which the screenshot script reads from the title. Return: `recording`, `refused`, `select`, `lookup` (the recent-lookups list scrolled part way, fades at both edges), `scrolled` (the page at its real bottom, the footer whole) or `rest`.
    fn state(&self) -> &'static str {
        if self.stage == Stage::Recording {
            "recording"
        } else if self.stage == Stage::Refused {
            "refused"
        } else if self.mode.menu.open || self.mic.menu.open {
            "select"
        } else if part_way(-f32::from(self.scroll.offset().y), f32::from(self.scroll.max_offset().y)) {
            "lookup"
        } else if at_bottom(-f32::from(self.page.offset().y), f32::from(self.page.max_offset().y)) {
            "scrolled"
        } else {
            "rest"
        }
    }
}

/// Whether a scrolling page is at its bottom boundary: it overflows and is scrolled to within half a dip of its furthest offset. Input: how far it is scrolled down and how far it can be (both dip). Return: true at the end of a page that scrolls.
fn at_bottom(offset: f32, max: f32) -> bool {
    max > 0.0 && offset >= max - 0.5
}

/// Whether a scroll area is strictly between its start and its end, more than half a dip from each. Input: how far it is scrolled down and how far it can be (both dip). Return: true part way.
fn part_way(offset: f32, max: f32) -> bool {
    offset > 0.5 && offset < max - 0.5
}

impl Render for KitView {
    /// The page: the sections in a column with the error notice between them, on the window's colour, scrolling when the window is shorter. The title carries the state.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        window.set_window_title(&format!("{TITLE} - {}", self.state()));
        let t = self.t;
        let notice = Notice::new("Speech model missing", "whisper-small.bin could not be loaded. Download it again from Models.", t)
            .action(Button::new("retry", "Retry", t));
        page(
            &t,
            &self.page,
            [
                self.dictation(cx).into_any_element(),
                notice.into_any_element(),
                self.app(cx).into_any_element(),
                self.lookups(cx).into_any_element(),
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window state at rest.
    fn view() -> KitView {
        KitView::at_rest(cue_ui::tokens::tokens("dark", "Inter", true), Subscription::new(|| {}))
    }

    /// The Kit window takes the colours of a theme Cue sends while it is up.
    #[gpui_kit::test]
    fn a_theme_repaints_the_kit(cx: &mut gpui_kit::TestAppContext) {
        crate::child::light(cx);
        let kit = cx.update(|cx| cx.new(KitView::new));
        assert!(!kit.read_with(cx, |kit, _| kit.t.dark));
        crate::child::darken(cx);
        assert!(kit.read_with(cx, |kit, _| kit.t.dark));
    }

    /// The state names follow what is open, the tray's stage first.
    #[test]
    fn the_title_state_follows_what_is_open() {
        let mut v = view();
        assert_eq!(v.state(), "rest");
        v.mic.menu.open = true;
        assert_eq!(v.state(), "select");
        v.stage = Stage::Recording;
        assert_eq!(v.state(), "recording");
        v.stage = Stage::Refused;
        assert_eq!(v.state(), "refused");
        v.stage = Stage::Rest;
        v.mic.menu.open = false;
        assert_eq!(v.state(), "rest");
    }

    /// A page counts as scrolled only at its end: not when it fits, not at the start, not part way.
    #[test]
    fn scrolled_means_the_pages_end() {
        assert!(!at_bottom(0.0, 0.0) && !part_way(0.0, 0.0));
        assert_eq!([0.0, 40.0, 100.0].map(|at| part_way(at, 100.0)), [false, true, false]);
        for (at, want) in [(0.0, false), (40.0, false), (299.0, false), (300.0, true)] {
            assert_eq!(at_bottom(at, 300.0), want, "at {at}");
        }
    }

    /// The script comes from Cue's rules: Ctrl + Space, Ctrl and Alt live, and Cue's refusal for a bare Space; the stages cycle and show them.
    #[test]
    fn the_script_shows_cues_own_labels_and_refusal() {
        let mut v = view();
        assert_eq!(v.script.keys, ["Ctrl", "Space"]);
        assert_eq!(v.script.live, ["Ctrl", "Alt"]);
        assert!(v.script.refusal.starts_with("Add a modifier key"));
        assert!(!v.recorder().recording);
        v.stage = v.stage.next();
        assert!(v.recorder().recording && v.recorder().held == ["Ctrl", "Alt"]);
        v.stage = v.stage.next();
        assert_eq!(v.recorder().message.as_deref(), Some(v.script.refusal.as_str()));
        assert_eq!(v.stage.next(), Stage::Rest);
    }
}
