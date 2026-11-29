//! File: platform/tests/read_end.rs
//! Purpose: Each fact a selection read can stop at decides one capture and one outcome word together, and the capture the user sees is the one the read gave before the words existed.
//! Contents: tests of conclude, one per stage of the read; STOPS — each way a read stops with its word; before_send_steps — the pre-send seam over a scripted read (what is sent, and when nothing is); the refused admission, the stopped update wait and the let-go pill.

use std::time::Duration;

use crate::input::Stop;
use crate::platform::read_end::{conclude, Answer, Miss, Seen};
use crate::platform::{Capture, ReadOutcome, Target};

/// The refusal sentence of a capture, or a panic naming what it was instead.
fn refused(capture: &Capture) -> &str {
    match capture {
        Capture::Refused(why) => why,
        _ => panic!("not a refusal"),
    }
}

/// Before anything is sent: a busy clipboard, an administrator app, a password field and a failed setup are refusals with their own words; focus off the target is unknown; a believed empty field is nothing selected; a cancel is cancelled. None has a copy time.
#[test]
fn a_read_stopped_before_the_copy_names_why() {
    let (c, t) = conclude(Seen::ClipboardBusy);
    assert_eq!((refused(&c), t.outcome, t.copy), ("Cue is busy with another clipboard operation. Try again.", ReadOutcome::Busy, None));
    let (c, t) = conclude(Seen::Elevated);
    assert_eq!((refused(&c), t.outcome), ("This app runs as administrator, so Cue cannot read its selection.", ReadOutcome::Elevated));
    let (c, t) = conclude(Seen::Password);
    assert_eq!((refused(&c), t.outcome), ("Cue does not read from password fields.", ReadOutcome::Password));
    let (c, t) = conclude(Seen::Failed("Windows said no".into()));
    assert_eq!((refused(&c), t.outcome), ("Windows said no", ReadOutcome::Error));
    let (c, t) = conclude(Seen::OffTarget);
    assert!(matches!(c, Capture::Unknown) && t.outcome == ReadOutcome::Focus);
    let (c, t) = conclude(Seen::EmptyBelieved);
    assert!(matches!(c, Capture::Empty) && t.outcome == ReadOutcome::Empty);
    for (stop, outcome) in STOPS {
        let (c, t) = conclude(Seen::Stopped(stop));
        assert!(matches!(c, Capture::Cancelled) && t.outcome == outcome && t.copy.is_none() && t.held.is_none());
    }
}

/// Each way a read stops before its result is used, with its outcome word.
const STOPS: [(Stop, ReadOutcome); 4] = [
    (Stop::Escape, ReadOutcome::Escape),
    (Stop::Repress, ReadOutcome::Repress),
    (Stop::Reset, ReadOutcome::Reset),
    (Stop::Held, ReadOutcome::Held),
];

/// A clipboard that cannot be borrowed is refused (`borrow`) unless UI Automation knows the text: then it is used when it came from the target's field and unknown (`focus`) when it came from another.
#[test]
fn an_unborrowed_clipboard_falls_back_to_ui_automation() {
    let (c, t) = conclude(Seen::NotBorrowed { why: "busy".into(), uia: None });
    assert_eq!((refused(&c), t.outcome), ("busy", ReadOutcome::Borrow));
    let (c, t) = conclude(Seen::NotBorrowed { why: "busy".into(), uia: Some(("hi".into(), None)) });
    assert!(matches!(c, Capture::Unknown) && t.outcome == ReadOutcome::Focus);
    let bound = Target { window: 7, ..Target::default() };
    let (c, t) = conclude(Seen::NotBorrowed { why: "busy".into(), uia: Some(("hi".into(), Some(bound))) });
    assert!(matches!(c, Capture::Text(ref x) if x.text == "hi" && x.html.is_none() && x.restored && x.target.window == 7));
    assert_eq!((t.outcome, t.copy), (ReadOutcome::Text, None));
}

/// A copy that never came is told apart by why (a clipboard changed before the send, focus that left, no update by the deadline), while the capture stays nothing selected after an empty field and unknown otherwise.
#[test]
fn a_missing_copy_names_why_and_keeps_its_capture() {
    let cases =
        [(Miss::ChangedBeforeSend, ReadOutcome::Foreign), (Miss::FocusLeft, ReadOutcome::Focus), (Miss::NoUpdate, ReadOutcome::Timeout)];
    for (miss, outcome) in cases {
        let (c, t) = conclude(Seen::NoCopy { miss, said_empty: true });
        assert!(matches!(c, Capture::Empty) && t.outcome == outcome && t.copy.is_none());
        let (c, t) = conclude(Seen::NoCopy { miss, said_empty: false });
        assert!(matches!(c, Capture::Unknown) && t.outcome == outcome);
    }
}

/// A copy that came: unproved is unknown, too long is refused, text is used, an empty copy is nothing selected, and a cancel after it wins over all of them; each keeps the copy time.
#[test]
fn a_copy_that_came_is_judged_with_its_time() {
    let answer = |accepted: bool, text: Option<&str>, too_large: bool, stopped: Option<Stop>| {
        Seen::Copied(Box::new(Answer {
            accepted,
            text: text.map(str::to_string),
            html: Some("<b>hi</b>".into()),
            too_large,
            restored: false,
            bound: Target { window: 9, ..Target::default() },
            took: Duration::from_millis(14),
            stopped,
        }))
    };
    let took = Some(Duration::from_millis(14));
    let (c, t) = conclude(answer(false, Some("hi"), false, None));
    assert!(matches!(c, Capture::Unknown) && (t.outcome, t.copy) == (ReadOutcome::Unproved, took));
    let (c, t) = conclude(answer(true, None, true, None));
    assert_eq!((refused(&c), t.outcome, t.copy), ("The selection is too long.", ReadOutcome::TooLong, took));
    let (c, t) = conclude(answer(true, Some("hi"), false, None));
    assert!(
        matches!(c, Capture::Text(ref x) if x.text == "hi" && x.html.as_deref() == Some("<b>hi</b>") && !x.restored && x.target.window == 9)
    );
    assert_eq!((t.outcome, t.copy), (ReadOutcome::Text, took));
    for text in [None, Some("")] {
        let (c, t) = conclude(answer(true, text, false, None));
        assert!(matches!(c, Capture::Empty) && t.outcome == ReadOutcome::Blank);
    }
    for accepted in [true, false] {
        for (stop, outcome) in STOPS {
            let (c, t) = conclude(answer(accepted, Some("hi"), false, Some(stop)));
            assert!(matches!(c, Capture::Cancelled) && (t.outcome, t.copy) == (outcome, took));
        }
    }
}

/// The pre-send seam over scripted steps: each step is logged, `Ok` is the moment the copy keys go out.
mod before_send_steps {
    use std::cell::{Cell, RefCell};

    use crate::input::Stop;
    use crate::platform::read_end::{before_send, Halted, Miss};

    /// A scripted read: the answers of the modifier check at the send boundary in order, and when a stop comes (the step count at which `stopped` answers).
    struct Script {
        clear: RefCell<Vec<bool>>,
        stop_at: Option<usize>,
        stop: Stop,
        steps: RefCell<Vec<&'static str>>,
        count: Cell<usize>,
    }

    impl Script {
        /// A script with the clear answers and an optional stop after `stop_at` steps.
        fn new(clear: &[bool], stop_at: Option<usize>, stop: Stop) -> Script {
            Script { clear: RefCell::new(clear.to_vec()), stop_at, stop, steps: RefCell::new(Vec::new()), count: Cell::new(0) }
        }

        /// Logs a step and counts it.
        fn step(&self, name: &'static str) {
            self.steps.borrow_mut().push(name);
            self.count.set(self.count.get() + 1);
        }

        /// Whether the stop has come by now.
        fn stopped(&self) -> Option<Stop> {
            self.stop_at.filter(|at| self.count.get() >= *at).map(|_| self.stop)
        }

        /// Runs `before_send` over the script, with `miss` as the look's answer. Return: the result and the steps.
        fn run(&self, miss: Option<Miss>) -> (Result<u8, Halted>, Vec<&'static str>) {
            let result = before_send(
                &|| {
                    self.step("wait-keys");
                    self.stopped().map_or(Ok(()), Err)
                },
                &mut || {
                    self.step("look");
                    miss.map_or(Ok(7), Err)
                },
                &|| {
                    self.step("clear?");
                    let mut answers = self.clear.borrow_mut();
                    if answers.is_empty() {
                        true
                    } else {
                        answers.remove(0)
                    }
                },
                &|| self.stopped(),
            );
            (result, self.steps.borrow().clone())
        }
    }

    /// Keys up and nothing changed: one wait, one look, one last modifier check, then the keys go out.
    #[test]
    fn released_keys_go_straight_to_the_send() {
        let (result, steps) = Script::new(&[true], None, Stop::Escape).run(None);
        assert_eq!(result, Ok(7));
        assert_eq!(steps, ["wait-keys", "look", "clear?"]);
    }

    /// A modifier pressed while the (slow) target look ran is seen at the send boundary: the wait and the look run again before anything is sent.
    #[test]
    fn a_modifier_pressed_during_the_look_holds_the_send_back() {
        let (result, steps) = Script::new(&[false, true], None, Stop::Escape).run(None);
        assert_eq!(result, Ok(7));
        assert_eq!(steps, ["wait-keys", "look", "clear?", "wait-keys", "look", "clear?"]);
    }

    /// Escape, a second press, a reset or the hold limit during the modifier wait, or a stop that comes during the look: nothing is sent, and the reason is kept.
    #[test]
    fn a_stop_before_the_send_sends_nothing() {
        for stop in [Stop::Escape, Stop::Repress, Stop::Reset, Stop::Held] {
            let (result, steps) = Script::new(&[true], Some(0), stop).run(None);
            assert_eq!((result, steps), (Err(Halted::Stopped(stop)), vec!["wait-keys"]));
            let (result, _) = Script::new(&[true], Some(2), stop).run(None);
            assert_eq!(result, Err(Halted::Stopped(stop)));
        }
    }

    /// A clipboard that changed first, or a focus that left, ends the read before the send with that miss.
    #[test]
    fn a_miss_before_the_send_sends_nothing() {
        for miss in [Miss::ChangedBeforeSend, Miss::FocusLeft] {
            let (result, steps) = Script::new(&[true], None, Stop::Escape).run(Some(miss));
            assert_eq!((result, steps), (Err(Halted::Missed(miss)), vec!["wait-keys", "look"]));
        }
    }
}

/// A clipboard gate that refused a read: a stop that came meanwhile names itself (Escape, second press, reset), else it is the busy refusal.
#[test]
fn a_refused_admission_names_its_stop() {
    use crate::platform::read_end::refused_admission;
    for (stop, outcome) in STOPS {
        let (c, t) = conclude(refused_admission(Some(stop)));
        assert!(matches!(c, Capture::Cancelled) && t.outcome == outcome);
    }
    let (c, t) = conclude(refused_admission(None));
    assert_eq!((refused(&c), t.outcome), ("Cue is busy with another clipboard operation. Try again.", ReadOutcome::Busy));
}

/// A copy that never came while the read had stopped is the stop, with its word (the clipboard-update wait after a cancel); without a stop it is the miss.
#[test]
fn a_missing_copy_after_a_stop_is_the_stop() {
    use crate::platform::read_end::missed_or_stopped;
    for (stop, outcome) in STOPS {
        let (c, t) = conclude(missed_or_stopped(Miss::NoUpdate, false, Some(stop)));
        assert!(matches!(c, Capture::Cancelled) && t.outcome == outcome);
    }
    let (c, t) = conclude(missed_or_stopped(Miss::NoUpdate, false, None));
    assert!(matches!(c, Capture::Unknown) && t.outcome == ReadOutcome::Timeout);
}

/// Keys held past the limit are the one stop with a pill: "Let go of the shortcut to use it"; every other outcome shows none from here.
#[test]
fn only_held_keys_show_the_let_go_pill() {
    assert_eq!(ReadOutcome::Held.notice(), Some("Let go of the shortcut to use it"));
    for (_, outcome) in STOPS.iter().filter(|(s, _)| *s != Stop::Held) {
        assert_eq!(outcome.notice(), None);
    }
    assert_eq!(ReadOutcome::Text.notice(), None);
}

/// The menu-bar state at the press, from a worker's sample: a sample begun before the release (or with the keys still down) is believed either way; a worker that sampled only after the release (delayed) cannot tell the user's menu from the shortcut's Alt's, so the menu counts as open and is left alone.
#[test]
fn a_menu_sample_counts_only_from_before_the_release() {
    use crate::platform::read_end::menu_at_press;
    use std::time::Instant;
    let began = Instant::now();
    for sampled in [true, false] {
        assert_eq!(menu_at_press(sampled, began, None), sampled);
        assert_eq!(menu_at_press(sampled, began, Some(began + Duration::from_millis(5))), sampled);
    }
    assert!(menu_at_press(false, began + Duration::from_millis(5), Some(began)), "delayed worker: left alone");
    assert!(menu_at_press(true, began + Duration::from_millis(5), Some(began)));
}
