//! File: surface/mod.rs
//! Purpose: A surface: one window in its own short-lived process (ADR 0034), the same executable started with `--window <role>`. The parent starts it, talks to it over one named pipe and always cleans it up; the child shows the window and ends with it.
//! Contents: Role — which window a child shows; Ask / Told — the messages to and from the child; PIPE — where the child finds the pipe; the limits; Surfaces / Update (`parent`) — the parent's side; Attached / attach / Peer (`child`) — the child's side; `wire` — the frames.
//! Neither side waits without a limit except for the next message of a window that is up, asleep in the kernel. Every message names its surface's generation, and one of another generation is dropped.

mod child;
mod parent;
mod wire;

use std::time::Duration;

use serde::{Deserialize, Serialize};

pub use child::{attach, Attached, Peer};
pub use parent::{Surfaces, Update};

/// The environment variable that gives the child its pipe's key: not on the command line, which any process may list.
const PIPE: &str = "CUE_SURFACE_PIPE";
/// The longest a child may take to start and connect. Generous: the first start after an update is scanned by the antivirus.
const CONNECT: Duration = Duration::from_secs(10);
/// The longest wait for the other side's first message; the child's comes once its app has started and its window is up.
const FIRST: Duration = Duration::from_secs(10);
/// The longest a started frame may stall, reading or writing.
const STALL: Duration = Duration::from_secs(2);
/// How long a child whose pipe closed may take to end by itself.
const GRACE: Duration = Duration::from_secs(2);
/// How long the OS may take to end a child it was told to end.
const REAP: Duration = Duration::from_secs(5);

/// Which window a child shows; it is known when the child is started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// The dev Kit window.
    Kit,
}

impl Role {
    /// The role's name on the command line.
    pub fn name(self) -> &'static str {
        match self {
            Role::Kit => "kit",
        }
    }

    /// The role with this name. Return: it, None for any other word.
    pub fn parse(name: &str) -> Option<Role> {
        (name == Role::Kit.name()).then_some(Role::Kit)
    }
}

/// What the parent asks of the child.
#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub enum Ask {
    /// Show the window: always the first message, sent once the child is tied to Cue.
    Open,
}

/// What the child tells the parent.
#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub enum Told {
    /// The window is up: always the first message.
    Shown,
}
