//! File: crates/cue-app/src/platform/stub.rs
//! Purpose: The twin of `win` for tests, whose GPUI windows have no Win32 handle: every call succeeds and does nothing, except that a test can have Windows refuse to fade.
//! Contents: REFUSED / refuse_fade — whether fading is refused; borderless / disable / fade / handle / no_activate / no_border / opaque / show — as `win`'s.

use std::cell::Cell;

use gpui_kit::Window;

thread_local! {
    /// Whether this test's windows refuse to fade.
    static REFUSED: Cell<bool> = const { Cell::new(false) };
}

/// Has Windows refuse every fade of this test from now on.
pub fn refuse_fade() {
    REFUSED.set(true);
}

/// As `win::borderless`. Return: true.
pub fn borderless(_: &Window) -> bool {
    true
}

/// As `win::disable`.
pub fn disable(_: &Window) {}

/// As `win::fade`. Return: false once the test refuses it (`refuse_fade`).
pub fn fade(_: &Window, _: f32) -> bool {
    !REFUSED.get()
}

/// As `win::handle`. Return: None, a test window has no handle.
pub fn handle(_: &Window) -> Option<isize> {
    None
}

/// As `win::no_border`. Return: true.
pub fn no_border(_: &Window) -> bool {
    true
}

/// As `win::no_activate`. Return: true.
pub fn no_activate(_: &Window) -> bool {
    true
}

/// As `win::opaque`. Return: true.
pub fn opaque(_: &Window) -> bool {
    true
}

/// As `win::show`. Return: true.
pub fn show(_: &Window) -> bool {
    true
}
