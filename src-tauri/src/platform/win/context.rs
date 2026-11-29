//! File: context.rs
//! Purpose: Ask the focused text field about itself through Windows UI Automation: its identity, the few characters before the cursor (so a dictation can be fitted to them), and whether it is a password field.
//! Every question uses one `Session` (COM, one automation object with a short timeout, the focused element), so a flow pays for UI Automation once and a hung target cannot hold it for seconds. Only the text pattern of the focused element is asked for; the element tree is never walked.
//! Contents: focused_field / field_of — the focused element's runtime id and rebuild-proof key (own segment plus its ancestors'); Session — COM plus the automation object (released in that order), opened once per question; focused_is_password; text_before_cursor — up to `LOOKBACK` characters before the caret or the start of the selection.
//! All of them return None / false when the app does not expose its text (many do not), the field is a password field, or anything fails. Call from a worker thread: they talk to another process.

use windows::core::Interface;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Ole::{SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound, SafeArrayUnaccessData};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomation2, IUIAutomationElement, IUIAutomationTextPattern, IUIAutomationTextRange,
    TextPatternRangeEndpoint_End, TextPatternRangeEndpoint_Start, TextUnit_Character, UIA_TextPatternId,
};

use super::com::Com;

/// How many characters before the caret `text_before_cursor` reads.
const LOOKBACK: i32 = 3;
/// How long one question to another process may take, in ms.
const TIMEOUT_MS: u32 = 200;

/// Field order matters: the automation object is released before COM is uninitialised. Keep a session bound for as long as anything made from it lives.
pub struct Session {
    automation: IUIAutomation,
    _com: Com,
}

impl Session {
    /// Opens a session on this thread; None when UI Automation is not available. Safety: creates an automation object on this thread.
    pub fn open() -> Option<Session> {
        unsafe { Session::new() }
    }

    /// Safety: COM is initialised on this thread by the `Com` guard kept in the session.
    unsafe fn new() -> Option<Session> {
        let com = Com::init();
        let automation: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        if let Ok(more) = automation.cast::<IUIAutomation2>() {
            let _ = more.SetConnectionTimeout(TIMEOUT_MS);
            let _ = more.SetTransactionTimeout(TIMEOUT_MS);
        }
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
        let session = Session::new()?;
        let range = session.first_selection()?.Clone().ok()?;
        range.MoveEndpointByRange(TextPatternRangeEndpoint_End, &range, TextPatternRangeEndpoint_Start).ok()?;
        range.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -LOOKBACK).ok()?;
        Some(range.GetText(LOOKBACK).ok()?.to_string())
    }
}

/// Whether the focused field is a password field. False when the app does not say, so only a field that declares itself a password is skipped. Safety: UI Automation calls on objects made here.
pub fn focused_is_password() -> bool {
    unsafe {
        let session = Session::new();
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
