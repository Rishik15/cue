//! File: crates/cue-features/src/dictionary/window.rs
//! Purpose: The dictionary's window as the resident app knows it: Tauri's own lifecycle (`cue_domain`'s `dictionary/state.rs`: one lookup or window up, what it is opened on handed over once, on the later of "ready" and the decision) over a window shown by the window process, which gets ready at the press while the selection is still read. Added here is only what the process brings: every message about the window names its surface's generation, and one of an older surface changes nothing; and the Search window reads Escape itself only from the moment its process says it has the keyboard, so until then Escape still drops the open.
//! Contents: Opening — what the session does not hold; Window — press / opened / ready / decided / focused / ended / close, and what the keys need to know (is_up / card / reads_escape); tests.

use std::time::{Instant, SystemTime};

use cue_domain::blur::Focus;
use cue_domain::dictionary::state::{Mode, Phase, Press as Action, Session, State};
use cue_domain::placement::Anchor;
use cue_process::surface::Show;

/// What a window opens on beside its session: the Card's word (None: the Search window) and the moment of the press, on the one clock both processes share.
type Opening = (Option<String>, SystemTime);

/// The one window up, if any: its lifecycle, its surface's generation and which surface has had the keyboard.
pub struct Window {
    state: State<Opening>,
    surface: u64,
    focus: Focus,
}

impl Default for Window {
    /// No window up.
    fn default() -> Self {
        Window { state: State::CLOSED, surface: 0, focus: Focus::new() }
    }
}

impl Window {
    /// What a press of the shortcut does now, as Tauri's. Input: the moment of the press. Return: the action; nothing changes until the caller acts on it.
    pub fn press(&self, at: Instant) -> Action {
        self.state.press(at)
    }

    /// A window was asked for, in place of any other. Inputs: its surface's generation and the moment of the press or click that asked.
    pub fn opened(&mut self, surface: u64, at: Instant) {
        self.state.close();
        self.state.begin(at);
        self.surface = surface;
    }

    /// The window process is ready for `surface`. Return: its generation and what to hand over now, None when it is not decided yet, was handed over or is not the one up.
    pub fn ready(&mut self, surface: u64) -> Option<(u64, Show)> {
        let id = self.state.current();
        (self.is(surface) && self.state.page_ready(id)).then(|| self.hand_over()).flatten()
    }

    /// The open in flight was decided. Input: the Card's word (None: the Search window), the anchor, the reading direction with the window the shortcut was pressed in, and the moment of the press. Return: as `ready`, None when the process is not ready yet or is gone.
    pub fn decided(&mut self, word: Option<String>, anchor: Anchor, (rtl, source): (bool, isize), pressed: Instant) -> Option<(u64, Show)> {
        let id = self.state.current();
        let mode = if word.is_some() { Mode::Card } else { Mode::Search };
        let open = Some((word, SystemTime::now() - pressed.elapsed()));
        let ready = self.state.publish(id, Session { id, mode, anchor, rtl, source, placed: None, open })?;
        ready.then(|| self.hand_over()).flatten()
    }

    /// Takes what the window opens on, once. Return: the surface's generation and what its process is told.
    fn hand_over(&mut self) -> Option<(u64, Show)> {
        let (id, (word, pressed)) = self.state.claim()?;
        let session = self.state.session(id)?;
        let Anchor { lines, work, scale, .. } = session.anchor.clone();
        Some((self.surface, Show { word, lines, work, scale, rtl: session.rtl, source: session.source, pressed }))
    }

    /// The window of `surface` has the keyboard; one of an older surface changes nothing.
    pub fn focused(&mut self, surface: u64) {
        if self.is(surface) {
            self.focus.gained(surface);
        }
    }

    /// The window of `surface` is closed, or gone with its process, so the next press opens a new one. Return: whether it was the one up.
    pub fn ended(&mut self, surface: u64) -> bool {
        self.is(surface) && self.close().is_some()
    }

    /// Forgets the window up and what it opened on. Return: its surface's generation, for the caller to close; None when none was up.
    pub fn close(&mut self) -> Option<u64> {
        self.is_up().then(|| {
            self.state.close();
            self.surface
        })
    }

    /// Whether `surface` is the one up.
    fn is(&self, surface: u64) -> bool {
        self.is_up() && self.surface == surface
    }

    /// Whether a window is up, shown or not.
    pub fn is_up(&self) -> bool {
        self.state.phase() != Phase::Idle
    }

    /// Whether a Card is up, from the moment it is decided: the hook then swallows Escape, and a typed key closes it.
    pub fn card(&self) -> bool {
        self.state.is_card()
    }

    /// Whether the Search window is up and has had the keyboard, so it reads Escape itself.
    pub fn reads_escape(&self) -> bool {
        self.state.is_search() && self.focus.held(self.surface)
    }
}

#[cfg(test)]
mod tests {
    use super::{Anchor, Instant, Show, Window};
    use cue_domain::geometry::Rect;

    /// Decides the open in flight. Input: the window and the Card's word, None for the Search window. Return: what is handed over.
    fn decide(window: &mut Window, word: Option<&str>) -> Option<(u64, Show)> {
        let work = Rect { left: 0, top: 0, right: 1920, bottom: 1040 };
        let line = Rect { left: 10, top: 20, right: 60, bottom: 40 };
        let anchor = Anchor { lines: vec![line], work, scale: 1.5, source: "none", ms: 0 };
        window.decided(word.map(Into::into), anchor, (true, 7), Instant::now())
    }

    /// The surface and the word handed over. Input: what was handed over.
    fn handed(over: Option<(u64, Show)>) -> Option<(u64, Option<String>)> {
        over.map(|(surface, show)| (surface, show.word))
    }

    /// A window just opened as `surface`.
    fn opened(surface: u64) -> Window {
        let mut window = Window::default();
        window.opened(surface, Instant::now());
        window
    }

    /// Ready before the decision or after it: the window is handed over once, whole, on the later of the two; a Card is one from its decision, as Tauri's.
    #[test]
    fn it_is_handed_over_once_in_either_order() {
        let mut window = opened(3);
        assert_eq!(window.ready(3), None);
        assert!(!window.card());
        let (surface, show) = decide(&mut window, Some("serene")).expect("both are there");
        assert_eq!((surface, show.word.as_deref(), show.lines.len()), (3, Some("serene"), 1));
        assert_eq!((show.work.right, show.scale, show.rtl, show.source), (1920, 1.5, true, 7));
        assert!(window.card() && !window.reads_escape());
        assert_eq!(window.ready(3), None, "handed over already");

        let mut window = opened(4);
        assert_eq!(decide(&mut window, Some("calm")), None);
        assert!(window.card());
        assert_eq!(handed(window.ready(4)), Some((4, Some("calm".into()))));
    }

    /// The Search window reads Escape itself only once the window process says it has the keyboard; the next one starts without it.
    #[test]
    fn search_reads_escape_once_it_has_the_keyboard() {
        let mut window = opened(4);
        window.ready(4);
        assert_eq!(handed(decide(&mut window, None)), Some((4, None)));
        assert!(!window.reads_escape() && !window.card(), "Escape still drops the open");
        window.focused(3);
        assert!(!window.reads_escape(), "an older window's keyboard");
        window.focused(4);
        assert!(window.reads_escape());
        window.opened(5, Instant::now());
        decide(&mut window, None);
        assert!(!window.reads_escape());
    }

    /// What comes late of an older window after a second press replaced it neither hands over nor ends the one up.
    #[test]
    fn an_older_window_changes_nothing() {
        let mut window = opened(1);
        assert_eq!(window.close(), Some(1));
        window.opened(2, Instant::now());
        assert_eq!(decide(&mut window, Some("calm")), None);
        assert_eq!(window.ready(1), None);
        assert!(!window.ended(1));
        assert!(window.is_up());
        assert_eq!(handed(window.ready(2)), Some((2, Some("calm".into()))));
        assert!(window.ended(2));
        assert!(!window.card() && !window.is_up());
    }

    /// A window that was closed or died with its process while the selection was read is not handed the decision that comes late.
    #[test]
    fn a_decision_after_the_end_is_dropped() {
        let mut window = opened(1);
        window.ready(1);
        assert!(window.ended(1));
        assert_eq!(decide(&mut window, Some("calm")), None);
        assert_eq!(window.close(), None);
    }
}
