//! File: stub/process.rs
//! Purpose: The child-process twins for development on Linux.
//! Contents: end_with_parent; TiedChild; ProcessExit; end_self.

use std::io;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

/// How often a process is looked at. shortcut: polled, as std has no bounded wait and this target only runs tests; upgrade to a pidfd if Cue ships here.
pub(super) const LOOK: Duration = Duration::from_millis(5);

/// Twin of the Windows `end_with_parent`: true, nothing to tie.
pub fn end_with_parent(_child: &Child) -> bool {
    true
}

/// Twin of the Windows `TiedChild`: a plain child, as there is no job here.
pub struct TiedChild(Child);

impl TiedChild {
    /// Starts `command` with no standard input or output. Return: the child, or why it did not start.
    pub fn start(command: &mut Command) -> io::Result<Self> {
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(TiedChild)
    }

    /// The process id.
    pub fn id(&self) -> u32 {
        self.0.id()
    }

    /// The child's end, to wait for from another thread. Return: it; it never fails here.
    pub fn exit(&self) -> io::Result<ProcessExit> {
        Ok(ProcessExit(self.0.id()))
    }

    /// Tells the OS to end the process, without waiting; one that has ended is left alone.
    pub fn terminate(&mut self) {
        let _ = self.0.kill();
    }

    /// How the child ended, reaping it; ask only once its `exit` says it has, as this waits for it. Return: it, or why the OS does not say.
    pub fn status(&mut self) -> io::Result<ExitStatus> {
        self.0.wait()
    }
}

/// Twin of the Windows `ProcessExit`: the child's process id.
pub struct ProcessExit(u32);

impl ProcessExit {
    /// Whether the process has ended: gone from /proc, or a zombie nobody has waited for yet.
    pub(super) fn ended(&self) -> bool {
        let stat = std::fs::read_to_string(format!("/proc/{}/stat", self.0)).unwrap_or_default();
        stat.rsplit(')').next().is_none_or(|rest| rest.is_empty() || rest.trim_start().starts_with('Z'))
    }

    /// Waits for the end for at most `limit`. Return: whether the process has ended.
    pub fn within(&self, limit: Duration) -> bool {
        let began = Instant::now();
        while !self.ended() {
            if began.elapsed() >= limit {
                return false;
            }
            std::thread::sleep(LOOK);
        }
        true
    }
}

/// Twin of the Windows `end_self`: ends this process with `code`.
pub fn end_self(code: i32) -> ! {
    std::process::exit(code)
}
