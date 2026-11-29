//! File: menu.rs
//! Purpose: Leave the menu mode an app's menu bar enters when the Alt of Cue's shortcut is released. Windows 11 Notepad (and classic menu bars) activate the menu on every Alt release, even after a chord with another key, and no injected mask key stops it; UI Automation then reports the menu item (File) as the focused element, so the selection cannot be read and a result cannot be delivered. One Escape ends the mode and the document has the focus again.
//! Only a menu the shortcut's Alt started is left: the token says whether a menu bar already had the focus before the shortcut's keys were released (`Target::menu_open`, `menu_open_at_press`) and when the press was (`Target::pressed`). A read recovers only within `RECENT` of the release of the shortcut's keys (the Alt release is what opens the menu, so a slow release still recovers), after which the user may have opened a menu themselves; a delivery has no time limit, because while the strip holds the keyboard the user cannot open an app menu without ending the flow. The decision is the pure `should_escape`.
//! Accepted limit: a menu the user opens by hand within `RECENT` of the release is closed too.
//! Contents: is_bar_item — whether a field key names a top-level menu-bar item; menu_open_at_press — whether a menu bar had the focus at the press; should_escape — the decision; escapable — the decision on the live state; leave_held — leave the menu mode with the transaction gate already held; leave_for — the same for a caller that does not hold it.

use std::time::{Duration, Instant};

use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;

use super::clipboard_tx::{self, Tx};
use super::context::focused_field;
use super::focus::foreground;
use super::input::Lift;
use super::insert::{send, taps};
use crate::platform::Target;

/// How long after the release of the shortcut's keys a read still takes a menu for the shortcut's Alt: the app opens it at the Alt release, and after this long the user may have opened a menu themselves.
pub const RECENT: Duration = Duration::from_secs(1);
/// How long the app gets to move the focus out of its menu bar after the Escape.
const LEAVE_WAIT: Duration = Duration::from_millis(500);

/// Whether a field key (control type and automation id of the element and its ancestors) names a top-level menu-bar item: UI Automation control type 50011 is a menu item and its parent is the menu bar (50010). An item of an expanded submenu has a menu between, so it is not one. Input: the key. Return: the answer.
pub(super) fn is_bar_item(key: &str) -> bool {
    let mut segments = key.split('/');
    segments.next().is_some_and(|own| own.starts_with("50011:")) && segments.next().is_some_and(|parent| parent.starts_with("50010:"))
}

/// Whether a menu bar had the focus at `press`, for `Target::menu_open`: one UI Automation read of the focus on the reading worker (false when it cannot be read), judged by `read_end::menu_at_press` against the release (a sample begun after it counts as open). Input: the press. Return: the answer.
pub fn menu_open_at_press(press: &crate::input::Press) -> bool {
    let began = Instant::now();
    let sampled = focused_field().is_some_and(|field| is_bar_item(&field.key));
    crate::platform::read_end::menu_at_press(sampled, began, press.release_time())
}

/// Whether the window and time still allow recovery: the moment the limit runs from is known (no longer ago than `within`, when there is a limit), no menu was open at the press, and the foreground is the token's window, process and thread. Input: the press token, the foreground now, the time since the moment the limit runs from (the release for a read, the press for a delivery; None when unknown) and the limit. Return: the answer.
fn window_allows(press: &Target, front: &Target, elapsed: Option<Duration>, within: Option<Duration>) -> bool {
    press.window != 0
        && !press.menu_open
        && elapsed.is_some_and(|e| within.is_none_or(|limit| e <= limit))
        && front.window == press.window
        && (press.pid == 0 || front.pid == press.pid)
        && (press.thread == 0 || front.thread == press.thread)
}

/// Whether Escape should be sent: `window_allows` and the focused element is a top-level menu-bar item. Input: the press token, the foreground now, the focused element's key, the time since the release (a read) or the press (a delivery) and the limit on it. Return: the answer.
pub(super) fn should_escape(
    press: &Target,
    front: &Target,
    focused_key: &str,
    elapsed: Option<Duration>,
    within: Option<Duration>,
) -> bool {
    window_allows(press, front, elapsed, within) && is_bar_item(focused_key)
}

/// `should_escape` on the live state; the focused element is read only when the window and time allow. Input: the press token, the moment the limit runs from and the limit. Return: the answer.
fn escapable(press: &Target, from: Option<Instant>, within: Option<Duration>) -> bool {
    let (front, elapsed) = (foreground(), from.map(|at| at.elapsed()));
    window_allows(press, &front, elapsed, within)
        && focused_field().is_some_and(|field| should_escape(press, &front, &field.key, elapsed, within))
}

/// Ends the menu mode the shortcut's Alt started, for a caller that already holds the transaction gate (`_tx` proves it; the gate is not entered again). The state is checked again after the held keys are lifted and right before the Escape goes out, so a window or popup that appeared meanwhile gets nothing. A stopped read (`stop`: Escape, a second press, a reset) sends nothing. Input: the press token, the held gate, the moment the limit runs from (the release of the shortcut's keys for a read, `press.pressed` for a delivery), the limit (None for a delivery) and the stop question. Call from a worker thread: it waits for another process.
/// shortcut: polls the focused element every 10 ms for at most `LEAVE_WAIT` (500 ms), only after an Escape was sent; upgrade to a UI Automation focus-changed handler if that wait ever shows in a bench.
pub fn leave_held(press: &Target, _tx: &Tx, (from, within): (Option<Instant>, Option<Duration>), stop: &dyn Fn() -> bool) {
    if stop() || !escapable(press, from, within) {
        return;
    }
    let lift = match Lift::new() {
        Ok(lift) => lift,
        Err(why) => return crate::log::note(&format!("menu: the held keys could not be lifted: {why}")),
    };
    if stop() || !escapable(press, from, within) {
        return crate::log::note("menu: the state changed before the Escape, nothing was sent");
    }
    crate::log::note("menu: the shortcut's Alt activated the menu bar, leaving it");
    if let Err(why) = send(&taps(VK_ESCAPE, 1)) {
        return crate::log::note(&format!("menu: Escape was not sent: {why}"));
    }
    drop(lift);
    let start = Instant::now();
    while start.elapsed() < LEAVE_WAIT && focused_field().is_some_and(|field| is_bar_item(&field.key)) {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// `leave_held` for a read outside the transaction gate (limited to `RECENT` after the release): the gate is entered only when recovery looks needed, and a busy gate or a stop of the read (which also ends the wait for the gate) skips it. Input: the press token, when the shortcut's keys were released (None: not yet, nothing to leave) and the read's stop question (atomics and the press board only).
pub fn leave_for(press: &Target, released: Option<Instant>, stop: &dyn Fn() -> bool) {
    if stop() || !escapable(press, released, Some(RECENT)) {
        return;
    }
    if let Ok(tx) = clipboard_tx::enter_unless(stop) {
        leave_held(press, &tx, (released, Some(RECENT)), stop);
    }
}

#[cfg(test)]
mod tests {
    use super::{is_bar_item, should_escape, RECENT};
    use crate::platform::Target;
    use std::time::Duration;

    const BAR: &str = "50011:File/50010:MenuBar/50033:/50032:";

    /// The token of a press in window 7 with no menu open.
    fn press() -> Target {
        Target { window: 7, pid: 1, thread: 2, pressed: None, ..Target::default() }
    }

    /// Only a top-level item of a menu bar is the menu mode: the document, an item with no bar, a bar itself and an item of an expanded submenu (a menu between) are not.
    #[test]
    fn only_a_top_level_bar_item_is_the_menu_mode() {
        assert!(is_bar_item(BAR));
        assert!(!is_bar_item("50030:/50033:/50032:"));
        assert!(!is_bar_item("50011:Copy/50033:/50032:"));
        assert!(!is_bar_item("50010:MenuBar/50033:"));
        assert!(!is_bar_item("50011:Save/50009:File/50010:MenuBar/50032:"));
        assert!(!is_bar_item(""));
    }

    /// The shortcut's Alt left a menu bar active soon after the press in the same window: Escape is right; the same state with the document focused needs nothing.
    #[test]
    fn a_menu_soon_after_the_press_in_the_same_window_is_left() {
        let ms = Some(Duration::from_millis(300));
        assert!(should_escape(&press(), &press(), BAR, ms, Some(RECENT)));
        assert!(should_escape(&press(), &press(), BAR, Some(RECENT), Some(RECENT)));
        assert!(!should_escape(&press(), &press(), "50030:", ms, Some(RECENT)));
    }

    /// Alt let go of 3 s after the press, menu met 200 ms after that release: the limit runs from the release, so the menu is left.
    #[test]
    fn a_slow_release_still_gets_the_menu_closed() {
        let since_release = Some(Duration::from_millis(200));
        assert!(should_escape(&press(), &press(), BAR, since_release, Some(RECENT)));
        assert_eq!(RECENT, Duration::from_secs(1));
    }

    /// A menu met more than 1 s after the release is the user's: nothing is sent.
    #[test]
    fn a_menu_later_than_a_second_after_the_release_is_left_alone() {
        assert!(!should_escape(&press(), &press(), BAR, Some(Duration::from_millis(1001)), Some(RECENT)));
    }

    /// A menu the user already had open at the press, one met after the limit of a read, or a token with no press is not the shortcut's: nothing is sent.
    #[test]
    fn a_deliberate_or_late_menu_is_left_alone() {
        let ms = Some(Duration::from_millis(300));
        assert!(!should_escape(&Target { menu_open: true, ..press() }, &press(), BAR, ms, Some(RECENT)));
        assert!(!should_escape(&Target { menu_open: true, ..press() }, &press(), BAR, ms, None));
        assert!(!should_escape(&press(), &press(), BAR, Some(RECENT + Duration::from_millis(1)), Some(RECENT)));
        assert!(!should_escape(&press(), &press(), BAR, None, Some(RECENT)));
        assert!(!should_escape(&press(), &press(), BAR, None, None));
    }

    /// A delivery has no time limit: a slow pick on the strip still recovers the menu the shortcut's Alt started.
    #[test]
    fn a_delivery_has_no_time_limit() {
        let slow = Some(Duration::from_secs(60));
        assert!(should_escape(&press(), &press(), BAR, slow, None));
        assert!(!should_escape(&press(), &press(), BAR, slow, Some(RECENT)));
    }

    /// Another window, process or thread in front, or a token for no window, gets no Escape.
    #[test]
    fn another_window_gets_no_escape() {
        let ms = Some(Duration::from_millis(300));
        assert!(!should_escape(&press(), &Target { window: 8, ..press() }, BAR, ms, None));
        assert!(!should_escape(&press(), &Target { pid: 9, ..press() }, BAR, ms, None));
        assert!(!should_escape(&press(), &Target { thread: 9, ..press() }, BAR, ms, None));
        assert!(!should_escape(&Target::default(), &press(), BAR, ms, None));
    }
}
