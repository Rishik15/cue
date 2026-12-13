//! File: crates/cue-app/src/settings/mod.rs
//! Purpose: The Settings window in the window process (Tauri's settings window, drawn by `cue_ui::settings`), up beside any dictionary window and outside their slot: an ordinary 797 by 565 window (at least 640 by 420) built hidden, placed where it was last (`place`), or centred on the monitor in front, then shown and given the keyboard with Tauri's `focus_window` (never GPUI's activation, which injects an Alt press); no system title bar, its header drags it and carries its own minimize and close; it remembers its normal bounds when it closes and stays inside its work area through a display change; the sidebar's search and the page history; the General page. A choice shows at once and goes to Cue, which saves it and answers (`Ask::Setting`); the window never writes a setting itself. It follows the theme as every window does.
//! Contents: Up / up — the Settings window up, as a GPUI global; open / own / shown — build it, make it the one up, and a test's; raise — show it and bring it forward; remember — tell Cue its bounds; close / closed — destroy it, or forget one the system destroyed; saved — Cue answered a choice; frame — its corners and edge; style — the field's colours; SettingsView — the view; its new / refits / repaint / choose / menu_event / header / typed / find_key / opened / reveal; Render; `general` — the sidebar and the General page.

mod general;
mod place;

use std::cell::Cell;
use std::rc::Rc;

use futures::channel::mpsc::unbounded;
use futures::StreamExt;

use cue_features::settings::{Find, History, Key, Outcome, Pick, Shown, BOUNDS, PAGES, UNLOAD, UNLOAD_SECS};
use cue_lib::host;
use cue_process::surface::{Told, Values};
use cue_runtime::log::note;
use cue_ui::kit::SelectEvent;
use cue_ui::settings::grid::{H, W};
use cue_ui::settings::{shell, Header, HeaderEvent, Skin};
use cue_ui::state::Outcome as MenuOutcome;
use gpui_kit::base::input::{InputEditorStyle, InputEvent, InputState};
use gpui_kit::{
    point, px, size, AnyWindowHandle, App, AppContext, Bounds, Context, Entity, Focusable, Global, InteractiveElement, IntoElement,
    ParentElement, Pixels, Render, ScrollHandle, Styled, Subscription, Task, TitlebarOptions, WeakEntity, Window, WindowBounds, WindowId,
    WindowOptions,
};
use serde_json::{json, Value};

use crate::child::{self, Look};
use crate::window_host;

/// The window's title, which the scripts find it by (Tauri's settings window is "Cue").
const TITLE: &str = "Cue";
/// The smallest the window may be made (`tauri.conf.json`).
const MIN: (f32, f32) = (640.0, 420.0);

/// The Settings window up and its generation, so Cue's answers and a raise reach it.
struct Up(u64, AnyWindowHandle, WeakEntity<SettingsView>);

impl Global for Up {}

/// The Settings window: its generation, skin, values, page history, search with its field and the scrolls, the unload menu, the row flashing (its id and a count that replays it), where that row was last laid out, what keeps it inside its work area, and its subscriptions.
pub struct SettingsView {
    id: u64,
    skin: Skin,
    shown: Shown,
    history: History,
    find: Find,
    input: Entity<InputState>,
    results: ScrollHandle,
    page: ScrollHandle,
    menu: cue_ui::state::Menu,
    flash: Option<(&'static str, u32)>,
    flashed: Rc<Cell<Option<Bounds<Pixels>>>>,
    _refit: Option<(Subscription, Task<()>)>,
    _subs: Vec<Subscription>,
}

/// Builds the Settings window as window `id` on the values Cue sent, hidden, then moves it to where it opens (twice, as a move onto a monitor of another scale resizes it) before its first layout; the view keeps it inside its work area from then on (`refits`). Its own close request goes down the close queue. It is shown with the keyboard and Cue told; a dictionary window up stays. Inputs: the app, the generation and the values. Return: whether it is up.
pub fn open(cx: &mut App, id: u64, values: Values) -> bool {
    if !window_host::windowed(cx) {
        return false;
    }
    let target = place::target(values.get(BOUNDS));
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(W), px(H)), cx))),
        titlebar: Some(TitlebarOptions { title: Some(TITLE.into()), appears_transparent: true, traffic_light_position: None }),
        window_min_size: Some(size(px(MIN.0), px(MIN.1))),
        focus: false,
        show: false,
        ..WindowOptions::default()
    };
    let built = gpui_kit::open_window(opts, cx, |window, cx| {
        window_host::own_close(window, cx, id);
        let view = cx.new(|cx| SettingsView::new(id, values, window, cx));
        if let (Some(handle), Some(target)) = (crate::platform::handle(window), target) {
            let content = window.viewport_size();
            let frame = place::frame(handle, (f32::from(content.width), f32::from(content.height)), window.scale_factor());
            let at = place::opening(target, frame);
            cue_platform::move_window(handle, at);
            cue_platform::move_window(handle, at);
        }
        window.bounds_changed(cx);
        view
    });
    let Some((window, view)) = built.map_err(|e| note(&format!("settings: the window could not be built: {e}"))).ok() else {
        return false;
    };
    own(cx, id, window, &view);
    true
}

/// Makes a built Settings window window `id`, brings it forward and tells Cue. Inputs: the app, the generation, the window and its view.
fn own(cx: &mut App, id: u64, window: AnyWindowHandle, view: &Entity<SettingsView>) {
    cx.set_global(Up(id, window, view.downgrade()));
    raise(cx, id);
    child::tell(cx, id, &Told::Shown);
}

/// Opens a test's Settings window as window `id` on no values, as `open` does but without the display. Inputs: the test's app and the generation.
#[cfg(test)]
pub fn shown(cx: &mut gpui_kit::TestAppContext, id: u64) {
    let window = cx.add_window(|window, cx| SettingsView::new(id, Values::default(), window, cx));
    cx.update(|cx| {
        let view = window.root(cx).expect("the view");
        own(cx, id, window.into(), &view);
    });
}

/// The Settings window and its view when window `id` is the one up. Inputs: the app and the generation. Return: the two.
fn up(cx: &App, id: u64) -> Option<(AnyWindowHandle, Entity<SettingsView>)> {
    cx.try_global::<Up>().filter(|u| u.0 == id).and_then(|u| Some((u.1, u.2.upgrade()?)))
}

/// Shows the Settings window and brings it forward with the keyboard, restored when minimized (opened, or opened again from the tray, a launch or its shortcut), with Tauri's `focus_window` on this thread, the window's own: GPUI's `activate_window` injects an Alt press that Cue's keyboard hook sees (INVARIANTS). Inputs: the app and the generation.
pub fn raise(cx: &mut App, id: u64) {
    let Some((window, _)) = up(cx, id) else { return };
    let _ = window.update(cx, |_, window, _| {
        if !crate::platform::show(window) {
            note("settings: the window could not be shown");
        }
        if let Some(handle) = crate::platform::handle(window) {
            host::focus_window(handle);
        }
    });
}

/// Tells Cue the Settings window's normal bounds to save, when it is window `id`; Cue checks them at its settings door. Called before Cue hears that it closed, while it still takes the window's messages. Inputs: the app and the generation.
/// shortcut: saved only when the window closes, so quitting Cue with Settings open keeps the last saved place; save at the end of each move or resize if that is missed.
pub fn remember(cx: &mut App, id: u64) {
    let Some((window, _)) = up(cx, id) else { return };
    let bounds = window.update(cx, |_, window, _| crate::platform::handle(window).and_then(place::remembered)).ok().flatten();
    if let Some(bounds) = bounds {
        child::tell(cx, id, &Told::Set(BOUNDS.to_owned(), bounds));
    }
}

/// Destroys the Settings window when it is window `id`. Inputs: the app and the generation. Return: whether it was.
pub fn close(cx: &mut App, id: u64) -> bool {
    let Some(up) = cx.try_global::<Up>().filter(|u| u.0 == id).map(|u| u.1) else {
        return false;
    };
    cx.remove_global::<Up>();
    let _ = up.update(cx, |_, window, _| window.remove_window());
    true
}

/// A window the system destroyed: when it is the Settings window, its generation is over (`child::gone`). Inputs: the app and the window.
pub fn closed(cx: &mut App, window: WindowId) {
    if let Some(id) = cx.try_global::<Up>().filter(|u| u.1.window_id() == window).map(|u| u.0) {
        child::gone(cx, id);
    }
}

/// Cue answered a choice of window `id`: the value it has now. Inputs: the app, the generation, the key and the value.
pub fn saved(cx: &mut App, id: u64, key: &str, now: Value) {
    let Some((_, view)) = up(cx, id) else { return };
    view.update(cx, |view, cx| {
        view.shown.saved(key, now);
        cx.notify();
    });
}

/// Rounds the window's corners, its edge in the sidebar's colour, logging a refusal. Inputs: the window and the skin.
fn frame(window: &Window, skin: &Skin) {
    if !crate::platform::frame(window, skin.sidebar) {
        note("settings: Windows refused the window's corners or edge");
    }
}

/// The search field's colours. Input: the skin. Return: the style.
fn style(s: &Skin) -> InputEditorStyle {
    InputEditorStyle { foreground: s.ink, muted_foreground: s.placeholder, caret: s.ink, selection: s.mark, ..Default::default() }
}

impl SettingsView {
    /// The window on its values, on the General page, its search field empty (it takes the keyboard when pressed, as Tauri's). Inputs: the generation, the values, the window and the context. Return: the view.
    fn new(id: u64, values: Values, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let skin = cx.global::<Look>().skin();
        let input = cx.new(|cx| {
            let mut state = InputState::new(window, cx).placeholder("Search settings...");
            state.set_editor_style(style(&skin));
            state
        });
        let subs = vec![
            cx.subscribe_in(&input, window, |this, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    this.typed(cx);
                }
            }),
            cx.observe_global_in::<Look>(window, Self::repaint),
        ];
        frame(window, &skin);
        SettingsView {
            id,
            skin,
            shown: Shown::new(values),
            history: History::new(PAGES[0].id),
            find: Find::default(),
            input,
            results: ScrollHandle::new(),
            page: ScrollHandle::new(),
            menu: cue_ui::state::Menu::default(),
            flash: None,
            flashed: Rc::new(Cell::new(None)),
            _refit: crate::platform::handle(window).map(|h| Self::refits(h, window, cx)),
            _subs: subs,
        }
    }

    /// Keeps the window inside its work area (`place::refit`) after a display change (GPUI's observer) or a work-area change (the window procedure, `on_work_area`, which also keeps its least size within the work area). The refit waits for the update that heard the change to finish: moving the window inside one has GPUI's resize and move callbacks find the app borrowed and drop the new size. The task ends with the view, so no refit reaches a closed window or a later one. Inputs: the window's handle, the window and the context. Return: the display subscription and the task.
    fn refits(handle: isize, window: &Window, cx: &mut Context<Self>) -> (Subscription, Task<()>) {
        let (changed, mut changes) = unbounded::<()>();
        let heard = changed.clone();
        if !crate::platform::on_work_area(window, move || {
            let _ = heard.unbounded_send(());
        }) {
            note("settings: Windows refused to report work-area changes");
        }
        let displays = cx.observe_displays(move |_, _| {
            let _ = changed.unbounded_send(());
        });
        let task = cx.spawn(async move |_, _| {
            while changes.next().await.is_some() {
                place::refit(handle);
            }
        });
        (displays, task)
    }

    /// The theme changed: the window and its field take the new colours. Input: the context.
    fn repaint(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.skin = cx.global::<Look>().skin();
        frame(window, &self.skin);
        let style = style(&self.skin);
        self.input.update(cx, |state, cx| {
            state.set_editor_style(style);
            cx.notify();
        });
        cx.notify();
    }

    /// The user chose a value: it shows at once and goes to Cue to be saved. Inputs: the key, the value and the context.
    fn choose(&mut self, key: &str, value: Value, cx: &mut Context<Self>) {
        self.shown.choose(key, value.clone());
        child::tell(cx, self.id, &Told::Set(key.to_owned(), value));
        cx.notify();
    }

    /// The unload menu's events, as the kit select's: open and close, highlight, pick (which chooses the delay's seconds) and keys. Inputs: the event, the option chosen now and the context.
    fn menu_event(&mut self, event: SelectEvent, chosen: usize, cx: &mut Context<Self>) {
        let len = UNLOAD.len();
        let picked = match event {
            SelectEvent::Toggle => {
                self.menu.toggle(chosen, len);
                None
            }
            SelectEvent::Close => {
                self.menu.open = false;
                None
            }
            SelectEvent::Hover(i) => {
                self.menu.hi = i;
                None
            }
            SelectEvent::Pick(i) => {
                self.menu.open = false;
                Some(i)
            }
            SelectEvent::Key(key) => match self.menu.key(key, len, chosen) {
                MenuOutcome::Picked(i) => Some(i),
                _ => None,
            },
        };
        if let Some((_, secs)) = picked.and_then(|i| UNLOAD.get(i)) {
            self.choose(UNLOAD_SECS, json!(secs), cx);
        }
        cx.notify();
    }

    /// The header's buttons: the history arrows, minimize, and close (as any window's own close). Inputs: the event, the window and the context.
    fn header(&mut self, event: HeaderEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            HeaderEvent::Back => self.history.back(),
            HeaderEvent::Forward => self.history.forward(),
            HeaderEvent::Minimize => window.minimize_window(),
            HeaderEvent::Close => child::close(self.id),
        }
        cx.notify();
    }

    /// The field changed: the search follows it. Input: the context.
    fn typed(&mut self, cx: &mut Context<Self>) {
        self.find.typed(self.input.read(cx).value().to_string());
        cx.notify();
    }

    /// A search key while the field has the keyboard: the arrows, Enter and Escape as the Tauri sidebar reads them. Inputs: the key, the window and the context. Return: whether the key was the search's.
    fn find_key(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let typing = self.input.focus_handle(cx).is_focused(window);
        if !typing || (!self.find.querying() && key != Key::Escape) {
            return false;
        }
        match self.find.key(key, PAGES) {
            Outcome::Open(pick) => self.opened(pick, window, cx),
            Outcome::Clear => self.input.update(cx, |state, cx| state.set_value("", window, cx)),
            Outcome::Nothing => cx.notify(),
        }
        true
    }

    /// A result was chosen (by Enter or a click): the field empties, its page opens, and a setting's row is scrolled to the middle of the page and flashed (`openSetting`). Inputs: the result, the window and the context.
    fn opened(&mut self, (page, row): Pick, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |state, cx| state.set_value("", window, cx));
        self.find.typed(String::new());
        self.history.go(page);
        if let Some(row) = row {
            let count = self.flash.map_or(0, |(_, n)| n + 1);
            self.flash = Some((row, count));
            self.flashed.set(None);
            cx.on_next_frame(window, |this, _, cx| this.reveal(cx));
        }
        cx.notify();
    }

    /// Scrolls the page so the flashed row, as last laid out, sits in its middle. shortcut: it moves at once where Tauri scrolls smoothly; animate the offset with `motion` when a page is long enough to scroll far. Input: the context.
    fn reveal(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.flashed.get() else { return };
        let view = self.page.bounds();
        let offset = self.page.offset();
        let top = row.top() - view.top() - offset.y;
        let wanted = (top - (view.size.height - row.size.height) / 2.0).clamp(px(0.0), self.page.max_offset().y);
        self.page.set_offset(point(offset.x, -wanted));
        cx.notify();
    }
}

impl Render for SettingsView {
    /// The shell: the header with the page's name and arrows, the sidebar with the search, and the open page.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.skin.clone();
        let this = cx.entity().downgrade();
        let name = PAGES.iter().find(|p| p.id == self.history.current()).map_or("", |p| p.label);
        let on_header = this.clone();
        let header = Header::new(
            name,
            (self.history.can_back(), self.history.can_forward()),
            &s,
            Rc::new(move |e, w, cx| drop(on_header.update(cx, |v, cx| v.header(e, w, cx)))),
        );
        let sidebar = general::sidebar(self, &this);
        let page = general::page(self, &this, window, cx);
        let on_key = cx.listener(|this, e: &gpui_kit::KeyDownEvent, window, cx| {
            let key = match e.keystroke.key.as_str() {
                "up" => Key::Up,
                "down" => Key::Down,
                "enter" => Key::Enter,
                "escape" => Key::Escape,
                _ => return,
            };
            if !e.keystroke.modifiers.modified() && this.find_key(key, window, cx) {
                cx.stop_propagation();
            }
        });
        gpui_kit::div().size_full().capture_key_down(on_key).child(shell(header, sidebar, page, &self.page, &s))
    }
}
