//! File: platform/text_read.rs
//! Purpose: The one way Cue reads a selection, decided here over the signals a desk reports, with no operating system call: wait for the shortcut's release, refuse an administrator app or a password field before any key, take the clipboard gate, leave a menu the shortcut's Alt opened, borrow the clipboard and listen, check the keys, the clipboard and the focus right before the copy keys, wait at most `READ_DEADLINE` for the update, use it only when proved, put the user's clipboard back; and after no update by the deadline ("nothing" or a cancel), a short grace in which a late copy is still put back. The Windows desk (`win::text_read`) gives the signals; tests give scripted ones.
//! Contents: READ_DEADLINE / GRACE; Desk — the signals and steps a read needs; Waited — how a wait for the update ended; Clip — what the clipboard held after the update; Ended — a read's result and trace, with the moment the copy keys went out when a late copy may still come (`waits_for_late`); read / Halt / ready / copy / judge — the read, why it ends before the copy keys, the steps before them, the copy and what it means; grace / put_back — the wait for a late copy (and the retries of a copy a busy clipboard kept unread), then the desk and the barrier go; in_place — the foreground sign of a copy's proof; Barrier / Hold — a new read waits for a running grace to be over; grace — the wait for a late copy; Span — the clipboard sequence numbers a read's own copies fall in (Notes skips them); Spans — the spans of the reads whose copies may still be on the clipboard, dropped once the clipboard moved past them.

use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::input::Stop;
use crate::lock::{lock, wait};
use crate::platform::read_end::{stopped as outcome_of_stop, Miss};
use crate::platform::{Read, ReadOutcome, ReadTrace, Refusal, Target};

/// How long after the copy keys the target has to update the clipboard before the read is "nothing selected".
/// shortcut: 300 ms is a guess from logged 40-60 ms copies; retune from the read log in ticket 09.
pub(crate) const READ_DEADLINE: Duration = Duration::from_millis(300);
/// How long after the deadline a late copy is still waited for, so it can be put back.
pub(crate) const GRACE: Duration = Duration::from_secs(1);

/// The signals and steps of one read, as the operating system (or a test) gives them. Every wait ends on the read's stop unless it says otherwise.
pub(crate) trait Desk {
    /// The time now.
    fn now(&self) -> Instant;
    /// Waits for the shortcut's release. Return: the release moment, None for a read whose keys were already up, or why the wait stopped.
    fn released(&mut self) -> Result<Option<Instant>, Stop>;
    /// Whether the target runs as administrator (Cue's keys would be dropped).
    fn elevated(&mut self) -> bool;
    /// Whether the focused field is a password field (false when unknown).
    fn password(&mut self) -> bool;
    /// Takes the clipboard gate; a stop ends the wait only when `stoppable`. Err(Some) for a stop, Err(None) when it stayed busy.
    fn admit(&mut self, stoppable: bool) -> Result<(), Option<Stop>>;
    /// Leaves a menu the shortcut's Alt opened at the release. Input: the release moment.
    fn leave_menu(&mut self, released: Option<Instant>);
    /// Borrows the clipboard and starts listening for its updates. Err with the refusal.
    fn borrow(&mut self) -> Result<(), Refusal>;
    /// Waits until no modifier is physically down. Err with why the wait stopped.
    fn keys_up(&mut self) -> Result<(), Stop>;
    /// Whether no modifier is down right now, without waiting.
    fn keys_clear(&mut self) -> bool;
    /// Why the read should stop now, if it should.
    fn stopped(&mut self) -> Option<Stop>;
    /// Whether the clipboard is unchanged since the borrow and the foreground window and its focused control are still the target's. Err with what changed.
    fn unchanged(&mut self) -> Result<(), Miss>;
    /// Sends the copy keys. Err with why it failed.
    fn send(&mut self) -> Result<(), String>;
    /// Waits for a clipboard update until `until`; in the `grace` a new read ends the wait too (a stop does not: a late copy is still put back). Return: how it ended.
    fn wait(&mut self, until: Instant, grace: bool) -> Waited;
    /// Reads the clipboard after the update, with whether every sign proves it the target's copy (the foreground sign is `in_place`; `late` for a copy that came in the grace). Err with why it could not be read.
    fn clip(&mut self, late: bool) -> Result<Clip, String>;
    /// Puts the user's clipboard back over the copy just read, unless something newer came. Return: the clipboard sequence it left when it put the clipboard back, None when it kept a newer copy or failed.
    fn restore(&mut self) -> Option<u32>;
    /// Frees the clipboard gate (the borrow and the listener stay).
    fn free(&mut self);
}

/// How a wait for the clipboard update ended.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Waited {
    /// An update came at this moment.
    Update(Instant),
    /// None came in time.
    Timeout,
    /// A new read ended the grace.
    Ended,
}

/// What the clipboard held after the update.
#[derive(Clone, Debug)]
pub(crate) struct Clip {
    /// Every origin sign ties it to the target's answer to Cue's copy keys.
    pub proved: bool,
    pub text: Option<String>,
    pub html: Option<String>,
    /// The text was larger than the room for it.
    pub too_large: bool,
}

/// A read's result, its trace, the moment it was decided, and, when a late copy may still come (`grace`), the moment the copy keys went out with the barrier held until the grace is over.
pub(crate) struct Ended<'b> {
    pub read: Read,
    pub trace: ReadTrace,
    pub at: Instant,
    /// The clipboard sequence this read's restore left when it put the user's clipboard back: Cue's own value, the only one a result may later be copied over. None when nothing was restored (no copy, an unproved one, a newer copy kept, a failed restore).
    pub left: Option<u32>,
    /// The moment the copy keys went out, the held barrier, and whether an update already came that could not be read (the clipboard was busy).
    pending: Option<(Instant, Hold<'b>, bool)>,
}

impl Ended<'_> {
    /// Whether a late copy may still come, so `grace` has something to wait for. Return: the answer.
    pub fn waits_for_late(&self) -> bool {
        self.pending.is_some()
    }
}

/// Reads the selection of `target`, in this order: release, administrator check, password check, gate, menu, borrow and listen, then (looping while a modifier is held at the send) the modifier wait, the clipboard and focus look and the stop, then the copy keys and the wait for the update. No key goes out after any refusal or stop; once the keys are out the update is still waited for and restored, and a stop then decides the result. With no update by the deadline, "nothing" (or the cancel) is returned with the gate freed and `barrier` held (so no new read starts before `grace` is over); `grace` then waits for a late copy, cancelled or not (restore wins over cancel). Input: the desk, the target, the press moment and the grace barrier. Return: the result.
pub(crate) fn read<'b>(desk: &mut impl Desk, target: &Target, pressed: Instant, barrier: &'b Barrier) -> Ended<'b> {
    let released = match desk.released() {
        Ok(at) => at,
        Err(stop) => return end(desk, Read::Cancelled(stop), outcome_of_stop(stop)),
    };
    let mut ended = match ready(desk, released) {
        Ok(()) => copy(desk, target, barrier),
        Err(Halt::Cancelled(stop)) => end(desk, Read::Cancelled(stop), outcome_of_stop(stop)),
        Err(Halt::Refused(refusal)) => {
            let outcome = outcome_of_refusal(&refusal);
            end(desk, Read::Refused(refusal), outcome)
        }
    };
    ended.trace.held = released.map(|at| at.saturating_duration_since(pressed));
    ended
}

/// Why a read ends before its copy keys.
enum Halt {
    Refused(Refusal),
    Cancelled(Stop),
}

/// Everything before the copy keys, as `read` orders it. Input: the desk and the release moment. Return: Ok when the keys may go out, else why not.
fn ready(desk: &mut impl Desk, released: Option<Instant>) -> Result<(), Halt> {
    if desk.elevated() {
        return Err(Halt::Refused(Refusal::Elevated));
    }
    if desk.password() {
        return Err(Halt::Refused(Refusal::Password));
    }
    desk.admit(true).map_err(|stop| stop.map_or(Halt::Refused(Refusal::Busy), Halt::Cancelled))?;
    desk.leave_menu(released);
    desk.borrow().map_err(Halt::Refused)?;
    loop {
        desk.keys_up().map_err(Halt::Cancelled)?;
        desk.unchanged().map_err(|miss| {
            Halt::Refused(if miss == Miss::ChangedBeforeSend { Refusal::ForeignBeforeSend } else { Refusal::FocusMoved })
        })?;
        if let Some(stop) = desk.stopped() {
            return Err(Halt::Cancelled(stop));
        }
        if desk.keys_clear() {
            return Ok(());
        }
    }
}

/// Sends the copy keys and waits for the update until the deadline; no update (nothing or a cancel), or an update the busy clipboard kept from being read, holds the barrier for `grace`. Input: the desk, the target and the barrier. Return: the result.
fn copy<'b>(desk: &mut impl Desk, target: &Target, barrier: &'b Barrier) -> Ended<'b> {
    if desk.send().is_err() {
        return end(desk, Read::Refused(Refusal::SendFailed), ReadOutcome::SendFailed);
    }
    let sent = desk.now();
    let Waited::Update(at) = desk.wait(sent + READ_DEADLINE, false) else {
        let at = desk.now();
        desk.free();
        let (read, outcome) =
            desk.stopped().map_or((Read::Nothing, ReadOutcome::Timeout), |stop| (Read::Cancelled(stop), outcome_of_stop(stop)));
        let pending = Some((sent, barrier.hold(), false));
        return Ended { read, trace: ReadTrace::ended(outcome), at, left: None, pending };
    };
    let (read, outcome, left, pending) = match desk.clip(false) {
        Ok(clip) => {
            let (read, outcome, left) = judge(desk, clip, target);
            (read, outcome, left, None)
        }
        Err(why) => {
            desk.free();
            (Read::Refused(Refusal::Failed(why)), ReadOutcome::Error, None, Some((sent, barrier.hold(), true)))
        }
    };
    let (read, outcome) = desk.stopped().map_or((read, outcome), |stop| (Read::Cancelled(stop), outcome_of_stop(stop)));
    Ended { read, trace: ReadTrace { copy: Some(at - sent), ..ReadTrace::ended(outcome) }, at: desk.now(), left, pending }
}

/// What a copy that came means, restoring the user's clipboard over it only when it is proved the target's. Input: the desk, the copy and the target. Return: the result, its outcome and the sequence the restore left (`Ended::left`).
fn judge(desk: &mut impl Desk, clip: Clip, target: &Target) -> (Read, ReadOutcome, Option<u32>) {
    if !clip.proved {
        return (Read::Refused(Refusal::Unproved), ReadOutcome::Unproved, None);
    }
    let left = desk.restore();
    if clip.too_large {
        return (Read::Refused(Refusal::TooLong), ReadOutcome::TooLong, left);
    }
    match clip.text.filter(|t| !t.is_empty()) {
        Some(text) => (Read::Text { text, html: clip.html, target: target.clone() }, ReadOutcome::Text, left),
        None => (Read::Nothing, ReadOutcome::Blank, left),
    }
}

/// After a read that had no update in time (nothing, or a cancel), or whose update could not be read because another program kept the clipboard busy: waits up to `GRACE` past the deadline for a late update, which is put back (gate taken again, only when proved, unless something newer came); a new read ends the wait, after restoring an update that had already come, and a cancel does not. An update still unread because the clipboard is busy is tried again on each later update (a render of the copy) and once when the wait ends, with no other wake-up, so the read's span reaches every sequence it read.
/// shortcut: a render of the copy that becomes visible only after the grace's last try is outside the read's span, so Notes may collect it; upgrade: keep the span open until the clipboard is first read successfully after the read, if that case shows up in `text-access`. Then the desk is dropped (its listener, borrow and owner window go) and only then the barrier is let go, so a new read never overlaps any of it. Any other read only drops its desk. A late restore leaves no baseline (`Ended::left` stays None), so a later fallback keeps its result rather than overwrite. Input: the desk (consumed) and the read. Return: its trace with the late time (from the copy keys).
pub(crate) fn grace<D: Desk>(mut desk: D, ended: Ended) -> ReadTrace {
    let mut trace = ended.trace;
    let Some((sent, hold, mut unread)) = ended.pending else { return trace };
    loop {
        let waited = desk.wait(sent + READ_DEADLINE + GRACE, true);
        if let Waited::Update(at) = waited {
            trace.late.get_or_insert(at - sent);
            unread = true;
        }
        if !unread || put_back(&mut desk) || !matches!(waited, Waited::Update(_)) {
            break;
        }
    }
    drop(desk);
    drop(hold);
    trace
}

/// Reads an update under the gate again and puts the user's clipboard back over it when proved. Input: the desk. Return: false when the clipboard was still busy (the gate is freed for the next try), true when it is settled.
fn put_back(desk: &mut impl Desk) -> bool {
    if desk.admit(false).is_err() {
        return true;
    }
    match desk.clip(true) {
        Ok(clip) => {
            if clip.proved {
                let _ = desk.restore();
            }
            true
        }
        Err(_) => {
            desk.free();
            false
        }
    }
}

/// The foreground sign of a copy's proof: the target's window is still in front, or, for a late copy (`late`, in the grace), a window of Cue's own process is: the dictionary opens its Search window at the deadline and it takes the foreground, and the user cannot copy in the target meanwhile without bringing the target back. The other signs (one update, the owner in the target's process) still have to agree. Input: the target, the foreground now, Cue's process id and whether the copy is late. Return: the answer; an unknown foreground (window 0) never passes.
pub(crate) fn in_place(target: &Target, front: &Target, cue_pid: u32, late: bool) -> bool {
    front.window != 0 && (target.same_as(front) || (late && front.pid == cue_pid))
}

/// The one-at-a-time rule between a read's grace and the next read: a read with no update by the deadline holds it from the moment it returns until its grace is over and its desk is gone; every read starts by counting itself (which ends a running grace, `newer`) and waiting until no grace holds it.
pub(crate) struct Barrier {
    state: Mutex<Count>,
    freed: Condvar,
}

/// Reads begun so far and graces holding the barrier.
struct Count {
    reads: u64,
    held: u32,
}

/// Proof that a grace holds the barrier; dropping it lets waiting reads go on.
pub(crate) struct Hold<'b>(&'b Barrier);

impl Barrier {
    /// A barrier no grace holds.
    pub const fn new() -> Barrier {
        Barrier { state: Mutex::new(Count { reads: 0, held: 0 }), freed: Condvar::new() }
    }

    /// A read begins: counts it, calls `wake` (so a grace waiting on window messages asks `newer` again), then waits until no grace holds the barrier. Do not call it on a thread that still holds an `Ended` with a grace. Input: the wake. Return: this read's number.
    pub fn begin(&self, wake: impl Fn()) -> u64 {
        let id = {
            let mut count = lock(&self.state);
            count.reads += 1;
            count.reads
        };
        wake();
        let mut count = lock(&self.state);
        while count.held > 0 {
            count = wait(&self.freed, count);
        }
        id
    }

    /// Whether a read began after read `id`. Input: the number. Return: the answer.
    pub fn newer(&self, id: u64) -> bool {
        lock(&self.state).reads != id
    }

    /// A grace takes the barrier. Return: the hold.
    fn hold(&self) -> Hold<'_> {
        lock(&self.state).held += 1;
        Hold(self)
    }
}

impl Drop for Hold<'_> {
    /// The grace is over: waiting reads go on.
    fn drop(&mut self) {
        lock(&self.0.state).held -= 1;
        self.0.freed.notify_all();
    }
}

/// A result decided now, with no copy time. Input: the desk, the result and its outcome. Return: the ended read.
fn end<'b>(desk: &impl Desk, read: Read, outcome: ReadOutcome) -> Ended<'b> {
    Ended { read, trace: ReadTrace::ended(outcome), at: desk.now(), left: None, pending: None }
}

/// The outcome word of a refusal before the copy keys. Input: the refusal. Return: the outcome.
fn outcome_of_refusal(refusal: &Refusal) -> ReadOutcome {
    match refusal {
        Refusal::Elevated => ReadOutcome::Elevated,
        Refusal::Password => ReadOutcome::Password,
        Refusal::Busy => ReadOutcome::Busy,
        Refusal::ForeignBeforeSend => ReadOutcome::Foreign,
        Refusal::FocusMoved => ReadOutcome::Focus,
        Refusal::Borrow(_) => ReadOutcome::Borrow,
        _ => ReadOutcome::Error,
    }
}

/// The clipboard sequence numbers a read's own copies fall in: after the number at the copy keys, up to the last one the read saw (any number while it runs), with the read's number so only that read moves or closes it.
#[derive(Clone, Copy, Debug)]
struct Span {
    read: u64,
    from: u32,
    to: u32,
    open: bool,
}

impl Span {
    /// Whether the update at sequence `seq` came from inside the read. Input: the number. Return: the answer.
    fn covers(&self, seq: u32) -> bool {
        seq > self.from && (self.open || seq <= self.to)
    }
}

/// The spans of the reads whose copies may still be on the clipboard. The watcher classifies a copy in the same clipboard open that reads its sequence, so the sequence is at least the one any later read began at: a closed span below that, or an empty one, can never match again and is dropped when a read begins. A copy a failed restore left on the clipboard stays covered through any number of later reads, and the list stays a few entries.
pub(crate) struct Spans(Vec<Span>);

impl Spans {
    /// No span yet. Return: the empty set.
    pub const fn new() -> Spans {
        Spans(Vec::new())
    }

    /// Read `read` sends its copy keys at sequence `from`, the clipboard's sequence now; closed spans that cannot match from here on are dropped. Input: the read's number and the sequence.
    pub fn began(&mut self, read: u64, from: u32) {
        self.0.retain(|span| span.open || (span.to >= from && span.to > span.from));
        self.0.push(Span { read, from, to: from, open: true });
    }

    /// Read `read` saw the clipboard at sequence `seq` (the update it heard, the copy it read, its restore): its span reaches at least that far once it ends. Input: the read's number and the sequence.
    pub fn saw(&mut self, read: u64, seq: u32) {
        for span in self.0.iter_mut().filter(|span| span.read == read) {
            span.to = span.to.max(seq);
        }
    }

    /// Read `read` ended: its span closes at the last sequence it saw; other reads' spans are left alone. Input: the read's number.
    pub fn ended(&mut self, read: u64) {
        for span in self.0.iter_mut().filter(|span| span.read == read) {
            span.open = false;
        }
    }

    /// Whether the update at sequence `seq` came from inside any kept read. Input: the number. Return: the answer.
    pub fn covers(&self, seq: u32) -> bool {
        self.0.iter().any(|span| span.covers(seq))
    }

    /// How many spans are kept. Return: the count.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.0.len()
    }
}
