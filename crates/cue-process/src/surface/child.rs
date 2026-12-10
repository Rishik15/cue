//! File: surface/child.rs
//! Purpose: The child's side of a surface: connect to the parent, learn that the window may show, tell the parent about it, and end with the parent whatever the window is doing.
//! Contents: Peer — the way back to the parent (tell); join — connect and wait for the go-ahead.

use cue_platform::{end_self, PipeEnd};
use cue_runtime::log::note;

use super::wire::{encode, write, Reader, MAX_QUEUED};
use super::{Ask, Told, FIRST, PIPE};
use crate::child::pipe_thread;
use crate::queue::{outbox, Outbox};

/// The way back to the parent.
pub struct Peer {
    id: u64,
    out: Outbox<Vec<u8>>,
}

/// Connects to the parent that started this process and waits until it says the window may show (`Ask::Open`, which carries the surface's generation). From then on this process ends when the pipe does. Return: the way back to the parent, or why this process has no surface: it was not started by Cue, or Cue is gone.
pub fn join() -> Result<Peer, String> {
    let key = std::env::var(PIPE).map_err(|_| "only Cue starts a window's process")?;
    let end = PipeEnd::to_parent(&key).map_err(|e| format!("no pipe to Cue: {e}"))?;
    let mut writer = end.other().map_err(|e| e.to_string())?;
    let mut reader = Reader::new(end);
    let first = reader.next(Some(FIRST)).map_err(|e| format!("no word from Cue: {e}"))?;
    let (id, Ask::Open) = first.ok_or("Cue closed the pipe")?;
    let (out, inbox) = outbox(MAX_QUEUED, Vec::len);
    pipe_thread("surface-tx", move || inbox.write_all(|frame| write(&mut writer, frame), |_| end_self(1))).map_err(|e| e.to_string())?;
    pipe_thread("surface-rx", move || {
        let ended = reader.listen(id, None, |Ask::Open| note(&format!("surface: {id} is open already")));
        if let Err(e) = &ended {
            note(&format!("surface: {id} lost Cue: {e}"));
        }
        end_self(i32::from(ended.is_err()))
    })
    .map_err(|e| e.to_string())?;
    Ok(Peer { id, out })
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
