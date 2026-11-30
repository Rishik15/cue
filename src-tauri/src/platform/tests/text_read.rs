//! File: platform/tests/text_read.rs
//! Purpose: The one selection read (`text_read::read`, `grace` and the grace `Barrier`) over a scripted desk: what it returns, which steps it took (a key is sent only on the happy path), when it returns, what a late copy does and how a second read waits for the first read's grace; and the Notes span that keeps Cue's read copies out of a collecting note.
//! Contents: Fake — the scripted desk with its shared step log and clock; BARRIER / go / after / run — a read and its grace on it; the tests, one behaviour each (two reads racing through the grace barrier included).

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::input::Stop;
use crate::platform::read_end::Miss;
use crate::platform::text_read::{grace, in_place, read, Barrier, Clip, Desk, Ended, Spans, Waited};
use crate::platform::{Read, ReadOutcome, Refusal, Target};

/// Milliseconds as a duration.
fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// A desk whose every signal is scripted; it logs each step it is asked to take and keeps a fake clock.
struct Fake {
    start: Instant,
    now: Duration,
    /// Every step taken, in order, shared so it outlives a desk `grace` consumed (its drop logs `dropped`).
    log: Log,
    /// The release: Ok(Some(ms after the press)), Ok(None) for a read already released, or the stop.
    release: Result<Option<u64>, Stop>,
    elevated: bool,
    password: bool,
    busy: bool,
    borrow: Result<(), Refusal>,
    /// How many modifier waits find a key still held right at the send.
    held_at_send: u32,
    unchanged: Result<(), Miss>,
    send: Result<(), String>,
    /// The clipboard update, ms after the send.
    update: Option<u64>,
    /// A second update (a render of the same copy), ms after the send.
    more: Option<u64>,
    /// How many updates a wait already returned (each comes once).
    delivered: usize,
    /// How many clipboard reads find the clipboard busy before one opens.
    clip_busy: u32,
    /// A new read ending the grace, ms after the send.
    ended: Option<u64>,
    clip: Clip,
    /// The foreground window and the clipboard owner's process when the copy is read; when set, the proof is the desk's real rule (`in_place` and an owner in the target's process) instead of `clip.proved`.
    front: Option<(Target, u32)>,
    /// The stop that appears once this step has been taken.
    stop_after: Option<(&'static str, Stop)>,
    sent: Option<Duration>,
    /// The sequence the restore leaves when it put the user's clipboard back; None when it kept a newer copy or failed.
    restored: Option<u32>,
}

impl Fake {
    /// A desk where everything works: released at 120 ms, an update 40 ms after the copy keys, the target's copy proved.
    fn happy() -> Fake {
        Fake {
            start: Instant::now(),
            now: Duration::ZERO,
            log: Log(Arc::default(), Duration::ZERO),
            release: Ok(Some(120)),
            elevated: false,
            password: false,
            busy: false,
            borrow: Ok(()),
            held_at_send: 0,
            unchanged: Ok(()),
            send: Ok(()),
            update: Some(40),
            more: None,
            delivered: 0,
            clip_busy: 0,
            ended: None,
            clip: Clip { proved: true, text: Some("hello".into()), html: Some("<b>hello</b>".into()), too_large: false },
            front: None,
            stop_after: None,
            sent: None,
            restored: Some(77),
        }
    }

    /// Logs a step and moves the clock 1 ms.
    fn step(&mut self, name: &'static str) {
        self.log.0.lock().unwrap().push(name);
        self.now += ms(1);
    }

    /// The scripted stop, once its step was taken.
    fn stop(&self) -> Option<Stop> {
        self.stop_after.filter(|(after, _)| self.steps().contains(after)).map(|(_, stop)| stop)
    }

    /// Whether the copy keys went out.
    fn sent_keys(&self) -> bool {
        self.steps().contains(&"send")
    }

    /// The steps so far.
    fn steps(&self) -> Vec<&'static str> {
        self.log.0.lock().unwrap().clone()
    }
}

/// The step log of one fake desk and how long its drop takes; dropping it (with its desk) logs `dropped` at the end, where the real desk destroys its listener, borrow and owner window.
struct Log(Arc<Mutex<Vec<&'static str>>>, Duration);

impl Drop for Log {
    /// The desk is gone, after its cleanup time.
    fn drop(&mut self) {
        std::thread::sleep(self.1);
        self.0.lock().unwrap().push("dropped");
    }
}

impl Desk for Fake {
    fn now(&self) -> Instant {
        self.start + self.now
    }
    fn released(&mut self) -> Result<Option<Instant>, Stop> {
        self.step("release");
        let at = self.release?;
        if let Some(stop) = self.stop() {
            return Err(stop);
        }
        Ok(at.map(|n| {
            self.now = self.now.max(ms(n));
            self.start + ms(n)
        }))
    }
    fn elevated(&mut self) -> bool {
        self.step("elevated");
        self.elevated
    }
    fn password(&mut self) -> bool {
        self.step("password");
        self.password
    }
    fn admit(&mut self, stoppable: bool) -> Result<(), Option<Stop>> {
        self.step("admit");
        match (self.stop().filter(|_| stoppable), self.busy) {
            (Some(stop), _) => Err(Some(stop)),
            (None, true) => Err(None),
            (None, false) => Ok(()),
        }
    }
    fn leave_menu(&mut self, _released: Option<Instant>) {
        self.step("menu");
    }
    fn borrow(&mut self) -> Result<(), Refusal> {
        self.step("borrow");
        self.borrow.clone()
    }
    fn keys_up(&mut self) -> Result<(), Stop> {
        self.step("keys_up");
        self.stop().map_or(Ok(()), Err)
    }
    fn keys_clear(&mut self) -> bool {
        self.step("keys_clear");
        let clear = self.held_at_send == 0;
        self.held_at_send = self.held_at_send.saturating_sub(1);
        clear
    }
    fn stopped(&mut self) -> Option<Stop> {
        self.stop()
    }
    fn unchanged(&mut self) -> Result<(), Miss> {
        self.step("look");
        self.unchanged
    }
    fn send(&mut self) -> Result<(), String> {
        self.step("send");
        self.sent = Some(self.now);
        self.send.clone()
    }
    fn wait(&mut self, until: Instant, grace: bool) -> Waited {
        self.step(if grace { "grace" } else { "wait" });
        let sent = self.sent.expect("a wait follows the send");
        let until = until - self.start;
        let update = self.update.iter().chain(&self.more).nth(self.delivered).map(|n| sent + ms(*n)).filter(|at| *at <= until);
        let ended = self.ended.map(|n| sent + ms(n)).filter(|at| grace && *at <= until);
        match (update, ended) {
            (Some(at), e) if e.is_none_or(|e| at <= e) => {
                self.now = self.now.max(at);
                self.delivered += 1;
                Waited::Update(self.start + at)
            }
            (_, Some(at)) => {
                self.now = self.now.max(at);
                Waited::Ended
            }
            _ => {
                self.now = until;
                Waited::Timeout
            }
        }
    }
    fn clip(&mut self, late: bool) -> Result<Clip, String> {
        self.step("clip");
        if self.clip_busy > 0 {
            self.clip_busy -= 1;
            return Err("busy".into());
        }
        let Some((front, owner)) = &self.front else { return Ok(self.clip.clone()) };
        let proved = in_place(&target(), front, CUE, late) && *owner == target().pid;
        Ok(Clip { proved, ..self.clip.clone() })
    }
    fn restore(&mut self) -> Option<u32> {
        self.step("restore");
        self.restored
    }
    fn free(&mut self) {
        self.step("free");
    }
}

/// Cue's own process in these tests.
const CUE: u32 = 500;

/// The target every read is for.
fn target() -> Target {
    Target { window: 7, pid: 1, thread: 2, focus: 9, exe: "notepad".into(), ..Target::default() }
}

/// The grace barrier of the tests that do not race reads.
static BARRIER: Barrier = Barrier::new();

/// Runs a read on the fake, pressed at its start. Return: the ended read.
fn go(fake: &mut Fake) -> Ended<'static> {
    let start = fake.start;
    read(fake, &target(), start, &BARRIER)
}

/// Runs the grace of a read on the fake, which it consumes. Return: the late time and the steps.
fn after(fake: Fake, ended: Ended) -> (Option<Duration>, Vec<&'static str>) {
    let log = fake.log.0.clone();
    let late = grace(fake, ended).late;
    let steps = log.lock().unwrap().clone();
    (late, steps)
}

/// Runs a read on the fake. Return: what it found, its outcome, its total and the fake.
fn run(mut fake: Fake) -> (Read, ReadOutcome, Duration, Fake) {
    let ended = go(&mut fake);
    (ended.read, ended.trace.outcome, ended.at - fake.start, fake)
}

/// The happy path, in the spec's order: release, elevated, password, gate, menu, borrow, modifier wait, look, last modifier check, send, wait, read the copy, restore; the text keeps its HTML and target.
#[test]
fn a_proved_copy_is_the_text_with_its_html() {
    let (found, outcome, _, fake) = run(Fake::happy());
    let target = target();
    assert_eq!(found, Read::Text { text: "hello".into(), html: Some("<b>hello</b>".into()), target });
    assert_eq!(outcome, ReadOutcome::Text);
    let order =
        ["release", "elevated", "password", "admit", "menu", "borrow", "keys_up", "look", "keys_clear", "send", "wait", "clip", "restore"];
    assert_eq!(fake.steps(), order);
}

/// An update 299 ms after the copy keys is the text; none by 300 ms is nothing, returned at the deadline with the gate freed.
#[test]
fn the_deadline_is_300_ms_after_the_copy_keys() {
    let (found, _, _, _) = run(Fake { update: Some(299), ..Fake::happy() });
    assert!(matches!(found, Read::Text { .. }));
    let mut fake = Fake { update: Some(301), ..Fake::happy() };
    let ended = go(&mut fake);
    assert_eq!((ended.read, ended.trace.outcome, ended.trace.copy), (Read::Nothing, ReadOutcome::Timeout, None));
    assert_eq!(ended.at - fake.start - fake.sent.unwrap(), ms(300));
    assert_eq!(fake.steps().last(), Some(&"free"));
    assert!(!fake.steps().contains(&"restore"));
}

/// A late update (800 ms after the copy keys) is taken under the gate again, read and restored, and named `late 800`; the read's total stays at the deadline; the desk goes last.
#[test]
fn a_late_copy_is_restored_and_named() {
    let mut fake = Fake { update: Some(800), ..Fake::happy() };
    let ended = go(&mut fake);
    assert_eq!(ended.at - fake.start, fake.sent.unwrap() + ms(300));
    let (late, steps) = after(fake, ended);
    assert_eq!(late, Some(ms(800)));
    assert_eq!(steps[steps.len() - 5..], ["grace", "admit", "clip", "restore", "dropped"]);
}

/// A late update that is not provably the target's is never restored over; past the grace (1 s after the deadline) nothing is waited for.
#[test]
fn a_late_copy_is_restored_only_when_proved() {
    let unproved = Clip { proved: false, ..Fake::happy().clip };
    let mut fake = Fake { update: Some(800), clip: unproved, ..Fake::happy() };
    let ended = go(&mut fake);
    let (late, steps) = after(fake, ended);
    assert!(late == Some(ms(800)) && !steps.contains(&"restore"));
    let mut fake = Fake { update: Some(1301), ..Fake::happy() };
    let ended = go(&mut fake);
    let (late, steps) = after(fake, ended);
    assert!(late.is_none() && steps.ends_with(&["grace", "dropped"]));
}

/// A new read during the grace ends it (a cancel does not: restore wins over cancel); an update that had already come is restored first.
#[test]
fn a_new_read_ends_the_grace() {
    let mut fake = Fake { update: Some(800), ended: Some(500), ..Fake::happy() };
    let ended = go(&mut fake);
    let (late, steps) = after(fake, ended);
    assert!(late.is_none() && steps.ends_with(&["grace", "dropped"]));
    let mut fake = Fake { update: Some(400), ended: Some(500), ..Fake::happy() };
    let ended = go(&mut fake);
    let (late, steps) = after(fake, ended);
    assert!(late == Some(ms(400)) && steps.ends_with(&["restore", "dropped"]));
}

/// A read with text or a refusal has no grace: nothing more is waited for, and it holds no barrier (a new read starts at once).
#[test]
fn only_nothing_has_a_grace() {
    let barrier = Box::leak(Box::new(Barrier::new()));
    let mut fake = Fake::happy();
    let start = fake.start;
    let ended = read(&mut fake, &target(), start, barrier);
    let before = fake.steps().len();
    let (late, steps) = after(fake, ended);
    assert!(late.is_none() && steps.len() == before + 1);
    barrier.begin(|| {});
}

/// Two reads interleaved: a read that found nothing holds the barrier from the moment it returns (before its caller frees the next flow), a second read starting meanwhile wakes the grace, sees it end (`newer`) and waits until the first read's desk is gone; only then does it go on.
#[test]
fn a_new_read_waits_for_the_whole_grace() {
    static RACE: Barrier = Barrier::new();
    let first = RACE.begin(|| {});
    let mut fake = Fake { update: None, ..Fake::happy() };
    fake.log.1 = ms(50);
    let log = fake.log.0.clone();
    let start = fake.start;
    let ended = read(&mut fake, &target(), start, &RACE);
    let second = {
        let log = log.clone();
        std::thread::spawn(move || {
            let wake = log.clone();
            RACE.begin(move || wake.lock().unwrap().push("wake"));
            log.lock().unwrap().push("second reads");
        })
    };
    std::thread::sleep(ms(50));
    assert!(RACE.newer(first));
    let steps = log.lock().unwrap().clone();
    assert!(steps.contains(&"wake") && !steps.contains(&"second reads"), "{steps:?}");
    grace(fake, ended);
    second.join().unwrap();
    let steps = log.lock().unwrap().clone();
    assert_eq!(steps[steps.len() - 3..], ["grace", "dropped", "second reads"]);
}

/// A read already released does not wait for a release (no held time) but still waits for a held modifier before the keys go out.
#[test]
fn an_already_released_read_still_waits_for_a_held_modifier() {
    let (found, _, _, fake) = run(Fake { release: Ok(None), held_at_send: 1, ..Fake::happy() });
    assert!(matches!(found, Read::Text { .. }));
    let steps = fake.steps();
    let send = steps.iter().position(|s| *s == "send").unwrap();
    assert_eq!(steps[6..send], ["keys_up", "look", "keys_clear", "keys_up", "look", "keys_clear"]);
    let mut fake = Fake { release: Ok(None), ..Fake::happy() };
    let ended = go(&mut fake);
    assert_eq!(ended.trace.held, None);
    let mut fake = Fake::happy();
    let ended = go(&mut fake);
    assert_eq!(ended.trace.held, Some(ms(120)));
}

/// Every refusal before the copy keys sends no key and names itself: administrator app, password field (the check answers false for an unknown field, so only true refuses), busy gate, clipboard not borrowed, a clipboard change or a focus move before the send.
#[test]
fn each_pre_send_refusal_sends_no_key() {
    let borrow = Refusal::Borrow("Your clipboard holds data Cue cannot read.".into());
    let cases = [
        (Fake { elevated: true, ..Fake::happy() }, Refusal::Elevated, ReadOutcome::Elevated),
        (Fake { password: true, ..Fake::happy() }, Refusal::Password, ReadOutcome::Password),
        (Fake { busy: true, ..Fake::happy() }, Refusal::Busy, ReadOutcome::Busy),
        (Fake { borrow: Err(borrow.clone()), ..Fake::happy() }, borrow, ReadOutcome::Borrow),
        (Fake { unchanged: Err(Miss::ChangedBeforeSend), ..Fake::happy() }, Refusal::ForeignBeforeSend, ReadOutcome::Foreign),
        (Fake { unchanged: Err(Miss::FocusLeft), ..Fake::happy() }, Refusal::FocusMoved, ReadOutcome::Focus),
    ];
    for (fake, refusal, outcome) in cases {
        let (found, word, _, fake) = run(fake);
        assert_eq!((found, word), (Read::Refused(refusal), outcome));
        assert!(!fake.sent_keys(), "{:?}", fake.steps());
    }
    let (_, _, _, fake) = run(Fake { password: true, ..Fake::happy() });
    assert_eq!(fake.steps(), ["release", "elevated", "password"]);
}

/// A failed send is its own refusal with its own sentence.
#[test]
fn a_failed_send_says_so() {
    let (found, outcome, _, _) = run(Fake { send: Err("SendInput failed".into()), ..Fake::happy() });
    assert_eq!((found, outcome), (Read::Refused(Refusal::SendFailed), ReadOutcome::SendFailed));
    assert_eq!(Refusal::SendFailed.sentence(), Some("Cue could not send the copy keys to the app."));
}

/// An update whose proof fails is unproved, never nothing, and is not restored over; a too-long copy is refused; a copy with no text is nothing.
#[test]
fn a_failed_proof_is_unproved_never_nothing() {
    let (found, outcome, _, fake) = run(Fake { clip: Clip { proved: false, ..Fake::happy().clip }, ..Fake::happy() });
    assert_eq!((found, outcome), (Read::Refused(Refusal::Unproved), ReadOutcome::Unproved));
    assert!(!fake.steps().contains(&"restore"));
    let (found, outcome, _, _) = run(Fake { clip: Clip { too_large: true, text: None, ..Fake::happy().clip }, ..Fake::happy() });
    assert_eq!((found, outcome), (Read::Refused(Refusal::TooLong), ReadOutcome::TooLong));
    let (found, outcome, _, _) = run(Fake { clip: Clip { text: Some(String::new()), ..Fake::happy().clip }, ..Fake::happy() });
    assert_eq!((found, outcome), (Read::Nothing, ReadOutcome::Blank));
}

/// A stop at each stage before the send is `Cancelled` with its reason and no key after it; after the send the copy is still waited for and restored, and the stop decides.
#[test]
fn a_cancel_at_each_stage_sends_nothing_after_it() {
    for after in ["release", "elevated", "password", "admit", "menu", "borrow", "keys_up", "look"] {
        let (found, outcome, _, fake) = run(Fake { stop_after: Some((after, Stop::Escape)), ..Fake::happy() });
        assert_eq!((found, outcome), (Read::Cancelled(Stop::Escape), ReadOutcome::Escape), "{after}");
        assert!(!fake.sent_keys(), "{after}: {:?}", fake.steps());
    }
    let (found, _, _, fake) = run(Fake { release: Err(Stop::Held), ..Fake::happy() });
    assert_eq!(found, Read::Cancelled(Stop::Held));
    assert_eq!(fake.steps(), ["release"]);
    let (found, outcome, _, fake) = run(Fake { stop_after: Some(("send", Stop::Repress)), ..Fake::happy() });
    assert_eq!((found, outcome), (Read::Cancelled(Stop::Repress), ReadOutcome::Repress));
    assert!(fake.steps().ends_with(&["clip", "restore"]));
    let (found, _, _, fake) = run(Fake { stop_after: Some(("send", Stop::Escape)), update: None, ..Fake::happy() });
    assert_eq!(found, Read::Cancelled(Stop::Escape));
    assert_eq!(fake.steps().last(), Some(&"free"));
}

/// Escape after the copy keys, no update by the deadline: the read ends cancelled at the deadline, but its listener and borrowed clipboard stay through the grace, so the target's proved copy at 500 ms is still put back (restore wins over cancel) and the outcome stays the cancel.
#[test]
fn a_cancelled_read_still_restores_a_late_copy() {
    let mut fake = Fake { stop_after: Some(("send", Stop::Escape)), update: Some(500), ..Fake::happy() };
    let ended = go(&mut fake);
    assert_eq!((&ended.read, ended.trace.outcome), (&Read::Cancelled(Stop::Escape), ReadOutcome::Escape));
    assert_eq!(ended.at - fake.start, fake.sent.unwrap() + ms(300));
    assert!(ended.waits_for_late());
    let log = fake.log.0.clone();
    let trace = grace(fake, ended);
    assert_eq!((trace.late, trace.outcome), (Some(ms(500)), ReadOutcome::Escape));
    let steps = log.lock().unwrap().clone();
    assert_eq!(steps[steps.len() - 5..], ["grace", "admit", "clip", "restore", "dropped"]);
}

/// The update came but another program kept the clipboard busy: the read fails at once, with the gate freed and the barrier held, and its grace reads the copy again at the grace's end and puts the user's clipboard back over it when proved.
#[test]
fn a_busy_clipboard_read_is_retried_in_the_grace() {
    let mut fake = Fake { clip_busy: 1, ..Fake::happy() };
    let ended = go(&mut fake);
    assert!(matches!(ended.read, Read::Refused(Refusal::Failed(_))));
    assert_eq!(ended.trace.outcome, ReadOutcome::Error);
    assert!(ended.waits_for_late());
    assert!(fake.steps().ends_with(&["wait", "clip", "free"]));
    let (late, steps) = after(fake, ended);
    assert_eq!(late, None);
    assert_eq!(steps[steps.len() - 5..], ["grace", "admit", "clip", "restore", "dropped"]);
}

/// A render of the same copy (a second update at 600 ms) while the clipboard is still busy is a new try; still busy, the gate is freed and the grace waits on, and the try at its end reads the copy (`late` names the render).
#[test]
fn a_busy_read_tries_again_on_each_update_and_at_the_end() {
    let mut fake = Fake { clip_busy: 2, more: Some(600), ..Fake::happy() };
    let ended = go(&mut fake);
    let (late, steps) = after(fake, ended);
    assert_eq!(late, Some(ms(600)));
    assert_eq!(steps[steps.len() - 9..], ["grace", "admit", "clip", "free", "grace", "admit", "clip", "restore", "dropped"]);
}

/// A clipboard busy through the whole grace is given up at its end: nothing is restored and the desk goes.
#[test]
fn a_clipboard_busy_through_the_grace_is_given_up() {
    let mut fake = Fake { clip_busy: 9, ..Fake::happy() };
    let ended = go(&mut fake);
    let (_, steps) = after(fake, ended);
    assert!(!steps.contains(&"restore"));
    assert_eq!(steps[steps.len() - 5..], ["grace", "admit", "clip", "free", "dropped"]);
}

/// The sentences each refusal shows: a password field and a focus that moved show nothing.
#[test]
fn each_refusal_has_its_sentence() {
    assert_eq!(Refusal::Elevated.sentence(), Some("This app runs as administrator, so Cue cannot read it"));
    assert_eq!(Refusal::Unproved.sentence(), Some("Cue could not tell what was selected, so it used nothing"));
    assert_eq!(Refusal::ForeignBeforeSend.sentence(), Refusal::Unproved.sentence());
    assert_eq!(Refusal::Password.sentence(), None);
    assert_eq!(Refusal::FocusMoved.sentence(), None);
}

/// Notes: a clipboard update inside a read (after the sequence at the copy keys, up to the last one the read saw) is Cue's and skipped; one before it, or after the read ended, is the user's and collected. A read still running covers every later update.
#[test]
fn notes_skip_only_updates_inside_a_read() {
    let mut spans = Spans::new();
    spans.began(1, 10);
    assert!(!spans.covers(10));
    assert!(spans.covers(11) && spans.covers(500));
    spans.saw(1, 12);
    spans.ended(1);
    assert!(spans.covers(11) && spans.covers(12));
    assert!(!spans.covers(10) && !spans.covers(13));
}

/// An earlier read's cleanup that ends after a later read opened its span leaves that span open, so the later read's copy is still kept out of Notes.
#[test]
fn an_earlier_read_never_closes_a_later_span() {
    let mut spans = Spans::new();
    spans.began(1, 10);
    spans.began(2, 20);
    spans.ended(1);
    assert!(spans.covers(21) && spans.covers(400));
}

/// The watcher takes the first read's copy (11); that read restores (12) and ends, and a second read opens its span at 12 before the watcher classifies 11: the copy is still the first read's and stays out of Notes.
#[test]
fn a_delayed_watcher_still_finds_an_earlier_reads_copy() {
    let mut spans = Spans::new();
    spans.began(1, 10);
    spans.saw(1, 11);
    spans.saw(1, 12);
    spans.ended(1);
    spans.began(2, 12);
    assert!(spans.covers(11));
    assert!(spans.covers(12), "the first read's restore");
}

/// A read closes its span at the last sequence it saw (its restore): a user copy that comes after the restore, before the read's cleanup ran, is collected.
#[test]
fn a_copy_after_the_restore_is_the_users() {
    let mut spans = Spans::new();
    spans.began(1, 10);
    spans.saw(1, 12);
    spans.ended(1);
    assert!(!spans.covers(13));
    assert!(!spans.covers(10));
}

/// The read heard its copy's update (11) but another program kept the clipboard busy, so the copy was never read or restored: the span still ends at 11, and the watcher that retries later skips it.
#[test]
fn an_update_heard_but_never_read_stays_the_reads() {
    let mut spans = Spans::new();
    spans.began(1, 10);
    spans.saw(1, 11);
    spans.ended(1);
    assert!(spans.covers(11));
}

/// A read whose restore failed leaves its copy (11) on the clipboard; any number of later reads that changed nothing begin and end at 11, and the watcher that finally captures 11 still finds it inside the first read. The spans stay few.
#[test]
fn a_copy_still_on_the_clipboard_stays_the_reads_after_any_number_of_reads() {
    let mut spans = Spans::new();
    spans.began(1, 10);
    spans.saw(1, 11);
    spans.ended(1);
    for read in 2..=20 {
        spans.began(read, 11);
        spans.ended(read);
    }
    assert!(spans.covers(11));
    assert!(spans.len() <= 2);
}

/// A span the clipboard has moved past is dropped when the next read begins: no capture can show its sequences again.
#[test]
fn spans_the_clipboard_moved_past_are_dropped() {
    let mut spans = Spans::new();
    spans.began(1, 10);
    spans.saw(1, 12);
    spans.ended(1);
    spans.began(2, 13);
    assert!(!spans.covers(11));
    assert_eq!(spans.len(), 1);
}

/// The foreground sign: the target's window always counts; a window of Cue's own process counts only for a late copy (the Search window a lookup opened at the deadline took the foreground); another window, or none, never does.
#[test]
fn only_a_late_copy_may_find_cue_in_front() {
    let cue = Target { window: 99, pid: CUE, thread: 3, ..Target::default() };
    for late in [false, true] {
        assert!(in_place(&target(), &target(), CUE, late));
        assert!(!in_place(&target(), &Target { window: 50, pid: 77, thread: 4, ..Target::default() }, CUE, late));
        assert!(!in_place(&target(), &Target::default(), CUE, late));
    }
    assert!(in_place(&target(), &cue, CUE, true));
    assert!(!in_place(&target(), &cue, CUE, false));
}

/// Nothing by the deadline, then the Search window takes the foreground: the target's late copy (800 ms) is still proved and the user's clipboard is put back. A late update from any other process (the user copying in the Search window, another app) is not restored over, and neither is the target's copy once another app is in front. Cue in front proves nothing for a copy within the deadline.
#[test]
fn a_late_copy_behind_the_search_window_is_restored() {
    let search = Target { window: 99, pid: CUE, thread: 3, ..Target::default() };
    let late = |front: &Target, owner: u32| {
        let mut fake = Fake { update: Some(800), front: Some((front.clone(), owner)), ..Fake::happy() };
        let ended = go(&mut fake);
        after(fake, ended).1
    };
    assert!(late(&search, target().pid).contains(&"restore"));
    assert!(!late(&search, CUE).contains(&"restore"));
    assert!(!late(&search, 77).contains(&"restore"));
    assert!(!late(&Target { window: 50, pid: 77, thread: 4, ..Target::default() }, target().pid).contains(&"restore"));
    let (found, outcome, _, _) = run(Fake { front: Some((search, target().pid)), ..Fake::happy() });
    assert_eq!((found, outcome), (Read::Refused(Refusal::Unproved), ReadOutcome::Unproved));
}

/// Only a read whose restore put the user's clipboard back leaves a baseline a result may later be copied over: a proved read leaves the sequence its restore wrote; an unproved read (a foreign copy, nothing restored), a restore that kept a newer copy and a read that found no copy leave none, so a fallback never overwrites a foreign copy.
#[test]
fn only_a_restored_read_leaves_a_baseline() {
    assert_eq!(go(&mut Fake::happy()).left, Some(77));
    let unproved = Clip { proved: false, ..Fake::happy().clip };
    assert_eq!(go(&mut Fake { clip: unproved, ..Fake::happy() }).left, None);
    assert_eq!(go(&mut Fake { restored: None, ..Fake::happy() }).left, None);
    let mut nothing = Fake { update: None, ..Fake::happy() };
    let ended = go(&mut nothing);
    assert_eq!(ended.left, None);
    drop(after(nothing, ended));
}
