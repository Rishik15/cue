//! File: crates/cue-app/src/popup.rs
//! Purpose: The one dictionary window: built at the press beside its anchor (a Card, or the Search window), and destroyed on close, so idle keeps no window, view or pack connection. Placement is cue_lib's (`placement`): sizes in dip become physical pixels at the anchor monitor's scale, the window is the placed card grown by the transparent margin, and GPUI gets it in that monitor's logical pixels.
//! Contents: phase — a timing line of a press; windowed / headless_when_empty / closed — attach GPUI to the display only while a window is up, and forget a window the system destroyed; Popup / Open — the open window, if any; px_of / placed — the placement of a card of a size on an anchor; window_rect — the window round a placed card; on_work — whether a display is the anchor's monitor; options — the GPUI window options at a physical rectangle; built — keep a built window or go headless again; open_card / open_search — build each; close / close_if — destroy it, ending its watch; is_open / is_card — what is up; tests.

use std::time::Instant;

use cue_data::dictionary::book::Entry;
use cue_domain::geometry::Rect;
use cue_domain::placement::{Anchor, Kind, Placed, Request};
use cue_lib::host;
use cue_lib::host::dictionary::Recent;
use cue_platform::FrontWatch;
use gpui_kit::{
    px, size, AnyWindowHandle, App, AppContext, Bounds, Global, GraphicalEnvironment, Pixels, TitlebarOptions, WindowBackgroundAppearance,
    WindowBounds, WindowId, WindowKind, WindowOptions, WindowingRequest,
};

use cue_features::dictionary::set_card_up;
use cue_ui::dictionary::{CARD_MAX_H, CARD_W, MARGIN, SEARCH};

use crate::card::CardView;
use crate::search::SearchView;

/// The window that is up: its handle, its number (the generation of the open that built it), whether it is a Card, and its click-away watch (dropped with it).
pub struct Open {
    pub window: AnyWindowHandle,
    pub id: u64,
    pub card: bool,
    pub watch: Option<FrontWatch>,
}

/// The open window, if any.
#[derive(Default)]
pub struct Popup {
    pub open: Option<Open>,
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

/// Whether a display is the anchor's monitor: its work area, in its own logical pixels, is the anchor's physical work area at the anchor's scale. Logical rectangles of displays at different scales can overlap, so a point is never compared across them. Input: the display's work area, the anchor's work area and scale. Return: the answer.
fn on_work(visible: Bounds<Pixels>, work: Rect, scale: f32) -> bool {
    let near = |logical: Pixels, physical: i32| (f32::from(logical) * scale - physical as f32).abs() < 1.0;
    let (o, s) = (visible.origin, visible.size);
    near(o.x, work.left) && near(o.y, work.top) && near(o.x + s.width, work.right) && near(o.y + s.height, work.bottom)
}

/// The options of a dictionary window at a physical rectangle: a borderless, topmost, transparent PopUp on the anchor's monitor, in that monitor's logical pixels; it takes the keyboard only when `focus`. Input: the app, the rectangle, the anchor and whether it takes the keyboard. Return: the options.
fn options(cx: &App, r: Rect, a: &Anchor, focus: bool) -> WindowOptions {
    let at = |v: i32| px(v as f32 / a.scale);
    let bounds = Bounds::new(gpui_kit::point(at(r.left), at(r.top)), size(at(r.right - r.left), at(r.bottom - r.top)));
    let display_id = cx.displays().into_iter().find(|d| on_work(d.visible_bounds(), a.work, a.scale)).map(|d| d.id());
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

/// Logs how long after the press a step of an open was reached (`gpui: <step> at N ms`), so each phase of a press can be timed from the log. Input: the step and the moment of the press.
pub fn phase(step: &str, pressed: Instant) {
    host::note(&format!("gpui: {step} at {} ms", pressed.elapsed().as_millis()));
}

/// Attaches GPUI to the display (DirectX devices and the vsync thread); it starts headless. Called at the press, so the attach runs while the selection is read, and again before a window is built (then a no-op). Windows applies the switch at once. Input: the app. Return: whether GPUI is attached (a failure is logged).
pub fn windowed(cx: &mut App) -> bool {
    if cx.graphical_environment().is_none() {
        cx.request_windowing(WindowingRequest::Windowed(GraphicalEnvironment::detect())).detach();
    }
    let attached = cx.graphical_environment().is_some();
    if !attached {
        host::note("dictionary: could not attach to the display");
    }
    attached
}

/// Detaches GPUI from the display once no window is left, so the DirectX devices and the vsync thread (a `DwmFlush` every frame) are gone at idle. Input: the app.
pub fn headless_when_empty(cx: &mut App) {
    if cx.windows().is_empty() && cx.graphical_environment().is_some() {
        cx.request_windowing(WindowingRequest::Headless).detach();
    }
}

/// A window the system destroyed (or any closed window): when it is the one up, it is forgotten with its Card state and watch, then GPUI detaches once none is left. Input: the app and the closed window.
pub fn closed(cx: &mut App, window: WindowId) {
    let popup = cx.default_global::<Popup>();
    if popup.open.as_ref().is_some_and(|o| o.window.window_id() == window) {
        popup.open = None;
        set_card_up(false);
        host::note("dictionary: window closed by the system");
    }
    headless_when_empty(cx);
}

/// Keeps a newly built window as the one up, or, when it could not be built, logs why and detaches GPUI again so a failed open leaves nothing resident. Input: the app, the build's result, its number and whether it is a Card. Return: whether it was built.
fn built<V>(cx: &mut App, result: Result<(AnyWindowHandle, V), impl std::fmt::Display>, id: u64, card: bool) -> bool {
    match result {
        Ok((window, _)) => {
            cx.default_global::<Popup>().open = Some(Open { window, id, card, watch: None });
            true
        }
        Err(e) => {
            host::note(&format!("dictionary: the window could not be built: {e}"));
            headless_when_empty(cx);
            false
        }
    }
}

/// Builds Card `id` of a word: placed first at the tallest card, then the view measures its content and moves the window to its own height before it fades in; it never takes the keyboard. Input: the app, its number, the entry, the anchor, the reading direction with the word's window, and the moment of the press. Return: none; a failure is logged.
pub fn open_card(cx: &mut App, id: u64, entry: Entry, anchor: Anchor, (rtl, source): (bool, isize), pressed: Instant) {
    let Some(first) = placed(&anchor, Kind::Card, (CARD_W, CARD_MAX_H), rtl) else {
        return host::note("dictionary: no room for the card");
    };
    if !windowed(cx) {
        return;
    }
    phase("display attached", pressed);
    let opts = options(cx, window_rect(&first, anchor.scale), &anchor, false);
    let result = gpui_kit::open_window(opts, cx, |window, cx| {
        crate::platform::borderless(window);
        crate::platform::no_activate(window);
        cx.new(|_| CardView::new(id, entry, anchor, (rtl, source), pressed))
    });
    if built(cx, result, id, true) {
        phase("window built", pressed);
        set_card_up(true);
    }
}

/// Builds Search window `id` at its fixed 360 by 360 dip beside the anchor (centred when there is none); it takes the keyboard (raised past the foreground lock), and once it has it the view starts cue_lib's click-away watch on the card's bounds (`SearchView::follow`). Input: the app, its number, the anchor, the recent words with whether a pack is installed, the window the shortcut was pressed in and the moment of the press. Return: none; a failure is logged.
pub fn open_search(cx: &mut App, id: u64, anchor: Anchor, (recent, pack, source): (Vec<Recent>, bool, isize), pressed: Instant) {
    let Some(at) = placed(&anchor, Kind::Search, (SEARCH, SEARCH), false) else {
        return host::note("dictionary: no room for the search window");
    };
    if !windowed(cx) {
        return;
    }
    phase("display attached", pressed);
    let opts = options(cx, window_rect(&at, anchor.scale), &anchor, true);
    let book = std::sync::Arc::new(host::dictionary::book());
    let result = gpui_kit::open_window(opts, cx, |window, cx| {
        crate::platform::borderless(window);
        crate::platform::raise(window);
        cx.new(|cx| SearchView::new(id, (recent, pack, book), (at.rect, source), pressed, window, cx))
    });
    if built(cx, result, id, false) {
        phase("window built", pressed);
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

#[cfg(test)]
mod tests {
    use super::on_work;
    use cue_domain::geometry::Rect;
    use gpui_kit::{point, px, size, Bounds};

    /// A display's work area in its own logical pixels: the physical one divided by its scale, as GPUI's Windows display does.
    fn logical(r: Rect, scale: f32) -> Bounds<gpui_kit::Pixels> {
        let at = |v: i32| px(v as f32 / scale);
        Bounds::new(point(at(r.left), at(r.top)), size(at(r.right - r.left), at(r.bottom - r.top)))
    }

    /// Mixed DPI: a 100% primary (0..1920) and a 200% secondary to its right (1920..4480), whose logical rectangle (960..2240) overlaps the primary's. An anchor on the secondary picks the secondary only.
    #[test]
    fn mixed_dpi_picks_the_anchor_monitor() {
        let primary = Rect { left: 0, top: 0, right: 1920, bottom: 1040 };
        let secondary = Rect { left: 1920, top: 0, right: 4480, bottom: 1400 };
        assert!(logical(primary, 1.0).contains(&point(px(1300.0), px(300.0))));
        assert!(logical(secondary, 2.0).contains(&point(px(1300.0), px(300.0))));
        assert!(on_work(logical(secondary, 2.0), secondary, 2.0));
        assert!(!on_work(logical(primary, 1.0), secondary, 2.0));
        assert!(on_work(logical(primary, 1.0), primary, 1.0));
        assert!(!on_work(logical(secondary, 2.0), primary, 1.0));
    }

    /// A fractional scale (150%) still matches its own monitor despite rounding.
    #[test]
    fn fractional_scale_matches() {
        let work = Rect { left: -2561, top: 0, right: -1, bottom: 1393 };
        assert!(on_work(logical(work, 1.5), work, 1.5));
    }
}
