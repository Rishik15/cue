//! File: crates/cue-app/src/surface.rs
//! Purpose: Cue's windows in their one warm process, both sides of `cue_process::surface`: the resident process starts it and opens, fills and closes windows in it (one dictionary window or the Kit at a time, Settings beside them), and this executable started with `--window` is that process (`run`), which claims no instance, tray or keyboard.
//! Contents: WINDOWS — the process and its windows; theme — the theme as it is now; start — start it ahead of the first window, and follow Windows' dark mode; theme_changed — have the windows follow the theme; open_kit — the dev Kit window; open_settings / show_settings — the Settings window, or bring it forward; save — a choice of the Settings window; open_dictionary / show_dictionary — the dictionary's; close; finish — at Cue's quit; report — log what became of a window and queue it for the app; run — the window process's whole life.

use std::sync::LazyLock;

use cue_features::dictionary::{self, Event};
use cue_features::settings;
use cue_lib::host;
use cue_process::surface::{attach, Ask, Lane, Show, Surfaces, Theme, Told, Update, View};
use cue_runtime::log::note;
use gpui_kit::WindowingRequest;

use crate::child;

/// The window process and the window up in it.
static WINDOWS: LazyLock<Surfaces> = LazyLock::new(|| Surfaces::new(theme, report));

/// The theme as it is now: the saved mode and family, and Windows' dark setting (`host::theme`). Return: it.
pub fn theme() -> Theme {
    let (mode, family, dark) = host::theme();
    Theme { mode, family, dark }
}

/// Starts the window process, so the first window finds it running, and has it follow Windows' dark mode from now on; it only starts threads.
pub fn start() {
    WINDOWS.start();
    cue_platform::watch_dark_theme(theme_changed);
}

/// The theme may have changed, by a saved setting or by Windows: the window process is told when it did. Any thread may call it.
pub fn theme_changed() {
    WINDOWS.theme_changed();
}

/// Opens the Kit window, closing the dictionary's or Kit window up; it waits for nothing, so any thread may call it.
pub fn open_kit() {
    match WINDOWS.open(Lane::Popup) {
        Ok(id) => WINDOWS.show(id, View::Kit),
        Err(e) => note(&format!("surface: could not open: {e}")),
    }
}

/// Opens the Settings window beside any dictionary window, or brings it forward when it is up (Tauri's `tray::open_settings`). It goes through the app's queue, behind every choice a window has already told (`show_settings`). It waits for nothing, so any thread may call it.
pub fn open_settings() {
    dictionary::send(Event::OpenSettings);
}

/// `open_settings` on the app's thread. The window opens on the settings as they are once every choice asked for before is saved (`settings::in_order`), so a window closed and opened again during a save never shows the old value.
pub fn show_settings() {
    match WINDOWS.raise_or_open(Lane::Settings) {
        Ok(Some(id)) => settings::in_order(move |_| WINDOWS.show(id, View::Settings(settings::values()))),
        Ok(None) => {}
        Err(e) => note(&format!("surface: could not open Settings: {e}")),
    }
}

/// Saves a choice of Settings window `id` in order and sends it the value Cue then has (never logged: it is the user's). Run on the app's thread, which holds no lock of the windows. Inputs: the generation, the key and the value.
pub fn save(id: u64, key: String, value: serde_json::Value) {
    settings::save_in_order(key, value, move |key, now| WINDOWS.tell(id, &Ask::Setting(key, now)));
}

/// Asks for a dictionary window, closing the dictionary's or Kit window up but not Settings; it shows nothing until `show_dictionary` and waits for nothing. Return: its generation, which every `Event::Surface` of it names, or why the window process cannot be started now.
pub fn open_dictionary() -> Result<u64, String> {
    WINDOWS.open(Lane::Popup)
}

/// Has the dictionary window built and shown. Inputs: its generation and what it opens on.
pub fn show_dictionary(id: u64, show: Show) {
    WINDOWS.show(id, View::Dictionary(show));
}

/// Closes a window without waiting; nothing when it is no longer up. Input: its generation.
pub fn close(id: u64) {
    WINDOWS.close(id);
}

/// Ends the window process and waits, at most 2 s, until it has finished its Looked Up writes; it blocks, so not on the GPUI thread.
pub fn finish() {
    WINDOWS.finish();
}

/// Logs what became of a window (never a choice of the Settings window: it is the user's) and queues it for the app, which knows its own by the generation and saves a choice (`save`). It runs on the process's thread with the windows locked, so it takes no other lock. Inputs: the generation and the update.
fn report(id: u64, update: Update) {
    match &update {
        Update::Told(Told::Set(..)) => {}
        Update::Told(told) => note(&format!("surface: {id} {told:?}")),
        Update::Ended(Ok(())) => note("surface: its process ended"),
        Update::Ended(Err(why)) => note(&format!("surface: {id} failed: {why}")),
    }
    dictionary::send(Event::Surface(id, update));
}

/// The life of the window process: the watch on the Cue that started it, before anything that can stall; Cue's log and settings, the go-ahead, then GPUI with no window (headless: no DirectX device, no vsync thread) until Cue quits, and what it was still writing. Return: Err with the reason when this process was not started by a running Cue.
pub fn run() -> Result<(), String> {
    let asks = child::asks();
    let attached = attach(child::send)?;
    dictionary::set_dirs(host::start("cue.log")?);
    let peer = attached.join()?;
    gpui_kit::application()
        .with_quit_mode(gpui_kit::QuitMode::Explicit)
        .with_windowing(WindowingRequest::Headless)
        .run(move |cx| child::start(cx, asks, peer));
    child::finish_writes();
    Ok(())
}
