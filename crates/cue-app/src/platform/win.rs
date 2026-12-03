//! File: crates/cue-app/src/platform/win.rs
//! Purpose: The Win32 side of the dictionary windows: no frame drawn by the desktop (GPUI's PopUp is created as an overlapped window, so Windows gives it a caption, whose edge shows as a thin line above the transparent margin, and Windows 11's compositor draws its 1 px border and rounds its corners, upstream zed #61508), a Card that a click never activates (`WS_EX_NOACTIVATE`, which GPUI's PopUp kind does not set, and a window procedure answering `WM_MOUSEACTIVATE` with `MA_NOACTIVATE`, since GPUI's answers `MA_ACTIVATE`, which overrides the style; the keyboard stays in the user's app, as Cue's tray menu `popup/mod.rs`), moving a window to a placement in physical pixels without activating it, and showing a window built hidden, topmost and without activating it (as Tauri's `show` with `topmost.rs` `float_window`).
//! Contents: hwnd — a GPUI window's handle; set_style — set a window word, logging a warning when Windows refuses; raise — take the foreground; in_front — whether it is the window in front; borderless — popup style, no desktop border, square corners; GPUI_PROC / card_proc — GPUI's window procedure and the Card's in front of it; no_activate — add `WS_EX_NOACTIVATE` and `card_proc`; set_bounds — move and size in physical pixels; show — show it topmost without activating.

use std::sync::atomic::{AtomicIsize, Ordering};

use cue_domain::geometry::Rect;
use gpui_kit::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::{GetLastError, SetLastError, HWND, LPARAM, LRESULT, NO_ERROR, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWLP_WNDPROC, GWL_EXSTYLE, GWL_STYLE, HWND_TOPMOST, MA_NOACTIVATE,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, WINDOW_LONG_PTR_INDEX, WM_MOUSEACTIVATE,
    WNDPROC, WS_CAPTION, WS_EX_NOACTIVATE, WS_POPUP,
};

/// The Win32 handle of a GPUI window. Input: the window. Return: the handle, None when GPUI gives none.
fn hwnd(window: &Window) -> Option<HWND> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as *mut _)),
        _ => None,
    }
}

/// Sets a window word (its style, extended style or procedure), and logs a warning when Windows refuses (a 0 return is only a failure with a last error set, since 0 is also a valid previous value). Input: the handle, which word and its new value. Return: whether it was set. Safety: as `no_activate`.
fn set_style(hwnd: HWND, index: WINDOW_LONG_PTR_INDEX, value: isize) -> bool {
    let error = unsafe {
        SetLastError(NO_ERROR);
        if SetWindowLongPtrW(hwnd, index, value) == 0 {
            GetLastError()
        } else {
            NO_ERROR
        }
    };
    if error != NO_ERROR {
        cue_lib::host::note(&format!("gpui: warning: SetWindowLongPtrW({}) failed: {}", index.0, windows::core::Error::from(error)));
    }
    error == NO_ERROR
}

/// Brings a window to the front with the keyboard through Cue's own raise (it shares the foreground thread's input queue for the request: a window opened from a keyboard hook is otherwise refused by the foreground lock). Input: the window. Return: whether GPUI gave a handle.
pub fn raise(window: &Window) -> bool {
    hwnd(window).map(|h| cue_lib::host::raise_window(h.0 as isize)).is_some()
}

/// Whether a window is the one in front (its top-level window is the foreground window). Input: the window. Return: the answer, false when GPUI gives no handle.
pub fn in_front(window: &Window) -> bool {
    hwnd(window).is_some_and(|h| cue_lib::host::in_front(h.0 as isize))
}

/// Leaves a window no frame at all: a popup style without the caption that Windows gives every overlapped window (GPUI's PopUp has style 0, and with the caption kept the desktop draws a thin line along the window's top edge above the transparent margin, since GPUI only hides the caption's height), and the desktop compositor told to draw no border and no rounded corners (Windows 11; before it the attributes are refused, which is harmless). The card draws its own edge inside the transparent margin. Input: the window. Return: whether the style was set, the frame changed and both attributes set. Safety: as `no_activate`; each value is a local that outlives its call, passed with its own size.
pub fn borderless(window: &Window) -> bool {
    let Some(hwnd) = hwnd(window) else {
        return false;
    };
    let (color, corner) = (DWMWA_COLOR_NONE, DWMWCP_DONOTROUND);
    let size = |bytes: usize| u32::try_from(bytes).unwrap_or(4);
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) & !(WS_CAPTION.0 as isize) | WS_POPUP.0 as isize;
        let styled = set_style(hwnd, GWL_STYLE, style);
        let flags = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        let framed = SetWindowPos(hwnd, None, 0, 0, 0, 0, flags).is_ok();
        let border = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, (&raw const color).cast(), size(size_of_val(&color)));
        let round = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const corner).cast(), size(size_of_val(&corner)));
        styled && framed && border.is_ok() && round.is_ok()
    }
}

/// GPUI's window procedure, set when the first Card is made; every GPUI window shares it (one window class), so one slot serves every Card.
static GPUI_PROC: AtomicIsize = AtomicIsize::new(0);

/// The Card's window procedure: a click never activates it, so the user's app keeps the keyboard (GPUI's answers `MA_ACTIVATE`, which overrides `WS_EX_NOACTIVATE`); every other message goes to GPUI's procedure. Input: the message. Return: `MA_NOACTIVATE`, or GPUI's answer. Safety: `GPUI_PROC` holds GPUI's procedure before this procedure is installed (`no_activate`), and a null one is `None`, which `CallWindowProcW` refuses.
unsafe extern "system" fn card_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    let gpui: WNDPROC = std::mem::transmute::<isize, WNDPROC>(GPUI_PROC.load(Ordering::Acquire));
    CallWindowProcW(gpui, hwnd, msg, wp, lp)
}

/// Makes a window one that a click does not activate, so it never takes the keyboard: `WS_EX_NOACTIVATE`, and `card_proc` in front of GPUI's procedure. Input: the window. Return: whether both were set. Safety: the handle is the window's own, alive while `window` is borrowed; GPUI's procedure is kept before `card_proc` replaces it, and never replaced twice.
pub fn no_activate(window: &Window) -> bool {
    let Some(hwnd) = hwnd(window) else {
        return false;
    };
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
    let styled = set_style(hwnd, GWL_EXSTYLE, style | WS_EX_NOACTIVATE.0 as isize);
    let ours = card_proc as *const () as isize;
    let current = unsafe { GetWindowLongPtrW(hwnd, GWLP_WNDPROC) };
    if current == ours {
        return styled;
    }
    GPUI_PROC.store(current, Ordering::Release);
    styled && set_style(hwnd, GWLP_WNDPROC, ours)
}

/// Moves and sizes a window to `rect` (physical virtual-screen pixels) without activating it or changing its z-order. Input: the window and the rectangle. Return: whether Windows moved it. Safety: as `no_activate`.
pub fn set_bounds(window: &Window, rect: Rect) -> bool {
    let Some(hwnd) = hwnd(window) else {
        return false;
    };
    let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
    unsafe { SetWindowPos(hwnd, None, rect.left, rect.top, w, h, SWP_NOACTIVATE | SWP_NOZORDER).is_ok() }
}

/// Shows a window built hidden at the top of the topmost band, without moving, resizing or activating it: the keyboard stays where it is (a window that takes it is raised after, `raise`). Input: the window. Return: whether Windows showed it. Safety: as `no_activate`.
pub fn show(window: &Window) -> bool {
    let Some(hwnd) = hwnd(window) else {
        return false;
    };
    let flags = SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE;
    unsafe { SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags).is_ok() }
}
