//! File: insert.rs
//! Purpose: Insert text into the focused app without taking focus (Windows), as one target-checked delivery under the clipboard coordinator that returns an honest receipt.
//! Contents: insert / replace_rich / replace / paste_over — deliver text (paste_over always pastes, rescues only over the re-read's baseline and returns the receipt); sequence_now — an ordinary delivery's rescue baseline; short single-line text (up to 100 UTF-16 units, espanso's limit) is typed as Unicode key events in one `SendInput` batch with the erase and the caret move, anything else is pasted through `paste` (also when the focused app's IME is open in a native mode or does not answer, and on a weak, virtual or remote machine where a typed burst may be dropped or repeated — `fragile_env`, decided by `platform::typing_policy`).
//! deliver — the one path: prepare, validate the target immediately before the keys go out (an unknown foreground fails closed), place, rescue to the clipboard on failure, then keep a copy and press the submit key only for text that was sent (`conclude`); named — a target named for the log, with no automation ids. An elevated target is detected up front and the text is left on the clipboard instead.
//! key_chord / try_send / send / taps / key — SendInput helpers (in `insert/keys.rs`) shared with `paste`; every key is marked as Cue's own and the shortcut's held modifiers are lifted around it (`input::Lift`), so nothing waits for the user to let go. Call from a worker thread: it sleeps while waiting for the target app.
//! Before the target check, `menu::leave_held` ends a menu mode the shortcut's Alt started in the target window.
//! The `on_sent` hook of the options runs where the placement becomes known (`InsertOptions::notify`): after the typed batch, or inside `paste` once the target has read the text.
//! The caret move after a paste is skipped when the target moved or the user typed a key since the text went out (`input::activity_mark`), and the receipt says so.
//! A short `SendInput` batch is balanced (`unreleased`): the keys it pressed get their key-ups. shortcut: the re-press of held modifiers that `input::Lift` sends goes through the same path, so a short re-press releases a modifier the user still holds, a rare double fault.

use std::time::Duration;

use windows::Win32::UI::Input::KeyboardAndMouse::*;

mod caret;
mod keys;

pub(in crate::platform::win) use keys::key;
pub use keys::{ctrl_shift_chord, key_chord, send, taps, try_send, Short};

use super::clipboard::sequence;
use super::clipboard_tx::{self, Tx};
use super::focus::target_now;
use super::ime::{self, ImeState};
use super::input::Lift;
use super::{elevation, paste};
use crate::input::activity_mark;
use crate::platform::typing_policy::{burst_is_safe, Env};
use crate::platform::{Caret, Failure, InsertError, InsertOptions, Placement, Receipt, Submit, Target};

/// Text longer than this is pasted, not typed (espanso's `clipboard_threshold`).
const TYPE_MAX_UNITS: usize = 100;
/// How long the target gets to take pasted text (and a Return after it) before more keys follow.
const SETTLE: Duration = Duration::from_millis(150);

/// What goes around inserted text when it replaces something the user typed: characters to erase first and how far to move the caret left afterwards.
#[derive(Clone, Copy, Default)]
struct Around {
    erase: usize,
    back: usize,
}

/// Delivers `text` where the cursor is, typed or pasted as fits it. See `deliver` for the guarantees.
pub fn insert(text: &str, options: &InsertOptions) -> Result<(), InsertError> {
    deliver(text, None, options, Around::default(), sequence_now).into_result()
}

/// Replaces the last `erase` typed characters with `text` and leaves the caret `back` characters before its end (for a `{cursor}`). Typed text goes in with the erasing and the caret moves as one batch of input, so nothing the user types in the meantime can land between them; pasted text is erased for first, then pasted.
pub fn replace(erase: usize, text: &str, back: usize, options: &InsertOptions) -> Result<(), InsertError> {
    deliver(text, None, options, Around { erase, back }, sequence_now).into_result()
}

/// Replaces the last `erase` typed characters with `text` pasted with `html` (a fragment) beside it, so apps that take formatting get it and the rest get the text; then moves the caret `back`.
pub fn replace_rich(erase: usize, text: &str, html: &str, back: usize, options: &InsertOptions) -> Result<(), InsertError> {
    deliver(text, Some(html), options, Around { erase, back }, sequence_now).into_result()
}

/// Pastes `text` over the selection as one paste, never typed (a strip Paste): the delivery of `insert`, with its receipt kept for the caller. A refusal's rescue copy writes only over the clipboard the re-read's restore left (`text_read::baseline`), so a copy made after the re-read is kept. Input: the text and the options (`always_paste` is forced on). Return: the receipt.
pub fn paste_over(text: &str, options: InsertOptions) -> Receipt {
    deliver(text, None, &InsertOptions { always_paste: true, ..options }, Around::default(), super::text_read::baseline)
}

/// The one delivery every insertion passes through, under the coordinator. Typed or pasted text can reach a terminal or an editor, so control characters and hidden formatting never go through. The target is checked before the keys go out and refused when unknown; whatever goes wrong before the text is in, it waits on the clipboard, and the receipt says whether it does. `since` gives, once the gate is held, the clipboard sequence a rescue may overwrite when the delivery wrote nothing (`Receipt::rescue_baseline`; None: nothing).
fn deliver(text: &str, html: Option<&str>, options: &InsertOptions, around: Around, since: fn() -> Option<u32>) -> Receipt {
    let text = crate::sanitize::strip_hidden(text);
    let html = html.map(crate::sanitize::strip_hidden);
    let tx = match clipboard_tx::enter() {
        Ok(tx) => tx,
        Err(_) => return refused(Failure::Busy),
    };
    let start = since();
    let token = options.place();
    super::menu::leave_held(&token, &tx, (token.pressed, None), &|| false);
    if let Err(failure) = still_there(&options.place()) {
        let mut receipt = refused(failure);
        rescue(&tx, &mut receipt, &format!("{text}{}", options.separator), start);
        return receipt;
    }
    let text = match options.fit.and_then(|fit| super::context::text_before_cursor().map(|before| fit(&text, &before))) {
        Some(fitted) => fitted,
        None => text,
    };
    let typed = format!("{text}{}", options.separator);
    let mut receipt = place(&tx, &typed, html.as_deref(), options, around);
    rescue(&tx, &mut receipt, &typed, start);
    conclude(&tx, &mut receipt, &text, options);
    receipt
}

/// The clipboard sequence now: an ordinary delivery's rescue baseline. Return: the sequence.
fn sequence_now() -> Option<u32> {
    Some(sequence())
}

/// The receipt of a delivery that did nothing, with its reason.
fn refused(failure: Failure) -> Receipt {
    Receipt { failure: Some(failure), ..Receipt::nothing() }
}

/// The last check before keys go out: the keys would still go to the target, then the caller still wants the delivery (`InsertOptions::proceed`), asked last so the target read never sits between the veto and the send. A veto also wins over a moved focus, so a cancelled paste still gives the borrowed clipboard back. Inputs: the options and the target. Return: Ok, or why nothing is sent.
fn ready(options: &InsertOptions, want: &Target) -> Result<(), Failure> {
    if let Err(failure) = still_there(want) {
        return Err(if options.may_proceed() { failure } else { Failure::Cancelled });
    }
    if options.may_proceed() {
        Ok(())
    } else {
        Err(Failure::Cancelled)
    }
}

/// Whether the keys would still go where the text is for: the same window, process and thread, and the same focused element when the token has one. An unknown foreground never passes.
fn still_there(want: &Target) -> Result<(), Failure> {
    judge(want, &target_now(want.runtime_id.is_some()))
}

/// The rule of `still_there` on a target already read: an unknown foreground never passes; the field is `Target::same_as`'s.
fn judge(want: &Target, now: &Target) -> Result<(), Failure> {
    if now.window != 0 && want.same_as(now) {
        Ok(())
    } else {
        crate::log::note(&format!("insert: the focus is not where the text is for (wanted {}, now {})", named(want), named(now)));
        Err(Failure::FocusMoved)
    }
}

/// A place for a log line, with no user text: the window, its class, the focused field's runtime id and the control types of its key. The automation ids in the key are left out, since apps fill them with names and page text; a piece whose prefix is not a number is skipped. Input: the token. Return: the text.
fn named(t: &Target) -> String {
    let types: Vec<i32> = t.key.split('/').filter_map(|s| s.split_once(':')?.0.parse().ok()).collect();
    format!("window {:#x} ({}) field {:?} types {types:?}", t.window, t.class, t.runtime_id)
}

/// For a delivery whose text may not be in (and was not cancelled), leaves the text on the clipboard (once, unless the paste already did) and records what happened. It writes only while the clipboard is still as Cue last left it (`Receipt::rescue_baseline`), checked while the clipboard is open: a copy the user made meanwhile stays, and with no baseline nothing is overwritten (recorded as a newer copy).
fn rescue(tx: &Tx, receipt: &mut Receipt, text: &str, start: Option<u32>) {
    if !needs_rescue(receipt) {
        return;
    }
    let outcome = match receipt.rescue_baseline(start) {
        Some(seen) => tx.copy_text_unless_newer(text, Some(seen)),
        None => Ok(false),
    };
    record_rescue(receipt, outcome);
}

/// Whether a delivery's text must still be left on the clipboard: not when it was sent, is already there, would overwrite a newer copy, or the caller cancelled it (the caller does not want the text, and a paste already gave the old clipboard back).
fn needs_rescue(receipt: &Receipt) -> bool {
    !(receipt.placement == Placement::Sent || receipt.copied || receipt.newer_copy || receipt.failure == Some(Failure::Cancelled))
}

/// Records the outcome of a rescue copy: written, left alone because something newer is on the clipboard, or failed.
fn record_rescue(receipt: &mut Receipt, outcome: Result<bool, String>) {
    match outcome {
        Ok(true) => receipt.copied = true,
        Ok(false) => receipt.newer_copy = true,
        Err(_) => {}
    }
}

/// After the text is sent: copies `text` as given, without the separator, when `keep_copy` is set, so it is what stays on the clipboard, then presses the submit key. Neither runs for text that was not sent. All steps run; each failure is recorded.
fn conclude(tx: &Tx, receipt: &mut Receipt, text: &str, options: &InsertOptions) {
    if receipt.placement != Placement::Sent {
        return;
    }
    if options.keep_copy {
        receipt.keep_copy_failed = tx.copy_text(text).is_err();
        receipt.copied |= !receipt.keep_copy_failed;
    }
    receipt.submit = press_submit(options.submit, options.settle, &options.place()).err();
}

/// Presses the submit key a moment (`SETTLE` plus `extra`) after an insertion so the target has taken the text. Nothing for `Submit::None`, and nothing when the keys would no longer go to the target. The caller holds the coordinator.
fn press_submit(submit: Submit, extra: Duration, want: &Target) -> Result<(), String> {
    let with_ctrl = match submit {
        Submit::None => return Ok(()),
        Submit::Enter => false,
        Submit::CtrlEnter => true,
    };
    std::thread::sleep(SETTLE + extra);
    let _lift = Lift::new()?;
    still_there(want).map_err(|_| "focus moved to another window before the key".to_string())?;
    if with_ctrl {
        return send(&key_chord(VK_CONTROL, VK_RETURN));
    }
    send(&[key(VK_RETURN, 0, KEYBD_EVENT_FLAGS(0)), key(VK_RETURN, 0, KEYEVENTF_KEYUP)])
}

/// Types or pastes the text, choosing the way that fits it and the machine; everything slow (the IME query) is done before the target is checked for the last time.
fn place(tx: &Tx, text: &str, html: Option<&str>, options: &InsertOptions, around: Around) -> Receipt {
    let want = options.place();
    if elevation::target_blocks_input() {
        return refused(Failure::Elevated);
    }
    let may_type = !options.always_paste && html.is_none() && fits_typing(text);
    if may_type && !fragile_env() && ime::state() == ImeState::Inactive {
        let receipt = type_unicode(text, around, options);
        options.notify(receipt.placement);
        return receipt;
    }
    let _lift = match Lift::new() {
        Ok(lift) => lift,
        Err(why) => return refused(Failure::Other(why)),
    };
    let mark = activity_mark();
    let mut receipt = paste::paste(tx, text, html, options, around.erase, &|| ready(options, &want));
    if receipt.placement == Placement::Sent && around.back > 0 {
        receipt.caret = caret::move_caret(&want, mark, around.back);
    }
    receipt
}

/// Erases, types and moves the caret as one `SendInput` call, which Windows keeps together, so the user's own keys cannot come between (espanso injects the same way). The target is checked after the held keys are lifted, right before the call.
fn type_unicode(text: &str, around: Around, options: &InsertOptions) -> Receipt {
    let _lift = match Lift::new() {
        Ok(lift) => lift,
        Err(why) => return refused(Failure::Other(why)),
    };
    if let Err(failure) = ready(options, &options.place()) {
        return refused(failure);
    }
    let mut inputs = taps(VK_BACK, around.erase);
    inputs.extend(
        text.encode_utf16()
            .flat_map(|u| [key(VIRTUAL_KEY(0), u, KEYEVENTF_UNICODE), key(VIRTUAL_KEY(0), u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]),
    );
    inputs.extend(taps(VK_LEFT, around.back));
    sent_or_short(try_send(&inputs), around.back)
}

/// The receipt of one batch: sent whole, or short with the count.
fn sent_or_short(result: Result<(), Short>, back: usize) -> Receipt {
    match result {
        Ok(()) => {
            Receipt { placement: Placement::Sent, caret: if back > 0 { Caret::Moved } else { Caret::NotNeeded }, ..Receipt::nothing() }
        }
        Err(short) => Receipt {
            placement: if short.sent > 0 { Placement::Uncertain } else { Placement::NotDone },
            failure: Some(Failure::Other(short.to_string())),
            ..Receipt::nothing()
        },
    }
}

/// Short single-line text is typed; anything else is pasted.
fn fits_typing(text: &str) -> bool {
    text.encode_utf16().take(TYPE_MAX_UNITS + 1).count() <= TYPE_MAX_UNITS && !text.contains(['\n', '\r'])
}

/// A machine where a typed burst of key events may be dropped, repeated or reordered: a small PC, a Remote Desktop session or a virtual machine. There Auto pastes instead, one atomic clipboard read the target takes whole.
fn fragile_env() -> bool {
    use super::hardware::{remote_session, virtual_machine, weak_machine};
    !burst_is_safe(Env { weak: weak_machine(), remote: remote_session(), virtual_machine: virtual_machine() })
}

#[cfg(test)]
mod tests {
    use super::{fits_typing, judge, named, needs_rescue, ready, record_rescue, sent_or_short, Short};
    use crate::platform::{Caret, Failure, InsertOptions, Placement, Receipt, Target};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    /// With a moved target, delivery fails as a moved focus while the veto lets it go, and as cancelled once the veto says no, so a cancelled paste still gives the borrowed clipboard back. The call order is not observable here; `ready` itself keeps the veto last.
    #[test]
    fn a_moved_focus_is_cancelled_only_when_the_veto_says_no() {
        let asked = Arc::new(AtomicBool::new(false));
        let flag = asked.clone();
        let proceed = Box::new(move || !flag.load(Ordering::SeqCst));
        let options = InsertOptions { proceed: Some(proceed), ..InsertOptions::default() };
        let gone = Target { window: -1, ..Target::default() };
        assert_eq!(ready(&options, &gone), Err(Failure::FocusMoved));
        asked.store(true, Ordering::SeqCst);
        assert_eq!(ready(&options, &gone), Err(Failure::Cancelled), "a late key with a moved focus must still cancel");
    }

    /// A cancelled delivery is never rescued to the clipboard, so the old clipboard a paste gave back stays; an unsent, uncancelled one still is.
    #[test]
    fn a_cancelled_delivery_is_not_rescued() {
        let unsent = Receipt { failure: Some(Failure::FocusMoved), ..Receipt::nothing() };
        assert!(needs_rescue(&unsent));
        assert!(!needs_rescue(&Receipt { failure: Some(Failure::Cancelled), ..Receipt::nothing() }));
        assert!(!needs_rescue(&Receipt { copied: true, ..unsent }));
    }

    /// Two fields under one window: typing goes on in the field it began in and stops in another, even though the window is the same.
    #[test]
    fn a_step_stops_when_the_field_changes_under_the_same_window() {
        let a = Target { window: 7, pid: 1, thread: 2, runtime_id: Some(vec![1, 1]), key: "50004:a".into(), ..Target::default() };
        let b = Target { runtime_id: Some(vec![1, 2]), key: "50004:b".into(), ..a.clone() };
        assert_eq!(judge(&a, &a), Ok(()));
        assert_eq!(judge(&a, &b), Err(Failure::FocusMoved));
        assert_eq!(judge(&a, &Target::default()), Err(Failure::FocusMoved));
    }

    /// 100 UTF-16 units are typed, 101 are pasted, and a surrogate pair counts as two.
    #[test]
    fn typing_stops_at_100_utf16_units_and_pairs_count_twice() {
        assert!(fits_typing(&"a".repeat(100)));
        assert!(!fits_typing(&"a".repeat(101)));
        assert!(fits_typing(&"😀".repeat(50)));
        assert!(!fits_typing(&format!("{}a", "😀".repeat(50))));
        assert!(!fits_typing("two\nlines"));
    }

    /// A whole batch is sent with its caret move; a short one keeps its counts and is uncertain when some events went out.
    #[test]
    fn a_short_batch_keeps_its_counts_and_is_uncertain() {
        let whole = sent_or_short(Ok(()), 2);
        assert_eq!((whole.placement, whole.caret), (Placement::Sent, Caret::Moved));
        let partial = sent_or_short(Err(Short { sent: 3, total: 12 }), 0);
        assert_eq!(partial.placement, Placement::Uncertain);
        assert_eq!(partial.failure, Some(Failure::Other("SendInput injected 3/12".into())));
        assert_eq!(sent_or_short(Err(Short { sent: 0, total: 12 }), 0).placement, Placement::NotDone);
    }

    /// A rescue copy records its three outcomes: written, left alone for a newer copy, failed.
    #[test]
    fn a_rescue_copy_records_what_became_of_it() {
        use crate::platform::Receipt;
        let mut written = Receipt::nothing();
        record_rescue(&mut written, Ok(true));
        assert!(written.copied && !written.newer_copy);
        let mut newer = Receipt::nothing();
        record_rescue(&mut newer, Ok(false));
        assert!(!newer.copied && newer.newer_copy);
        let mut failed = Receipt::nothing();
        record_rescue(&mut failed, Err("busy".into()));
        assert!(!failed.copied && !failed.newer_copy);
    }

    /// A target is named by its window, its class, the field's runtime id and its control types, never the automation ids of the field or its parents, which apps fill with customer names or page text.
    #[test]
    fn a_place_logs_no_automation_ids() {
        let t = Target {
            window: 0x7e09ca,
            class: "Chrome_WidgetWin_1".into(),
            runtime_id: Some(vec![42, 7]),
            key: "50004:jane.doe@example.com/50033:Invoice 2291: Acme/Jane Doe:x/50030:".into(),
            ..Target::default()
        };
        let line = named(&t);
        assert_eq!(line, "window 0x7e09ca (Chrome_WidgetWin_1) field Some([42, 7]) types [50004, 50033, 50030]");
        assert!(!line.contains("jane") && !line.contains("Jane") && !line.contains("Invoice") && !line.contains("Acme"));
    }
}
