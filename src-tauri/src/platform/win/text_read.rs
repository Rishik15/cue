//! File: win/text_read.rs
//! Purpose: The Windows desk of the one selection read (`platform::text_read`), run at the press: the elevation and password checks, the clipboard gate, Notepad's menu, the borrow and change listener, the copy keys (Ctrl+Shift+C in a terminal) with the shortcut's held modifiers lifted around them (`Lift`, so the target sees a plain copy chord while the user's keys are still down) or, to Notepad's edit control, always a copy message (no key, so no Alt release opens its menu), the update wait on the clipboard owner window, the origin proofs (on a look taken once the clipboard stayed quiet for `SETTLE` after the update, so a program that writes its copy twice is judged and restored on its last write) and the conditional restore. Writes the read's `text: read` line and the harness lines `selection: copied in`, `selection: no clipboard update`, `not provably` and `selection: the focus`.
//! Contents: read — the read (after a press or a click), returning its result and its `Grace`; Grace — the wait for a late copy, run when dropped; wake — a cancel wakes the gate waiters (a grace runs on: restore wins over cancel); WinDesk — the desk; end_grace — a new read ends a grace still running and waits for it (`BARRIER`); wait_on — the update wait, queued updates first; settle — the wait for the clipboard to stay quiet after an update; keys_unless_stopped — the copy keys inside the lift, unless the read stopped; copy_keys — the copy chord for a window; copy_way / copy_message / in_menu — keys or a copy message, the message itself, and whether Notepad's menu has the focus; baseline / copy_over_read — the clipboard the last read's restore left, and copy a result only over it.

use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, VK_C, VK_CONTROL};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_COPY, WM_NULL};

use super::borrow::{Borrow, Ours, Restored};
use super::clipboard::{look_within, sequence, HTML_BYTES, TEXT_BYTES};
use super::clipboard_tx::origin::{accepted, descends_from, Signs};
use super::clipboard_tx::owner::Listening;
use super::clipboard_tx::{self, Owner, Tx};
use super::focus::{described, foreground, press_target};
use super::input::Lift;
use super::insert::{ctrl_shift_chord, key_chord, send};
use crate::input::{Press, Stop};
use crate::platform::read_end::{copy_by, focus_holds, CopyBy, Miss};
use crate::platform::text_read::{self as core, Barrier, Clip, Desk, Ended, Waited, READ_DEADLINE};
use crate::platform::{Read, Refusal, Target};

/// Counts reads and is held from a "nothing" read's return until its grace is over and its desk gone, so a new read never overlaps either.
static BARRIER: Barrier = Barrier::new();
/// The clipboard owner window of the grace that is running, 0 for none, so a new read can wake its wait.
static GRACE_WINDOW: AtomicIsize = AtomicIsize::new(0);
/// The clipboard sequence the last read's restore left when it put the user's clipboard back (`Ended::left`: Cue's own value), `NO_READ` before any: a result may be copied over it (`copy_over_read`, `paste_over`'s rescue), never over a newer or foreign copy. A read that restored nothing (no copy, an unproved one, a newer copy kept) leaves it as it was.
static LEFT: AtomicU64 = AtomicU64::new(NO_READ);
/// `LEFT` before any read restored the clipboard (no clipboard sequence is this large).
const NO_READ: u64 = u64::MAX;
/// How many more updates `settle` waits through at most before the look, while the clipboard keeps moving.
const LOOKS: u32 = 3;
/// How long the clipboard must stay quiet after an update before the copy is looked at (`settle`). Firefox and Zen write one copy in two updates from the same copy command, back to back on their UI thread; 30 ms covers about two frames of a busy UI thread between them, while costing a quiet read one 30 ms window on top of the logged 40-60 ms copies; a clipboard that keeps moving costs up to `LOOKS` windows (90 ms), and no window runs past the read's deadline (`settle`).
const SETTLE: Duration = Duration::from_millis(30);

/// Reads the selection of `target` at once, without waiting for the shortcut's release (`platform::text_read::read` gives the order and the rules). Logs its `text: read` line, at once or, after no update by the deadline ("nothing" or a cancel) or an update the busy clipboard kept unread, when the grace ends. Input: the window-level target taken at the press (with `menu_open` set), the press (`Press::now` for a click) and the cancel (atomics only). Return: the result and its `Grace`, which the caller drops once it has shown the result: dropping it waits up to 1 s more for a late copy and puts the user's clipboard back over it. After no update by the deadline the barrier is already held when this returns, so a flow the caller admits next waits in its own read until the grace is over; never start another read on this thread before dropping the grace.
pub fn read<'a>(target: &'a Target, press: Press, cancel: &'a dyn Fn() -> Option<Stop>) -> (Read, Grace<'a>) {
    let id = end_grace();
    let mut desk = WinDesk {
        target,
        press,
        cancel,
        id,
        listening: None,
        borrow: None,
        owner: None,
        tx: None,
        before: 0,
        looked: 0,
        heard: 0,
        by: CopyBy::Keys,
        sent: false,
        until: press.at,
    };
    let mut ended = core::read(&mut desk, target, &BARRIER);
    if let Some(left) = ended.left {
        LEFT.store(u64::from(left), Ordering::SeqCst);
    }
    let read = std::mem::replace(&mut ended.read, Read::Nothing);
    let total = ended.at.saturating_duration_since(press.at);
    if !ended.waits_for_late() {
        crate::text_log::note_read(ended.trace, total, &target.exe, &target.class);
        return (read, Grace { target, pending: None, total });
    }
    (read, Grace { target, pending: Some((desk, ended)), total })
}

/// The rest of a read that found nothing: its desk (the borrowed clipboard and the listener), its trace and the held barrier. Dropping it runs the grace on this thread, drops the desk, lets the barrier go and logs the read's line.
pub struct Grace<'a> {
    target: &'a Target,
    pending: Option<(WinDesk<'a>, Ended<'static>)>,
    total: Duration,
}

impl Drop for Grace<'_> {
    /// Waits for a late copy (`platform::text_read::grace`), woken by a new read, then logs the read's line with the late time.
    fn drop(&mut self) {
        let Some((desk, ended)) = self.pending.take() else { return };
        GRACE_WINDOW.store(desk.owner.as_ref().map_or(0, |o| o.hwnd().0 as isize), Ordering::SeqCst);
        let trace = core::grace(desk, ended);
        GRACE_WINDOW.store(0, Ordering::SeqCst);
        crate::text_log::note_read(trace, self.total, &self.target.exe, &self.target.class);
    }
}

/// A cancel happened: the clipboard gate's waiters ask their stop again. A running grace is not ended: a late copy is still put back (restore wins over cancel). Safe on any thread, the hook's included (one short lock).
pub fn wake() {
    clipboard_tx::wake_waits();
}

/// Wakes the grace's update wait, if one runs. Safety: posting a no-op message to a window handle; a stale handle only fails.
fn post_to_grace() {
    let window = GRACE_WINDOW.load(Ordering::SeqCst);
    if window != 0 {
        let _ = unsafe { PostMessageW(Some(HWND(window as _)), WM_NULL, WPARAM(0), LPARAM(0)) };
    }
}

/// A new read starts: a grace still running ends (after putting back a late copy that came, and dropping its desk) before this read goes on. Return: this read's number.
fn end_grace() -> u64 {
    BARRIER.begin(post_to_grace)
}

/// The Windows desk of one read. Fields drop in order: the listener before its owner window.
struct WinDesk<'a> {
    target: &'a Target,
    press: Press,
    cancel: &'a dyn Fn() -> Option<Stop>,
    id: u64,
    listening: Option<Listening>,
    borrow: Option<Borrow>,
    owner: Option<Owner>,
    tx: Option<Tx>,
    /// The clipboard sequence at the borrow.
    before: u32,
    /// The sequence the last copy read was at, which the restore is conditional on.
    looked: u32,
    /// How many clipboard updates the waits have returned so far: a wait returns only on one after them.
    heard: u32,
    /// How the copy is asked for, decided again right before it goes out (`unchanged`).
    by: CopyBy,
    sent: bool,
    /// The deadline of the last update wait, which bounds `settle`.
    until: Instant,
}

impl Drop for WinDesk<'_> {
    /// Ends this read's Notes span at the last sequence it saw (the update, its copy, its restore), so a user copy after its restore is collected.
    fn drop(&mut self) {
        if self.sent {
            clipboard_tx::read_ended(self.id);
        }
    }
}

impl WinDesk<'_> {
    /// The owner window (made by `borrow`, which every step after it follows). Return: it, or Err when the borrow never made one.
    fn owner(&self) -> Result<&Owner, String> {
        self.owner.as_ref().ok_or_else(|| "The clipboard was not borrowed.".to_string())
    }
}

impl Desk for WinDesk<'_> {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn elevated(&mut self) -> bool {
        super::elevation::target_blocks_input()
    }

    fn password(&mut self) -> bool {
        super::context::focused_is_password()
    }

    fn admit(&mut self, stoppable: bool) -> Result<(), Option<Stop>> {
        let (press, cancel) = (self.press, self.cancel);
        match clipboard_tx::enter_unless(&|| stoppable && press.stopped(cancel).is_some()) {
            Ok(tx) => {
                self.tx = Some(tx);
                Ok(())
            }
            Err(_) => Err(if stoppable { press.stopped(cancel) } else { None }),
        }
    }

    fn leave_menu(&mut self) {
        let (press, cancel) = (self.press, self.cancel);
        if let Some(tx) = &self.tx {
            super::menu::leave_held(self.target, tx, (Some(press.at), Some(super::menu::RECENT)), &|| press.stopped(cancel).is_some());
        }
    }

    fn borrow(&mut self) -> Result<(), Refusal> {
        let owner = Owner::new().map_err(Refusal::Failed)?;
        self.listening = Some(owner.listen().map_err(Refusal::Failed)?);
        self.owner = Some(owner);
        let borrow = Borrow::begin().map_err(|refused| Refusal::Borrow(refused.reason()))?;
        self.before = borrow.sequence();
        self.borrow = Some(borrow);
        Ok(())
    }

    fn stopped(&mut self) -> Option<Stop> {
        self.press.stopped(self.cancel)
    }

    fn unchanged(&mut self) -> Result<(), Miss> {
        let owner = self.owner().map_err(|_| Miss::ChangedBeforeSend)?;
        owner.drain();
        if owner.updates() > 0 || sequence() != self.before {
            return Err(Miss::ChangedBeforeSend);
        }
        let now = press_target();
        self.by = copy_way(self.target);
        if self.target.same_as(&now) && focus_holds(self.by, self.target.focus, now.focus, || in_menu(self.target, now.focus)) {
            return Ok(());
        }
        crate::log::note(&format!(
            "selection: the focus left the window or its control before Ctrl+C, nothing was sent (press {:#x} ({}) control {:#x}, now {:#x} ({}) control {:#x})",
            self.target.window, self.target.class, self.target.focus, now.window, now.class, now.focus
        ));
        Err(Miss::FocusLeft)
    }

    fn send(&mut self) -> Result<(), Option<Stop>> {
        clipboard_tx::read_began(self.id, self.before);
        self.sent = true;
        match self.by {
            CopyBy::Keys => {
                let _lift = Lift::new().map_err(|_| None)?;
                keys_unless_stopped(self.press.stopped(self.cancel), || send(&copy_keys(self.target)))
            }
            CopyBy::Message => {
                copy_message(self.target.focus);
                Ok(())
            }
        }
    }

    fn wait(&mut self, until: Instant, grace: bool) -> Waited {
        self.until = until;
        let Ok(owner) = self.owner() else { return Waited::Timeout };
        let sent = Instant::now();
        let waited = wait_on(owner, until, self.heard, &|| grace && BARRIER.newer(self.id));
        let updated = matches!(waited, Waited::Update(_));
        if updated {
            self.heard = owner.updates();
            clipboard_tx::read_saw(self.id, sequence());
        }
        match (updated, grace) {
            (true, false) => crate::log::note(&format!("selection: copied in {} ms", sent.elapsed().as_millis())),
            (false, false) => crate::log::note(&format!(
                "selection: no clipboard update in {} ms, clipboard {} (was {})",
                READ_DEADLINE.as_millis(),
                sequence(),
                self.before
            )),
            _ => {}
        }
        waited
    }

    fn clip(&mut self, late: bool) -> Result<Clip, String> {
        let owner = self.owner()?;
        settle(owner, self.until);
        let Some(looked) = look_within(TEXT_BYTES, HTML_BYTES) else {
            return Err("The clipboard is busy, so Cue could not read the selection.".to_string());
        };
        owner.drain();
        let updates = owner.updates();
        let now = foreground();
        let target = self.target;
        let signs = Signs {
            before: self.before,
            after: looked.sequence,
            updates,
            still_there: core::in_place(target, &now, std::process::id(), late),
            owner_pid: looked.owner_pid,
            target_pid: target.pid,
            owner_in_tree: looked.owner_pid != 0 && looked.owner_pid != target.pid && descends_from(looked.owner_pid, target.pid),
        };
        let proved = accepted(&signs);
        if !proved {
            crate::log::note(&format!("selection: the clipboard changed but not provably by the target, nothing used ({signs:?})"));
        }
        self.looked = looked.sequence;
        self.heard = updates;
        clipboard_tx::read_saw(self.id, looked.sequence);
        Ok(Clip { proved, text: looked.text, html: looked.html, too_large: looked.too_large })
    }

    fn restore(&mut self) -> Option<u32> {
        let (Some(borrow), Ok(owner)) = (self.borrow.take(), self.owner()) else { return None };
        match borrow.finish(Ours::Sequence(self.looked), owner, None) {
            Ok(Restored::Back(left)) => {
                clipboard_tx::read_saw(self.id, left);
                Some(left)
            }
            Ok(Restored::NewerCopy) => None,
            Err(why) => {
                crate::log::note(&format!("selection: could not put the clipboard back: {why}"));
                crate::platform::report("Cue could not put your previous clipboard back after reading the selection.");
                None
            }
        }
    }

    fn free(&mut self) {
        self.tx = None;
    }
}

/// Waits on `owner`'s window messages for a clipboard update until `until`, or until `over` says the wait has ended. Updates already queued count before `over` is asked: messages are served first, and again after the wait, so an update that came just before a new read is never lost (its copy is then put back). Only an update after the `heard` already returned counts, so a copy the busy clipboard kept unread is tried again on the next update, not at once. Input: the owner window, the deadline, the updates already returned and the end question. Return: how it ended.
fn wait_on(owner: &Owner, until: Instant, heard: u32, over: &dyn Fn() -> bool) -> Waited {
    owner.drain();
    owner.pump_until(until, || owner.updates() > heard || over());
    owner.drain();
    match (owner.updates() > heard, over()) {
        (true, _) => Waited::Update(Instant::now()),
        (false, true) => Waited::Ended,
        (false, false) => Waited::Timeout,
    }
}

/// Waits until the clipboard stayed quiet for `SETTLE` after the last update, so a copy written in two updates (Firefox, Zen) is looked at and restored on its second write; each update in the window starts it again, at most `LOOKS` times, and no window runs past `until` (the read's deadline, or the grace's). The updates it waits through count toward the proof (`Signs::updates`), so a second write by another program makes the final owner foreign and the copy is refused; a write after the window lands after the look and the restore keeps it as a newer copy. Input: the owner window and the deadline. Return: how many more updates came.
fn settle(owner: &Owner, until: Instant) -> u32 {
    let mut more = 0;
    while more < LOOKS && matches!(wait_on(owner, (Instant::now() + SETTLE).min(until), owner.updates(), &|| false), Waited::Update(_)) {
        more += 1;
    }
    more
}

/// Sends the copy keys inside an acquired lift unless the read stopped while the held keys were being lifted. Input: the stop asked inside the lift and the send. Return: Err(Some) with the stop and no key sent, Err(None) when the send failed.
fn keys_unless_stopped(stop: Option<Stop>, keys: impl FnOnce() -> Result<(), String>) -> Result<(), Option<Stop>> {
    if let Some(stop) = stop {
        return Err(Some(stop));
    }
    keys().map_err(|_| None)
}

/// The keys that copy the selection: Ctrl+C everywhere, but Ctrl+Shift+C in a terminal (`Target::is_terminal`), where Ctrl+C interrupts the running program when nothing is selected and Ctrl+Shift+C copies the selection and does nothing otherwise. Input: the target. Return: the key events.
fn copy_keys(target: &Target) -> Vec<INPUT> {
    if target.is_terminal() {
        return ctrl_shift_chord(VK_C).to_vec();
    }
    key_chord(VK_CONTROL, VK_C).to_vec()
}

/// How to ask `target` for the copy (`read_end::copy_by`), judged on the control focused at the press only while that handle still belongs to the target's thread (Windows reuses the handles of closed windows). Input: the target. Return: the way.
/// shortcut: an editor destroyed and its handle reused by another RichEdit on the same thread before a delayed worker sends is not detected, and the copy's proof is process-level; upgrade: compare a control identity, such as the UIA RuntimeId taken with the menu sample, if `text-access` shows it.
fn copy_way(target: &Target) -> CopyBy {
    let control = described(target.focus);
    if target.focus == 0 || control.thread != target.thread {
        return CopyBy::Keys;
    }
    copy_by(&control.class)
}

/// Asks the control `window` to copy its selection (`WM_COPY`), waiting at most 200 ms for its answer (a hung app is not waited on). Every attempt counts as sent: with no answer the control may still be copying (a handler that began runs on after the timeout), so the read waits, proves, restores and keeps its grace as after the copy keys, and no answer is only logged. Input: the control's handle. Safety: a message with no pointers; a stale handle only fails.
fn copy_message(window: isize) {
    crate::log::note("selection: copying Notepad's editor by message");
    let answered = unsafe { SendMessageTimeoutW(HWND(window as _), WM_COPY, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 200, None) }.0 != 0;
    if !answered {
        crate::log::note("selection: Notepad's editor gave no answer in 200 ms, waiting for its copy as if sent");
    }
}

/// Whether Notepad's menu has the focus in the target: the focus window `focus` is the XAML input host (`InputSiteWindowClass`) of the target's thread and UI Automation names a top-level menu-bar item as the focused element (the Find box shares that host, so the class alone is not enough). Asked only for a copy message whose control lost the focus. Input: the target and the focus window now. Return: the answer.
fn in_menu(target: &Target, focus: isize) -> bool {
    let host = described(focus);
    host.class == "InputSiteWindowClass"
        && host.thread == target.thread
        && super::context::focused_field().is_some_and(|field| super::menu::is_bar_item(&field.key))
}

/// The clipboard sequence the last read's restore left (`LEFT`), None before any. Return: the baseline a result may be copied over.
pub(super) fn baseline() -> Option<u32> {
    u32::try_from(LEFT.load(Ordering::SeqCst)).ok()
}

/// Puts `text` on the clipboard as a Cue-marked entry (history and Notes skip it), under the clipboard gate, only while the clipboard is still at the sequence the last read's restore left (`baseline`): a copy the user or another app made since is never overwritten. Input: the text. Return: Ok(true) written, Ok(false) a newer copy is there (or no read restored the clipboard yet), Err when the gate or the clipboard stayed busy.
pub fn copy_over_read(text: &str) -> Result<bool, String> {
    let Some(left) = baseline() else { return Ok(false) };
    clipboard_tx::enter()?.copy_text_unless_newer(text, Some(left))
}

#[cfg(test)]
mod tests {
    use super::super::clipboard::{set_data, set_plain_text, unicode_text, utf16_bytes, with_clipboard};
    use super::{copy_keys, foreground, keys_unless_stopped, settle, wait_on, Clip, CopyBy, Desk, Owner, Waited, WinDesk, LOOKS, SETTLE};
    use crate::input::{Press, Stop};
    use crate::platform::Target;
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::System::DataExchange::EmptyClipboard;
    use windows::Win32::System::Ole::CF_UNICODETEXT;
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLIPBOARDUPDATE};

    /// A late clipboard update already queued when the grace's end (a new read) is already set is still counted, so its copy is put back; once returned it does not count again; with nothing queued the same end returns at once, and with no end the wait runs to its deadline. Safety: posts a message to the owner window this test made on its own thread.
    #[test]
    fn a_queued_update_counts_before_the_end_of_the_grace() {
        let owner = Owner::new().expect("owner window");
        let far = Instant::now() + Duration::from_secs(5);
        assert_eq!(wait_on(&owner, far, 0, &|| true), Waited::Ended);
        unsafe { PostMessageW(Some(owner.hwnd()), WM_CLIPBOARDUPDATE, WPARAM(0), LPARAM(0)) }.expect("post");
        assert!(matches!(wait_on(&owner, far, 0, &|| true), Waited::Update(_)));
        assert_eq!(wait_on(&owner, far, 1, &|| true), Waited::Ended, "an update already returned does not count again");
        let owner = Owner::new().expect("owner window");
        let start = Instant::now();
        assert_eq!(wait_on(&owner, start + Duration::from_millis(30), 0, &|| false), Waited::Timeout);
        assert!(start.elapsed() >= Duration::from_millis(30));
    }

    /// Posts a clipboard update to the owner window `hwnd`, as a write to the clipboard would. Safety: a message with no pointers to a window the test made.
    fn post(hwnd: isize) {
        unsafe { PostMessageW(Some(windows::Win32::Foundation::HWND(hwnd as _)), WM_CLIPBOARDUPDATE, WPARAM(0), LPARAM(0)) }.expect("post");
    }

    /// A quiet clipboard costs one `SETTLE` window; a write inside it (posted from another thread half a window in, as Firefox's second update) is waited through, counted toward the proof and starts the window again, so the wait lasts a full window after the write, not only to the end of the first; a deadline already past waits for nothing. Safety: posts from another thread to the window this test made.
    #[test]
    fn a_write_within_the_window_starts_it_again() {
        let owner = Owner::new().expect("owner window");
        let hwnd = owner.hwnd().0 as isize;
        let far = Instant::now() + Duration::from_secs(5);
        let start = Instant::now();
        assert_eq!(settle(&owner, far), 0);
        assert!(start.elapsed() >= SETTLE);
        let start = Instant::now();
        let writer = std::thread::spawn(move || {
            std::thread::sleep(SETTLE / 2);
            post(hwnd);
        });
        assert_eq!(settle(&owner, far), 1, "the second write is part of the copy");
        writer.join().expect("writer");
        assert_eq!(owner.updates(), 1, "and counts toward the proof");
        assert!(start.elapsed() >= SETTLE + SETTLE / 2, "the window starts again after the write");
        let start = Instant::now();
        assert_eq!(settle(&owner, start), 0);
        assert!(start.elapsed() < SETTLE, "a past deadline waits for nothing");
    }

    /// The cancel of a read nobody stops. Return: None.
    fn never() -> Option<Stop> {
        None
    }

    /// Writes `text` to the real clipboard, owned by `owner` (None: with no owner window, as Readest copies). Safety: the clipboard is open while it is emptied and written.
    fn write(owner: Option<HWND>, text: &str) {
        with_clipboard(owner, || {
            unsafe { EmptyClipboard() }.map_err(|e| e.to_string())?;
            set_data(CF_UNICODETEXT.0 as u32, &utf16_bytes(text))
        })
        .expect("write the clipboard");
    }

    /// Puts `prior` on the real clipboard as the user's, then admits and borrows it with a `WinDesk` for `target`, as `read` does before the copy keys. Input: the target and the user's text. Return: the desk.
    fn desk_over<'a>(target: &'a Target, prior: &str) -> WinDesk<'a> {
        set_plain_text(prior).expect("the user's clipboard");
        let mut desk = WinDesk {
            target,
            press: Press::now(),
            cancel: &never,
            id: 0,
            listening: None,
            borrow: None,
            owner: None,
            tx: None,
            before: 0,
            looked: 0,
            heard: 0,
            by: CopyBy::Keys,
            sent: false,
            until: Instant::now(),
        };
        desk.admit(false).expect("the clipboard gate");
        desk.borrow().expect("borrow");
        desk
    }

    /// Runs a copy written twice through the read's own wait, settle and look: "one" (by the writer's window, or with no owner when `first_owned` is false), then "two" by the writer's window 10 ms later, inside `SETTLE`. The writer's window lives until the look is done, as a copying app's does. Input: the desk. Return: the look.
    fn copied_twice(desk: &mut WinDesk<'_>, first_owned: bool) -> Clip {
        let (done, wait_done) = std::sync::mpsc::channel::<()>();
        let writer = std::thread::spawn(move || {
            let owner = Owner::new().expect("writer window");
            write(first_owned.then_some(owner.hwnd()), "one");
            std::thread::sleep(Duration::from_millis(10));
            write(Some(owner.hwnd()), "two");
            let _ = wait_done.recv();
        });
        assert!(matches!(desk.wait(Instant::now() + Duration::from_secs(1), false), Waited::Update(_)));
        let clip = desk.clip(false).expect("look");
        done.send(()).expect("writer");
        writer.join().expect("writer");
        clip
    }

    /// Against the real clipboard: a copy whose owner writes again 10 ms after its first write is read on that second write and the user's clipboard is put back after it; a second write by a foreign owner is looked at, refused and, as `judge` restores only a proved copy, left on the clipboard. The proof's foreground sign needs a foreground window (a headless session has none), so only the refusal is asserted unconditionally.
    #[test]
    fn a_second_write_is_read_and_restored_and_a_foreign_one_refused() {
        let shown = foreground().window != 0;
        let ours = Target { pid: std::process::id(), ..Target::default() };
        let mut desk = desk_over(&ours, "prior");
        let clip = copied_twice(&mut desk, true);
        assert_eq!(clip.text.as_deref(), Some("two"), "the look takes the second write");
        assert_eq!(clip.proved, shown);
        assert!(desk.restore().is_some(), "restored over the second write");
        drop(desk);
        assert_eq!(unicode_text().as_deref(), Some("prior"), "the user's clipboard is back");
        let elsewhere = Target { pid: 3, ..Target::default() };
        let mut desk = desk_over(&elsewhere, "prior");
        let clip = copied_twice(&mut desk, false);
        assert_eq!(clip.text.as_deref(), Some("two"), "the look takes the foreign write");
        assert!(!clip.proved, "a foreign final owner is refused");
        drop(desk);
        assert_eq!(unicode_text().as_deref(), Some("two"), "the foreign write stays");
    }

    /// A clipboard that keeps moving is waited through at most `LOOKS` times, then looked at anyway. Safety: posts from another thread to the window this test made.
    #[test]
    fn a_moving_clipboard_is_settled_at_most_looks_times() {
        let owner = Owner::new().expect("owner window");
        let hwnd = owner.hwnd().0 as isize;
        let writer = std::thread::spawn(move || {
            for _ in 0..40 {
                post(hwnd);
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        assert_eq!(settle(&owner, Instant::now() + Duration::from_secs(5)), LOOKS);
        writer.join().expect("writer");
    }

    /// The copy keys go out only when no stop came while the held keys were lifted: a stop ends the send with that stop and no key, a failed send is no stop.
    #[test]
    fn a_stop_inside_the_lift_sends_no_key() {
        let sent = std::cell::Cell::new(0);
        let keys = || {
            sent.set(sent.get() + 1);
            Ok(())
        };
        assert_eq!(keys_unless_stopped(Some(Stop::Reset), keys), Err(Some(Stop::Reset)));
        assert_eq!(sent.get(), 0);
        assert_eq!(keys_unless_stopped(None, keys), Ok(()));
        assert_eq!(sent.get(), 1);
        assert_eq!(keys_unless_stopped(None, || Err("SendInput failed".into())), Err(None));
    }

    /// A terminal copies with Ctrl+Shift+C (one more key pair than Ctrl+C); an editor copies with Ctrl+C.
    #[test]
    fn terminals_copy_with_ctrl_shift_c() {
        let term = Target { class: "CASCADIA_HOSTING_WINDOW_CLASS".into(), exe: "windowsterminal".into(), ..Target::default() };
        let notepad = Target { class: "Notepad".into(), exe: "notepad".into(), ..Target::default() };
        assert_eq!(copy_keys(&term).len(), 6);
        assert_eq!(copy_keys(&notepad).len(), 4);
    }
}
