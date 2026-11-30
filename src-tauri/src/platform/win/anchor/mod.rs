//! File: anchor/mod.rs
//! Purpose: Where the selection of the shortcut's window is on the screen (`selection_geometry`), asked at the press within a budget, so the Card, the Search window and the Transform Text strip open beside the selected text: UI Automation's selected range, IAccessible2 in Gecko windows, the GUI thread's caret, the MSAA caret, and last the pointer at the press. Every rectangle is checked (`geometry::usable`) against the target's window and its monitor before it is believed. Call from a worker thread: these talk to another process.
//! Contents: pointer — the pointer now; selection_geometry — the first source that gives a usable place; from_app — the app's own sources; uia_lines — UI Automation, asked twice in Chromium windows; checked — a source's rectangles kept only when usable; window_rect — the target's top-level window; ms_until — the budget left.

mod caret;
mod ia2;

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect, IsHungAppWindow};

use super::com::Com;
use super::context::selected_lines;
use super::monitor::{on_monitor, Display};
use crate::platform::geometry::{around, caret_line, usable};
use crate::platform::{Geometry, Point, Rect, Source, Target};

/// Where the pointer is now, in physical pixels; read at the press so a window placed by it is not moved by a later move of the mouse. Return: the point, None when Windows cannot say. Safety: `at` is a correctly sized out-parameter.
pub fn pointer() -> Option<Point> {
    let mut at = POINT::default();
    unsafe { GetCursorPos(&mut at) }.ok()?;
    Some(Point { x: at.x, y: at.y })
}

/// Where the selection of `target` is: the first of UI Automation, IAccessible2 (Gecko only), the GUI thread's caret and the MSAA caret that gives a usable rectangle within `budget`, else the box round `pointer` (read at the press). A hung app is not asked (its answers could block this thread), nor is anything once the budget is spent. Input: the press target, the pointer at the press and the budget. Return: the place, None when nothing is known.
pub fn selection_geometry(target: &Target, pointer: Option<Point>, budget: Duration) -> Option<Geometry> {
    let deadline = Instant::now() + budget;
    let hung = unsafe { IsHungAppWindow(HWND(target.window as _)) }.as_bool();
    let found = window_rect(target.window).filter(|_| !hung).and_then(|window| from_app(target, &window, deadline));
    found.or_else(|| {
        let at = pointer?;
        let display = on_monitor(at.x, at.y)?;
        Some(Geometry { source: Source::Pointer, lines: vec![around(at.x, at.y, display.scale)], work: display.work, scale: display.scale })
    })
}

/// The app's own sources in order, each only while the budget lasts. Input: the target, its window rectangle and the deadline. Return: the first usable place.
fn from_app(target: &Target, window: &Rect, deadline: Instant) -> Option<Geometry> {
    let _com = Com::init();
    let focus = if target.focus != 0 { target.focus } else { target.window };
    let gecko = target.class == "MozillaWindowClass";
    let sources: [(Source, &dyn Fn() -> Vec<Rect>); 4] = [
        (Source::Uia, &|| uia_lines(target, deadline)),
        (Source::Ia2, &|| if gecko { ia2::selected_lines(focus, deadline) } else { Vec::new() }),
        (Source::Caret, &|| caret::gui_caret(target).map(caret_line).into_iter().collect()),
        (Source::MsaaCaret, &|| caret::msaa_caret(focus).map(caret_line).into_iter().collect()),
    ];
    sources.iter().take_while(|_| Instant::now() < deadline).find_map(|(source, ask)| checked(*source, ask(), window))
}

/// UI Automation's selected lines; a Chromium or WebView2 window (`Chrome_WidgetWin_*`, `Tauri Window`) that gives none is asked once more, because Chromium builds its accessibility tree on the first question (docs/INVARIANTS.md). Input: the target and the deadline. Return: the lines, unchecked.
fn uia_lines(target: &Target, deadline: Instant) -> Vec<Rect> {
    let lines = selected_lines(ms_until(deadline));
    let chromium = target.class.starts_with("Chrome_WidgetWin_") || target.class == "Tauri Window";
    if !lines.is_empty() || !chromium || Instant::now() >= deadline {
        return lines;
    }
    selected_lines(ms_until(deadline))
}

/// A source's rectangles kept only when each is usable at the scale of the monitor holding its middle (off every monitor is dropped). Input: the source, its rectangles and the target's window. Return: the place on the first kept line's monitor, None when none is kept.
fn checked(source: Source, lines: Vec<Rect>, window: &Rect) -> Option<Geometry> {
    let kept: Vec<(Rect, Display)> = lines
        .into_iter()
        .filter_map(|l| {
            let display = on_monitor(l.left / 2 + l.right / 2, l.top / 2 + l.bottom / 2)?;
            usable(&l, display.scale, window).then_some((l, display))
        })
        .collect();
    let (_, display) = *kept.first()?;
    Some(Geometry { source, lines: kept.into_iter().map(|(l, _)| l).collect(), work: display.work, scale: display.scale })
}

/// The rectangle of the target's top-level window, None when it is gone. Input: the window handle. Return: the rectangle. Safety: `r` is a correctly sized out-parameter; a stale handle only fails.
fn window_rect(window: isize) -> Option<Rect> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(HWND(window as _), &mut r) }.ok()?;
    Some(Rect { left: r.left, top: r.top, right: r.right, bottom: r.bottom })
}

/// The whole milliseconds left before `deadline`, at least 1. Input: the deadline. Return: the milliseconds.
fn ms_until(deadline: Instant) -> u32 {
    deadline.saturating_duration_since(Instant::now()).as_millis().clamp(1, u128::from(u32::MAX)) as u32
}
