//! File: clip_watch.rs
//! Purpose: Reports text the user copies, for a note in AutoPaste mode (Windows): a hidden message-only window on its own thread that Windows tells when the clipboard changes (no polling), which exists only while a note is collecting.
//! Contents: watch — start the window and thread (or swap the handler); stop — end them; start_window / run — the window and its message loop; window_proc / look / retry_after — hear an update and look again on a window timer while the clipboard is busy (5 s at most); copied — receive the clipboard change and read its markers, sequence number and text in one open; Provenance / provenance — who wrote it (Cue's own marker, a foreign exclusion marker, or the user); fresh — one delivery per sequence number. Copies Cue made itself, the target's copies inside a Cue selection read (`clipboard_tx::inside_read`; accepted limit: a hand copy inside that window, normally under 100 ms, is skipped too) and copies other programs marked sensitive are not reported; copies that arrive faster than they are handled are folded into the newest, a limit of watching by events.

use crate::lock::lock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, IsClipboardFormatAvailable, RegisterClipboardFormatW, RemoveClipboardFormatListener,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::clipboard::{cue_marker, sequence, text_in_open, with_clipboard_within, ANY_TEXT_BYTES};
use super::watcher::{Lifecycle, Ready};

/// What is called with each copied text.
type Handler = Arc<dyn Fn(String) + Send + Sync>;

/// The current handler; None while nothing collects.
static HANDLER: Mutex<Option<Handler>> = Mutex::new(None);
/// The thread and window lifecycle.
static WATCHER: Lifecycle = Lifecycle::new();
/// The newest clipboard sequence number handled, so one copy is delivered once.
static LAST: AtomicU32 = AtomicU32::new(0);
/// How many times in a row the clipboard was found busy for the update being handled.
static BUSY: AtomicU32 = AtomicU32::new(0);
/// The id of the window timer that asks for another look at a busy clipboard.
const RETRY_TIMER: usize = 1;
/// The wait between looks at a busy clipboard.
const RETRY_STEP: Duration = Duration::from_millis(250);
/// How many looks are repeated for one update: 5 s in all, then the copy is given up.
const RETRIES: u32 = 20;

/// Starts watching (or swaps the handler of a watch already running); `handler` gets each text the user copies. Err with a line for the user when the window cannot be made.
pub fn watch(handler: Box<dyn Fn(String) + Send + Sync>) -> Result<(), String> {
    *lock(&HANDLER) = Some(handler.into());
    WATCHER.start("clip-watch", 128 * 1024, "clipboard", run).inspect_err(|_| *lock(&HANDLER) = None)
}

/// Ends the watch and drops the handler.
pub fn stop() {
    *lock(&HANDLER) = None;
    WATCHER.stop();
}

/// Makes the message-only window and registers it for clipboard changes. Safety: a window class and a message-only window owned by this thread, destroyed by `run`.
fn start_window() -> Result<HWND, String> {
    unsafe {
        let module = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let class = w!("CueClipboardWatcher");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: module.into(), lpszClassName: class, ..Default::default() });
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!(""),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(module.into()),
            None,
        )
        .map_err(|e| e.to_string())?;
        if let Err(e) = AddClipboardFormatListener(window) {
            let _ = DestroyWindow(window);
            return Err(e.to_string());
        }
        Ok(window)
    }
}

/// The watcher thread: makes the window, pumps its messages until stopped, then removes the listener and the window. Safety: only the window made here is used, on this thread.
fn run(ready: Ready) {
    let window = match start_window() {
        Ok(window) => window,
        Err(e) => return ready.failed(format!("Could not watch the clipboard: {e}")),
    };
    LAST.store(sequence(), Ordering::Release);
    unsafe {
        if ready.running() {
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = DispatchMessageW(&msg);
            }
        }
        let _ = RemoveClipboardFormatListener(window);
        let _ = DestroyWindow(window);
    }
    ready.ended();
}

/// Window procedure: a clipboard update is handled under `guard::contain`, because a panic must not unwind through Windows.
unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CLIPBOARDUPDATE => {
            BUSY.store(0, Ordering::Release);
            look(hwnd);
        }
        WM_TIMER if wp.0 == RETRY_TIMER => look(hwnd),
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

/// How long to wait before looking again after the clipboard was busy `busy` times in a row; None once the retries are used up.
fn retry_after(busy: u32) -> Option<Duration> {
    (busy < RETRIES).then_some(RETRY_STEP)
}

/// Looks at the clipboard for the update being handled. A clipboard another program keeps open is looked at again on a window timer (no polling while nothing is wrong) until it opens, a newer update replaces this one, or the retries are used up, so a copy is not lost for good because the clipboard was busy once. Safety: the timer belongs to `hwnd`, which is this thread's window.
unsafe fn look(hwnd: HWND) {
    let _ = KillTimer(Some(hwnd), RETRY_TIMER);
    if crate::guard::contain(copied) != Some(true) {
        return;
    }
    if let Some(wait) = retry_after(BUSY.fetch_add(1, Ordering::AcqRel)) {
        SetTimer(Some(hwnd), RETRY_TIMER, wait.as_millis() as u32, None);
    }
}

/// Who wrote what is on the clipboard.
#[derive(Debug, PartialEq, Eq)]
enum Provenance {
    /// Cue itself (its own marker): never collected.
    Cue,
    /// Another program asked monitors to leave the entry alone (a password manager): not collected either.
    Sensitive,
    /// An ordinary copy by the user.
    User,
}

/// The origin from the two markers read in the same open as the text.
fn provenance(cue_marker: bool, exclusion_marker: bool) -> Provenance {
    match (cue_marker, exclusion_marker) {
        (true, _) => Provenance::Cue,
        (false, true) => Provenance::Sensitive,
        (false, false) => Provenance::User,
    }
}

/// Records `now` as the newest sequence number handled; true when it is new. Several updates queued while the handler ran all find the same newest clipboard, and only the first of them counts.
fn fresh(last: &AtomicU32, now: u32) -> bool {
    last.swap(now, Ordering::AcqRel) != now
}

/// The clipboard changed: pass its text on when it is a user copy not handled before and not made inside a Cue selection read. The markers, the text and then the sequence number are read in one open: text that carries Cue's own marker (a paste still waiting for its reader) or a foreign exclusion marker is never read, so the watcher cannot render a pending paste or take Cue's text for a note; and the sequence number comes after the read, so a delayed renderer that changes it during the read leaves the deduplication on the final value. Whether that sequence came from inside a Cue selection read is asked in the same open, so the answer is the one at capture: no later read can begin past it while the clipboard is held. The return value is true when the clipboard stayed busy, so the caller looks again. Updates that arrive faster than they are handled are folded into the newest clipboard: the values copied in between are gone (the clipboard keeps only the last), a limit of event-based watching. Safety: asks about registered formats and reads the open clipboard; no handle is kept.
fn copied() -> bool {
    let marker = unsafe { RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")) };
    let seen = with_clipboard_within(None, Duration::from_millis(200), || {
        let (cue, exclusion) = unsafe { (IsClipboardFormatAvailable(cue_marker()).is_ok(), IsClipboardFormatAvailable(marker).is_ok()) };
        let origin = provenance(cue, exclusion);
        let text = if origin == Provenance::User { text_in_open(ANY_TEXT_BYTES) } else { None };
        let now = sequence();
        Ok((now, origin, text, super::clipboard_tx::inside_read(now)))
    });
    let Ok((now, origin, text, inside_read)) = seen else { return true };
    let handler = lock(&HANDLER).clone();
    if let (true, Provenance::User, false, Some(handler), Some(text)) = (fresh(&LAST, now), origin, inside_read, handler, text) {
        handler(text);
    }
    false
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicU32;

    use super::{fresh, provenance, retry_after, Provenance, RETRIES};

    /// Cue's own marker wins; a foreign exclusion marker is kept out too; only an unmarked copy is the user's.
    #[test]
    fn only_an_unmarked_copy_is_the_users() {
        assert_eq!(provenance(true, true), Provenance::Cue);
        assert_eq!(provenance(true, false), Provenance::Cue);
        assert_eq!(provenance(false, true), Provenance::Sensitive);
        assert_eq!(provenance(false, false), Provenance::User);
    }

    /// A sequence number handled once is not handled again when more updates for it are queued.
    #[test]
    fn a_sequence_number_counts_once() {
        let last = AtomicU32::new(10);
        assert!(fresh(&last, 11));
        assert!(!fresh(&last, 11));
        assert!(fresh(&last, 12));
    }

    /// A busy clipboard is looked at again a bounded number of times, then the copy is given up.
    #[test]
    fn a_busy_clipboard_is_retried_a_bounded_number_of_times() {
        assert!(retry_after(0).is_some());
        assert!(retry_after(RETRIES - 1).is_some());
        assert!(retry_after(RETRIES).is_none());
    }
}
