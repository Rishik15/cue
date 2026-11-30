//! File: context.rs
//! Purpose: Ask the focused text field about itself through Windows UI Automation: its identity, where its selection is on the screen, the few characters before the cursor (so a dictation can be fitted to them), and whether it is a password field.
//! Every question uses one `Session` (COM, one automation object with a short timeout, the focused element), so a flow pays for UI Automation once and a hung target cannot hold it for seconds. Only the text pattern of the focused element is asked for; the element tree is never walked.
//! Contents: focused_field / field_of — the focused element's runtime id and rebuild-proof key (own segment plus its ancestors'); Session — COM plus the automation object (released in that order), opened once per question only when its short timeouts are set (`open`, or `within` a budget); selected_lines / rects_of — one screen rectangle per visible line of the selection (no text read); focused_is_password; text_before_cursor — up to `LOOKBACK` characters before the caret or the start of the selection.
//! All of them return None / false when the app does not expose its text (many do not), the field is a password field, or anything fails. Call from a worker thread: they talk to another process.

use windows::core::Interface;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER, SAFEARRAY};
use windows::Win32::System::Ole::{SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound, SafeArrayUnaccessData};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationElement, IUIAutomationTextPattern, IUIAutomationTextRange,
    TextPatternRangeEndpoint_End, TextPatternRangeEndpoint_Start, TextUnit_Character, UIA_TextPatternId,
};

use super::com::Com;
use crate::platform::Rect;

/// How many characters before the caret `text_before_cursor` reads.
const LOOKBACK: i32 = 3;
/// How long one question to another process may take, in ms.
const TIMEOUT_MS: u32 = 200;
/// The shortest timeout Windows accepts, in ms: measured on Windows, `IUIAutomation2::SetConnectionTimeout` and `SetTransactionTimeout` return E_INVALIDARG (0x80070057) for 1, 40, 45 and 49 and accept 50 to 2000.
pub const MIN_TIMEOUT_MS: u32 = 50;

/// Field order matters: the automation object is released before COM is uninitialised. Keep a session bound for as long as anything made from it lives.
pub struct Session {
    automation: IUIAutomation,
    _com: Com,
}

impl Session {
    /// Opens a session on this thread; None when UI Automation is not available. Safety: creates an automation object on this thread.
    pub fn open() -> Option<Session> {
        Session::within(TIMEOUT_MS)
    }

    /// Opens a session whose questions to another process each give up after `ms` (`timeout_for`). Input: the budget in ms. Return: the session; None when UI Automation is not available. Safety: creates an automation object on this thread.
    pub fn within(ms: u32) -> Option<Session> {
        unsafe { Session::new(timeout_for(ms)) }
    }

    /// Opens a session only when both timeouts are set: the automation object comes from `CUIAutomation8` (the class that carries `IUIAutomation2`; `CUIAutomation` only when 8 is not registered), and without a timeout a question to a hung app could block for seconds, so then UI Automation is not asked at all. Input: the timeout in ms. Return: the session. Safety: COM is initialised on this thread by the `Com` guard kept in the session.
    unsafe fn new(timeout_ms: u32) -> Option<Session> {
        let com = Com::init();
        let automation: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
            .or_else(|_| CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER))
            .ok()?;
        let timed = automation.cast::<IUIAutomation2>().ok()?;
        timed.SetConnectionTimeout(timeout_ms).ok()?;
        timed.SetTransactionTimeout(timeout_ms).ok()?;
        Some(Session { automation, _com: com })
    }

    /// The focused element, if any. Safety: the element lives no longer than the session.
    unsafe fn focused(&self) -> Option<IUIAutomationElement> {
        self.automation.GetFocusedElement().ok()
    }

    /// The first selected range of the focused element, when it has a text pattern and is not a password field. Safety: as `focused`.
    unsafe fn first_selection(&self) -> Option<IUIAutomationTextRange> {
        selection_range(&self.focused()?)
    }
}

/// The timeout a session is opened with for a budget: at least `MIN_TIMEOUT_MS` (Windows refuses less), at most `TIMEOUT_MS`. Input: the budget in ms. Return: the timeout in ms.
fn timeout_for(ms: u32) -> u32 {
    ms.clamp(MIN_TIMEOUT_MS, TIMEOUT_MS)
}

/// The first selected range of `element`, when it has a text pattern, a selection and is not a password field. Safety: UI Automation calls on an element the caller owns.
unsafe fn selection_range(element: &IUIAutomationElement) -> Option<IUIAutomationTextRange> {
    if element.CurrentIsPassword().ok()?.as_bool() {
        return None;
    }
    let pattern: IUIAutomationTextPattern = element.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
    let selection = pattern.GetSelection().ok()?;
    if selection.Length().ok()? == 0 {
        return None;
    }
    selection.GetElement(0).ok()
}

/// Up to `LOOKBACK` characters before the caret or the start of the selection (typing replaces a selection); `Some("")` is the start of the field. Safety: UI Automation calls on objects made here.
pub fn text_before_cursor() -> Option<String> {
    unsafe {
        let session = Session::new(TIMEOUT_MS)?;
        let range = session.first_selection()?.Clone().ok()?;
        range.MoveEndpointByRange(TextPatternRangeEndpoint_End, &range, TextPatternRangeEndpoint_Start).ok()?;
        range.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -LOOKBACK).ok()?;
        Some(range.GetText(LOOKBACK).ok()?.to_string())
    }
}

/// One screen rectangle per visible line of the focused field's first selected range (`GetBoundingRectangles`, which leaves out lines scrolled off and gives nothing for a collapsed range), in the order the app gave them; empty for a password field, no text pattern, no selection or any failure. No text is read. Input: the budget in ms for each question. Return: the rectangles, unchecked (see `geometry::usable`). Safety: UI Automation calls on objects made here; the array is destroyed after it is read.
pub fn selected_lines(ms: u32) -> Vec<Rect> {
    unsafe {
        let Some(session) = Session::within(ms) else { return Vec::new() };
        let Some(array) = session.first_selection().and_then(|range| range.GetBoundingRectangles().ok()) else { return Vec::new() };
        let lines = lines_in(array);
        let _ = SafeArrayDestroy(array);
        lines
    }
}

/// The rectangles of a UI Automation bounding-rectangle array (doubles: left, top, width, height per line). Safety: `array` is a valid SAFEARRAY of doubles, locked here and unlocked before returning.
unsafe fn lines_in(array: *const SAFEARRAY) -> Vec<Rect> {
    let (Ok(high), Ok(low)) = (SafeArrayGetUBound(array, 1), SafeArrayGetLBound(array, 1)) else { return Vec::new() };
    let count = high - low + 1;
    let mut data = std::ptr::null_mut();
    if count < 4 || SafeArrayAccessData(array, &mut data).is_err() {
        return Vec::new();
    }
    let lines = rects_of(std::slice::from_raw_parts(data as *const f64, count as usize));
    let _ = SafeArrayUnaccessData(array);
    lines
}

/// The rectangles of a flat list of left, top, width, height groups, rounded to whole pixels; a group that is not finite or has no size, and a trailing partial group, are left out. Input: the values. Return: the rectangles.
fn rects_of(values: &[f64]) -> Vec<Rect> {
    let whole = |v: f64| v.round().clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32;
    values
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|[left, top, w, h]| left.is_finite() && top.is_finite() && w.is_finite() && h.is_finite() && *w >= 1.0 && *h >= 1.0)
        .map(|&[left, top, w, h]| Rect { left: whole(left), top: whole(top), right: whole(left + w), bottom: whole(top + h) })
        .collect()
}

/// Whether the focused field is a password field. False when the app does not say, so only a field that declares itself a password is skipped. Safety: UI Automation calls on objects made here.
pub fn focused_is_password() -> bool {
    unsafe {
        let session = Session::new(TIMEOUT_MS);
        let element = session.as_ref().and_then(|s| s.focused());
        element.and_then(|e| e.CurrentIsPassword().ok()).is_some_and(|p| p.as_bool())
    }
}

/// The focused element as far as the identity of a field goes.
pub struct Field {
    /// UI Automation's runtime id, which tells two fields of one window apart.
    pub runtime_id: Vec<i32>,
    /// Control type and automation id of the element and its ancestors, which survive an app rebuilding the element and tell same-id controls under different parents apart; empty when the element has no automation id.
    pub key: String,
}

/// The focused element's identity on a session of its own; None when the app exposes none or anything fails. Safety: the SAFEARRAY is read while locked and destroyed before returning.
pub fn focused_field() -> Option<Field> {
    let session = Session::open()?;
    unsafe { field_of(&session, &session.focused()?) }
}

/// How many ancestors of a field go into its key.
const PARENT_DEPTH: usize = 8;

/// The control type and automation id of `element` as one key segment; the id part is empty when the element has none, so an unnamed ancestor still tells its type. Safety: UI Automation calls on an element the caller owns.
unsafe fn segment(element: &IUIAutomationElement) -> String {
    let automation = element.CurrentAutomationId().map(|a| a.to_string()).unwrap_or_default();
    format!("{}:{automation}", element.CurrentControlType().map_or(0, |c| c.0))
}

/// The key of a field: its own segment and those of its ancestors up to `PARENT_DEPTH`, so two same-type same-id controls under different parents differ. Empty when the field itself has no automation id. Safety: UI Automation calls on objects the caller owns.
unsafe fn field_key(session: &Session, element: &IUIAutomationElement) -> String {
    let own = segment(element);
    if own.ends_with(':') {
        return String::new();
    }
    let Ok(walker) = session.automation.ControlViewWalker() else { return String::new() };
    let mut chain = vec![own];
    let mut current = element.clone();
    for _ in 0..PARENT_DEPTH {
        let Ok(parent) = walker.GetParentElement(&current) else { break };
        chain.push(segment(&parent));
        current = parent;
    }
    chain.join("/")
}

/// The identity of `element`. Safety: the SAFEARRAY is read while locked and destroyed before returning.
unsafe fn field_of(session: &Session, element: &IUIAutomationElement) -> Option<Field> {
    let array = element.GetRuntimeId().ok()?;
    if array.is_null() {
        return None;
    }
    let (low, high) = (SafeArrayGetLBound(array, 1).ok()?, SafeArrayGetUBound(array, 1).ok()?);
    let mut data = std::ptr::null_mut();
    let id = SafeArrayAccessData(array, &mut data).ok().map(|()| {
        let ids = std::slice::from_raw_parts(data as *const i32, (high - low + 1).max(0) as usize).to_vec();
        let _ = SafeArrayUnaccessData(array);
        ids
    });
    let _ = SafeArrayDestroy(array);
    let runtime_id = id.filter(|ids| !ids.is_empty())?;
    Some(Field { runtime_id, key: field_key(session, element) })
}

#[cfg(test)]
mod tests {
    use super::{rects_of, timeout_for, Session, MIN_TIMEOUT_MS, TIMEOUT_MS};
    use crate::platform::Rect;
    use windows::core::Interface;
    use windows::Win32::UI::Accessibility::IUIAutomation2;

    /// A budget is clamped to what Windows accepts and the most a question may take.
    #[test]
    fn a_budget_is_clamped_to_the_accepted_timeouts() {
        assert_eq!([0, 1, 49, 50, 120, 200, 201, u32::MAX].map(timeout_for), [50, 50, 50, 50, 120, 200, 200, 200]);
        assert_eq!((MIN_TIMEOUT_MS, TIMEOUT_MS), (50, 200));
    }

    /// A session opens on Windows and holds the timeouts it was asked for, clamped to what Windows accepts and the most a question may take, so no question it asks can block longer.
    #[test]
    fn a_session_holds_its_timeouts() {
        for (asked, held) in [(40, 50), (0, 50), (10_000, 200)] {
            let session = Session::within(asked).expect("UI Automation with timeouts");
            let timed = session.automation.cast::<IUIAutomation2>().expect("IUIAutomation2");
            unsafe {
                assert_eq!(timed.ConnectionTimeout().expect("connection timeout"), held);
                assert_eq!(timed.TransactionTimeout().expect("transaction timeout"), held);
            }
        }
    }

    /// Each left, top, width, height group is one rectangle; an empty, a non-finite and a trailing partial group are left out.
    #[test]
    fn bounding_rectangles_are_one_rectangle_per_line() {
        let values = [100.0, 200.0, 300.5, 20.0, 40.0, 220.0, 480.0, 20.0, 0.0, 0.0, 0.0, 0.0, f64::NAN, 1.0, 5.0, 5.0, 1.0, 2.0];
        let r = |left, top, right, bottom| Rect { left, top, right, bottom };
        assert_eq!(rects_of(&values), [r(100, 200, 401, 220), r(40, 220, 520, 240)]);
        assert!(rects_of(&[]).is_empty());
    }
}
