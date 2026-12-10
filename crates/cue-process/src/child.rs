//! File: child.rs
//! Purpose: Cue's child processes: the speech worker's, started and then tied to Cue's life, the bounded end of a window's, and the named threads their pipes run on.
//! Contents: pipe_thread — start a pipe thread; Process — the speech worker's child (start / pipes / kill); reap — end a window's child in bounded time; tests.

use std::io;
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus};
use std::time::Duration;

use cue_platform::TiedChild;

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

    /// Takes the child's piped stdin and stdout. Return: both, None when it has not both.
    pub fn pipes(&mut self) -> Option<(ChildStdin, ChildStdout)> {
        self.child.stdin.take().zip(self.child.stdout.take())
    }

    /// Ends the process and waits for it, so its memory and file handles are released when this returns.
    pub fn kill(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Lets a child end by itself within `grace`, otherwise ends it and waits for at most `limit`. Return: how it ended, None when it is still there.
pub fn reap(mut child: TiedChild, grace: Duration, limit: Duration) -> Option<ExitStatus> {
    let exit = child.exit();
    if !exit.as_ref().is_ok_and(|e| e.within(grace)) {
        child.terminate();
        if !exit.is_ok_and(|e| e.within(limit)) {
            return None;
        }
    }
    child.status().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A child that stays is ended and reaped, and is no success.
    #[test]
    fn a_child_that_stays_is_ended_and_reaped() {
        #[cfg(unix)]
        let (mut command, args) = (Command::new("sleep"), ["60"]);
        #[cfg(windows)]
        let (mut command, args) =
            (Command::new(std::env::var("SystemRoot").expect("Windows") + r"\System32\PING.EXE"), ["-n", "60", "127.0.0.1"]);
        let child = TiedChild::start(command.args(args)).expect("start the child");
        #[cfg(unix)]
        let listed = std::path::PathBuf::from(format!("/proc/{}", child.id()));
        let exit = child.exit().expect("its end");
        assert!(!exit.within(Duration::from_millis(300)), "it ended by itself");
        let status = reap(child, Duration::ZERO, Duration::from_secs(20));
        assert!(status.is_some_and(|s| !s.success()), "{status:?}");
        assert!(exit.within(Duration::ZERO), "it is still there");
        #[cfg(unix)]
        assert!(!listed.exists(), "it was not reaped");
    }
}
