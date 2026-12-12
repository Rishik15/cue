//! File: surface/child.rs
//! Purpose: The child's side: watch the parent from the first moment, learn that the process may go on, hand on what the parent asks of a window it asked for (never of one not asked for yet), tell the parent about it, and end with the parent whatever the rest of the process is doing.
//! Contents: attach — connect and start the watch; Attached — a watched process without its go-ahead yet (join); watch — the watching thread; fits — whether an ask is for a window asked for; Peer — the way back to the parent (tell); tests.

use std::io;
use std::sync::mpsc::{channel, Receiver, Sender};

use cue_platform::{end_self, PipeEnd};
use cue_runtime::log::note;

use super::wire::{encode, write, Reader, MAX_QUEUED};
use super::{Ask, Told, FIRST, PIPE};
use crate::child::pipe_thread;
use crate::frame::invalid;
use crate::queue::{outbox, Outbox};

/// A process that ends with its parent and has yet to hear that it may go on.
pub struct Attached {
    writer: PipeEnd,
    opened: Receiver<()>,
}

/// The way back to the parent.
pub struct Peer(Outbox<Vec<u8>>);

/// Connects to the parent that started this process; from then on this process ends when the pipe does. It must be the first thing the process does: where the OS has no job to tie it to its parent only this watch ends it, whatever stalls later, and a parent that has died already has no pipe to connect to. Input: what is done with every later ask of the parent and the generation it names (0 for `Ask::Quit` and `Ask::Theme`), on the watch's thread, so it only passes it on. Return: the attached process, or why it has no parent: it was not started by Cue, or Cue is gone.
pub fn attach(on: impl Fn(u64, Ask) + Send + 'static) -> Result<Attached, String> {
    let key = std::env::var(PIPE).map_err(|_| "only Cue starts the window process")?;
    let end = PipeEnd::to_parent(&key).map_err(|e| format!("no pipe to Cue: {e}"))?;
    let writer = end.other().map_err(|e| e.to_string())?;
    let (go, opened) = channel();
    pipe_thread("surface-rx", move || {
        let ended = watch(Reader::new(end), &go, on);
        if let Err(e) = &ended {
            note(&format!("surface: lost Cue: {e}"));
        }
        end_self(i32::from(ended.is_err()))
    })
    .map_err(|e| e.to_string())?;
    Ok(Attached { writer, opened })
}

/// Reads the pipe until it ends. Inputs: its reader, what is told that the process may go on (`Ask::Open`), and the handler of every later ask. Return: Ok when the parent closed the pipe, otherwise what went wrong.
fn watch(mut reader: Reader, go: &Sender<()>, on: impl Fn(u64, Ask)) -> io::Result<()> {
    if reader.next(Some(FIRST))?.ok_or(io::ErrorKind::UnexpectedEof)? != (0, Ask::Open) {
        return Err(invalid("a message before the go-ahead"));
    }
    let _ = go.send(());
    let mut wanted = 0;
    reader.listen(|id, ask| {
        if !fits(id, &ask, wanted) {
            return note(&format!("surface: {id} dropped an ask, {wanted} is wanted"));
        }
        wanted = wanted.max(id);
        on(id, ask);
    })
}

/// Whether an ask is for a window asked for: a window is asked for under a new, higher generation, and shown, told or closed under one asked for already (two may be up, a dictionary window beside Settings; the GPUI thread drops one that is gone); the theme and the quit are the process's own. Inputs: the generation it names, the ask and the newest generation. Return: the answer.
fn fits(id: u64, ask: &Ask, wanted: u64) -> bool {
    match ask {
        Ask::Open => false,
        Ask::Prepare => id > wanted,
        Ask::Show(_) | Ask::Setting(..) | Ask::Raise | Ask::Close => id <= wanted && id != 0,
        Ask::Theme(_) | Ask::Quit => id == 0,
    }
}

impl Attached {
    /// Waits until the parent says the process may go on; the watch bounds the wait by ending the process. Return: the way back to the parent, or why its writer could not start.
    pub fn join(self) -> Result<Peer, String> {
        let Attached { mut writer, opened } = self;
        opened.recv().map_err(|_| "Cue is gone")?;
        let (out, inbox) = outbox(MAX_QUEUED, Vec::len);
        pipe_thread("surface-tx", move || inbox.write_all(|frame| write(&mut writer, frame), |_| end_self(1)))
            .map_err(|e| e.to_string())?;
        Ok(Peer(out))
    }
}

impl Peer {
    /// Queues a message for the parent without blocking; a parent that cannot be told is gone or stuck, so this process ends. Inputs: the generation it is about (0: the process) and the message.
    pub fn tell(&self, id: u64, message: &Told) {
        let queued = encode(id, message).is_ok_and(|frame| self.0.send(frame).is_ok());
        if !queued {
            note(&format!("surface: {id} could not tell Cue"));
            end_self(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{fits, Ask};
    use crate::surface::{Theme, View};

    /// With window 5 the newest asked for, a window asked for (an older one too, as Settings stays beside a newer dictionary window) is shown and closed, a newer one is asked for, and the theme and the quit are the process's: an ask about a window never asked for or a second go-ahead changes nothing.
    #[test]
    fn only_windows_asked_for_are_shown_or_closed() {
        let theme = Ask::Theme(Theme { mode: "Dark".into(), family: "default".into(), dark: false });
        for id in 0..=7 {
            assert_eq!(fits(id, &Ask::Show(View::Kit), 5), (1..=5).contains(&id), "show {id}");
            assert_eq!(fits(id, &Ask::Close, 5), (1..=5).contains(&id), "close {id}");
            assert_eq!(fits(id, &Ask::Prepare, 5), id > 5, "prepare {id}");
            assert_eq!(fits(id, &Ask::Quit, 5), id == 0, "quit {id}");
            assert_eq!(fits(id, &theme, 5), id == 0, "theme {id}");
            assert!(!fits(id, &Ask::Open, 5), "open {id}");
        }
        assert!(!fits(0, &Ask::Close, 0) && !fits(0, &Ask::Show(View::Kit), 0), "nothing is wanted yet");
    }
}
