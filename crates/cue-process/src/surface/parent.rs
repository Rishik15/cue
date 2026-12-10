//! File: surface/parent.rs
//! Purpose: The parent's side of a surface: start the child, tie it to Cue, connect, hand its messages on, and leave no process behind however it ends. Nothing here blocks the caller: each surface has one thread that starts the child and reads its pipe, and one that writes.
//! Contents: Update — what the owner is told; Held / Hold — the child and its pipe while its surface lives, with why it was ended; Surface — one surface (open / ask; dropping it ends the child); run / finish / serve — its thread; Surfaces — the one surface up, under its generation (open / close).

use std::io;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cue_platform::{random_key, PipeEnd, PipeServer};
use cue_runtime::lock::lock;
use cue_runtime::log::note;

use super::wire::{encode, write, Reader, MAX_QUEUED};
use super::{Ask, Role, Told, CONNECT, FIRST, GRACE, PIPE, REAP};
use crate::child::{pipe_thread, Process};
use crate::queue::{outbox, Inbox, Outbox};

/// What the owner of a surface is told, on the surface's thread.
#[derive(Debug, PartialEq)]
pub enum Update {
    /// A message of the child.
    Told(Told),
    /// The surface is over and its process gone: Ok when its window closed or Cue closed it, otherwise why it failed. Always the last.
    Ended(Result<(), String>),
}

/// The child of a surface, a hold on its pipe once it connected, and why the surface was ended, once it was.
#[derive(Default)]
struct Held {
    process: Option<Process>,
    pipe: Option<PipeEnd>,
    why: Option<Result<(), String>>,
}

/// The child of a surface, reachable by every thread that may end it; the lock is never held across a wait.
#[derive(Default)]
struct Hold(Mutex<Held>);

impl Hold {
    /// Ends the surface: the child is told to end, now or as soon as it has started, and its pipe is cut, so its threads stop waiting for a child that does not end. Input: why (the first reason stays): Ok when Cue closes it.
    fn end(&self, why: Result<(), String>) {
        let mut held = lock(&self.0);
        held.why.get_or_insert(why);
        if let Some(process) = &mut held.process {
            process.terminate();
        }
        if let Some(pipe) = &held.pipe {
            pipe.cut();
        }
    }

    /// Keeps the child just started; when the surface was ended meanwhile the child is told to end.
    fn keep(&self, mut process: Process) {
        let mut held = lock(&self.0);
        if held.why.is_some() {
            process.terminate();
        }
        held.process = Some(process);
    }

    /// Keeps a hold on the pipe of the child that connected; when the surface was ended meanwhile the pipe is cut.
    fn connected(&self, pipe: PipeEnd) {
        let mut held = lock(&self.0);
        if held.why.is_some() {
            pipe.cut();
        }
        held.pipe = Some(pipe);
    }

    /// Why the surface was ended, None while nobody has ended it.
    fn why(&self) -> Option<Result<(), String>> {
        lock(&self.0).why.clone()
    }

    /// Lets go of the pipe and takes the child to reap it.
    fn take(&self) -> Option<Process> {
        let mut held = lock(&self.0);
        held.pipe = None;
        held.process.take()
    }
}

/// One surface; dropping it ends its child without waiting (its thread reaps it).
struct Surface {
    id: u64,
    out: Outbox<Vec<u8>>,
    hold: Arc<Hold>,
}

impl Drop for Surface {
    /// Ends the child.
    fn drop(&mut self) {
        self.hold.end(Ok(()));
    }
}

impl Surface {
    /// Starts surface `id` on its own thread. Inputs: the child's command, the generation and the owner's handler, called on that thread. Return: the surface, or why its thread could not start.
    fn open(command: Command, id: u64, on: impl Fn(Update) + Send + 'static) -> io::Result<Surface> {
        let (out, inbox) = outbox(MAX_QUEUED, Vec::len);
        let surface = Surface { id, out, hold: Arc::default() };
        surface.ask(&Ask::Open);
        let hold = surface.hold.clone();
        pipe_thread("surface-rx", move || on(Update::Ended(run(command, id, inbox, &hold, &on))))?;
        Ok(surface)
    }

    /// Queues a message for the child without blocking; when it cannot be queued (the child reads too slowly, or no longer) the surface is ended. Input: the message.
    fn ask(&self, message: &Ask) {
        let queued = encode(self.id, message)
            .map_err(|e| e.to_string())
            .and_then(|frame| self.out.send(frame).map_err(|refused| format!("its queue is {refused:?}")));
        if let Err(why) = queued {
            self.hold.end(Err(why));
        }
    }
}

/// A surface's thread: serves it, ends it when that failed, then makes sure its process is gone. Inputs: as `Surface::open`, the writer's end of its queue and its child. Return: how it ended, for `Update::Ended`.
fn run(command: Command, id: u64, inbox: Inbox<Vec<u8>>, hold: &Arc<Hold>, on: &impl Fn(Update)) -> Result<(), String> {
    let mut shown = false;
    let served = serve(command, id, inbox, hold, |told| {
        shown = true;
        on(Update::Told(told));
    });
    if served.is_err() {
        hold.end(served);
    }
    let grace = if hold.why().is_none() { GRACE } else { Duration::ZERO };
    let status = hold.take().map(|process| process.reap(grace, REAP));
    finish(status, shown, hold.why())
}

/// How a surface ended. Inputs: the child's end (None: it never started; Some(None): it is still there), whether its window was up and why the surface was ended, if it was. Return: Ok when the window closed or Cue closed it, otherwise the first thing that went wrong; a good exit code never hides a failure.
fn finish(status: Option<Option<ExitStatus>>, shown: bool, why: Option<Result<(), String>>) -> Result<(), String> {
    match (status, why) {
        (Some(None), _) => Err("its process did not end".into()),
        (_, Some(why)) => why,
        (Some(Some(status)), None) if !(shown && status.success()) => Err(format!("its process ended early ({status})")),
        _ => Ok(()),
    }
}

/// Starts the child, ties it to Cue, connects and hands its messages on until the pipe closes. Between the start and the tie a dying Cue leaves the child untied; it ends by itself then, because the first thing it does is watch the pipe (`child::attach`). Inputs: as `run`, and the handler of a message. Return: Ok when the child closed the pipe, otherwise what went wrong.
fn serve(mut command: Command, id: u64, inbox: Inbox<Vec<u8>>, hold: &Arc<Hold>, on: impl FnMut(Told)) -> Result<(), String> {
    let key = random_key()?;
    let server = PipeServer::create(&key).map_err(|e| format!("its pipe could not be made: {e}"))?;
    command.env(PIPE, &key).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if hold.why().is_some() {
        return Ok(());
    }
    let process = Process::start(&mut command).map_err(|e| format!("its process did not start: {e}"))?;
    let (tied, pid, exit) = (process.tied(), process.id(), process.exit());
    hold.keep(process);
    if !tied {
        return Err("Windows would not tie its process to Cue, so it was stopped".into());
    }
    let exit = exit.map_err(|e| format!("its process cannot be watched: {e}"))?;
    let end = server.accept(&exit, pid, CONNECT).map_err(|e| format!("its process did not connect: {e}"))?;
    let mut writer = end.other().map_err(|e| format!("its pipe cannot be written: {e}"))?;
    hold.connected(end.other().map_err(|e| format!("its pipe cannot be cut: {e}"))?);
    let deaf = hold.clone();
    let stopped = move |e| deaf.end(Err(format!("its process stopped reading: {e}")));
    let send = move || inbox.write_all(|frame| write(&mut writer, frame), stopped);
    pipe_thread("surface-tx", send).map_err(|e| format!("its writer did not start: {e}"))?;
    Reader::new(end).listen(id, Some(FIRST), on).map_err(|e| format!("its messages failed: {e}"))
}

/// The surface up and the generation of the last one opened.
struct Current {
    last: u64,
    up: Option<Surface>,
}

/// The one surface a parent has up; opening another ends it.
pub struct Surfaces(Mutex<Current>);

impl Default for Surfaces {
    /// No surface up.
    fn default() -> Self {
        Self::new()
    }
}

impl Surfaces {
    /// No surface up.
    pub const fn new() -> Self {
        Surfaces(Mutex::new(Current { last: 0, up: None }))
    }

    /// Opens a window of `role` in its own process, this executable started again, ending the one up. It returns at once. Inputs: the role and the owner's handler, told the generation with each update on the surface's thread; once this returns, nothing of a replaced surface reaches its handler. The handler runs while the surfaces are locked, so it only passes the update on and never calls back into them. Return: the generation, or why the surface could not start.
    pub fn open(&'static self, role: Role, on: fn(u64, Update)) -> Result<u64, String> {
        let mut command = Command::new(std::env::current_exe().map_err(|e| e.to_string())?);
        command.args(["--window", role.name()]);
        self.open_command(command, on)
    }

    /// Opens a surface with any command (the seam that lets a test run its own children). Inputs and return: as `open`.
    fn open_command(&'static self, command: Command, on: impl Fn(u64, Update) + Send + 'static) -> Result<u64, String> {
        let mut current = lock(&self.0);
        current.up = None;
        current.last += 1;
        let id = current.last;
        let surface = Surface::open(command, id, move |update| self.update(id, update, &on)).map_err(|e| e.to_string())?;
        current.up = Some(surface);
        Ok(id)
    }

    /// Ends the surface up, if any; its end is still reported.
    pub fn close(&self) {
        lock(&self.0).up = None;
    }

    /// Hands an update on unless a newer surface has replaced its own, forgetting a surface that ended. The lock is held through the handler, so no replacement comes between the check and the delivery. Inputs: the generation, the update and the owner's handler.
    fn update(&self, id: u64, update: Update, on: &impl Fn(u64, Update)) {
        let mut current = lock(&self.0);
        if current.last != id {
            return note(&format!("surface: {id} was replaced, an update of it was dropped"));
        }
        if matches!(update, Update::Ended(_)) {
            current.up = None;
        }
        on(id, update);
    }
}

#[cfg(test)]
mod tests;
