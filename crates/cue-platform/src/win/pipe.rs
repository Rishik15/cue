//! File: win/pipe.rs
//! Purpose: The named pipe between Cue and one child process: local, one connection, open to the current user alone, each side checking by process id that the other is who it should be. Every wait has a limit and sleeps in the kernel (overlapped I/O, so a blocked read never holds up a write on the same pipe).
//! Contents: path — a pipe's full name; os_error — a Win32 failure as an io::Error; millis — a limit for the kernel; user_sid — the current user's SID; Descriptor — the access list for that user; PipeServer — Cue's side before the child connects (create / accept); event — a new event; Connection — the pipe and its cut; PipeEnd — one direction's hold on the connection (to_parent / other / cut / read_within / write_within); tests.

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::Arc;
use std::time::Duration;

use windows::core::{Error, Owned, HSTRING, PWSTR};
use windows::Win32::Foundation::{
    ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, GENERIC_READ, GENERIC_WRITE, HANDLE, HLOCAL, WAIT_EVENT, WAIT_OBJECT_0,
    WAIT_TIMEOUT, WIN32_ERROR,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FILE_SHARE_NONE, OPEN_EXISTING,
    PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, GetNamedPipeServerProcessId, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Threading::{CreateEventW, GetCurrentProcess, OpenProcessToken, SetEvent, WaitForMultipleObjects, INFINITE};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

use super::process::{process_parents, ProcessExit};

/// The pipe's buffer in each direction.
const BUFFER: u32 = 64 * 1024;

/// The full name of pipe `key`. Return: it, or InvalidInput when the key is not hex (it reaches the child through its environment, so it is checked before it becomes a path).
fn path(key: &str) -> io::Result<HSTRING> {
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a pipe key"));
    }
    Ok(HSTRING::from(format!(r"\\.\pipe\cue-surface-{key}")))
}

/// A Win32 failure as an io::Error that keeps its code, so its kind (a broken pipe, a missing file) is known. Input: the failure.
pub(super) fn os_error(e: &Error) -> io::Error {
    WIN32_ERROR::from_error(e).map_or_else(|| io::Error::other(e.to_string()), |code| io::Error::from_raw_os_error(code.0 as i32))
}

/// A limit in the kernel's milliseconds, one short of its "forever". Input: the limit.
pub(super) fn millis(limit: Duration) -> u32 {
    u32::try_from(limit.as_millis()).unwrap_or(INFINITE).min(INFINITE - 1)
}

/// The current user's SID as text. Safety: the token handle closes when dropped; the buffer is aligned and holds the largest TOKEN_USER; the text is copied before Windows' copy is freed.
fn user_sid() -> windows::core::Result<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let token = Owned::new(token);
        let mut buffer = [0u64; 16];
        let mut len = 0;
        GetTokenInformation(*token, TokenUser, Some(buffer.as_mut_ptr().cast()), std::mem::size_of_val(&buffer) as u32, &mut len)?;
        let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut text)?;
        let _free = Owned::new(HLOCAL(text.0.cast()));
        Ok(text.to_string()?)
    }
}

/// An access list that lets only the current user in, inheriting nothing.
struct Descriptor(Owned<HLOCAL>);

impl Descriptor {
    /// Builds it. Return: it, or Windows' reason. Safety: Windows allocates the descriptor; `Owned` frees it once.
    fn for_user() -> windows::core::Result<Self> {
        let rules = HSTRING::from(format!("D:P(A;;GA;;;{})", user_sid()?));
        let mut made = PSECURITY_DESCRIPTOR::default();
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(&rules, SDDL_REVISION_1, &mut made, None)?;
            Ok(Descriptor(Owned::new(HLOCAL(made.0))))
        }
    }
}

/// Cue's side of a pipe no child has connected to yet.
pub struct PipeServer(OwnedHandle);

impl PipeServer {
    /// Makes the pipe `key`: one instance ever (a name somebody else made first is an error), no remote clients, the current user only, never inherited. Return: it, or why not. Safety: the attributes and the descriptor outlive the call; the new handle is owned at once.
    pub fn create(key: &str) -> io::Result<Self> {
        let name = path(key)?;
        let descriptor = Descriptor::for_user().map_err(|e| os_error(&e))?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0 .0,
            bInheritHandle: false.into(),
        };
        let access = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE;
        let mode = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
        let pipe = unsafe { CreateNamedPipeW(&name, access, mode, 1, BUFFER, BUFFER, 0, Some(&attributes)) };
        if pipe.is_invalid() {
            return Err(io::Error::last_os_error());
        }
        Ok(PipeServer(unsafe { OwnedHandle::from_raw_handle(pipe.0) }))
    }

    /// Waits for the child to connect. Inputs: the child's end (a child that dies first is noticed at once), its process id and the limit. Return: the connection, or why there is none: the time ran out, the child ended, or another process took the one connection. Safety: the pipe is open for the call.
    pub fn accept(self, child: &ProcessExit, pid: u32, limit: Duration) -> io::Result<PipeEnd> {
        let mut end = PipeEnd::new(self.0)?;
        end.transfer(Some(limit), Some(child), |pipe, overlapped| match unsafe { ConnectNamedPipe(pipe, Some(overlapped)) } {
            Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => Ok(false),
            other => other.map(|()| true),
        })?;
        let mut client = 0;
        unsafe { GetNamedPipeClientProcessId(end.handle(), &mut client) }.map_err(|e| os_error(&e))?;
        if client != pid {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "another process took the connection"));
        }
        Ok(end)
    }
}

/// A new event that stays signalled once set. Return: it, or why not. Safety: the new handle is owned at once.
fn event() -> io::Result<OwnedHandle> {
    let event = unsafe { CreateEventW(None, true, false, None) }.map_err(|e| os_error(&e))?;
    Ok(unsafe { OwnedHandle::from_raw_handle(event.0) })
}

/// A connected pipe with the event that cuts it.
struct Connection {
    pipe: OwnedHandle,
    cut: OwnedHandle,
}

/// One thread's hold on a connected pipe: one thread reads through its own, another writes through `other`.
pub struct PipeEnd {
    connection: Arc<Connection>,
    event: OwnedHandle,
}

impl PipeEnd {
    /// The first hold on `pipe`. Return: it, or why its events could not be made.
    fn new(pipe: OwnedHandle) -> io::Result<Self> {
        Ok(PipeEnd { connection: Arc::new(Connection { pipe, cut: event()? }), event: event()? })
    }

    /// Connects this child to pipe `key` and checks that the process behind it is the one that started this one. Return: the connection, or why not. Safety: the new handle is owned at once; the server may identify this process but not act as it.
    pub fn to_parent(key: &str) -> io::Result<Self> {
        let (access, flags) = (GENERIC_READ | GENERIC_WRITE, FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION);
        let opened = unsafe { CreateFileW(&path(key)?, access.0, FILE_SHARE_NONE, None, OPEN_EXISTING, flags, None) };
        let pipe = opened.map_err(|e| os_error(&e))?;
        let end = PipeEnd::new(unsafe { OwnedHandle::from_raw_handle(pipe.0) })?;
        let mut server = 0;
        unsafe { GetNamedPipeServerProcessId(end.handle(), &mut server) }.map_err(|e| os_error(&e))?;
        let parent = process_parents().and_then(|parents| parents.get(&std::process::id()).copied());
        if parent != Some(server) {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "the pipe is not the parent's"));
        }
        Ok(end)
    }

    /// A second hold on the same connection, for the thread of the other direction. Return: it, or why not.
    pub fn other(&self) -> io::Result<Self> {
        Ok(PipeEnd { connection: self.connection.clone(), event: event()? })
    }

    /// Cuts the connection from any thread: what waits on any hold of this side fails with ConnectionAborted at once, and so does everything after. Safety: the event is open as long as `self`.
    pub fn cut(&self) {
        let _ = unsafe { SetEvent(HANDLE(self.connection.cut.as_raw_handle())) };
    }

    /// The pipe's handle, open as long as `self`.
    fn handle(&self) -> HANDLE {
        HANDLE(self.connection.pipe.as_raw_handle())
    }

    /// Runs one overlapped call to its end. Inputs: the limit (None: none), a child whose end also stops the wait, and the call (it returns false when it was already complete and signals nothing). Return: the bytes moved, ConnectionAborted once the pipe was cut, TimedOut, UnexpectedEof when the child ended, or Windows' failure. Safety: a call that did not finish in time is cancelled and waited for, so Windows never touches `overlapped` or the caller's buffer after this returns.
    fn transfer(
        &mut self,
        limit: Option<Duration>,
        child: Option<&ProcessExit>,
        start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> windows::core::Result<bool>,
    ) -> io::Result<usize> {
        let event = HANDLE(self.event.as_raw_handle());
        let mut overlapped = OVERLAPPED { hEvent: event, ..Default::default() };
        match start(self.handle(), &mut overlapped) {
            Ok(false) => return Ok(0),
            Err(e) if e.code() != ERROR_IO_PENDING.to_hresult() => return Err(os_error(&e)),
            _ => {}
        }
        let done = WAIT_EVENT(WAIT_OBJECT_0.0 + 1);
        let waits = [HANDLE(self.connection.cut.as_raw_handle()), event, child.map_or(event, ProcessExit::handle)];
        let count = 2 + usize::from(child.is_some());
        let ended = unsafe { WaitForMultipleObjects(&waits[..count], false, limit.map_or(INFINITE, millis)) };
        if ended != done {
            let _ = unsafe { CancelIoEx(self.handle(), Some(&overlapped)) };
        }
        let mut moved = 0;
        match unsafe { GetOverlappedResult(self.handle(), &overlapped, &mut moved, true) } {
            _ if ended == WAIT_OBJECT_0 => Err(io::ErrorKind::ConnectionAborted.into()),
            Ok(()) => Ok(moved as usize),
            Err(_) if ended == WAIT_TIMEOUT => Err(io::ErrorKind::TimedOut.into()),
            Err(_) if ended != done => Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the process ended")),
            Err(e) => Err(os_error(&e)),
        }
    }

    /// Reads what has arrived, waiting for at most `limit` (None: until something does). Input: the buffer. Return: the bytes read, 0 once the other side is gone, or the failure. Safety: `transfer` keeps the buffer until Windows is done with it.
    pub fn read_within(&mut self, buffer: &mut [u8], limit: Option<Duration>) -> io::Result<usize> {
        let read =
            self.transfer(limit, None, |pipe, overlapped| unsafe { ReadFile(pipe, Some(buffer), None, Some(overlapped)) }.map(|()| true));
        match read {
            Err(e) if e.raw_os_error() == Some(ERROR_BROKEN_PIPE.0 as i32) => Ok(0),
            other => other,
        }
    }

    /// Writes `bytes`, waiting for at most `limit` for the other side to take them. Return: the bytes written, or the failure. Safety: as `read_within`.
    pub fn write_within(&mut self, bytes: &[u8], limit: Duration) -> io::Result<usize> {
        self.transfer(Some(limit), None, |pipe, overlapped| unsafe { WriteFile(pipe, Some(bytes), None, Some(overlapped)) }.map(|()| true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random_key;
    use std::process::{Child, Command, Stdio};
    use windows::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, GetSecurityInfo, SE_KERNEL_OBJECT,
    };
    use windows::Win32::Security::DACL_SECURITY_INFORMATION;

    /// A child that lives long enough to wait for.
    fn idle() -> Child {
        let mut command = Command::new("powershell");
        command.args(["-NoProfile", "-Command", "Start-Sleep 30"]).stdin(Stdio::null()).stdout(Stdio::null());
        command.spawn().expect("start the idle child")
    }

    /// The pipe's access list holds one entry, the current user's, and inherits none.
    #[test]
    fn only_the_current_user_is_let_in() {
        let server = PipeServer::create(&random_key().unwrap()).unwrap();
        let written = |of: PSECURITY_DESCRIPTOR| unsafe {
            let mut text = PWSTR::null();
            ConvertSecurityDescriptorToStringSecurityDescriptorW(of, SDDL_REVISION_1, DACL_SECURITY_INFORMATION, &mut text, None).unwrap();
            let _text = Owned::new(HLOCAL(text.0.cast()));
            text.to_string().unwrap()
        };
        let rules = HSTRING::from(format!("D:P(A;;FA;;;{})", user_sid().unwrap()));
        let (mut found, mut mine) = (PSECURITY_DESCRIPTOR::default(), PSECURITY_DESCRIPTOR::default());
        unsafe {
            let pipe = HANDLE(server.0.as_raw_handle());
            GetSecurityInfo(pipe, SE_KERNEL_OBJECT, DACL_SECURITY_INFORMATION, None, None, None, None, Some(&mut found)).ok().unwrap();
            let _found = Owned::new(HLOCAL(found.0));
            ConvertStringSecurityDescriptorToSecurityDescriptorW(&rules, SDDL_REVISION_1, &mut mine, None).unwrap();
            let _mine = Owned::new(HLOCAL(mine.0));
            assert_eq!(written(found), written(mine));
        }
    }

    /// A name is made once, and a key that is not hex names no pipe.
    #[test]
    fn a_pipe_is_made_once_from_a_key() {
        let key = random_key().unwrap();
        let _first = PipeServer::create(&key).unwrap();
        assert!(PipeServer::create(&key).is_err());
        assert!(PipeServer::create(r"..\x").is_err());
    }

    /// A process whose pipe is not its parent's refuses it.
    #[test]
    fn a_pipe_of_another_process_is_refused() {
        let key = random_key().unwrap();
        let _server = PipeServer::create(&key).unwrap();
        assert!(PipeEnd::to_parent(&key).is_err_and(|e| e.kind() == io::ErrorKind::PermissionDenied));
    }

    /// A connection of a process that is not the child is refused, a child that never connects runs into the limit, and one that ends is noticed before it.
    #[test]
    fn only_the_child_is_accepted() {
        let mut child = idle();
        let exit = ProcessExit::of(&child).unwrap();
        let pid = child.id();
        let accept = |limit| {
            let server = PipeServer::create(&random_key().unwrap()).unwrap();
            server.accept(&exit, pid, limit).map(|_| ()).map_err(|e| e.kind())
        };
        let key = random_key().unwrap();
        let server = PipeServer::create(&key).unwrap();
        let _stranger = std::fs::OpenOptions::new().read(true).write(true).open(path(&key).unwrap().to_string()).unwrap();
        let refused = server.accept(&exit, pid, Duration::from_secs(5));
        assert!(refused.is_err_and(|e| e.kind() == io::ErrorKind::PermissionDenied));
        assert_eq!(accept(Duration::from_millis(50)), Err(io::ErrorKind::TimedOut));
        child.kill().unwrap();
        assert_eq!(accept(Duration::from_secs(20)), Err(io::ErrorKind::UnexpectedEof));
        child.wait().unwrap();
    }

    /// A cut releases a read that waits without a limit, and fails the next read and write too, although the other side is still connected.
    #[test]
    fn a_cut_pipe_releases_its_reader() {
        let mut child = idle();
        let key = random_key().unwrap();
        let server = PipeServer::create(&key).unwrap();
        let _client = std::fs::OpenOptions::new().read(true).write(true).open(path(&key).unwrap().to_string()).unwrap();
        let mut end = server.accept(&ProcessExit::of(&child).unwrap(), std::process::id(), Duration::from_secs(5)).unwrap();
        let cutter = end.other().unwrap();
        let cutting = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            cutter.cut();
        });
        for _ in 0..2 {
            assert!(end.read_within(&mut [0], None).is_err_and(|e| e.kind() == io::ErrorKind::ConnectionAborted));
        }
        assert!(end.write_within(&[0], Duration::from_secs(5)).is_err_and(|e| e.kind() == io::ErrorKind::ConnectionAborted));
        cutting.join().unwrap();
        child.kill().unwrap();
        child.wait().unwrap();
    }
}
