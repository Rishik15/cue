//! File: child.rs
//! Purpose: A child process of Cue: started tied to Cue's life, never left behind, and the named threads its pipes run on.
//! Contents: Process — the child (start / tied / id / pipes / exit / terminate / kill / reap); pipe_thread — start a pipe thread.

use std::io;
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus};
use std::time::Duration;

use cue_platform::ProcessExit;

/// Starts one pipe thread. Inputs: its name and body. Returns why it could not start.
pub fn pipe_thread(name: &str, body: impl FnOnce() + Send + 'static) -> io::Result<()> {
    cue_runtime::guard::spawn(name, 256 * 1024, body)
}

/// A started child process; dropping it does not end it.
pub struct Process {
    child: Child,
    tied: bool,
}

impl Process {
    /// Starts `command` and ties it to Cue, so a child stuck in its work does not outlive Cue. Return: it, or why it did not start.
    pub fn start(command: &mut Command) -> io::Result<Process> {
        let child = command.spawn()?;
        let tied = cue_platform::end_with_parent(&child);
        Ok(Process { child, tied })
    }

    /// Whether Windows tied the child to Cue; when not it would outlive a crashed Cue, so the caller decides whether to keep it.
    pub fn tied(&self) -> bool {
        self.tied
    }

    /// The process id.
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// Takes the child's piped stdin and stdout. Return: both, None when it has not both.
    pub fn pipes(&mut self) -> Option<(ChildStdin, ChildStdout)> {
        self.child.stdin.take().zip(self.child.stdout.take())
    }

    /// The child's end, to wait for from another thread. Return: it, or why its handle could not be copied.
    pub fn exit(&self) -> io::Result<ProcessExit> {
        ProcessExit::of(&self.child)
    }

    /// Tells the OS to end the process, without waiting; one that has ended is left alone.
    pub fn terminate(&mut self) {
        let _ = self.child.kill();
    }

    /// Ends the process and waits for it, so its memory and file handles are released when this returns.
    pub fn kill(mut self) {
        self.terminate();
        let _ = self.child.wait();
    }

    /// Lets the process end by itself within `grace`, otherwise ends it and waits for at most `limit`. Return: how it ended, None when it is still there.
    pub fn reap(mut self, grace: Duration, limit: Duration) -> Option<ExitStatus> {
        let exit = self.exit();
        if !exit.as_ref().is_ok_and(|e| e.within(grace)) {
            self.terminate();
            if !exit.is_ok_and(|e| e.within(limit)) {
                return None;
            }
        }
        self.child.wait().ok()
    }
}
