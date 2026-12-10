//! File: surface/wire.rs
//! Purpose: The frames on a surface's pipe: one `frame` block holding `[u16 version][json]`, the JSON naming the surface's generation beside the message. A frame that is too large, cut short, malformed or of another version is an error that closes the surface; its text never quotes the message, which can hold what the user looked up.
//! Contents: VERSION; MAX_FRAME; MAX_QUEUED; Envelope; encode / read — one frame; Reader — frames from a pipe with their time limits (next / listen); write — one frame to a pipe.

use std::io::{self, Read};
use std::time::Duration;

use cue_platform::PipeEnd;
use cue_runtime::log::note;
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use super::STALL;
use crate::frame::{invalid, put_block, read_block};

/// The protocol revision. Both ends are the same executable, so this only guards against an exe replaced while Cue runs.
pub const VERSION: u16 = 1;
/// The largest frame in bytes, version included: a dictionary entry is a few KB, so this is generous.
pub const MAX_FRAME: u32 = 1024 * 1024;
/// The most bytes waiting to be written: a side that is this far behind is stuck.
pub const MAX_QUEUED: usize = 4 * MAX_FRAME as usize;

/// A message with the generation of its surface.
#[derive(Serialize, Deserialize)]
struct Envelope<T> {
    id: u64,
    message: T,
}

/// Builds one frame. Inputs: the surface's generation and the message. Return: the bytes, or InvalidData for a message over the limit.
pub fn encode<T: Serialize>(id: u64, message: &T) -> io::Result<Vec<u8>> {
    let mut body = VERSION.to_le_bytes().to_vec();
    serde_json::to_writer(&mut body, &Envelope { id, message })?;
    if body.len() > MAX_FRAME as usize {
        return Err(invalid("a message over the size limit"));
    }
    let mut frame = Vec::with_capacity(4 + body.len());
    put_block(&mut frame, &body);
    Ok(frame)
}

/// Reads one frame. Input: the source. Return: the generation and the message, None when the other side closed between frames, or what is wrong with the frame.
pub fn read<T: DeserializeOwned>(input: &mut impl Read) -> io::Result<Option<(u64, T)>> {
    let Some(body) = read_block(input, MAX_FRAME, "a frame over the size limit")? else {
        return Ok(None);
    };
    let Some((version, json)) = body.split_first_chunk() else {
        return Err(invalid("a frame without a version"));
    };
    if u16::from_le_bytes(*version) != VERSION {
        return Err(invalid("a frame of another version"));
    }
    let envelope: Envelope<T> = serde_json::from_slice(json).map_err(|_| invalid("a malformed message"))?;
    Ok(Some((envelope.id, envelope.message)))
}

/// Writes one frame to a pipe, each part of it taken within `STALL`. Inputs: the pipe and the frame. Return: the failure.
pub fn write(end: &mut PipeEnd, frame: &[u8]) -> io::Result<()> {
    let mut left = frame;
    while !left.is_empty() {
        match end.write_within(left, STALL)? {
            0 => return Err(io::ErrorKind::WriteZero.into()),
            n => left = &left[n..],
        }
    }
    Ok(())
}

/// Frames from a pipe: the wait for a frame to start has its own limit, and a started one must keep coming.
pub struct Reader {
    end: PipeEnd,
    wait: Option<Duration>,
    started: bool,
}

impl Read for Reader {
    /// Reads what has arrived of the current frame, under the limit of where it is.
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let limit = if self.started { Some(STALL) } else { self.wait };
        let n = self.end.read_within(buffer, limit)?;
        self.started |= n > 0;
        Ok(n)
    }
}

impl Reader {
    /// A reader of the frames that arrive on `end`.
    pub fn new(end: PipeEnd) -> Self {
        Reader { end, wait: None, started: false }
    }

    /// Reads the next frame. Input: how long it may take to start (None: as long as the window is up). Return: as `read`; a pipe that closed inside the length is cut short, not closed.
    pub fn next<T: DeserializeOwned>(&mut self, wait: Option<Duration>) -> io::Result<Option<(u64, T)>> {
        (self.wait, self.started) = (wait, false);
        match read(self) {
            Ok(None) if self.started => Err(invalid("a frame cut short")),
            other => other,
        }
    }

    /// Hands each message of surface `id` to `on` until the pipe closes; a message of another generation is dropped. Inputs: the generation, how long the first message may take, and the handler. Return: Ok when the other side closed, otherwise what went wrong.
    pub fn listen<T: DeserializeOwned>(&mut self, id: u64, first: Option<Duration>, mut on: impl FnMut(T)) -> io::Result<()> {
        let mut wait = first;
        while let Some((from, message)) = self.next(wait)? {
            if from != id {
                note(&format!("surface: {id} dropped a message of generation {from}"));
                continue;
            }
            wait = None;
            on(message);
        }
        Ok(())
    }
}
