//! File: anchor/ia2.rs
//! Purpose: Where the selection is in a Gecko window (Firefox, Zen, Thunderbird) through IAccessible2: the focused accessible's selected characters, measured in screen pixels and joined per visual line. The `windows` crate has no IAccessible2 bindings, so the two interfaces used are declared here with their published IIDs and method order (IAccessible2's methods are never called, so it is declared empty: only its IID is used).
//! Contents: IAccessible2 / IAccessibleText — the declarations; SAMPLE — how many characters each end of a long selection measures; selected_lines — the lines; focused — the focused accessible; offsets — which characters are measured; extents — one character's rectangle.

use std::time::Instant;

use windows::core::{interface, IUnknown, IUnknown_Vtbl, Interface, HRESULT};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{IDispatch, IServiceProvider};
use windows::Win32::System::Variant::{VT_DISPATCH, VT_I4};
use windows::Win32::UI::Accessibility::{AccessibleObjectFromWindow, IAccessible};
use windows::Win32::UI::WindowsAndMessaging::{CHILDID_SELF, OBJID_CLIENT};

use crate::platform::geometry::group_lines;
use crate::platform::Rect;

/// `IAccessible2`, asked for through `IServiceProvider::QueryService` from an MSAA object; only its IID is used here.
#[interface("E89F726E-C4F4-4c19-BB19-B647D7FA8478")]
unsafe trait IAccessible2: IUnknown {}

/// `IAccessibleText`, in the IDL's method order up to `selection` (the last one used; later methods are not declared).
#[interface("24FD2FFB-3AAD-4a08-8335-A3AD89C0FB4B")]
unsafe trait IAccessibleText: IUnknown {
    /// `addSelection` (unused, declared for the order). Input: the offsets. Return: the HRESULT.
    fn add_selection(&self, start: i32, end: i32) -> HRESULT;
    /// `get_attributes` (unused). Input: the offset and three out-pointers. Return: the HRESULT.
    fn attributes(&self, offset: i32, start: *mut i32, end: *mut i32, text: *mut *mut u16) -> HRESULT;
    /// `get_caretOffset` (unused). Input: the out-pointer. Return: the HRESULT.
    fn caret_offset(&self, offset: *mut i32) -> HRESULT;
    /// `get_characterExtents`: one character's box. Input: the offset, the coordinate type (0, screen), and the out-pointers. Return: the HRESULT.
    fn character_extents(&self, offset: i32, coords: i32, x: *mut i32, y: *mut i32, w: *mut i32, h: *mut i32) -> HRESULT;
    /// `get_nSelections`: how many selections the text has. Input: the out-pointer. Return: the HRESULT.
    fn n_selections(&self, count: *mut i32) -> HRESULT;
    /// `get_offsetAtPoint` (unused). Input: the point, the coordinate type and the out-pointer. Return: the HRESULT.
    fn offset_at_point(&self, x: i32, y: i32, coords: i32, offset: *mut i32) -> HRESULT;
    /// `get_selection`: one selection's start and end offsets. Input: its index and the out-pointers. Return: the HRESULT.
    fn selection(&self, index: i32, start: *mut i32, end: *mut i32) -> HRESULT;
}

/// `IA2_COORDTYPE_SCREEN_RELATIVE`.
const SCREEN: i32 = 0;
/// How many characters are measured at each end of a selection longer than twice this: every character is one call to the app, and the lines between the first and the last never decide where a window goes (it is placed below the last or above the first).
const SAMPLE: i32 = 64;
/// How deep `focused` follows `accFocus`.
const DEPTH: usize = 8;

/// The selection of the focused accessible in `window` (the window with the keyboard at the press), one screen rectangle per visual line; empty when it has no IAccessible2 text, no selection, the budget runs out (a half-measured selection would place a window over its unmeasured lines) or anything fails. Input: the window and the deadline. Return: the lines, unchecked (see `geometry::usable`). Safety: COM is initialised on this thread by the caller; every interface is owned here.
pub fn selected_lines(window: isize, deadline: Instant) -> Vec<Rect> {
    let Some(text) = focused(window).and_then(|a| text_of(&a)) else { return Vec::new() };
    let (mut start, mut end) = (0, 0);
    let (mut count, mut chars) = (0, Vec::new());
    unsafe {
        if text.n_selections(&mut count).is_err() || count < 1 || text.selection(0, &mut start, &mut end).is_err() {
            return Vec::new();
        }
    }
    for offset in offsets(start, end) {
        if Instant::now() >= deadline {
            return Vec::new();
        }
        chars.extend(extents(&text, offset));
    }
    group_lines(&chars)
}

/// The focused accessible of `window`: its client object, then `accFocus` followed down while it names another object (`CHILDID_SELF` or nothing stops at the current one). Input: the window. Return: the accessible. Safety: COM calls on objects owned here; the client object is taken over only after a successful call.
fn focused(window: isize) -> Option<IAccessible> {
    unsafe {
        let mut raw = std::ptr::null_mut();
        AccessibleObjectFromWindow(HWND(window as _), OBJID_CLIENT.0 as u32, &IAccessible::IID, &mut raw).ok()?;
        if raw.is_null() {
            return None;
        }
        let mut current = IAccessible::from_raw(raw);
        for _ in 0..DEPTH {
            let Ok(focus) = current.accFocus() else { break };
            let next = match focus.vt() {
                VT_DISPATCH => IDispatch::try_from(&focus).ok().and_then(|d| d.cast::<IAccessible>().ok()),
                VT_I4 if i32::try_from(&focus).is_ok_and(|id| id != CHILDID_SELF as i32) => {
                    current.get_accChild(&focus).ok().and_then(|d| d.cast::<IAccessible>().ok())
                }
                _ => None,
            };
            let Some(next) = next.filter(|n| n.as_raw() != current.as_raw()) else { break };
            current = next;
        }
        Some(current)
    }
}

/// The IAccessible2 text of an MSAA object (`QueryService` for IAccessible2, then its text interface). Input: the object. Return: the text interface. Safety: COM calls on objects owned here.
fn text_of(accessible: &IAccessible) -> Option<IAccessibleText> {
    unsafe {
        let provider: IServiceProvider = accessible.cast().ok()?;
        let ia2: IAccessible2 = provider.QueryService(&IAccessible::IID).ok()?;
        ia2.cast().ok()
    }
}

/// The offsets measured for a selection from `start` to `end` (either order): all of them, or `SAMPLE` at each end of a longer one. Input: the offsets. Return: the offsets in text order.
fn offsets(start: i32, end: i32) -> Vec<i32> {
    let (lo, hi) = (start.min(end), start.max(end));
    if hi - lo <= 2 * SAMPLE {
        return (lo..hi).collect();
    }
    (lo..lo + SAMPLE).chain(hi - SAMPLE..hi).collect()
}

/// One character's rectangle in screen pixels, None when the app cannot say. Input: the text and the offset. Return: the rectangle. Safety: a COM call with local out-parameters.
fn extents(text: &IAccessibleText, offset: i32) -> Option<Rect> {
    let (mut x, mut y, mut w, mut h) = (0, 0, 0, 0);
    unsafe { text.character_extents(offset, SCREEN, &mut x, &mut y, &mut w, &mut h) }.ok().ok()?;
    Some(Rect { left: x, top: y, right: x.saturating_add(w), bottom: y.saturating_add(h) })
}

#[cfg(test)]
mod tests {
    use super::{offsets, SAMPLE};

    /// A short selection measures every character (either direction); a long one only `SAMPLE` at each end.
    #[test]
    fn a_long_selection_measures_only_its_ends() {
        assert_eq!(offsets(3, 6), [3, 4, 5]);
        assert_eq!(offsets(6, 3), [3, 4, 5]);
        assert!(offsets(5, 5).is_empty());
        let long = offsets(0, 1000);
        assert_eq!(long.len(), 2 * SAMPLE as usize);
        assert_eq!((long[0], long[long.len() - 1]), (0, 999));
    }
}
