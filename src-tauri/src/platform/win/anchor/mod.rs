//! File: anchor/mod.rs
//! Purpose: Where the selection of the shortcut's window is on the screen (`selection_geometry`), asked at the press until a deadline, so the Card, the Search window and the Transform Text strip open beside the selected text: UI Automation's selected range, IAccessible2 in Gecko windows, the GUI thread's caret and the MSAA caret; the pointer's place at the press (`pointer_geometry`) is read on the caller's thread and is the fallback when none answers. Every rectangle is checked (`geometry::usable`) against the target's window and its monitor before it is believed. Call from a worker thread: these talk to another process.
//! Contents: pointer_geometry — the box round the pointer now, on its monitor; selection_geometry — the first app source that gives a usable place; from_app — the app's own sources; uia_lines — UI Automation, asked twice in Chromium windows and only while its shortest timeout fits the budget; ia2_place — IAccessible2's complete first and last lines, bridged; checked — a source's rectangles kept only when usable; window_rect — the target's top-level window; ms_until — the time left.

mod caret;
mod ia2;

use std::time::Instant;

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect, IsHungAppWindow};

use super::com::Com;
use super::context::{selected_lines, MIN_TIMEOUT_MS};
use crate::platform::geometry::{around, bridged, caret_line, usable};
use crate::platform::{Geometry, Rect, Source, Target};
use cue_platform::monitor::{on_monitor, Display};

/// The box round the pointer now (`geometry::around`) on the monitor it is on; read at the press, on the press's own thread (it does not ask any app), so a window placed by it is not moved by a later move of the mouse and is there whatever the app does. Return: the place, None when Windows cannot say where the pointer is. Safety: `at` is a correctly sized out-parameter.
pub fn pointer_geometry() -> Option<Geometry> {
    let mut at = POINT::default();
    unsafe { GetCursorPos(&mut at) }.ok()?;
    let display = on_monitor(at.x, at.y)?;
    Some(Geometry { source: Source::Pointer, lines: vec![around(at.x, at.y, display.scale)], work: display.work, scale: display.scale })
}

/// Where the selection of `target` is, from the app: the first of UI Automation, IAccessible2 (Gecko only), the GUI thread's caret and the MSAA caret that gives a usable rectangle before `deadline`. A hung app is not asked (its answers could block this thread), nor is anything once the deadline passes. Input: the press target and the deadline. Return: the place, None when the app gives none.
pub fn selection_geometry(target: &Target, deadline: Instant) -> Option<Geometry> {
    let hung = unsafe { IsHungAppWindow(HWND(target.window as _)) }.as_bool();
    window_rect(target.window).filter(|_| !hung && Instant::now() < deadline).and_then(|window| from_app(target, &window, deadline))
}

/// The app's own sources in order, each only while the budget lasts. Input: the target, its window rectangle and the deadline. Return: the first usable place.
fn from_app(target: &Target, window: &Rect, deadline: Instant) -> Option<Geometry> {
    let _com = Com::init();
    let focus = if target.focus != 0 { target.focus } else { target.window };
    let gecko = target.class == "MozillaWindowClass";
    let sources: [&dyn Fn() -> Option<Geometry>; 4] = [
        &|| checked(Source::Uia, uia_lines(target, deadline), window),
        &|| if gecko { ia2_place(focus, window, deadline) } else { None },
        &|| checked(Source::Caret, caret::gui_caret(target).map(caret_line).into_iter().collect(), window),
        &|| checked(Source::MsaaCaret, caret::msaa_caret(focus).map(caret_line).into_iter().collect(), window),
    ];
    sources.iter().take_while(|_| Instant::now() < deadline).find_map(|ask| ask())
}

/// IAccessible2's place: the selection's complete first and last lines, both usable, with a block as wide as the target's window over the lines between them that were not measured (`geometry::bridged`); a line dropped by the check would leave unmeasured text uncovered, so then the source gives nothing. Input: the focused window, the target's window rectangle and the deadline. Return: the place.
fn ia2_place(focus: isize, window: &Rect, deadline: Instant) -> Option<Geometry> {
    let ends = ia2::selected_lines(focus, deadline)?;
    let place = checked(Source::Ia2, ends.lines.clone(), window).filter(|g| g.lines.len() == ends.lines.len())?;
    Some(Geometry { lines: bridged(ends, window), ..place })
}

/// UI Automation's selected lines; a Chromium or WebView2 window (`Chrome_WidgetWin_*`, `Tauri Window`) that gives none is asked once more, because Chromium builds its accessibility tree on the first question (docs/INVARIANTS.md). Each question is asked only while at least `MIN_TIMEOUT_MS` of the budget remains: Windows refuses a shorter timeout, and asking with a longer one would overrun the deadline. Input: the target and the deadline. Return: the lines, unchecked.
fn uia_lines(target: &Target, deadline: Instant) -> Vec<Rect> {
    let ask = || Some(ms_until(deadline)).filter(|&ms| ms >= MIN_TIMEOUT_MS).map(selected_lines).unwrap_or_default();
    let lines = ask();
    let chromium = target.class.starts_with("Chrome_WidgetWin_") || target.class == "Tauri Window";
    if !lines.is_empty() || !chromium {
        return lines;
    }
    ask()
}

/// A source's rectangles kept only when each is usable at the scale of the monitor holding its middle (off every monitor is dropped). Input: the source, its rectangles and the target's window. Return: the place on the first kept line's monitor, None when none is kept.
fn checked(source: Source, lines: Vec<Rect>, window: &Rect) -> Option<Geometry> {
    let kept: Vec<(Rect, Display)> = lines
        .into_iter()
        .filter_map(|l| {
            let middle = |a: i32, b: i32| ((i64::from(a) + i64::from(b)) / 2) as i32;
            let display = on_monitor(middle(l.left, l.right), middle(l.top, l.bottom))?;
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
