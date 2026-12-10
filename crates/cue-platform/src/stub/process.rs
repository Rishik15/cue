//! File: stub/process.rs
//! Purpose: The child-process twins for development on Linux.
//! Contents: end_with_parent; ProcessExit; end_self.

use std::io;
use std::process::Child;
use std::time::{Duration, Instant};

/// How often a process is looked at. shortcut: polled, as std has no bounded wait and this target only runs tests; upgrade to a pidfd if Cue ships here.
pub(super) const LOOK: Duration = Duration::from_millis(5);

/// Twin of the Windows `end_with_parent`: true, nothing to tie.
pub fn end_with_parent(_child: &Child) -> bool {
    true
}

/// Twin of the Windows `ProcessExit`: the child's process id.
pub struct ProcessExit(u32);

impl ProcessExit {
    /// The end of `child`. Return: it; it never fails here.
    pub fn of(child: &Child) -> io::Result<Self> {
        Ok(ProcessExit(child.id()))
    }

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
