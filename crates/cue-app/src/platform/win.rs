//! File: crates/cue-app/src/platform/win.rs
//! Purpose: The Win32 side of the dictionary windows: no frame drawn by the desktop (GPUI's PopUp is created as an overlapped window, so Windows gives it a caption, whose edge shows as a thin line above the transparent margin, and Windows 11's compositor draws its 1 px border and rounds its corners, upstream zed #61508), a Card that a click never activates (`WS_EX_NOACTIVATE`, which GPUI's PopUp kind does not set, and a window procedure answering `WM_MOUSEACTIVATE` with `MA_NOACTIVATE`, since GPUI's answers `MA_ACTIVATE`, which overrides the style; the keyboard stays in the user's app, as Cue's tray menu `popup/mod.rs`), showing a window built hidden without activating it (Tauri's `show`), fading a window as one picture, and ending a window's input while it fades out. Placing, floating, raising and the in-front test are cue_platform's and cue_lib's, called with `handle`.
//! Contents: SETTINGS_PROC / ON_WORK_AREA / RESIZE_BAND / resize_edge / work_area_proc / on_work_area — a window drawn over its whole rectangle with its own resize edges, told when the work area changes, its least size within its work area; hwnd / handle — a GPUI window's handle, as HWND and as cue_platform takes it; set_style — set a window word, logging a warning when Windows refuses; borderless — popup style, no desktop border, square corners; frame / dwm — a whole window's corners and no border, and one compositor attribute; GPUI_PROC / card_proc — GPUI's window procedure and the Card's in front of it; no_activate — add `WS_EX_NOACTIVATE` and `card_proc`; fade — the window's opacity in the desktop compositor; opaque — a window that does not fade, for one Windows refuses to fade; show — show it without activating; disable — no pointer or key reaches it any more.

use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};

use cue_domain::bounds;
use cue_domain::geometry::Rect;

use gpui_kit::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::{GetLastError, SetLastError, COLORREF, HWND, LPARAM, LRESULT, NO_ERROR, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND,
    DWMWINDOWATTRIBUTE,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, GetWindowLongPtrW, GetWindowRect, IsZoomed, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, GWLP_WNDPROC,
    GWL_EXSTYLE, GWL_STYLE, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, LWA_ALPHA, MA_NOACTIVATE,
    MINMAXINFO, SPI_SETWORKAREA, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    WINDOW_LONG_PTR_INDEX, WM_GETMINMAXINFO, WM_MOUSEACTIVATE, WM_NCCALCSIZE, WM_NCHITTEST, WM_SETTINGCHANGE, WNDPROC, WS_CAPTION,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_POPUP,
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
        cue_runtime::log::note(&format!("gpui: warning: SetWindowLongPtrW({}) failed: {}", index.0, windows::core::Error::from(error)));
    }
    error == NO_ERROR
}

/// The Win32 handle of a GPUI window as cue_platform and cue_lib take it. Input: the window. Return: the handle, None when GPUI gives none.
pub fn handle(window: &Window) -> Option<isize> {
    hwnd(window).map(|h| h.0 as isize)
}

/// Leaves a window no frame at all: a popup style without the caption that Windows gives every overlapped window (GPUI's PopUp has style 0, and with the caption kept the desktop draws a thin line along the window's top edge above the transparent margin, since GPUI only hides the caption's height), and the desktop compositor told to draw no border and no rounded corners (Windows 11; before it the attributes are refused, which is harmless). The card draws its own edge inside the transparent margin. Input: the window. Return: whether the style was set, the frame changed and both attributes set. Safety: as `no_activate`; each value is a local that outlives its call, passed with its own size.
pub fn borderless(window: &Window) -> bool {
    let Some(hwnd) = hwnd(window) else {
        return false;
    };
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) & !(WS_CAPTION.0 as isize) | WS_POPUP.0 as isize;
        let styled = set_style(hwnd, GWL_STYLE, style);
        let flags = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        let framed = SetWindowPos(hwnd, None, 0, 0, 0, 0, flags).is_ok();
        let border = dwm(hwnd, DWMWA_BORDER_COLOR, &DWMWA_COLOR_NONE);
        styled && framed && border && dwm(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &DWMWCP_DONOTROUND)
    }
}

/// Frames a whole window as Windows 11 frames Tauri's: the usual 8 dip rounded corners and no 1 px border (before Windows 11 both attributes are refused, which is harmless); the shadow stays. Input: the window. Return: whether both were set. Safety: the handle is the window's own, alive while `window` is borrowed; each value is a local that outlives its call, passed with its own size.
pub fn frame(window: &Window) -> bool {
    let Some(hwnd) = hwnd(window) else {
        return false;
    };
    dwm(hwnd, DWMWA_BORDER_COLOR, &DWMWA_COLOR_NONE) & dwm(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &DWMWCP_ROUND)
}

/// Sets one desktop compositor attribute of a window. Inputs: the handle, which attribute and its value. Return: whether it was set. Safety: as `frame`.
fn dwm<T>(hwnd: HWND, attribute: DWMWINDOWATTRIBUTE, value: &T) -> bool {
    let size = u32::try_from(size_of::<T>()).unwrap_or(4);
    unsafe { DwmSetWindowAttribute(hwnd, attribute, std::ptr::from_ref(value).cast(), size).is_ok() }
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

/// GPUI's window procedure behind `work_area_proc`.
static SETTINGS_PROC: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    /// What `work_area_proc` calls when the work area changes; GPUI's windows and their procedures live on this thread.
    static ON_WORK_AREA: RefCell<Option<Box<dyn Fn()>>> = const { RefCell::new(None) };
}

/// How far inside a window's edge the pointer resizes it, in dip.
const RESIZE_BAND: i32 = 6;

/// The resize edge or corner under the pointer of a window whose drawn area is its whole rectangle, where Windows sees none. Inputs: the window's handle and `WM_NCHITTEST`'s point. Return: the hit-test code, None away from the edges or when maximized. Safety: the rectangle is a local.
unsafe fn resize_edge(hwnd: HWND, lp: LPARAM) -> Option<u32> {
    let mut r = RECT::default();
    if IsZoomed(hwnd).as_bool() || GetWindowRect(hwnd, &mut r).is_err() {
        return None;
    }
    let at = (i32::from(lp.0 as i16), i32::from((lp.0 >> 16) as i16));
    let band = RESIZE_BAND * i32::try_from(GetDpiForWindow(hwnd)).unwrap_or(96) / 96;
    match bounds::edge(at, Rect { left: r.left, top: r.top, right: r.right, bottom: r.bottom }, band) {
        (-1, -1) => Some(HTTOPLEFT),
        (0, -1) => Some(HTTOP),
        (1, -1) => Some(HTTOPRIGHT),
        (-1, 0) => Some(HTLEFT),
        (1, 0) => Some(HTRIGHT),
        (-1, 1) => Some(HTBOTTOMLEFT),
        (0, 1) => Some(HTBOTTOM),
        (1, 1) => Some(HTBOTTOMRIGHT),
        _ => None,
    }
}

/// A window procedure in front of GPUI's: it makes the drawn area the whole window (GPUI's stops short of the sides and bottom, leaving a strip that the rounded corners miss or Windows draws as a line), answers the resize edges that area then covers, calls `ON_WORK_AREA` when Windows says the work area changed (`WM_SETTINGCHANGE` with `SPI_SETWORKAREA`, as Tauri's overlay listens; GPUI tells no observer of it), passes every message to GPUI's procedure, and caps the least size GPUI answers to `WM_GETMINMAXINFO` (its fixed minimum) at the work area the window is on now, so Windows never enlarges it past a work area smaller than that minimum. Input: the message. Return: GPUI's answer. Safety: as `card_proc`, with `SETTINGS_PROC`; with `WM_GETMINMAXINFO`, `lp` is the `MINMAXINFO` Windows passes, valid for the call.
unsafe extern "system" fn work_area_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_SETTINGCHANGE && wp.0 == SPI_SETWORKAREA.0 as usize {
        ON_WORK_AREA.with_borrow(|on| on.as_ref().map(|on| on()));
    }
    if msg == WM_NCCALCSIZE && wp.0 != 0 && !IsZoomed(hwnd).as_bool() {
        return LRESULT(0);
    }
    if msg == WM_NCHITTEST {
        if let Some(hit) = resize_edge(hwnd, lp) {
            return LRESULT(hit as isize);
        }
    }
    let gpui: WNDPROC = std::mem::transmute::<isize, WNDPROC>(SETTINGS_PROC.load(Ordering::Acquire));
    let answer = CallWindowProcW(gpui, hwnd, msg, wp, lp);
    if msg == WM_GETMINMAXINFO && lp.0 != 0 {
        if let Some((work, _)) = cue_platform::work_area_of(hwnd.0 as isize) {
            let least = &mut (*(lp.0 as *mut MINMAXINFO)).ptMinTrackSize;
            (least.x, least.y) = bounds::least((least.x, least.y), work);
        }
    }
    answer
}

/// Puts `work_area_proc` in front of GPUI's procedure on a window: it calls `on` each time the work area changes, with no polling, and keeps the window's least size within the work area it is on. Inputs: the window and what to call (on this thread, inside the window procedure, so it must not reach GPUI's app). Return: whether it was set. Safety: as `no_activate`; `on` is stored before the procedure that reads it.
pub fn on_work_area(window: &Window, on: impl Fn() + 'static) -> bool {
    let Some(hwnd) = hwnd(window) else {
        return false;
    };
    ON_WORK_AREA.set(Some(Box::new(on)));
    let ours = work_area_proc as *const () as isize;
    let current = unsafe { GetWindowLongPtrW(hwnd, GWLP_WNDPROC) };
    if current != ours {
        SETTINGS_PROC.store(current, Ordering::Release);
    }
    let flags = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
    (current == ours || set_style(hwnd, GWLP_WNDPROC, ours)) && unsafe { SetWindowPos(hwnd, None, 0, 0, 0, 0, flags) }.is_ok()
}

/// Makes a window one the desktop compositor can fade (`WS_EX_LAYERED`), at an opacity, as one picture: GPUI's own element opacity is applied to each shape on its own, so mid-fade the shadow shows through the card and the notch's overlap as a line. Input: the window and the opacity, 0 to 1. Return: whether Windows took it. Safety: as `no_activate`.
pub fn fade(window: &Window, opacity: f32) -> bool {
    let Some(hwnd) = hwnd(window) else {
        return false;
    };
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
    let layered = WS_EX_LAYERED.0 as isize;
    if style & layered == 0 && !set_style(hwnd, GWL_EXSTYLE, style | layered) {
        return false;
    }
    unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), (opacity * 255.0).round() as u8, LWA_ALPHA).is_ok() }
}

/// Makes a window an ordinary opaque one again (no `WS_EX_LAYERED`, whose opacity Windows refused to set: a layered window is invisible until it has one). Input: the window. Return: whether it is opaque. Safety: as `no_activate`.
pub fn opaque(window: &Window) -> bool {
    let Some(hwnd) = hwnd(window) else {
        return false;
    };
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
    let layered = WS_EX_LAYERED.0 as isize;
    style & layered == 0 || set_style(hwnd, GWL_EXSTYLE, style & !layered)
}

/// Shows a window built hidden without moving, resizing, reordering or activating it: the keyboard stays where it is (Tauri's `window.show()`; the caller then floats it with cue_platform's `float_window` and raises a window that takes the keyboard). Input: the window. Return: whether Windows showed it. Safety: as `no_activate`.
pub fn show(window: &Window) -> bool {
    let Some(hwnd) = hwnd(window) else {
        return false;
    };
    let flags = SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER;
    unsafe { SetWindowPos(hwnd, None, 0, 0, 0, 0, flags).is_ok() }
}

/// Ends a window's input while it stays on the screen: Windows sends a disabled window no key and no pointer, and a click on it never activates it. Input: the window. Safety: as `no_activate`.
pub fn disable(window: &Window) {
    if let Some(hwnd) = hwnd(window) {
        let _ = unsafe { EnableWindow(hwnd, false) };
    }
}
