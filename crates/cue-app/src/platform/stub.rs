//! File: crates/cue-app/src/platform/stub.rs
//! Purpose: The twin of `win` for tests, whose GPUI windows have no Win32 handle: every call succeeds and does nothing, except that a test can have Windows refuse to fade.
//! Contents: REFUSED / refuse_fade — whether fading is refused; borderless / disable / fade / frame / handle / no_activate / on_work_area / opaque / show — as `win`'s.

use std::cell::Cell;

use gpui_kit::{Hsla, Window};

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

/// As `win::frame`. Return: true.
pub fn frame(_: &Window, _: Hsla) -> bool {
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

/// As `win::on_work_area`. Return: true.
pub fn on_work_area(_: &Window, _: impl Fn() + 'static) -> bool {
    true
}

/// As `win::show`. Return: true.
pub fn show(_: &Window) -> bool {
    true
}
