//! File: surface/process.rs
//! Purpose: One live window process as the parent holds it: started inside Cue's job, connected over a private pipe, asked without blocking, and gone for certain however it ends.
//! Contents: Held / Hold — the child and its pipe while it lives, with why it was ended; Process — the owner's hold on one (new / ask / fail / allow_front / leave; dropping it ends the child); live / serve / finish — its thread's whole work.

use std::io;
use std::process::{Command, ExitStatus};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cue_platform::{random_key, PipeEnd, PipeServer, TiedChild};
use cue_runtime::lock::lock;
use cue_runtime::log::note;

use super::wire::{encode, write, Reader, MAX_QUEUED};
use super::{Ask, Told, CONNECT, FIRST, GRACE, PIPE, REAP};
use crate::child::{pipe_thread, reap};
use crate::queue::{outbox, Inbox, Outbox};

/// The child, a hold on its pipe once it connected, and why it was ended, once it was.
#[derive(Default)]
pub struct Held {
    pub process: Option<TiedChild>,
    pipe: Option<PipeEnd>,
    why: Option<Result<(), String>>,
}

/// The child, reachable by every thread that may end it; the lock is never held across a wait.
#[derive(Default)]
pub struct Hold(pub Mutex<Held>);

impl Hold {
    /// Ends the process: the child is told to end, now or as soon as it has started, and its pipe is cut, so its threads stop waiting for a child that does not end. Input: why (the first reason stays): Ok when Cue ends it.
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

    /// Keeps the child just started; when it was ended meanwhile the child is told to end.
    fn keep(&self, mut process: TiedChild) {
        let mut held = lock(&self.0);
        if held.why.is_some() {
            process.terminate();
        }
        held.process = Some(process);
    }

    /// Keeps a hold on the pipe of the child that connected; when it was ended meanwhile the pipe is cut.
    fn connected(&self, pipe: PipeEnd) {
        let mut held = lock(&self.0);
        if held.why.is_some() {
            pipe.cut();
        }
        held.pipe = Some(pipe);
    }

    /// Why the process was ended, None while nobody has ended it.
    fn why(&self) -> Option<Result<(), String>> {
        lock(&self.0).why.clone()
    }

    /// Lets go of the pipe and takes the child to reap it.
    fn take(&self) -> Option<TiedChild> {
        let mut held = lock(&self.0);
        held.pipe = None;
        held.process.take()
    }
}

/// A live window process; dropping it ends the child without waiting (its thread reaps it).
pub struct Process {
    out: Outbox<Vec<u8>>,
    pub hold: Arc<Hold>,
}

impl Drop for Process {
    /// Ends the child.
    fn drop(&mut self) {
        self.hold.end(Ok(()));
    }
}

impl Process {
    /// A process not started yet, its go-ahead queued. Return: it, and the writer's end of its queue for `live`.
    pub fn new() -> (Process, Inbox<Vec<u8>>) {
        let (out, inbox) = outbox(MAX_QUEUED, Vec::len);
        let process = Process { out, hold: Arc::default() };
        process.ask(0, &Ask::Open);
        (process, inbox)
    }

    /// Queues a message for the child without blocking; when it cannot be queued (the child reads too slowly, or no longer) the process is ended. Inputs: the generation it is about (0: the process) and the message.
    pub fn ask(&self, id: u64, message: &Ask) {
        let queued = encode(id, message)
            .map_err(|e| e.to_string())
            .and_then(|frame| self.out.send(frame).map_err(|refused| format!("its queue is {refused:?}")));
        if let Err(why) = queued {
            self.fail(why);
        }
    }

    /// Ends the process as failed. Input: why.
    pub fn fail(&self, why: String) {
        self.hold.end(Err(why));
    }

    /// Lets the child bring its window to the front; a refusal is only logged, as the child then still asks Windows itself.
    pub fn allow_front(&self) {
        let allowed = lock(&self.hold.0).process.as_ref().map(|process| cue_platform::allow_foreground(process.id()));
        if let Some(Err(e)) = allowed {
            note(&format!("surface: its process was not given the foreground: {e}"));
        }
    }

    /// Has the child end, which is then no failure. Input: whether it runs its app, so it is asked to finish first; otherwise it has nothing to finish and is ended now.
    pub fn leave(&self, ready: bool) {
        if !ready {
            return self.hold.end(Ok(()));
        }
        lock(&self.hold.0).why.get_or_insert(Ok(()));
        self.ask(0, &Ask::Quit);
    }
}

/// The life of a process, on a thread of its own: serves it, ends it when that failed, then makes sure it is gone: one that ends unasked or was asked to quit gets `GRACE` to finish, a failed one none. Inputs: the child's command, the writer's end of its queue, its hold and the handler of its messages (the first is the process's own `Told::Ready`). Return: Ok when Cue ended it, otherwise why it died.
pub fn live(command: Command, inbox: Inbox<Vec<u8>>, hold: &Arc<Hold>, on: impl FnMut(u64, Told)) -> Result<(), String> {
    let served = serve(command, inbox, hold, on);
    if served.is_err() {
        hold.end(served);
    }
    let grace = if matches!(hold.why(), Some(Err(_))) { Duration::ZERO } else { GRACE };
    let status = hold.take().map(|process| reap(process, grace, REAP));
    finish(status, hold.why())
}

/// How a process ended. Inputs: the child's end (None: it never started; Some(None): it is still there) and why it was ended, if it was. Return: Ok when Cue ended it, otherwise the first thing that went wrong; a child that ends unasked failed, however good its exit code.
fn finish(status: Option<Option<ExitStatus>>, why: Option<Result<(), String>>) -> Result<(), String> {
    match (status, why) {
        (Some(None), _) => Err("its process did not end".into()),
        (_, Some(why)) => why,
        (Some(Some(status)), None) => Err(format!("its process ended early ({status})")),
        (None, None) => Err("its process never started".into()),
    }
}

/// Starts the child inside Cue's job, connects and hands its messages on until the pipe closes. Inputs: as `live`. Return: Ok when the child closed the pipe, otherwise what went wrong.
fn serve(mut command: Command, inbox: Inbox<Vec<u8>>, hold: &Arc<Hold>, mut on: impl FnMut(u64, Told)) -> Result<(), String> {
    let key = random_key()?;
    let server = PipeServer::create(&key).map_err(|e| format!("its pipe could not be made: {e}"))?;
    command.env(PIPE, &key);
    if hold.why().is_some() {
        return Ok(());
    }
    let process = TiedChild::start(&mut command).map_err(|e| format!("its process did not start: {e}"))?;
    let (pid, exit) = (process.id(), process.exit());
    hold.keep(process);
    let exit = exit.map_err(|e| format!("its process cannot be watched: {e}"))?;
    let end = server.accept(&exit, pid, CONNECT).map_err(|e| format!("its process did not connect: {e}"))?;
    let mut writer = end.other().map_err(|e| format!("its pipe cannot be written: {e}"))?;
    hold.connected(end.other().map_err(|e| format!("its pipe cannot be cut: {e}"))?);
    let deaf = hold.clone();
    let stopped = move |e| deaf.end(Err(format!("its process stopped reading: {e}")));
    let send = move || inbox.write_all(|frame| write(&mut writer, frame), stopped);
    pipe_thread("surface-tx", send).map_err(|e| format!("its writer did not start: {e}"))?;
    let failed = |e: io::Error| format!("its messages failed: {e}");
    let mut reader = Reader::new(end);
    match reader.next(Some(FIRST)).map_err(failed)? {
        Some((0, Told::Ready)) => on(0, Told::Ready),
        Some(_) => return Err("its messages failed: one before it was ready".into()),
        None => return Ok(()),
    }
    reader.listen(on).map_err(failed)
}
