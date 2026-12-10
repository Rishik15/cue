//! File: win/process.rs
//! Purpose: Child processes of Cue: tie one to Cue's life or create it tied, see it end, know who started whom, and end this process at once.
//! Contents: job — the kill-on-close job object; end_with_parent — a child that must not outlive Cue; TiedChild — a child created inside the job (start / id / exit / terminate / status); wide / command_line / by_name / environment / create — what its start hands to Windows; process_parents — the parent of every running process; ProcessExit — waits for a child's end from any thread; end_self — end this process without running its exit handlers; tests.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::ExitStatusExt;
use std::process::{Child, Command, ExitStatus};
use std::sync::OnceLock;
use std::time::Duration;

use windows::core::{Owned, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT, WAIT_OBJECT_0};
use windows::Win32::Globalization::{CompareStringOrdinal, CSTR_EQUAL, CSTR_LESS_THAN};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows::Win32::System::Threading::{
    CreateProcessW, GetCurrentProcess, GetExitCodeProcess, InitializeProcThreadAttributeList, TerminateProcess, UpdateProcThreadAttribute,
    WaitForSingleObject, CREATE_UNICODE_ENVIRONMENT, EXTENDED_STARTUPINFO_PRESENT, LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_INFORMATION,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_JOB_LIST, STARTF_USESTDHANDLES, STARTUPINFOEXW, STARTUPINFOW,
};

use super::pipe::os_error;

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

/// A child created inside Cue's job: there is no moment at which Cue can die and leave it behind. std cannot create one, so it is not a `Child`; dropping it does not end it.
pub struct TiedChild {
    process: OwnedHandle,
    id: u32,
}

impl TiedChild {
    /// Starts `command` inside the job, with no standard input or output. Only its program (a full path: nothing is searched for), arguments and environment changes are used. Return: the child, or why it did not start; there is no process then. Safety: the handles passed on are open for the call; the two new ones are owned at once.
    pub fn start(command: &mut Command) -> io::Result<Self> {
        let job = job().ok_or_else(|| io::Error::other("Windows would not make the job that ends it with Cue"))?;
        let program = wide(command.get_program())?;
        let (mut line, variables) = (command_line(command)?, environment(command)?);
        let nothing = File::options().read(true).write(true).open("NUL")?;
        let nul = HANDLE(nothing.as_raw_handle());
        let made = unsafe {
            SetHandleInformation(nul, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT)
                .and_then(|()| create(&program, &mut line, &variables, job, nul))
                .map_err(|e| os_error(&e))?
        };
        let _thread = unsafe { OwnedHandle::from_raw_handle(made.hThread.0) };
        Ok(TiedChild { process: unsafe { OwnedHandle::from_raw_handle(made.hProcess.0) }, id: made.dwProcessId })
    }

    /// The process id.
    pub fn id(&self) -> u32 {
        self.id
    }

    /// The child's end, to wait for from another thread. Return: it, or why its handle could not be copied.
    pub fn exit(&self) -> io::Result<ProcessExit> {
        ProcessExit::of(&self.process)
    }

    /// Tells Windows to end the process, without waiting; one that has ended is left alone. Safety: the handle is open as long as `self`.
    pub fn terminate(&mut self) {
        let _ = unsafe { TerminateProcess(HANDLE(self.process.as_raw_handle()), 1) };
    }

    /// How the child ended; ask only once its `exit` says it has. Return: it, or why Windows does not say. Safety: the handle is open as long as `self`.
    pub fn status(&mut self) -> io::Result<ExitStatus> {
        let mut code = 0;
        unsafe { GetExitCodeProcess(HANDLE(self.process.as_raw_handle()), &mut code) }.map_err(|e| os_error(&e))?;
        Ok(ExitStatus::from_raw(code))
    }
}

/// `text` as Windows reads it, ended by a zero. Return: it, or InvalidInput when a zero inside would cut it short.
fn wide(text: &OsStr) -> io::Result<Vec<u16>> {
    let mut units: Vec<u16> = text.encode_wide().collect();
    if units.contains(&0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "a zero in its command"));
    }
    units.push(0);
    Ok(units)
}

/// The command line of `command`, each part in quotes. Return: it, or InvalidInput for a part that quotes alone do not keep whole (no surface has one): a quote in it or a backslash at its end.
fn command_line(command: &Command) -> io::Result<Vec<u16>> {
    let mut line = OsString::new();
    for part in std::iter::once(command.get_program()).chain(command.get_args()) {
        let bytes = part.as_encoded_bytes();
        if bytes.contains(&b'"') || bytes.ends_with(b"\\") {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "an argument that cannot be quoted"));
        }
        for piece in [OsStr::new("\""), part, OsStr::new("\" ")] {
            line.push(piece);
        }
    }
    wide(&line)
}

/// Orders two variable names as Windows does: by UTF-16 unit, whatever the case, for every language. Inputs: both names. Return: how the first stands to the second.
fn by_name(first: &OsStr, second: &OsStr) -> Ordering {
    let (first, second): (Vec<u16>, Vec<u16>) = (first.encode_wide().collect(), second.encode_wide().collect());
    match unsafe { CompareStringOrdinal(&first, &second, true) } {
        CSTR_LESS_THAN => Ordering::Less,
        CSTR_EQUAL => Ordering::Equal,
        _ => Ordering::Greater,
    }
}

/// This process's environment with the changes of `command`, as one block sorted by name whatever its case, as Windows wants it. Return: it, or InvalidInput when a variable holds a zero.
fn environment(command: &Command) -> io::Result<Vec<u16>> {
    let mut variables: Vec<(OsString, OsString)> = std::env::vars_os().collect();
    for (name, value) in command.get_envs() {
        variables.retain(|(have, _)| by_name(have, name) != Ordering::Equal);
        if let Some(value) = value {
            variables.push((name.into(), value.into()));
        }
    }
    variables.sort_by(|(first, _), (second, _)| by_name(first, second));
    let mut block = Vec::new();
    for (mut entry, value) in variables {
        entry.push("=");
        entry.push(value);
        block.extend(wide(&entry)?);
    }
    block.push(0);
    Ok(block)
}

/// Creates a process inside `job` that inherits `nul` alone, as its standard input and output. Inputs: the program, the command line and the environment block, each ended by its zero, and the two handles. Return: the new process and thread handles, for the caller to own, or why there is no process. Safety: the caller passes open handles; everything the attribute list points to outlives it, and `Owned` deletes it before its buffer goes.
unsafe fn create(
    program: &[u16],
    line: &mut [u16],
    variables: &[u16],
    job: HANDLE,
    nul: HANDLE,
) -> windows::core::Result<PROCESS_INFORMATION> {
    let (jobs, inherited) = ([job], [nul]);
    let mut size = 0;
    let _tells_the_size = unsafe { InitializeProcThreadAttributeList(None, 2, None, &mut size) };
    let mut buffer = vec![0usize; size.div_ceil(size_of::<usize>())];
    let list = LPPROC_THREAD_ATTRIBUTE_LIST(buffer.as_mut_ptr().cast());
    unsafe { InitializeProcThreadAttributeList(Some(list), 2, None, &mut size) }?;
    let list = unsafe { Owned::new(list) };
    for (attribute, value) in [(PROC_THREAD_ATTRIBUTE_JOB_LIST, &jobs), (PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &inherited)] {
        unsafe { UpdateProcThreadAttribute(*list, 0, attribute as usize, Some(value.as_ptr().cast()), size_of_val(value), None, None) }?;
    }
    let startup = STARTUPINFOEXW {
        StartupInfo: STARTUPINFOW {
            cb: size_of::<STARTUPINFOEXW>() as u32,
            dwFlags: STARTF_USESTDHANDLES,
            hStdInput: nul,
            hStdOutput: nul,
            hStdError: nul,
            ..Default::default()
        },
        lpAttributeList: *list,
    };
    let mut made = PROCESS_INFORMATION::default();
    unsafe {
        CreateProcessW(
            PCWSTR(program.as_ptr()),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            true,
            EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
            Some(variables.as_ptr().cast()),
            None,
            (&raw const startup).cast(),
            &mut made,
        )
    }?;
    Ok(made)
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
    /// The end of `child`, anything that holds a process's handle. Return: it, or why its handle could not be copied.
    pub(super) fn of(child: &impl AsHandle) -> io::Result<Self> {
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
    use windows::Win32::System::Threading::GetProcessHandleCount;

    use super::*;

    /// Marks this executable as the child of a test.
    const CHILD: &str = "CUE_TEST_TIED_CHILD";

    /// This executable as a child that runs `child_process`.
    fn child() -> Command {
        let mut command = Command::new(std::env::current_exe().expect("this executable"));
        command.args(["win::process::tests::child_process", "--exact", "two words", ""]).env(CHILD, "1");
        command.env("temp", "many").env_remove("OS");
        command
    }

    /// Not a test of its own: the body of the child, which ends with code 7 when its arguments and environment are what `child` gave it; without `CHILD` it does nothing.
    #[test]
    fn child_process() {
        if std::env::var_os(CHILD).is_none() {
            return;
        }
        let given: Vec<String> = std::env::args().skip(3).collect();
        let named = |name: &str| std::env::vars_os().filter(|(n, _)| n.eq_ignore_ascii_case(name)).count();
        let replaced = named("TEMP") == 1 && std::env::var("TEMP").is_ok_and(|v| v == "many");
        let good = given == ["two words", ""] && replaced && named("OS") == 0 && named("SystemRoot") == 1;
        std::process::exit(if good { 7 } else { 8 });
    }

    /// A name differing only in a non-ASCII letter's case is one variable with the last value, and the block is in Windows' order.
    #[test]
    fn the_block_follows_windows_for_every_language() {
        let mut command = Command::new("x");
        command.env("\u{e9}", "old").env("\u{c9}", "new").env("\u{d7}", "x");
        let block = String::from_utf16(&environment(&command).expect("a block")).expect("text");
        let names: Vec<&str> =
            block.split('\0').filter(|entry| !entry.is_empty()).map(|entry| entry.split('=').next().unwrap_or_default()).collect();
        assert_eq!(names.iter().filter(|name| name.to_lowercase() == "\u{e9}").count(), 1);
        assert!(block.contains("=new") && !block.contains("old"));
        assert!(names.windows(2).all(|pair| by_name(OsStr::new(pair[0]), OsStr::new(pair[1])) != Ordering::Greater));
    }

    /// A child is in Cue's job as soon as there is one, and runs to its end with the arguments and environment it was given.
    #[test]
    fn a_child_is_created_in_the_job() {
        let mut child = TiedChild::start(&mut child()).expect("start the child");
        let mut inside = BOOL(0);
        let asked = unsafe { IsProcessInJob(HANDLE(child.process.as_raw_handle()), job(), &mut inside) };
        let ended = child.exit().expect("its end").within(Duration::from_secs(20));
        child.terminate();
        assert!(asked.is_ok() && inside.as_bool(), "it is in the job");
        assert!(ended, "it never ended");
        assert_eq!(child.status().expect("its end").code(), Some(7));
    }

    /// A child that is told to end does, with the code of a killed one.
    #[test]
    fn a_child_is_terminated() {
        let mut command =
            Command::new(std::env::var_os("SystemRoot").map(|at| std::path::Path::new(&at).join(r"System32\PING.EXE")).expect("Windows"));
        let mut child = TiedChild::start(command.args(["-n", "60", "127.0.0.1"])).expect("start the child");
        let exit = child.exit().expect("its end");
        assert!(!exit.within(Duration::from_millis(300)), "it ended");
        child.terminate();
        assert!(exit.within(Duration::from_secs(20)), "it is still there");
        assert_eq!(child.status().expect("its end").code(), Some(1));
    }

    /// A start that fails says why and keeps no handle; the margin is for the tests that run beside this one.
    #[test]
    fn a_failed_start_has_a_reason_and_keeps_nothing() {
        let count = || {
            let mut count = 0;
            unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) }.expect("the handle count");
            count
        };
        let kind = |command: &mut Command| TiedChild::start(command).err().map(|e| e.kind());
        assert_eq!(kind(&mut Command::new("cue-no-such-window")), Some(io::ErrorKind::NotFound));
        let before = count();
        for _ in 0..500 {
            assert!(kind(&mut Command::new("cue-no-such-window")).is_some());
        }
        assert!(count() < before + 250, "handles were left open");
    }

    /// What would reach the child changed is refused, not passed on.
    #[test]
    fn a_part_that_cannot_be_passed_is_refused() {
        for bad in ["a\"b", "a\\", "a\0b"] {
            let refused = TiedChild::start(child().arg(bad));
            assert!(refused.is_err_and(|e| e.kind() == io::ErrorKind::InvalidInput), "{bad:?}");
        }
    }
}
