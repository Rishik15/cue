//! File: popup.rs
//! Purpose: The one dictionary window: built at the press beside its anchor (a Card, or the Search window), and destroyed on close, so idle keeps no window, view or pack connection. Placement is cue_lib's (`placement`): sizes in dip become physical pixels at the anchor monitor's scale, the window is the placed card grown by the transparent margin, and GPUI gets it in that monitor's logical pixels.
//! Contents: windowed / headless_when_empty — attach GPUI to the display only while a window is up; Popup / Open — the open window, if any, and the number of the last one; px_of / placed — the placement of a card of a size on an anchor; window_rect — the window round a placed card; options — the GPUI window options at a physical rectangle; open_card / open_search — build each; close / close_if — destroy it; is_open / is_card — what is up.

use std::time::Instant;

use cue_lib::host::dictionary::{Entry, Recent};
use cue_lib::host::{self, Anchor, FrontWatch, Kind, Placed, Rect, Request};
use gpui_kit::{
    px, size, AnyWindowHandle, App, AppContext, Bounds, Global, GraphicalEnvironment, TitlebarOptions, WindowBackgroundAppearance,
    WindowBounds, WindowKind, WindowOptions, WindowingRequest,
};

use crate::card::CardView;
use crate::events::set_card_up;
use crate::search::SearchView;
use crate::surface::{CARD_MAX_H, CARD_W, MARGIN, SEARCH};

/// The window that is up: its handle, its number, whether it is a Card, and a Card's click-away watch (dropped with it).
pub struct Open {
    pub window: AnyWindowHandle,
    pub id: u64,
    pub card: bool,
    pub watch: Option<FrontWatch>,
}

/// The open window, if any, and the number of the last one built.
#[derive(Default)]
pub struct Popup {
    pub open: Option<Open>,
    last: u64,
}

impl Global for Popup {}

/// The window title, which the measuring script finds the window by (as Cue's webview window).
const TITLE: &str = "Cue Dictionary";

/// A dip length as physical pixels at a scale. Input: the length and the scale. Return: the pixels, at least 1.
pub fn px_of(dip: f32, scale: f32) -> i32 {
    host::to_px(f64::from(dip), f64::from(scale)).unwrap_or(1)
}

/// Where a card of `w` by `h` dip goes on an anchor: beside its first line as `kind` places it, centred when the anchor has no line. Input: the anchor, the kind, the size in dip and the reading direction. Return: the placement, None when there is no room.
pub fn placed(a: &Anchor, kind: Kind, (w, h): (f32, f32), rtl: bool) -> Option<Placed> {
    let scale = f64::from(a.scale);
    let size = (px_of(w, a.scale), px_of(h, a.scale));
    if a.lines.is_empty() {
        return host::centred(a.work, size, scale);
    }
    host::place(&Request { lines: &a.lines, kind, work: a.work, size, scale, rtl })
}

/// The window round a placed card: the card grown by the transparent margin. Input: the placement and the scale. Return: the rectangle in physical pixels.
pub fn window_rect(p: &Placed, scale: f32) -> Rect {
    host::grown(p.rect, px_of(MARGIN, scale))
}

/// The options of a dictionary window at a physical rectangle: a borderless, topmost, transparent PopUp on the anchor's monitor, in that monitor's logical pixels; it takes the keyboard only when `focus`. Input: the app, the rectangle, the scale and whether it takes the keyboard. Return: the options.
fn options(cx: &App, r: Rect, scale: f32, focus: bool) -> WindowOptions {
    let at = |v: i32| px(v as f32 / scale);
    let bounds = Bounds::new(gpui_kit::point(at(r.left), at(r.top)), size(at(r.right - r.left), at(r.bottom - r.top)));
    let display_id = cx.displays().into_iter().find(|d| d.bounds().contains(&bounds.center())).map(|d| d.id());
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions { title: Some(TITLE.into()), appears_transparent: true, traffic_light_position: None }),
        focus,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id,
        window_background: WindowBackgroundAppearance::Transparent,
        ..WindowOptions::default()
    }
}

/// Attaches GPUI to the display (DirectX devices and the vsync thread) before a window is built; it starts headless. Input: the app.
fn windowed(cx: &mut App) {
    if cx.graphical_environment().is_none() {
        cx.request_windowing(WindowingRequest::Windowed(GraphicalEnvironment::detect())).detach();
    }
}

/// Detaches GPUI from the display once no window is left, so the DirectX devices and the vsync thread (a `DwmFlush` every frame) are gone at idle. Input: the app.
pub fn headless_when_empty(cx: &mut App) {
    if cx.windows().is_empty() && cx.graphical_environment().is_some() {
        cx.request_windowing(WindowingRequest::Headless).detach();
    }
}

/// The next window's number. Input: the app. Return: the number.
fn next_id(cx: &mut App) -> u64 {
    let popup = cx.default_global::<Popup>();
    popup.last += 1;
    popup.last
}

/// Builds the Card of a word: placed first at the tallest card, then the view measures its content and moves the window to its own height before it fades in; it never takes the keyboard. The entry goes to Looked Up once shown. Input: the app, the entry, the anchor, the reading direction, the word's window and the moment of the press. Return: none; a failure is logged.
pub fn open_card(cx: &mut App, entry: Entry, anchor: Anchor, rtl: bool, source: isize, pressed: Instant) {
    let Some(first) = placed(&anchor, Kind::Card, (CARD_W, CARD_MAX_H), rtl) else {
        return host::note("dictionary: no room for the card");
    };
    let id = next_id(cx);
    windowed(cx);
    let opts = options(cx, window_rect(&first, anchor.scale), anchor.scale, false);
    let built = gpui_kit::open_window(opts, cx, |window, cx| {
        crate::platform::no_activate(window);
        cx.new(|_| CardView::new(id, entry.clone(), anchor, rtl, source, pressed))
    });
    match built {
        Ok((window, _)) => {
            cx.default_global::<Popup>().open = Some(Open { window, id, card: true, watch: None });
            set_card_up(true);
            host::dictionary::record(&entry);
        }
        Err(e) => host::note(&format!("dictionary: the card window could not be built: {e}")),
    }
}

/// Builds the Search window at its fixed 360 by 360 dip beside the anchor (centred when there is none); it takes the keyboard. Input: the app, the anchor, the recent words, whether a pack is installed and the moment of the press. Return: none; a failure is logged.
pub fn open_search(cx: &mut App, anchor: Anchor, recent: Vec<Recent>, pack: bool, pressed: Instant) {
    let Some(at) = placed(&anchor, Kind::Search, (SEARCH, SEARCH), false) else {
        return host::note("dictionary: no room for the search window");
    };
    let id = next_id(cx);
    windowed(cx);
    let opts = options(cx, window_rect(&at, anchor.scale), anchor.scale, true);
    let book = std::sync::Arc::new(host::dictionary::book());
    let built = gpui_kit::open_window(opts, cx, |window, cx| cx.new(|cx| SearchView::new(id, (recent, pack, book), pressed, window, cx)));
    match built {
        Ok((window, _)) => cx.default_global::<Popup>().open = Some(Open { window, id, card: false, watch: None }),
        Err(e) => host::note(&format!("dictionary: the search window could not be built: {e}")),
    }
}

/// Destroys the open window, ending a Card's watch. Input: the app.
pub fn close(cx: &mut App) {
    let Some(open) = cx.default_global::<Popup>().open.take() else {
        return;
    };
    set_card_up(false);
    drop(open.watch);
    let _ = open.window.update(cx, |_, window, _| window.remove_window());
    host::note("dictionary: window closed");
}

/// Destroys window `id` if it is the one up (a late close of an older window does nothing). Input: the app and the number.
pub fn close_if(cx: &mut App, id: u64) {
    if cx.default_global::<Popup>().open.as_ref().is_some_and(|o| o.id == id) {
        close(cx);
    }
}

/// Whether a dictionary window is up. Input: the app. Return: the answer.
pub fn is_open(cx: &mut App) -> bool {
    cx.default_global::<Popup>().open.is_some()
}

/// Whether the window up is a Card. Input: the app. Return: the answer.
pub fn is_card(cx: &mut App) -> bool {
    cx.default_global::<Popup>().open.as_ref().is_some_and(|o| o.card)
}
