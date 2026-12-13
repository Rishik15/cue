//! File: monitor.rs
//! Purpose: The one place that answers "which screen is this on": the work area (the screen minus the taskbar, physical pixels) and the DPI scale of the monitor under a point, a window or the pointer. The pill, the popup menu and every window at the pointer place themselves from it.
//! Contents: Display — a monitor's work area and scale; at_point / on_monitor / under_cursor / of_window — find one (on_monitor: only a monitor that holds the point); work_area_of / display_at — the same as a (Rect, scale) pair for one; normal_bounds — a window's bounds when neither minimized, maximized nor snapped, in screen pixels, and whether it is there now.

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromRect, MonitorFromWindow, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTONULL,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowPlacement, GetWindowRect, IsIconic, IsZoomed, WINDOWPLACEMENT};

use cue_domain::geometry::Rect;

/// A monitor as a window needs it: where it may draw and how big a dip is there.
#[derive(Clone, Copy)]
pub struct Display {
    pub work: Rect,
    pub scale: f32,
}

/// Reads the work area and DPI scale of `monitor`. Return: None when Windows cannot say. A failed DPI query leaves the 96 dpi default. Safety: plain queries on a handle Windows returned; `info` is a correctly sized out-parameter.
fn describe(monitor: HMONITOR) -> Option<Display> {
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return None;
    }
    let (mut dpi_x, mut dpi_y) = (96, 96);
    let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
    let work = info.rcWork;
    Some(Display {
        work: Rect { left: work.left, top: work.top, right: work.right, bottom: work.bottom },
        scale: dpi_x.max(96) as f32 / 96.0,
    })
}

/// The monitor nearest the screen point `(x, y)`. Safety: A plain query; the nearest monitor is always found.
pub fn at_point(x: i32, y: i32) -> Option<Display> {
    describe(unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) })
}

/// The monitor that holds the screen point `(x, y)`, None when no monitor does (a rectangle an app reported off every screen). Safety: a plain query; a null monitor is never described.
pub fn on_monitor(x: i32, y: i32) -> Option<Display> {
    let monitor = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL) };
    (!monitor.is_invalid()).then(|| describe(monitor)).flatten()
}

/// The monitor under the pointer, where a pill or a menu appears. Safety: `at` is a correctly sized out-parameter.
pub fn under_cursor() -> Option<Display> {
    let mut at = POINT::default();
    unsafe { GetCursorPos(&mut at) }.ok()?;
    at_point(at.x, at.y)
}

/// The monitor a window is on. A stale handle makes Windows answer with the nearest monitor. Safety: A plain query on a window handle.
pub fn of_window(handle: isize) -> Option<Display> {
    describe(unsafe { MonitorFromWindow(HWND(handle as _), MONITOR_DEFAULTTONEAREST) })
}

/// `handle` is a window handle (`foreground_window`), or 0 for "where the pointer is". None when Windows cannot say.
pub fn work_area_of(handle: isize) -> Option<(Rect, f32)> {
    let display = if handle != 0 { of_window(handle) } else { under_cursor() }?;
    Some((display.work, display.scale))
}

/// The monitor that holds the screen point `(x, y)` as a (work area, scale) pair, None when no monitor does (a saved place on a monitor since unplugged).
pub fn display_at(x: i32, y: i32) -> Option<(Rect, f32)> {
    on_monitor(x, y).map(|d| (d.work, d.scale))
}

/// A window's normal bounds in screen pixels, and whether it is at them now: where it is when neither minimized nor maximized and its size is its normal one, otherwise its restore rectangle (`rcNormalPosition`, kept by Windows through a minimize, maximize or snap), which is in workspace coordinates and so is moved by its monitor's work-area offset (a taskbar on the left or top). Input: the window handle. Return: the bounds and whether the window is there, None when Windows cannot say. Safety: plain queries on a window handle; `placement`, `now` and `info` are correctly sized out-parameters.
pub fn normal_bounds(window: isize) -> Option<(Rect, bool)> {
    let hwnd = HWND(window as _);
    let mut placement = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe { GetWindowPlacement(hwnd, &mut placement) }.ok()?;
    let normal = placement.rcNormalPosition;
    let mut now = RECT::default();
    let plain = unsafe { !IsIconic(hwnd).as_bool() && !IsZoomed(hwnd).as_bool() && GetWindowRect(hwnd, &mut now).is_ok() };
    let same_size = now.right - now.left == normal.right - normal.left && now.bottom - now.top == normal.bottom - normal.top;
    if plain && same_size {
        return Some((Rect { left: now.left, top: now.top, right: now.right, bottom: now.bottom }, true));
    }
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let known = unsafe { GetMonitorInfoW(MonitorFromRect(&normal, MONITOR_DEFAULTTONEAREST), &mut info) }.as_bool();
    let (dx, dy) = if known { (info.rcWork.left - info.rcMonitor.left, info.rcWork.top - info.rcMonitor.top) } else { (0, 0) };
    Some((Rect { left: normal.left + dx, top: normal.top + dy, right: normal.right + dx, bottom: normal.bottom + dy }, false))
}
