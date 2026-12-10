//! File: win/process.rs
//! Purpose: Child processes of Cue: tie one to Cue's life, see it end, know who started whom, and end this process at once.
//! Contents: job — the kill-on-close job object; end_with_parent — a child that must not outlive Cue; process_parents — the parent of every running process; ProcessExit — waits for a child's end from any thread; end_self — end this process without running its exit handlers.

use std::collections::HashMap;
use std::io;
use std::os::windows::io::{AsHandle, AsRawHandle, OwnedHandle};
use std::process::Child;
use std::sync::OnceLock;
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess, WaitForSingleObject};

/// One job for the whole app (kept as an integer: a raw handle is not `Sync`). Windows kills every process in it when Cue exits,
/// however Cue exits, so a model server cannot be left running after a crash. Safety: the job handle lives for the whole process, or is closed here when it could not be configured.
fn job() -> Option<HANDLE> {
    static JOB: OnceLock<isize> = OnceLock::new();
    let raw = *JOB.get_or_init(|| {
        let Ok(job) = (unsafe { CreateJobObjectW(None, None) }) else { return 0 };
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let size = std::mem::size_of_val(&info) as u32;
        let set = unsafe { SetInformationJobObject(job, JobObjectExtendedLimitInformation, &info as *const _ as _, size) };
        if set.is_ok() {
            return job.0 as isize;
        }
        let _ = unsafe { CloseHandle(job) };
        0
    });
    (raw != 0).then_some(HANDLE(raw as _))
}

/// Ties `child` to Cue's lifetime. False when Windows refused: the child would outlive a crashed Cue, so the caller decides whether to keep it. Safety: both handles are valid for the call.
pub fn end_with_parent(child: &Child) -> bool {
    let Some(job) = job() else { return false };
    unsafe { AssignProcessToJobObject(job, HANDLE(child.as_raw_handle())) }.is_ok()
}

/// The parent of every running process. Return: child id to parent id, None when the list cannot be read. Safety: the snapshot handle is closed before returning; the entry is a local with its size set.
pub fn process_parents() -> Option<HashMap<u32, u32>> {
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut parents = HashMap::new();
        let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
        Some(parents)
    }
}

/// A child's end, waited for through its own handle, so the `Child` stays free for a kill from another thread.
pub struct ProcessExit(OwnedHandle);

impl ProcessExit {
    /// The end of `child`. Return: it, or why its handle could not be copied.
    pub fn of(child: &Child) -> io::Result<Self> {
        child.as_handle().try_clone_to_owned().map(ProcessExit)
    }

    /// The handle Windows signals when the process ends.
    pub(super) fn handle(&self) -> HANDLE {
        HANDLE(self.0.as_raw_handle())
    }

    /// Waits for the end for at most `limit`. Return: whether the process has ended. Safety: the handle is open as long as `self`.
    pub fn within(&self, limit: Duration) -> bool {
        unsafe { WaitForSingleObject(self.handle(), super::pipe::millis(limit)) == WAIT_OBJECT_0 }
    }
}

/// Ends this process at once with `code`, running no exit handler (a graphics driver's can hang when another thread still draws). Safety: the pseudo handle names this process.
pub fn end_self(code: i32) -> ! {
    let _ = unsafe { TerminateProcess(GetCurrentProcess(), code as u32) };
    std::process::exit(code)
}
