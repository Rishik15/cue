//! File: crates/cue-app/src/surface.rs
//! Purpose: Windows in processes of their own (ADR 0034), both sides of `cue_process::surface`: the resident process opens one (`open`), and this executable started with `--window <role>` is that window's process (`run`), which claims no instance, tray or keyboard.
//! Contents: SURFACES — the one such window up; open — start one; report — log what became of it; run — the child's whole life.

use cue_process::surface::{attach, Surfaces, Told, Update};
use cue_runtime::log::note;
use gpui_kit::{GraphicalEnvironment, WindowingRequest};

pub use cue_process::surface::Role;

/// The window up in its own process.
static SURFACES: Surfaces = Surfaces::new();

/// Opens the window of `role` in its own process, ending the one up; it only starts a thread, so any thread may call it. Input: the role.
pub fn open(role: Role) {
    if let Err(e) = SURFACES.open(role, report) {
        note(&format!("surface: could not open: {e}"));
    }
}

/// Logs what became of a window (on its surface's thread). Inputs: its generation and the update.
fn report(id: u64, update: Update) {
    match update {
        Update::Told(Told::Shown) => note(&format!("surface: {id} shown")),
        Update::Ended(Ok(())) => note(&format!("surface: {id} closed")),
        Update::Ended(Err(why)) => note(&format!("surface: {id} failed: {why}")),
    }
}

/// The life of a window's process: the watch on the Cue that started it, before anything that can stall; Cue's log and settings, the go-ahead, then GPUI with the one window until it closes. Input: the word after `--window`. Return: Err with the reason when it is no role or this process was not started by a running Cue.
pub fn run(role: Option<&str>) -> Result<(), String> {
    let role = role.and_then(Role::parse).ok_or("--window needs a window's name")?;
    let attached = attach()?;
    cue_lib::host::start("cue.log")?;
    let peer = attached.join()?;
    let windowing = WindowingRequest::Windowed(GraphicalEnvironment::detect());
    gpui_kit::application().with_quit_mode(gpui_kit::QuitMode::Explicit).with_windowing(windowing).run(move |cx| {
        let shown = match role {
            Role::Kit => crate::app::launch_kit(cx),
        };
        if shown {
            peer.tell(&Told::Shown);
        }
    });
    Ok(())
}
