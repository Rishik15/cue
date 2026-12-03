//! File: crates/cue-app/src/window_host/mod.rs
//! Purpose: The WindowHost, the one owner of cue-gpui's windows: a window is built hidden from a `WindowSpec` (borderless, no-activate for a Card, moved to its physical bounds on its own monitor), revealed only once the window it was opened over is still in front (a Card also only once its click-away watch runs), raised when it takes the keyboard, and destroyed with its watch. Every close and focus callback names a generation, so a late one never touches a replacement. GPUI is attached to the display only while a window is up or an open is in flight; with no window the process stays resident (QuitMode::Explicit) and headless. The decisions are `slot`'s (its blur rule is `cue_domain::blur`); the Win32 calls are cue-app's `platform` (GPUI-only: handle, frame, no-activate, show), `cue_platform`'s (place, float, in front, click-away watch) and cue_lib's (raise).
//! Contents: Host — the slot as a GPUI global; windowed / headless_when_empty — attach and detach GPUI; options — the GPUI options of a spec; prepare — the Win32 set-up of a hidden window; open — build one; reveal — show it after the foreground recheck; keep_watch / focus / role — the slot's answers; close / close_if / closed — destroy it, or forget one the system destroyed.

mod slot;

use cue_runtime::log::note;
use gpui_kit::{
    px, size, AnyWindowHandle, App, Bounds, Entity, Global, GraphicalEnvironment, Render, TitlebarOptions, WindowBackgroundAppearance,
    WindowBounds, WindowId, WindowKind, WindowOptions, WindowingRequest,
};

use cue_features::dictionary::set_card_up;

use slot::{on_monitor, Slot, Up};
pub use slot::{Activation, Focus, Role, WindowSpec};

/// The window up, as a GPUI global.
#[derive(Default)]
struct Host(Slot<AnyWindowHandle>);

impl Global for Host {}

/// The window title, which the scripts find the window by (as Cue's webview window).
const TITLE: &str = "Cue Dictionary";

/// The slot. Input: the app. Return: it.
fn slot(cx: &mut App) -> &mut Slot<AnyWindowHandle> {
    &mut cx.default_global::<Host>().0
}

/// Attaches GPUI to the display (DirectX devices and the vsync thread); it starts headless. Called at the press, so the attach runs while the selection is read, and again before a window is built (then a no-op). Windows applies the switch at once. Input: the app. Return: whether GPUI is attached (a failure is logged).
pub fn windowed(cx: &mut App) -> bool {
    if cx.graphical_environment().is_none() {
        cx.request_windowing(WindowingRequest::Windowed(GraphicalEnvironment::detect())).detach();
    }
    let attached = cx.graphical_environment().is_some();
    if !attached {
        note("dictionary: could not attach to the display");
    }
    attached
}

/// Detaches GPUI from the display once no window is left, so the DirectX devices and the vsync thread (a `DwmFlush` every frame) are gone at idle. Input: the app.
pub fn headless_when_empty(cx: &mut App) {
    if cx.windows().is_empty() && cx.graphical_environment().is_some() {
        cx.request_windowing(WindowingRequest::Headless).detach();
    }
}

/// The GPUI options of a spec: a hidden, unfocused, borderless, topmost, transparent PopUp on the anchor's physical monitor, in that monitor's logical pixels. Input: the app and the spec. Return: the options.
fn options(cx: &App, spec: &WindowSpec) -> WindowOptions {
    let (r, scale) = (spec.bounds, spec.scale);
    let at = |v: i32| px(v as f32 / scale);
    let bounds = Bounds::new(gpui_kit::point(at(r.left), at(r.top)), size(at(r.right - r.left), at(r.bottom - r.top)));
    let display_id = cx.displays().into_iter().find(|d| on_monitor(d.visible_bounds(), spec.work, scale)).map(|d| d.id());
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions { title: Some(TITLE.into()), appears_transparent: true, traffic_light_position: None }),
        focus: false,
        show: false,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id,
        window_background: WindowBackgroundAppearance::Transparent,
        ..WindowOptions::default()
    }
}

/// Sets up a window GPUI just made hidden, before its first layout: no desktop frame, no activation for a no-activate spec, and its physical bounds. GPUI creates a hidden window at the system's default place and keeps the spec's placement for its own activation, which Cue never uses (it injects an Alt press), so the window is moved here; the move is made twice because a move onto a monitor of another scale makes the window resize itself for the new DPI (as `dictionary/window.rs` `show`), then GPUI reads the new size and scale. Input: the window, the spec and the app.
fn prepare(window: &mut gpui_kit::Window, spec: &WindowSpec, cx: &mut App) {
    crate::platform::borderless(window);
    if spec.activation == Activation::NoActivate && !crate::platform::no_activate(window) {
        note("gpui: warning: a no-activate window could not be made so");
    }
    match crate::platform::handle(window) {
        Some(handle) => {
            cue_platform::place_window(handle, spec.bounds);
            cue_platform::place_window(handle, spec.bounds);
        }
        None => note("gpui: warning: a new window gave no handle to move to its bounds"),
    }
    window.bounds_changed(cx);
}

/// Builds window `id` hidden from its spec, with the view `build` makes, and makes it the window up (a window it replaces is destroyed). A failure is logged and GPUI detached again, so a failed open leaves nothing resident. Input: the app, the generation, the spec and the view's builder. Return: the window's handle, None when it could not be built.
pub fn open<V: Render>(
    cx: &mut App,
    id: u64,
    spec: WindowSpec,
    build: impl FnOnce(&mut gpui_kit::Window, &mut App) -> Entity<V>,
) -> Option<AnyWindowHandle> {
    if !windowed(cx) {
        return None;
    }
    let result = gpui_kit::open_window(options(cx, &spec), cx, |window, cx| {
        prepare(window, &spec, cx);
        if let Some(old) = slot(cx).put(Up::new(window.window_handle(), id, spec)) {
            destroy(old, cx);
        }
        set_card_up(spec.role == Role::Card);
        build(window, cx)
    });
    match result {
        Ok((window, _)) => Some(window),
        Err(e) => {
            note(&format!("dictionary: the window could not be built: {e}"));
            slot(cx).take_if(id);
            set_card_up(false);
            headless_when_empty(cx);
            None
        }
    }
}

/// Shows window `id` once it may be: it is still the window up, a click-away window's watch runs, and the window it was opened over is still in front (checked here, right before it shows, so a foreground race never puts it over another app or lets it take that app's keyboard). It shows topmost without activating; a foreground window is then raised past the foreground lock. Input: the app, the generation and its window. Return: whether it was shown.
pub fn reveal(cx: &mut App, id: u64, window: &gpui_kit::Window) -> bool {
    let Some((activation, source)) = slot(cx).revealable(id) else {
        note("dictionary: not revealed: closed, or a card without its click-away watch");
        return false;
    };
    if !cue_platform::in_front(source) {
        note("dictionary: stopped, the app left the front");
        return false;
    }
    let Some(handle) = crate::platform::handle(window).filter(|_| crate::platform::show(window)) else {
        note("dictionary: the window could not be shown");
        return false;
    };
    cue_platform::float_window(handle);
    if activation == Activation::Foreground {
        cue_lib::host::raise_window(handle);
    }
    true
}

/// Keeps window `id`'s click-away watch; a watch of a window no longer up ends at once. Input: the app, the generation and the watch. Return: whether it was kept.
pub fn keep_watch(cx: &mut App, id: u64, watch: cue_platform::FrontWatch) -> bool {
    slot(cx).keep_watch(id, watch)
}

/// Window `id` took or lost the keyboard. Input: the app, the generation, whether it is active and whether it is in front. Return: what its close policy asks (`Slot::focus`).
pub fn focus(cx: &mut App, id: u64, active: bool, in_front: bool) -> Focus {
    slot(cx).focus(id, active, in_front)
}

/// The role of the window up. Input: the app. Return: it, None when none is.
pub fn role(cx: &mut App) -> Option<Role> {
    slot(cx).role()
}

/// Destroys a window taken from the slot: its watch ends, a Card is no longer up, the window is removed. Input: the window and the app.
fn destroy(up: Up<AnyWindowHandle>, cx: &mut App) {
    set_card_up(false);
    drop(up.watch);
    let _ = up.window.update(cx, |_, window, _| window.remove_window());
}

/// Destroys the window up. Input: the app.
pub fn close(cx: &mut App) {
    if let Some(up) = slot(cx).take() {
        destroy(up, cx);
        note("dictionary: window closed");
    }
}

/// Destroys window `id` if it is the window up (a late close of an older window does nothing). Input: the app and the generation.
pub fn close_if(cx: &mut App, id: u64) {
    if let Some(up) = slot(cx).take_if(id) {
        destroy(up, cx);
        note("dictionary: window closed");
    }
}

/// A closed window (the system destroyed it, or any close): when it is the one up it is forgotten with its watch and Card state; then GPUI detaches once none is left. Input: the app and the closed window.
pub fn closed(cx: &mut App, window: WindowId) {
    if let Some(up) = slot(cx).take_where(|w| w.window_id() == window) {
        set_card_up(false);
        drop(up.watch);
        note("dictionary: window closed by the system");
    }
    headless_when_empty(cx);
}
