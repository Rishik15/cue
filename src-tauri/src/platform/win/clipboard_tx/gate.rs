//! File: gate.rs
//! Purpose: The one-at-a-time gate of the clipboard coordinator: whoever holds it owns every Cue clipboard write and injected key until it is dropped, and a waiter gives up after a deadline instead of hanging.
//! Contents: Gate — the lock with a deadline (`enter_unless`, whose wait a cancel ends, and `wake` for that cancel); Held — the guard that frees it; Busy — the gate stayed taken or the wait was cancelled.

use crate::lock::{lock, wait_timeout};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// The gate stayed taken for the whole wait.
#[derive(Debug, PartialEq, Eq)]
pub struct Busy;

/// A lock that can be waited on for a bounded time (`std::sync::Mutex` has no timed lock).
pub struct Gate {
    held: Mutex<bool>,
    freed: Condvar,
}

/// Proof that the gate is held; dropping it frees the gate and wakes one waiter.
pub struct Held {
    gate: &'static Gate,
}

impl Gate {
    /// A free gate.
    pub const fn new() -> Gate {
        Gate { held: Mutex::new(false), freed: Condvar::new() }
    }

    /// Takes the gate, waiting at most `within` and only while `stop` says no; a `wake` makes the waiter ask again at once. Input: the longest wait and the cancel question (asked under the gate's lock: atomics only). Returns the guard, or `Busy` when the gate stayed taken or the wait was stopped (the caller asks its own question to tell which).
    pub fn enter_unless(&'static self, within: Duration, stop: &dyn Fn() -> bool) -> Result<Held, Busy> {
        let deadline = Instant::now() + within;
        let mut held = lock(&self.held);
        while *held {
            if stop() {
                return Err(Busy);
            }
            let left = deadline.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()).ok_or(Busy)?;
            held = wait_timeout(&self.freed, held, left);
        }
        *held = true;
        Ok(Held { gate: self })
    }
}

impl Gate {
    /// Wakes every waiter so each asks its cancel question again (a cancel happened).
    pub fn wake(&self) {
        drop(lock(&self.held));
        self.freed.notify_all();
    }
}

impl Drop for Held {
    /// Frees the gate and wakes every waiter: one that was cancelled leaves, the next takes the gate.
    fn drop(&mut self) {
        *lock(&self.gate.held) = false;
        self.gate.freed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A taken gate refuses a second taker after the deadline, and takes it again once freed.
    #[test]
    fn a_taken_gate_is_busy_until_it_is_freed() {
        static GATE: Gate = Gate::new();
        let first = GATE.enter_unless(Duration::from_millis(10), &|| false).expect("free gate");
        assert_eq!(GATE.enter_unless(Duration::from_millis(20), &|| false).err(), Some(Busy));
        drop(first);
        assert!(GATE.enter_unless(Duration::from_millis(10), &|| false).is_ok());
    }

    /// A waiter whose cancel comes is woken by `wake` and leaves at once, without the gate; the holder is untouched.
    #[test]
    fn a_cancelled_waiter_leaves_at_once() {
        use std::sync::atomic::{AtomicBool, Ordering};
        static GATE: Gate = Gate::new();
        static STOP: AtomicBool = AtomicBool::new(false);
        let first = GATE.enter_unless(Duration::from_millis(10), &|| false).expect("free gate");
        let start = Instant::now();
        let waiter = std::thread::spawn(|| GATE.enter_unless(Duration::from_secs(5), &|| STOP.load(Ordering::Acquire)).is_err());
        std::thread::sleep(Duration::from_millis(30));
        STOP.store(true, Ordering::Release);
        GATE.wake();
        assert!(waiter.join().expect("waiter ran"));
        assert!(start.elapsed() < Duration::from_secs(1));
        drop(first);
    }

    /// A waiter is woken by the release and does not wait for its whole deadline.
    #[test]
    fn a_waiter_gets_the_gate_when_it_is_freed() {
        static GATE: Gate = Gate::new();
        let first = GATE.enter_unless(Duration::from_millis(10), &|| false).expect("free gate");
        let waiter = std::thread::spawn(|| GATE.enter_unless(Duration::from_secs(5), &|| false).is_ok());
        std::thread::sleep(Duration::from_millis(30));
        drop(first);
        assert!(waiter.join().expect("waiter ran"));
    }
}
