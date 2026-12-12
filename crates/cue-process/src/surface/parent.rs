//! File: surface/parent.rs
//! Purpose: The parent's side: the one window process kept warm, and the windows it shows, at most one up in each lane (a dictionary window or the Kit, and Settings beside it, as Tauri keeps its settings window apart). Nothing here blocks the caller. The process is started once and again after it died (`starts` bounds that); one that does not answer in time is ended, so a hang is a crash, and the owner always hears what became of its window.
//! Contents: Update — what the owner is told; Lane — where a window lives; Stage — how far a window up is; Up — a window up; Due — an answer the process owes, with its limit; Current — the process and the windows up (stage / set); Surfaces — start / open / raise_or_open / show / tell / close / theme_changed / finish for the owner; launch / run / told / closed / ready / ended — the process's thread; send_theme — give the process the theme it was not told yet; leave / expect / watched — close the window up, and the watchdog.

use std::io;
use std::process::Command;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use cue_runtime::lock::{lock, wait_timeout_while};
use cue_runtime::log::note;

use super::process::{live, Hold, Process};
use super::starts::Starts;
use super::{Ask, Show, Theme, Told, View, FIRST, GRACE};
use crate::child::pipe_thread;
use crate::queue::Inbox;

/// What the owner is told about a window, on the process's thread.
#[derive(Debug, PartialEq)]
pub enum Update {
    /// A message of the child about this window; after `Told::Closed` nothing more comes of it.
    Told(Told),
    /// The process is gone with this window (generation 0: none was up): Ok when Cue quits, otherwise why it died.
    Ended(Result<(), String>),
}

/// Where a window lives: the dictionary's windows and the Kit replace one another; Settings lives beside them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lane {
    Popup,
    Settings,
}

/// How far a window up is: asked for, its process ready for it, asked to show, visible.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    Asked,
    Ready,
    Showing,
    Shown,
}

/// A window up: its generation, lane and stage.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Up {
    id: u64,
    lane: Lane,
    stage: Stage,
}

/// An answer the process owes about a window.
#[derive(Clone, Copy)]
enum Due {
    Ready,
    Shown,
    Closed,
}

impl Due {
    /// How long it may take, and what is said when it does not come. Return: the two.
    fn limit(self) -> (Duration, &'static str) {
        match self {
            Due::Ready => (FIRST, "its process did not get ready for a window in time"),
            Due::Shown => (FIRST, "its window did not show in time"),
            Due::Closed => (GRACE, "its window did not close in time"),
        }
    }
}

/// The process, whether it runs its app yet, its restart policy and whether Cue quits; the theme it was last told; the newest generation given, the windows asked to close that are not gone yet (each with whether another replaced it, so its owner still waits to hear of its end), and the windows up, at most one a lane.
struct Current {
    process: Option<Process>,
    ready: bool,
    starts: Starts,
    quitting: bool,
    theme: Option<Theme>,
    last: u64,
    closing: Vec<(u64, bool)>,
    up: Vec<Up>,
}

impl Current {
    /// Whether window `id` still owes an answer. Inputs: the generation and the answer.
    fn owes(&self, id: u64, due: Due) -> bool {
        match due {
            Due::Ready => self.stage(id) == Some(Stage::Asked),
            Due::Shown => self.stage(id) == Some(Stage::Showing),
            Due::Closed => self.closing.iter().any(|(closing, _)| *closing == id),
        }
    }

    /// How far window `id` is. Input: the generation. Return: its stage, None when it is not up.
    fn stage(&self, id: u64) -> Option<Stage> {
        self.up.iter().find(|up| up.id == id).map(|up| up.stage)
    }

    /// Moves window `id` on to a stage, or forgets it (None). Inputs: the generation and the stage.
    fn set(&mut self, id: u64, stage: Option<Stage>) {
        match (self.up.iter_mut().find(|up| up.id == id), stage) {
            (Some(up), Some(stage)) => up.stage = stage,
            (Some(_), None) => self.up.retain(|up| up.id != id),
            (None, _) => {}
        }
    }

    /// Queues a message for the process, if there is one. Inputs: the generation and the message.
    fn ask(&self, id: u64, message: &Ask) {
        if let Some(process) = &self.process {
            process.ask(id, message);
        }
    }
}

/// Makes the command that starts the window process.
type Start = Box<dyn Fn() -> io::Result<Command> + Send + Sync>;
/// The owner's handler of an update and the generation it is about.
type Handler = Box<dyn Fn(u64, Update) + Send + Sync>;

/// The window process and its windows, the signal that something about them changed, how the process is started, where the theme is read and who is told.
pub struct Surfaces {
    current: Mutex<Current>,
    changed: Condvar,
    command: Start,
    theme: Box<dyn Fn() -> Theme + Send + Sync>,
    on: Handler,
}

impl Surfaces {
    /// No process yet. Inputs: what reads the theme as it is now (called while the surfaces are locked, so the last change read is the last one told; it never calls back into them), and the owner's handler, told the generation with each update. It runs while the surfaces are locked, so no update overtakes another: it only passes the update on and never calls back into them.
    pub fn new(theme: fn() -> Theme, on: fn(u64, Update)) -> Self {
        let command = || {
            let mut command = Command::new(std::env::current_exe()?);
            command.arg("--window");
            Ok(command)
        };
        Self::with(command, theme, on)
    }

    /// Surfaces over any command (the seam that lets a test run its own children). Inputs: what makes the command, and the theme and the handler as `new`.
    fn with(
        command: impl Fn() -> io::Result<Command> + Send + Sync + 'static,
        theme: impl Fn() -> Theme + Send + Sync + 'static,
        on: impl Fn(u64, Update) + Send + Sync + 'static,
    ) -> Self {
        let current = Current {
            process: None,
            ready: false,
            starts: Starts::new(),
            quitting: false,
            theme: None,
            last: 0,
            closing: Vec::new(),
            up: Vec::new(),
        };
        Surfaces {
            current: Mutex::new(current),
            changed: Condvar::new(),
            command: Box::new(command),
            theme: Box::new(theme),
            on: Box::new(on),
        }
    }

    /// Starts the process ahead of the first window, which then only has to be built; it only starts a thread. A failure is logged: the next `open` tries again.
    pub fn start(&'static self) {
        if let Err(e) = self.launch(&mut lock(&self.current)) {
            note(&format!("surface: its process could not be started: {e}"));
        }
    }

    /// Asks for a window in a lane, closing the one up in it (its owner is told once it is gone, or that its process died) and starting the process when it is not there; a window up in the other lane stays. Nothing shows until `show`. It returns at once. Input: the lane. Return: the window's generation, or why its process cannot be started now.
    pub fn open(&'static self, lane: Lane) -> Result<u64, String> {
        self.opened(&mut lock(&self.current), lane)
    }

    /// Brings the window up in a lane to the front, which it may then take, or asks for one when none is up there (`open`); one lock, so two callers never open two. Input: the lane. Return: None when one was up, otherwise as `open`.
    pub fn raise_or_open(&'static self, lane: Lane) -> Result<Option<u64>, String> {
        let mut current = lock(&self.current);
        let Some(id) = current.up.iter().find(|up| up.lane == lane).map(|up| up.id) else {
            return self.opened(&mut current, lane).map(Some);
        };
        if !current.quitting {
            Self::raise(&current, id);
        }
        Ok(None)
    }

    /// `open` on the locked state. Inputs: the state and the lane. Return: as `open`.
    fn opened(&'static self, current: &mut Current, lane: Lane) -> Result<u64, String> {
        self.launch(current)?;
        if let Some(old) = current.up.iter().find(|up| up.lane == lane).map(|up| up.id) {
            self.leave(current, old, true);
        }
        current.last += 1;
        let id = current.last;
        current.up.push(Up { id, lane, stage: Stage::Asked });
        current.ask(id, &Ask::Prepare);
        self.expect(current, id, Due::Ready);
        Ok(id)
    }

    /// Has window `id` built and shown; nothing when it is no longer the one up, was shown already or Cue quits. The process may take the foreground for the Search window, allowed right before the message, as Windows forgets it at the user's next input. Inputs: the generation and what it shows.
    pub fn show(&'static self, id: u64, view: View) {
        let mut current = lock(&self.current);
        if current.quitting || !matches!(current.stage(id), Some(Stage::Asked | Stage::Ready)) {
            return;
        }
        let takes_keys = matches!(view, View::Dictionary(Show { word: None, .. }) | View::Settings(_));
        if let Some(process) = current.process.as_ref().filter(|_| takes_keys) {
            process.allow_front();
        }
        current.set(id, Some(Stage::Showing));
        current.ask(id, &Ask::Show(view));
        self.expect(&current, id, Due::Shown);
    }

    /// Closes window `id` without waiting, shown or not; nothing when it is no longer up. The owner is told nothing more about it. Input: the generation.
    pub fn close(&'static self, id: u64) {
        let mut current = lock(&self.current);
        if current.stage(id).is_some() {
            self.leave(&mut current, id, false);
        }
    }

    /// Tells window `id` something (a saved setting, or to come to the front, which it may then take); nothing when it is no longer up or Cue quits. Inputs: the generation and the message.
    pub fn tell(&'static self, id: u64, message: &Ask) {
        let current = lock(&self.current);
        if current.quitting || current.stage(id).is_none() {
            return;
        }
        if *message == Ask::Raise {
            return Self::raise(&current, id);
        }
        current.ask(id, message);
    }

    /// Lets the process take the foreground, right before it is asked to bring window `id` forward. Inputs: the state and the generation.
    fn raise(current: &Current, id: u64) {
        if let Some(process) = &current.process {
            process.allow_front();
        }
        current.ask(id, &Ask::Raise);
    }

    /// The theme may have changed: the process is told when it did, so the window up repaints and every later one is built in it. It waits for nothing, so any thread may call it.
    pub fn theme_changed(&self) {
        self.send_theme(&mut lock(&self.current));
    }

    /// Tells the process the theme as it is now, unless it was told that one, there is none or Cue quits. Input: the state.
    fn send_theme(&self, current: &mut Current) {
        let theme = (self.theme)();
        if current.process.is_none() || current.quitting || current.theme.as_ref() == Some(&theme) {
            return;
        }
        current.ask(0, &Ask::Theme(theme.clone()));
        current.theme = Some(theme);
    }

    /// Ends the process for good and waits until it is over, so it finishes what it was writing; one that takes over `GRACE` is ended. It blocks: for Cue's quit, off its main thread.
    pub fn finish(&self) {
        let mut current = lock(&self.current);
        current.quitting = true;
        if let Some(process) = &current.process {
            process.leave(current.ready);
        }
        let mut current = wait_timeout_while(&self.changed, current, GRACE, |current| current.process.is_some());
        current.process = None;
    }

    /// Starts the process on its own thread unless it is there, the theme its first message after the go-ahead. Input: the state. Return: why it may not or could not be started; always an error once Cue quits, though the process is still there.
    fn launch(&'static self, current: &mut Current) -> Result<(), String> {
        if current.quitting {
            return Err("Cue is quitting".into());
        }
        if current.process.is_some() {
            return Ok(());
        }
        if !current.starts.begin(Instant::now()) {
            return Err("it keeps failing, so it is left alone for a moment".into());
        }
        let (process, inbox) = Process::new();
        let hold = process.hold.clone();
        pipe_thread("surface-rx", move || self.run(inbox, &hold)).map_err(|e| e.to_string())?;
        (current.process, current.ready, current.theme) = (Some(process), false, None);
        self.send_theme(current);
        Ok(())
    }

    /// The process's thread, from its start to its end. Inputs: the writer's end of its queue and its hold.
    fn run(&'static self, inbox: Inbox<Vec<u8>>, hold: &Arc<Hold>) {
        let lived = (self.command)()
            .map_err(|e| format!("its process cannot be named: {e}"))
            .and_then(|command| live(command, inbox, hold, |id, told| self.told(id, told)));
        self.ended(lived);
    }

    /// The process told something: it runs (generation 0), or something about a window up, which goes to the owner when it is the next thing that window can say; anything else is dropped. Inputs: the generation and the message.
    fn told(&'static self, id: u64, told: Told) {
        let mut current = lock(&self.current);
        if id == 0 && told == Told::Ready && !current.ready {
            return self.ready(&mut current);
        }
        let next = match (current.stage(id), &told) {
            (Some(_), Told::Closed) => None,
            (Some(Stage::Asked), Told::Ready) => Some(Stage::Ready),
            (Some(Stage::Showing), Told::Shown) => Some(Stage::Shown),
            (Some(Stage::Shown), Told::Focused | Told::Set(..)) => Some(Stage::Shown),
            (_, Told::Closed) => return self.closed(&mut current, id),
            _ => return note(&format!("surface: {id} dropped a late message")),
        };
        if told == Told::Shown {
            current.starts.worked();
        }
        current.set(id, next);
        self.changed.notify_all();
        (self.on)(id, Update::Told(told));
    }

    /// A window that was asked to close is gone; the owner of one that was replaced is told, any other closed it itself. Inputs: the state and the generation.
    fn closed(&self, current: &mut Current, id: u64) {
        let Some(at) = current.closing.iter().position(|(closing, _)| *closing == id) else {
            return note(&format!("surface: {id} dropped a late message"));
        };
        let (_, replaced) = current.closing.remove(at);
        self.changed.notify_all();
        note(&format!("surface: {id} is gone"));
        if replaced {
            (self.on)(id, Update::Told(Told::Closed));
        }
    }

    /// The process runs its app: what it was asked meanwhile, closes included, is due from now on. Input: the state.
    fn ready(&'static self, current: &mut Current) {
        current.ready = true;
        note("surface: its process is ready");
        for (id, _) in &current.closing {
            self.expect(current, *id, Due::Closed);
        }
        for up in &current.up {
            match up.stage {
                Stage::Asked => self.expect(current, up.id, Due::Ready),
                Stage::Showing => self.expect(current, up.id, Due::Shown),
                Stage::Ready | Stage::Shown => {}
            }
        }
    }

    /// The process is gone: every window with it, the owner is told of each one up (generation 0 when none was) and of those replaced that were still closing, and it is started again unless Cue quits or it keeps failing. Input: how it ended.
    fn ended(&'static self, how: Result<(), String>) {
        let mut current = lock(&self.current);
        (current.process, current.ready) = (None, false);
        for (id, _) in std::mem::take(&mut current.closing).into_iter().filter(|(_, replaced)| *replaced) {
            (self.on)(id, Update::Ended(how.clone()));
        }
        let mut up: Vec<u64> = std::mem::take(&mut current.up).iter().map(|up| up.id).collect();
        if up.is_empty() {
            up.push(0);
        }
        for id in up {
            (self.on)(id, Update::Ended(how.clone()));
        }
        if !current.quitting && current.starts.ended(Instant::now()) {
            if let Err(e) = self.launch(&mut current) {
                note(&format!("surface: its process could not be started again: {e}"));
            }
        }
        self.changed.notify_all();
    }

    /// Has window `id`, which is up, closed, its answer due. Inputs: the state, the generation and whether another window replaces it, so its owner is to be told of its end.
    fn leave(&'static self, current: &mut Current, id: u64, replaced: bool) {
        current.set(id, None);
        current.closing.push((id, replaced));
        current.ask(id, &Ask::Close);
        self.expect(current, id, Due::Closed);
    }

    /// Ends the process when it does not answer about window `id` in time, watched by a thread that sleeps until the answer and then ends; a process that has yet to start has its own limits, and `ready` calls this again. Inputs: the state, the generation and what is due.
    fn expect(&'static self, current: &Current, id: u64, due: Due) {
        if !current.ready {
            return;
        }
        let watch = move || {
            let (limit, late) = due.limit();
            let current = wait_timeout_while(&self.changed, lock(&self.current), limit, |current| current.owes(id, due));
            if let Some(process) = current.process.as_ref().filter(|_| current.owes(id, due)) {
                process.fail(late.into());
            }
        };
        Self::watched(current, pipe_thread("surface-watch", watch));
    }

    /// Ends the process as failed when its watch could not start, as a hang would then last for ever. Inputs: the state and the outcome of the start.
    fn watched(current: &Current, started: io::Result<()>) {
        if let (Err(e), Some(process)) = (started, &current.process) {
            process.fail(format!("it could not be watched for a hang: {e}"));
        }
    }
}

#[cfg(test)]
mod tests;
