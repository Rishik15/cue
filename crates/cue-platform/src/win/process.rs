//! File: win/process.rs
//! Purpose: Child processes of Cue: tie one to Cue's life, see it end, know who started whom, and end this process at once.
//! Contents: job — the kill-on-close job object; end_with_parent — a child that must not outlive Cue; spawn_suspended / tie_and_resume / resume — a child that runs nothing before it is tied; process_parents — the parent of every running process; ProcessExit — waits for a child's end from any thread; end_self — end this process without running its exit handlers; tests.

use std::collections::HashMap;
use std::io;
use std::os::windows::io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command};
use std::sync::OnceLock;
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, Thread32First, Thread32Next, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    TH32CS_SNAPTHREAD, THREADENTRY32,
};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenThread, ResumeThread, TerminateProcess, WaitForSingleObject, CREATE_SUSPENDED, THREAD_SUSPEND_RESUME,
};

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

/// Starts `command` with its first thread suspended, so it runs no code, not even the loader's, until `tie_and_resume`. It replaces the command's creation flags. Return: the child, or why it did not start.
pub fn spawn_suspended(command: &mut Command) -> io::Result<Child> {
    command.creation_flags(CREATE_SUSPENDED.0).spawn()
}

/// Ties a child of `spawn_suspended` to Cue's lifetime, then lets it run. Return: why it could not; the child is then still there for the caller to end.
pub fn tie_and_resume(child: &Child) -> io::Result<()> {
    if !end_with_parent(child) {
        return Err(io::Error::other("Windows would not tie it to Cue"));
    }
    resume(child)
}

/// Lets a suspended child run. Its thread is looked up, as stable std keeps the handle to itself; one the child got from elsewhere was not suspended and is left as it was. Return: why no thread was restarted. Safety: the snapshot and thread handles are owned here; the entry is a local with its size set.
fn resume(child: &Child) -> io::Result<()> {
    let owned = unsafe { OwnedHandle::from_raw_handle(CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)?.0) };
    let snapshot = HANDLE(owned.as_raw_handle());
    let mut entry = THREADENTRY32 { dwSize: std::mem::size_of::<THREADENTRY32>() as u32, ..Default::default() };
    let mut restarted = false;
    let mut more = unsafe { Thread32First(snapshot, &mut entry) }.is_ok();
    while more {
        if entry.th32OwnerProcessID == child.id() {
            restarted |= restart(entry.th32ThreadID);
        }
        more = unsafe { Thread32Next(snapshot, &mut entry) }.is_ok();
    }
    restarted.then_some(()).ok_or_else(|| io::Error::other("Windows would not let it run"))
}

/// Resumes thread `id`. Return: whether it was suspended and runs now (Windows then says it was suspended once). Safety: the handle is owned here and open for the call.
fn restart(id: u32) -> bool {
    let Ok(thread) = (unsafe { OpenThread(THREAD_SUSPEND_RESUME, false, id) }) else { return false };
    let thread = unsafe { OwnedHandle::from_raw_handle(thread.0) };
    unsafe { ResumeThread(HANDLE(thread.as_raw_handle())) == 1 }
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

#[cfg(test)]
mod tests {
    use windows::core::BOOL;
    use windows::Win32::System::JobObjects::IsProcessInJob;

    use super::*;

    /// A command that ends with code 7 as soon as it runs.
    fn seven() -> Command {
        let mut command = Command::new("cmd");
        command.args(["/c", "exit 7"]);
        command
    }

    /// A suspended child runs nothing, is in Cue's job before it does, and then runs to its end.
    #[test]
    fn a_child_is_in_the_job_before_it_runs() {
        let mut child = spawn_suspended(&mut seven()).expect("start the child");
        let exit = ProcessExit::of(&child).expect("its end");
        let mut inside = BOOL(0);
        let tied = end_with_parent(&child);
        let asked = unsafe { IsProcessInJob(HANDLE(child.as_raw_handle()), job(), &mut inside) };
        let waited = !exit.within(Duration::from_millis(500));
        let resumed = resume(&child);
        let ended = exit.within(Duration::from_secs(20));
        let _ = child.kill();
        assert!(tied && asked.is_ok() && inside.as_bool(), "it is in the job");
        assert!(waited, "it ran before it was resumed");
        assert!(resumed.is_ok() && ended, "it never ran: {resumed:?}");
        assert_eq!(child.wait().expect("reap it").code(), Some(7));
    }

    /// A child that has ended cannot be let run, and that is an error, not silence.
    #[test]
    fn a_child_that_is_gone_is_not_resumed() {
        let mut child = spawn_suspended(&mut seven()).expect("start the child");
        child.kill().expect("end it");
        child.wait().expect("reap it");
        assert!(resume(&child).is_err());
    }
}
