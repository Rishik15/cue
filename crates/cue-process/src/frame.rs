//! File: frame.rs
//! Purpose: The length-prefixed block every pipe of Cue's child processes carries: `[u32 length][bytes]`, little endian. A length is checked before anything is allocated, so a corrupt pipe cannot ask for gigabytes.
//! Contents: invalid — an InvalidData error; put_block — append a block; read_u32 — a number; read_block — read a block under a cap.

use std::io::{self, Read};

/// An InvalidData error with this description. Input: what is wrong.
pub fn invalid(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

/// Appends one block to a frame being built. Inputs: the frame and the block's bytes.
pub fn put_block(frame: &mut Vec<u8>, bytes: &[u8]) {
    frame.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    frame.extend_from_slice(bytes);
}

/// Reads a little-endian u32. Input: the source.
pub fn read_u32(input: &mut impl Read) -> io::Result<u32> {
    let mut b = [0u8; 4];
    input.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

/// Reads one block. Inputs: the source, the largest length allowed and what to call a larger one. Return: its bytes; `Ok(None)` is a clean end of stream (the other side closed its pipe between frames).
pub fn read_block(input: &mut impl Read, max: u32, too_large: &str) -> io::Result<Option<Vec<u8>>> {
    let len = match read_u32(input) {
        Ok(n) => n,
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    };
    if len > max {
        return Err(invalid(too_large));
    }
    let mut bytes = vec![0u8; len as usize];
    input.read_exact(&mut bytes)?;
    Ok(Some(bytes))
}
