//! File: surface/starts.rs
//! Purpose: When the window process may be started again, so one that keeps failing never becomes a crash loop: a failure is answered by a new start at once, but after `QUICK` failures in a row only a request starts it, at most once per `PAUSE`. Pure: the caller gives the time, and nothing waits or wakes for it.
//! Contents: QUICK / STEADY / PAUSE — the limits; Starts — the failures so far (begin / worked / ended); tests.

use std::time::{Duration, Instant};

/// How many failures in a row stop the starts nobody asked for.
const QUICK: u32 = 3;
/// A process that lived this long did not fail at its start, so its end is the first failure again.
const STEADY: Duration = Duration::from_secs(60);
/// The least time between two requested starts once it has failed `QUICK` times in a row.
const PAUSE: Duration = Duration::from_secs(10);

/// The failures in a row and the last start.
#[derive(Default)]
pub struct Starts {
    failed: u32,
    begun: Option<Instant>,
}

impl Starts {
    /// No start yet.
    pub const fn new() -> Self {
        Starts { failed: 0, begun: None }
    }

    /// Asks for a start. Input: the time. Return: whether it may be made, which then counts as the last one.
    pub fn begin(&mut self, now: Instant) -> bool {
        let early = self.begun.is_some_and(|at| now.duration_since(at) < PAUSE);
        let may = self.failed < QUICK || !early;
        if may {
            self.begun = Some(now);
        }
        may
    }

    /// The process showed a window, so it works: earlier failures no longer count.
    pub fn worked(&mut self) {
        self.failed = 0;
    }

    /// The process is gone though nobody asked it to end. Input: the time. Return: whether to start it again at once.
    pub fn ended(&mut self, now: Instant) -> bool {
        let steady = self.begun.is_some_and(|at| now.duration_since(at) >= STEADY);
        self.failed = if steady { 1 } else { self.failed + 1 };
        self.failed < QUICK
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, Instant, Starts, PAUSE, QUICK, STEADY};

    /// A process that always fails is started `QUICK` times, then only on request and never sooner than the pause.
    #[test]
    fn a_crash_loop_is_bounded() {
        let (mut starts, mut now, mut made) = (Starts::new(), Instant::now(), 0);
        loop {
            assert!(starts.begin(now));
            made += 1;
            now += Duration::from_millis(5);
            if !starts.ended(now) {
                break;
            }
        }
        assert_eq!(made, QUICK);
        assert!(!starts.begin(now), "a request right after is refused");
        now += PAUSE;
        assert!(starts.begin(now));
        assert!(!starts.ended(now), "one requested start, no new loop");
        assert!(!starts.begin(now));
    }

    /// A process that showed a window, or lived long, starts the count again.
    #[test]
    fn a_process_that_worked_is_started_again() {
        let (mut starts, mut now) = (Starts::new(), Instant::now());
        for _ in 0..3 * QUICK {
            assert!(starts.begin(now));
            starts.worked();
            assert!(starts.ended(now));
        }
        for _ in 0..3 * QUICK {
            assert!(starts.begin(now));
            now += STEADY;
            assert!(starts.ended(now));
        }
    }
}
