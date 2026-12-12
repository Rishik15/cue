//! File: surface/mod.rs
//! Purpose: Cue's windows in one process of their own, kept warm: this executable started again with `--window`, once, with GPUI loaded and no window. The parent starts it, has it show windows over one named pipe (one after another, with Settings beside them), starts it again when it dies and always cleans it up; the child builds a window when it is asked to, destroys it on close and lives on.
//! Contents: View / Show / Values — what a window shows; Theme — how every window is painted; Ask / Told — the messages to and from the child; PIPE — where the child finds the pipe; the limits; Surfaces / Update / Lane (`parent`) — the parent's side, over one live process (`process`) and its restart policy (`starts`); Attached / attach / Peer (`child`) — the child's side; `wire` — the frames.
//! A surface is one window, named by its generation, which every message carries (0: the process itself); numbers only grow, and a message of a generation that is not up is dropped on both sides. Every answer that is due has a limit; with none due both sides sleep in the kernel.

mod child;
mod parent;
mod process;
mod starts;
mod wire;

use std::collections::BTreeMap;
use std::time::{Duration, SystemTime};

use cue_domain::geometry::Rect;
use serde::{Deserialize, Serialize};

pub use child::{attach, Attached, Peer};
pub use parent::{Lane, Surfaces, Update};

/// The environment variable that gives the child its pipe's key: not on the command line, which any process may list.
const PIPE: &str = "CUE_SURFACE_PIPE";
/// The longest a child may take to start and connect. Generous: the first start after an update is scanned by the antivirus.
const CONNECT: Duration = Duration::from_secs(10);
/// The longest wait for the other side's first message, for the window process to be ready for a window, and for a window asked for to show (Tauri's dictionary gives a hidden window the same).
const FIRST: Duration = Duration::from_secs(10);
/// The longest a started frame may stall, reading or writing.
const STALL: Duration = Duration::from_secs(2);
/// How long a window may take to close, and the process to end when Cue quits or its pipe closed.
const GRACE: Duration = Duration::from_secs(2);
/// How long the OS may take to end a child it was told to end.
const REAP: Duration = Duration::from_secs(5);

/// What a dictionary window opens on: the word of a Card (None: the Search window), the anchor's visible lines (none: the window is centred) with the work area and scale of their monitor, the reading direction, the window the shortcut was pressed in (0 for none) and the moment of the press, on the one clock both processes share.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Show {
    pub word: Option<String>,
    pub lines: Vec<Rect>,
    pub work: Rect,
    pub scale: f32,
    pub rtl: bool,
    pub source: isize,
    pub pressed: SystemTime,
}

/// The theme every window is painted in: the saved Appearance mode ("System", "Light" or "Dark") and family id, and whether Windows is set to dark apps (what "System" follows).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Theme {
    pub mode: String,
    pub family: String,
    pub dark: bool,
}

/// The settings a Settings window opens on, by key as Cue's settings file names them (`launch_at_login` is the Run entry, not in the file; absent when it could not be read).
pub type Values = BTreeMap<String, serde_json::Value>;

/// Which window to show.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum View {
    /// The dev Kit window.
    Kit,
    /// The dictionary's window: a Card or the Search window, as its `Show` says.
    Dictionary(Show),
    /// The Settings window, on these values.
    Settings(Values),
}

/// What the parent asks of the child.
#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub enum Ask {
    /// The process may go on: always the first message, sent once the child is tied to Cue.
    Open,
    /// The theme from now on, for the window up and every later one (generation 0): sent right after the go-ahead and at each change.
    Theme(Theme),
    /// A window of this generation may be asked for soon: get ready for it, and say so.
    Prepare,
    /// Build and show the window of this generation.
    Show(View),
    /// A setting the Settings window chose was saved, or was not: the value it has now (the old one when not, `Null` when it cannot be read).
    Setting(String, serde_json::Value),
    /// Bring the window of this generation to the front (the Settings window opened again).
    Raise,
    /// Destroy the window of this generation, shown or not; the process lives on.
    Close,
    /// Cue quits: close what is up, finish what was being written and end.
    Quit,
}

/// What the child tells the parent.
#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub enum Told {
    /// The process runs (generation 0, its first message), or is ready to show the window of this generation.
    Ready,
    /// The window is visible.
    Shown,
    /// The window has the keyboard for the first time (the Search window's), so it reads Escape itself from now on.
    Focused,
    /// The user chose a setting in the Settings window: save it (by key, with the value), then answer with `Ask::Setting`.
    Set(String, serde_json::Value),
    /// The window is closing and takes no more input (its picture may fade out before it is destroyed), or there was none to show; the process lives. It answers every `Ask::Prepare` once, unless the process dies: then `Update::Ended` comes.
    Closed,
}
