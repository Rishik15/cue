//! File: crates/cue-app/src/window_host/mod.rs
//! Purpose: The WindowHost, the one owner of the window up in the window process (`child`): the dictionary's window is built hidden from a `WindowSpec` (borderless, no-activate for a Card, moved to its physical bounds on its own monitor), revealed only once the window it was opened over is still in front (a Card also only once its click-away watch runs), given the keyboard by Tauri's `focus_window` on the GPUI thread, the window's own (a refusal keeps it, as Tauri's), and destroyed with its watch. Every close and focus callback names a generation, so a late one never touches a replacement. GPUI is attached to the display only while a window is up or may come; with none the process stays and is headless. The decisions are `slot`'s (its blur rule is `cue_domain::blur`); the Win32 calls are cue-app's `platform` (GPUI-only: handle, frame, no-activate, show), `cue_platform`'s (place, float, in front, click-away watch) and cue_lib's (focus, raise).
//! Contents: Host — the slot as a GPUI global; windowed / headless_when_empty — attach and detach GPUI (and read Windows' animation setting); options — the GPUI options of a spec; prepare — the Win32 set-up of a hidden window; own_close — a window's own close request goes down the close queue; open — build one (destroyed when its set-up failed); keep — own an ordinary window; reveal — show it after the foreground recheck; take_keyboard — give it the keyboard and hand back the slot's answer; keep_watch / focus — the slot's answers; leave / hand_back / leaving — end its input and fade it out before it is destroyed; end_late — the task that ends it when its fade is not drawn; paint / opacity — draw its picture at an opacity, and how opaque it is, for the window that replaces it; close / close_if / closed — destroy it, or forget one the system destroyed; shown — a test's window on the screen; tests.

mod slot;

use cue_domain::selection::Target;
use cue_lib::host;
use cue_process::surface::Told;
use cue_runtime::log::note;
use gpui_kit::{
    px, size, AnyWindowHandle, App, Bounds, Entity, Global, GraphicalEnvironment, Render, Task, TitlebarOptions,
    WindowBackgroundAppearance, WindowBounds, WindowId, WindowKind, WindowOptions, WindowingRequest,
};

use slot::{on_monitor, Slot, Stage, Up};
pub use slot::{Focus, WindowSpec};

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

/// Attaches GPUI to the display (DirectX devices and the vsync thread); it starts headless. Called when Cue says a window may come, so the attach runs while the selection is read, and again before a window is built (then a no-op). Windows applies the switch at once. Every window's motion, Settings' too, follows Windows' animation setting as read here. Input: the app. Return: whether GPUI is attached (a failure is logged).
pub fn windowed(cx: &mut App) -> bool {
    cx.set_reduce_motion(!cue_platform::animations_on());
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

/// The GPUI options of a spec: a hidden, unfocused, borderless, topmost, transparent PopUp on the anchor's physical monitor, in that monitor's logical pixels, drawn at the display's full rate: GPUI holds a window without the keyboard, which a Card always is and a closing window too, to 30 frames a second by default, too few for a 110 ms fade (a still window draws none either way). Input: the app and the spec. Return: the options.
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
        inactive_frame_interval: None,
        ..WindowOptions::default()
    }
}

/// Sets up a window GPUI just made hidden, before its first layout: no desktop frame, no activation for a no-activate spec, and its physical bounds. GPUI creates a hidden window at the system's default place and keeps the spec's placement for its own activation, which Cue never uses (it injects an Alt press), so the window is moved here; the move is made twice because a move onto a monitor of another scale makes the window resize itself for the new DPI (as `dictionary/window.rs` `show`), then GPUI reads the new size and scale. Input: the window, the spec and the app. Return: false when a no-activate window could not be made so (`WindowSpec::set_up`), and it must not be shown.
fn prepare(window: &mut gpui_kit::Window, spec: &WindowSpec, cx: &mut App) -> bool {
    crate::platform::borderless(window);
    let set_up = spec.set_up(|| crate::platform::no_activate(window));
    match crate::platform::handle(window) {
        Some(handle) => {
            cue_platform::place_window(handle, spec.bounds);
            cue_platform::place_window(handle, spec.bounds);
        }
        None => note("gpui: warning: a new window gave no handle to move to its bounds"),
    }
    window.bounds_changed(cx);
    set_up
}

/// Queues window `id`'s own close request (its close button, Alt+F4) as any other close (`child::close`) and refuses Windows' own. Left to Windows, WM_CLOSE destroys the window before GPUI can revoke its drop target (gpui-pre-windows 0.3.15 `window.rs` `register_drag_drop`), which then keeps the window and its DirectX devices for good: about 30 MB, 30 handles and 11 threads a window. Input: the window, the app and the generation.
pub fn own_close(window: &gpui_kit::Window, cx: &App, id: u64) {
    window.on_window_should_close(cx, move |_, _| {
        crate::child::close(id);
        false
    });
}

/// Builds window `id` hidden from its spec, with the view `build` makes, and makes it the window up (a window it replaces is destroyed), at the opacity its view fades it in from (`popup::appear`). A failure, or a set-up that failed (no-activate, or neither fading nor opaque), is logged and the hidden window destroyed, so a failed open is never shown. Input: the app, the generation, the spec and the view's builder. Return: the window's handle and view, None when it could not be built.
pub fn open<V: Render>(
    cx: &mut App,
    id: u64,
    spec: WindowSpec,
    build: impl FnOnce(&mut gpui_kit::Window, &mut App) -> Entity<V>,
) -> Option<(AnyWindowHandle, Entity<V>)> {
    if !windowed(cx) {
        return None;
    }
    let mut set_up = false;
    let result = gpui_kit::open_window(options(cx, &spec), cx, |window, cx| {
        set_up = prepare(window, &spec, cx);
        own_close(window, cx, id);
        if let Some(old) = slot(cx).put(Up::new(window.window_handle(), id, spec)) {
            destroy(old, cx);
        }
        let start = opacity(cx, id);
        set_up &= paint(cx, id, start, window);
        build(window, cx)
    });
    let built = result.map_err(|e| e.to_string()).and_then(|w| if set_up { Ok(w) } else { Err("it could not be set up".into()) });
    if let Err(e) = &built {
        note(&format!("dictionary: the window could not be built: {e}"));
        close_if(cx, id);
    }
    built.ok()
}

/// Makes an ordinary window that shows itself window `id`, the window up. Inputs: the app, the generation and the window.
pub fn keep(cx: &mut App, id: u64, window: AnyWindowHandle) {
    let _ = window.update(cx, |_, window, cx| own_close(window, cx, id));
    if let Some(old) = slot(cx).put(Up::new(window, id, WindowSpec::ordinary())) {
        destroy(old, cx);
    }
}

/// Shows window `id` once it may be: it is still the window up, a click-away window's watch runs, and the window it was opened over is still in front (checked here, right before it shows, so a foreground race never puts it over another app or lets it take that app's keyboard). It shows topmost without activating; Cue is told, and a foreground window then takes the keyboard (`take_keyboard`). Input: the app, the generation and its window. Return: whether it was shown.
pub fn reveal(cx: &mut App, id: u64, window: &gpui_kit::Window) -> bool {
    let Some(source) = slot(cx).revealable(id) else {
        note("dictionary: not revealed: closed, or a card without its click-away watch");
        return false;
    };
    let back = host::window_owner(source);
    if !cue_platform::in_front(source) {
        note("dictionary: stopped, the app left the front");
        return false;
    }
    let Some(handle) = crate::platform::handle(window).filter(|_| crate::platform::show(window)) else {
        note("dictionary: the window could not be shown");
        return false;
    };
    cue_platform::float_window(handle);
    slot(cx).revealed(id, back);
    crate::child::tell(cx, id, &Told::Shown);
    true
}

/// Gives window `id` the keyboard with Tauri's `focus_window` (as `dictionary/window.rs` `show`, which Tauri runs in the sync command `dict_place` on the main thread), on the GPUI thread that owns the window: Windows refused `SetForegroundWindow` from a background thread even with its input attached to the foreground thread (memory-gpui's search case), and grants it to the owning thread. It waits up to 1.5 s only when refused; a take returns in a few ms. Then hands the slot's answer (`Slot::took`: stale ignored, a refusal keeps the window, the first take asks for the watch) to `then` once the current update ends. Input: the app, the generation, its window and what acts on the answer. Return: false when the window has no handle.
pub fn take_keyboard(cx: &mut App, id: u64, window: &gpui_kit::Window, then: impl FnOnce(Focus, &mut App) + 'static) -> bool {
    let Some(handle) = crate::platform::handle(window) else {
        return false;
    };
    let took = host::focus_window(handle);
    cx.defer(move |cx| {
        let answer = slot(cx).took(id, took);
        then(answer, cx);
    });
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

/// Starts window `id`'s way out: its input ends now, as if it were destroyed (nothing in it holds or takes the keyboard again, `hand_back`, and its view acts on nothing more, `leaving`); only its picture stays, drawn again to fade, for the caller to destroy it once faded (`close_if`). Input: the app and the generation. Return: false when there is nothing on the screen to fade (`Slot::leave`) or it could not let go of the keyboard, so the caller closes at once.
pub fn leave(cx: &mut App, id: u64) -> bool {
    let Some((window, back)) = slot(cx).leave(id) else {
        return false;
    };
    let left = window.update(cx, |_, window, cx| {
        window.disable_focus(cx);
        hand_back(window, &back)
    });
    left.unwrap_or(false)
}

/// Gives the keyboard of a window on its way out back to the window it was revealed over, as Windows does when a window is destroyed, with the strip's `raise_window` (it asks once and waits for nothing), and ends the pointer's way to it (`slot::hand_back`). Input: the window and the one it was revealed over. Return: false when it still holds the keyboard, which only destroying it then ends.
fn hand_back(window: &gpui_kit::Window, back: &Target) -> bool {
    let Some(handle) = crate::platform::handle(window) else {
        return true;
    };
    let now = host::window_owner(back.window);
    slot::hand_back(handle, back, &now, host::foreground_window, host::raise_window, || crate::platform::disable(window))
}

/// Whether window `id` is on its way out. Input: the app and the generation. Return: the answer.
pub fn leaving(cx: &mut App, id: u64) -> bool {
    slot(cx).leaving(id)
}

/// Keeps the task that ends window `id` when its fade is not drawn; it is cancelled when the window is destroyed or replaced. Input: the app, the generation and the task.
pub fn end_late(cx: &mut App, id: u64, late: Task<()>) {
    slot(cx).end_late(id, late);
}

/// Draws window `id`'s picture at an opacity (`Slot::paint`); a refusal is logged, once, since the window fades no more. Input: the app, the generation, the opacity and the window. Return: false when the window must end now.
pub fn paint(cx: &mut App, id: u64, opacity: f32, window: &gpui_kit::Window) -> bool {
    let fade = |opacity| {
        let faded = crate::platform::fade(window, opacity);
        if !faded {
            note("gpui: warning: Windows refused to fade a window");
        }
        faded
    };
    slot(cx).paint(id, opacity, fade, || crate::platform::opaque(window))
}

/// The opacity window `id` was last drawn at, or fades in from (`Slot::put`). Input: the app and the generation. Return: it.
pub fn opacity(cx: &mut App, id: u64) -> f32 {
    slot(cx).opacity(id)
}

/// Destroys a window taken from the slot: its watch ends, the window is removed. Input: the window and the app.
fn destroy(up: Up<AnyWindowHandle>, cx: &mut App) {
    drop(up.watch);
    let _ = up.window.update(cx, |_, window, _| window.remove_window());
}

/// Destroys the window up, if any, and detaches GPUI from the display. Input: the app.
pub fn close(cx: &mut App) {
    if let Some(up) = slot(cx).take() {
        destroy(up, cx);
        note("dictionary: window closed");
    }
    headless_when_empty(cx);
}

/// Destroys window `id` if it is the window up (a late close of an older window does nothing). Input: the app and the generation.
pub fn close_if(cx: &mut App, id: u64) {
    if let Some(up) = slot(cx).take_if(id) {
        destroy(up, cx);
        note("dictionary: window closed");
    }
}

/// A closed window (the system destroyed it, or any close): when it is the one up it is forgotten with its watch, and its generation is over (one on its way out was already over, so GPUI only goes headless). Input: the app and the closed window.
pub fn closed(cx: &mut App, window: WindowId) {
    if let Some(up) = slot(cx).take_where(|w| w.window_id() == window) {
        drop(up.watch);
        note("dictionary: window closed by the system");
        if up.stage == Stage::Leaving {
            return crate::child::faded(cx, up.id);
        }
        crate::child::gone(cx, up.id);
    }
}

/// Makes a test's window the window up, on the screen. Input: the app, the generation and the window.
#[cfg(test)]
pub fn shown(cx: &mut App, id: u64, window: AnyWindowHandle) {
    keep(cx, id, window);
    slot(cx).revealed(id, Target::NONE);
}

#[cfg(test)]
mod tests {
    use cue_process::surface::Ask;
    use futures::{FutureExt, StreamExt};
    use gpui_kit::TestAppContext;

    /// A window's own close request is refused to Windows and queued as Cue's close of that window, so GPUI destroys it and frees what it holds.
    #[gpui_kit::test]
    fn a_windows_own_close_goes_through_the_queue(cx: &mut TestAppContext) {
        let mut asks = crate::child::asks();
        let cx = cx.add_empty_window();
        cx.update(|window, cx| super::own_close(window, cx, 7));
        assert!(!cx.simulate_close());
        assert!(matches!(asks.next().now_or_never(), Some(Some((7, Ask::Close)))));
    }
}
