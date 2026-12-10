//! File: child.rs
//! Purpose: A child process of Cue: started tied to Cue's life, never left behind, and the named threads its pipes run on.
//! Contents: Process — the child (start / start_tied / id / pipes / exit / terminate / kill / reap); pipe_thread — start a pipe thread; tests.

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
}

impl Process {
    /// Starts `command` and ties it to Cue, so a child stuck in its work does not outlive Cue; one Windows will not tie is kept. Return: it, or why it did not start.
    pub fn start(command: &mut Command) -> io::Result<Process> {
        let child = command.spawn()?;
        cue_platform::end_with_parent(&child);
        Ok(Process { child })
    }

    /// Starts `command` as a child that runs no code before it is tied to Cue. It replaces the command's creation flags. Inputs: the command, and how long to wait for the end of a child that could not be tied or let run. Return: it, or why it did not start; no child is kept then.
    pub fn start_tied(command: &mut Command, limit: Duration) -> io::Result<Process> {
        Self::release(cue_platform::spawn_suspended(command)?, limit, cue_platform::tie_and_resume)
    }

    /// Keeps a suspended child only when `tie` tied it and let it run, otherwise ends and reaps it. Inputs: the child, the longest wait for its end, and the tie (the seam that lets a test refuse it). Return: the process, or why it was ended.
    fn release(child: Child, limit: Duration, tie: impl FnOnce(&Child) -> io::Result<()>) -> io::Result<Process> {
        let tied = tie(&child);
        let process = Process { child };
        if let Err(e) = tied {
            process.reap(Duration::ZERO, limit);
            return Err(e);
        }
        Ok(process)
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Longer than any step takes.
    const SOON: Duration = Duration::from_secs(20);

    /// A command for a child that stays for longer than the test.
    fn stays() -> Command {
        #[cfg(unix)]
        let (program, args) = ("sleep", ["60"]);
        #[cfg(windows)]
        let (program, args) = ("ping", ["-n", "60", "127.0.0.1"]);
        let mut command = Command::new(program);
        command.args(args).stdout(std::process::Stdio::null());
        command
    }

    /// A child that cannot be tied or let run is ended and reaped before the start fails, with the reason.
    #[test]
    fn a_child_that_is_not_tied_is_ended_and_reaped() {
        let child = cue_platform::spawn_suspended(&mut stays()).expect("start the child");
        #[cfg(unix)]
        let listed = std::path::PathBuf::from(format!("/proc/{}", child.id()));
        let exit = ProcessExit::of(&child).expect("its end");
        assert!(!exit.within(Duration::ZERO), "it is there");
        let refused = Process::release(child, SOON, |_| Err(io::Error::other("no tie")));
        assert!(refused.is_err_and(|e| e.to_string() == "no tie"));
        assert!(exit.within(Duration::ZERO), "it is still there");
        #[cfg(unix)]
        assert!(!listed.exists(), "it was not reaped");
    }

    /// A child that was tied is kept and runs.
    #[test]
    fn a_tied_child_is_kept() {
        let process = Process::start_tied(&mut stays(), SOON).expect("start the child");
        assert!(!process.exit().expect("its end").within(Duration::from_millis(300)), "it ended");
        process.kill();
    }
}
