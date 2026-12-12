//! File: queue.rs
//! Purpose: The bounded queue between a caller that must never block and the thread that writes to a child's pipe.
//! Contents: Refused — why an item was not queued; Queue — the bound; outbox — make both ends; Outbox — the sender's end; Inbox — the writer thread's end (`write_all`); tests.

use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

/// Why an item was not queued.
#[derive(Debug, PartialEq)]
pub enum Refused {
    /// The writer queue is full: the other side is not reading.
    Full,
    /// The writer thread has ended: the pipe is closed or broke, and nothing queued will ever be written.
    Gone,
}

/// How much waits in the writer queue, with the bound on it.
struct Queue {
    waiting: AtomicUsize,
    max: usize,
}

impl Queue {
    /// An empty queue that admits at most `max`.
    fn new(max: usize) -> Self {
        Queue { waiting: AtomicUsize::new(0), max }
    }

    /// Counts `n` more queued. Returns Full, counting nothing, when that would pass the bound.
    fn admit(&self, n: usize) -> Result<(), Refused> {
        self.waiting
            .try_update(Ordering::AcqRel, Ordering::Acquire, |w| w.checked_add(n).filter(|&t| t <= self.max))
            .map(|_| ())
            .map_err(|_| Refused::Full)
    }

    /// Counts `n` as written.
    fn written(&self, n: usize) {
        self.waiting.fetch_sub(n, Ordering::AcqRel);
    }
}

/// The sender's end: queues without blocking.
pub struct Outbox<T> {
    tx: Sender<T>,
    queue: Arc<Queue>,
    size: fn(&T) -> usize,
}

/// The writer thread's end.
pub struct Inbox<T> {
    rx: Receiver<T>,
    queue: Arc<Queue>,
    size: fn(&T) -> usize,
}

/// Makes a queue. Inputs: the most it holds and how much one item counts. Return: its two ends.
pub fn outbox<T>(max: usize, size: fn(&T) -> usize) -> (Outbox<T>, Inbox<T>) {
    let (tx, rx) = mpsc::channel();
    let queue = Arc::new(Queue::new(max));
    (Outbox { tx, queue: queue.clone(), size }, Inbox { rx, queue, size })
}

impl<T> Outbox<T> {
    /// Queues an item without blocking. Input: the item. Returns Full, sending nothing, when what already waits is over the limit, and Gone when the writer has ended (it reported that itself; the item is not left counted).
    pub fn send(&self, item: T) -> Result<(), Refused> {
        let n = (self.size)(&item);
        self.queue.admit(n)?;
        if self.tx.send(item).is_err() {
            self.queue.written(n);
            return Err(Refused::Gone);
        }
        Ok(())
    }
}

impl<T> Inbox<T> {
    /// The writer thread's loop: writes each queued item until the queue closes or a write fails; a failed write means the other side no longer reads (its own pipe to us may still be open, so the reader would not notice), so `on_broken` is told why at once. Inputs: the write and the callback.
    pub fn write_all(&self, mut write: impl FnMut(&T) -> io::Result<()>, on_broken: impl FnOnce(io::Error)) {
        while let Ok(item) = self.rx.recv() {
            let written = write(&item);
            self.queue.written((self.size)(&item));
            if let Err(e) = written {
                return on_broken(e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A write that fails (the other side stopped reading) is told once and ends the writer, and what it will never write is not left counted.
    #[test]
    fn a_broken_pipe_is_reported_and_stops_the_writer() {
        let (out, inbox) = outbox::<Vec<u8>>(1000, Vec::len);
        out.send(vec![0; 10]).unwrap();
        out.send(vec![0; 10]).unwrap();
        let told = std::cell::Cell::new(0);
        inbox.write_all(|_| Err(io::ErrorKind::BrokenPipe.into()), |_| told.set(told.get() + 1));
        assert_eq!(told.get(), 1);
        assert_eq!(out.queue.waiting.load(Ordering::Acquire), 10, "the failed item is no longer counted");
        drop(inbox);
        assert_eq!(out.send(vec![0; 10]), Err(Refused::Gone));
        assert!(out.queue.admit(990).is_ok(), "nor is one refused as gone");
    }

    /// The queue admits up to its bound, refuses the piece that would pass it without counting it, and admits again once the writer caught up.
    #[test]
    fn a_full_writer_queue_overloads_without_counting_the_refused_item() {
        let queue = Queue::new(100);
        assert!(queue.admit(60).is_ok());
        assert!(queue.admit(40).is_ok(), "exactly the bound fits");
        assert_eq!(queue.admit(1), Err(Refused::Full));
        queue.written(60);
        assert!(queue.admit(60).is_ok());
        assert_eq!(queue.admit(1), Err(Refused::Full));
    }

    /// Senders racing for the last places never admit past the bound together.
    #[test]
    fn competing_senders_never_pass_the_bound() {
        const SENDERS: usize = 8;
        for _ in 0..200 {
            let queue = Queue::new(SENDERS / 2);
            let start = std::sync::Barrier::new(SENDERS);
            let admitted: usize = std::thread::scope(|s| {
                let racers: Vec<_> = (0..SENDERS)
                    .map(|_| {
                        s.spawn(|| {
                            start.wait();
                            (0..4).filter(|_| queue.admit(1).is_ok()).count()
                        })
                    })
                    .collect();
                racers.into_iter().map(|r| r.join().unwrap()).sum()
            });
            assert_eq!(admitted, SENDERS / 2);
            assert_eq!(queue.waiting.load(Ordering::Acquire), SENDERS / 2);
        }
    }

    /// A size so large that adding it would overflow is refused as Full and counts nothing.
    #[test]
    fn an_overflowing_admit_is_full_and_counts_nothing() {
        let queue = Queue::new(100);
        assert!(queue.admit(10).is_ok());
        assert_eq!(queue.admit(usize::MAX - 5), Err(Refused::Full));
        assert_eq!(queue.waiting.load(Ordering::Acquire), 10);
    }
}
