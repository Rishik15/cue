//! File: surface/child.rs
//! Purpose: The child's side of a surface: watch the parent from the first moment, learn that the window may show, tell the parent about it, and end with the parent whatever the rest of the process is doing.
//! Contents: attach — connect and start the watch; Attached — a watched process without its go-ahead yet (join); watch — the watching thread; Peer — the way back to the parent (tell).

use std::io;
use std::sync::mpsc::{channel, Receiver, Sender};

use cue_platform::{end_self, PipeEnd};
use cue_runtime::log::note;

use super::wire::{encode, write, Reader, MAX_QUEUED};
use super::{Ask, Told, FIRST, PIPE};
use crate::child::pipe_thread;
use crate::queue::{outbox, Outbox};

/// A process that ends with its parent and has yet to hear that its window may show.
pub struct Attached {
    writer: PipeEnd,
    opened: Receiver<u64>,
}

/// The way back to the parent.
pub struct Peer {
    id: u64,
    out: Outbox<Vec<u8>>,
}

/// Connects to the parent that started this process; from then on this process ends when the pipe does. It must be the first thing the process does: a parent that dies before it tied this process to itself leaves only this watch to end it, whatever stalls later, and one that has died already has no pipe to connect to. Return: the attached process, or why it has no surface: it was not started by Cue, or Cue is gone.
pub fn attach() -> Result<Attached, String> {
    let key = std::env::var(PIPE).map_err(|_| "only Cue starts a window's process")?;
    let end = PipeEnd::to_parent(&key).map_err(|e| format!("no pipe to Cue: {e}"))?;
    let writer = end.other().map_err(|e| e.to_string())?;
    let (go, opened) = channel();
    pipe_thread("surface-rx", move || {
        let ended = watch(Reader::new(end), &go);
        if let Err(e) = &ended {
            note(&format!("surface: lost Cue: {e}"));
        }
        end_self(i32::from(ended.is_err()))
    })
    .map_err(|e| e.to_string())?;
    Ok(Attached { writer, opened })
}

/// Reads the pipe until it ends. Inputs: its reader and where the surface's generation goes once the parent says the window may show (`Ask::Open`, which carries it). Return: Ok when the parent closed an open surface, otherwise what went wrong.
fn watch(mut reader: Reader, go: &Sender<u64>) -> io::Result<()> {
    let (id, Ask::Open) = reader.next(Some(FIRST))?.ok_or(io::ErrorKind::UnexpectedEof)?;
    let _ = go.send(id);
    reader.listen(id, None, |Ask::Open| note(&format!("surface: {id} is open already")))
}

impl Attached {
    /// Waits until the parent says the window may show; the watch bounds the wait by ending the process. Return: the way back to the parent, or why its writer could not start.
    pub fn join(self) -> Result<Peer, String> {
        let Attached { mut writer, opened } = self;
        let id = opened.recv().map_err(|_| "Cue is gone")?;
        let (out, inbox) = outbox(MAX_QUEUED, Vec::len);
        pipe_thread("surface-tx", move || inbox.write_all(|frame| write(&mut writer, frame), |_| end_self(1)))
            .map_err(|e| e.to_string())?;
        Ok(Peer { id, out })
    }
}

impl Peer {
    /// Queues a message for the parent without blocking; a parent that cannot be told is gone or stuck, so this process ends. Input: the message.
    pub fn tell(&self, message: &Told) {
        let queued = encode(self.id, message).is_ok_and(|frame| self.out.send(frame).is_ok());
        if !queued {
            note(&format!("surface: {} could not tell Cue", self.id));
            end_self(1);
        }
    }
}
