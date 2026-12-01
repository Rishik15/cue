//! File: platform/win.rs
//! Purpose: The Win32 side of the dictionary windows: a Card that a click never activates (`WS_EX_NOACTIVATE`, which GPUI's PopUp kind does not set, so the keyboard stays in the user's app), and moving a window to a placement in physical pixels without activating it.
//! Contents: hwnd — a GPUI window's handle; no_activate — add `WS_EX_NOACTIVATE`; set_bounds — move and size in physical pixels.

use cue_lib::host::Rect;
use gpui_kit::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, SWP_NOACTIVATE, SWP_NOZORDER, WS_EX_NOACTIVATE,
};

/// The Win32 handle of a GPUI window. Input: the window. Return: the handle, None when GPUI gives none.
fn hwnd(window: &Window) -> Option<HWND> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as *mut _)),
        _ => None,
    }
}

/// Makes a window one that a click does not activate, so it never takes the keyboard. Input: the window. Return: whether the style was set. Safety: the handle is the window's own, alive while `window` is borrowed.
pub fn no_activate(window: &Window) -> bool {
    let Some(hwnd) = hwnd(window) else {
        return false;
    };
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_NOACTIVATE.0 as isize);
    }
    true
}

/// Moves and sizes a window to `rect` (physical virtual-screen pixels) without activating it or changing its z-order. Input: the window and the rectangle. Return: whether Windows moved it. Safety: as `no_activate`.
pub fn set_bounds(window: &Window, rect: Rect) -> bool {
    let Some(hwnd) = hwnd(window) else {
        return false;
    };
    let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
    unsafe { SetWindowPos(hwnd, None, rect.left, rect.top, w, h, SWP_NOACTIVATE | SWP_NOZORDER).is_ok() }
}
