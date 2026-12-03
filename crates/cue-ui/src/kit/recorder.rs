//! File: crates/cue-ui/src/kit/recorder.rs
//! Purpose: What the shortcut tray and its recording popover show (Artifact v19 `recKey`): the keys, whether the popover is up, the caps held so far and the message of a refused combination. Plain data: Cue's own recorder (`cue_lib::host`) decides every value and the owner fills them in.
//! Contents: Recorder — the display state and its constructor.

use gpui_kit::SharedString;

/// The shortcut being edited as it is shown: its keys, whether it is recording, the caps held now and the message of the last refused combination.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recorder {
    pub keys: Vec<SharedString>,
    pub recording: bool,
    pub held: Vec<SharedString>,
    pub message: Option<String>,
}

impl Recorder {
    /// A recorder at rest. Input: the shortcut's keys. Return: the recorder.
    pub fn new(keys: Vec<SharedString>) -> Self {
        Recorder { keys, recording: false, held: Vec::new(), message: None }
    }
}
