//! File: anchor/caret.rs
//! Purpose: Where the text caret of the target window is, for apps that give no selection place: the caret of its GUI thread (classic controls), else the MSAA caret object (Chromium and Gecko expose one; Google Docs moves its input element to the caret).
//! Contents: gui_caret — the GUI thread's caret, when it is in the target's window; msaa_caret — the caret object's location.

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{AccessibleObjectFromWindow, IAccessible};
use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetGUIThreadInfo, CHILDID_SELF, GA_ROOT, GUITHREADINFO, OBJID_CARET};

use windows::core::Interface;

use crate::platform::{Rect, Target};

/// The caret of the target's GUI thread as a screen rectangle, only when the caret's window is in the target's top-level window (a caret elsewhere says nothing about the selection); the ownership check and the rectangle come from one snapshot. Input: the press target. Return: the rectangle, None when there is no caret there or a conversion failed. Safety: `info` is a correctly sized out-parameter; the points are local.
pub fn gui_caret(target: &Target) -> Option<Rect> {
    let mut info = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    unsafe { GetGUIThreadInfo(target.thread, &mut info) }.ok()?;
    let root = |w: HWND| unsafe { GetAncestor(w, GA_ROOT) };
    if info.hwndCaret.is_invalid() || root(info.hwndCaret) != root(HWND(target.window as _)) {
        return None;
    }
    let c = info.rcCaret;
    let (mut top_left, mut bottom_right) = (POINT { x: c.left, y: c.top }, POINT { x: c.right, y: c.bottom });
    unsafe {
        ClientToScreen(info.hwndCaret, &mut top_left).ok().ok()?;
        ClientToScreen(info.hwndCaret, &mut bottom_right).ok().ok()?;
    }
    Some(Rect { left: top_left.x, top: top_left.y, right: bottom_right.x, bottom: bottom_right.y })
}

/// The location of the MSAA caret object of `window` (the window with the keyboard at the press, else the top-level window), in screen pixels. Input: the window handle. Return: the rectangle, None when the app has no caret object or anything fails. Safety: COM is initialised on this thread by the caller; the object pointer is taken over by `IAccessible::from_raw` only after a successful call.
pub fn msaa_caret(window: isize) -> Option<Rect> {
    unsafe {
        let mut raw = std::ptr::null_mut();
        AccessibleObjectFromWindow(HWND(window as _), OBJID_CARET.0 as u32, &IAccessible::IID, &mut raw).ok()?;
        if raw.is_null() {
            return None;
        }
        let caret = IAccessible::from_raw(raw);
        let (mut x, mut y, mut w, mut h) = (0, 0, 0, 0);
        caret.accLocation(&mut x, &mut y, &mut w, &mut h, &VARIANT::from(CHILDID_SELF as i32)).ok()?;
        Some(Rect { left: x, top: y, right: x.saturating_add(w), bottom: y.saturating_add(h) })
    }
}
