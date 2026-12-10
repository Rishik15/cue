//! File: stub/pipe.rs
//! Purpose: The twin of the Windows pipe on a Unix socket, for development on Linux: the same calls, limits and failures over a real connection.
//! Contents: path; as_pipe; PipeServer (create / accept); PipeEnd (to_parent / other / cut / read_within / write_within).
//! shortcut: the socket is not restricted to the user and no process id is checked, upgrade with peer credentials if Cue ships here.

use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::process::{ProcessExit, LOOK};

/// The socket of pipe `key`. Return: its path, or InvalidInput when the key is not hex.
fn path(key: &str) -> io::Result<PathBuf> {
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a pipe key"));
    }
    Ok(std::env::temp_dir().join(format!("cue-surface-{key}")))
}

/// Twin of the Windows `PipeServer`: a listening socket, its file removed with it.
pub struct PipeServer {
    socket: UnixListener,
    path: PathBuf,
}

impl PipeServer {
    /// Makes the pipe `key`. Return: it, or why not (a name in use is an error).
    pub fn create(key: &str) -> io::Result<Self> {
        let path = path(key)?;
        let socket = UnixListener::bind(&path)?;
        socket.set_nonblocking(true)?;
        Ok(PipeServer { socket, path })
    }

    /// Waits for the child to connect. Inputs: the child's end, its process id (not checked here) and the limit. Return: the connection, TimedOut, or UnexpectedEof when the child ended.
    pub fn accept(self, child: &ProcessExit, _pid: u32, limit: Duration) -> io::Result<PipeEnd> {
        let began = Instant::now();
        loop {
            match self.socket.accept() {
                Ok((stream, _)) => return stream.set_nonblocking(false).map(|()| PipeEnd(stream)),
                Err(e) if e.kind() != io::ErrorKind::WouldBlock => return Err(e),
                Err(_) if child.ended() => return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the process ended")),
                Err(_) if began.elapsed() >= limit => return Err(io::ErrorKind::TimedOut.into()),
                Err(_) => std::thread::sleep(LOOK),
            }
        }
    }
}

impl Drop for PipeServer {
    /// Removes the socket's file.
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// A socket's failure as the Windows pipe gives it: its time limit is TimedOut, a side that left without reading everything is BrokenPipe. Input: the failure. Return: it.
fn as_pipe(e: io::Error) -> io::Error {
    match e.kind() {
        io::ErrorKind::WouldBlock => io::ErrorKind::TimedOut.into(),
        io::ErrorKind::ConnectionReset => io::ErrorKind::BrokenPipe.into(),
        _ => e,
    }
}

/// Twin of the Windows `PipeEnd`: a socket.
pub struct PipeEnd(UnixStream);

impl PipeEnd {
    /// Connects this child to pipe `key`. Return: the connection, or why not.
    pub fn to_parent(key: &str) -> io::Result<Self> {
        UnixStream::connect(path(key)?).map(PipeEnd)
    }

    /// A second hold on the same connection, for the thread of the other direction. Return: it, or why not.
    pub fn other(&self) -> io::Result<Self> {
        self.0.try_clone().map(PipeEnd)
    }

    /// Cuts the connection from any thread: a read that waits, on any hold, ends at once, and a write fails.
    pub fn cut(&self) {
        let _ = self.0.shutdown(Shutdown::Both);
    }

    /// Reads what has arrived, waiting for at most `limit` (None: until something does). Input: the buffer. Return: the bytes read, 0 once the other side is gone, or the failure.
    pub fn read_within(&mut self, buffer: &mut [u8], limit: Option<Duration>) -> io::Result<usize> {
        self.0.set_read_timeout(limit)?;
        match self.0.read(buffer).map_err(as_pipe) {
            Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(0),
            other => other,
        }
    }

    /// Writes `bytes`, waiting for at most `limit` for the other side to take some. Return: the bytes written, or the failure.
    pub fn write_within(&mut self, bytes: &[u8], limit: Duration) -> io::Result<usize> {
        self.0.set_write_timeout(Some(limit))?;
        self.0.write(bytes).map_err(as_pipe)
    }
}
