//! File: crates/cue-app/src/surface.rs
//! Purpose: Cue's windows in their one warm process, both sides of `cue_process::surface`: the resident process starts it and opens, fills and closes one window after another in it, and this executable started with `--window` is that process (`run`), which claims no instance, tray or keyboard.
//! Contents: WINDOWS — the process and its windows; SETTINGS — the Settings window's generation while it is up; theme — the theme as it is now; start — start it ahead of the first window, and follow Windows' dark mode; theme_changed — have the windows follow the theme; open_kit — the dev Kit window; open_settings — the Settings window, or bring it forward; open_dictionary / show_dictionary — the dictionary's; close; finish — at Cue's quit; report — log what became of a window, save a setting the Settings window chose, and queue the rest for the app; settings_told — what the Settings window told; run — the window process's whole life.

use std::sync::{LazyLock, Mutex};

use cue_features::dictionary::{self, Event};
use cue_features::settings;
use cue_lib::host;
use cue_process::surface::{attach, Ask, Show, Surfaces, Theme, Told, Update, View};
use cue_runtime::lock::lock;
use cue_runtime::log::note;
use gpui_kit::WindowingRequest;

use crate::child;

/// The window process and the window up in it.
static WINDOWS: LazyLock<Surfaces> = LazyLock::new(|| Surfaces::new(theme, report));

/// The Settings window's generation from its open until it is gone, so a second open brings it forward and its messages reach the settings.
static SETTINGS: Mutex<Option<u64>> = Mutex::new(None);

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

/// Opens the Kit window, closing the window up; it waits for nothing, so any thread may call it.
pub fn open_kit() {
    match WINDOWS.open() {
        Ok(id) => WINDOWS.show(id, View::Kit),
        Err(e) => note(&format!("surface: could not open: {e}")),
    }
}

/// Opens the Settings window on the settings as they are now, closing the window up, or brings it forward when it is up (Tauri's `tray::open_settings`); it waits for nothing (one read of the Run entry), so any thread may call it.
pub fn open_settings() {
    let mut up = lock(&SETTINGS);
    if let Some(id) = *up {
        return WINDOWS.tell(id, &Ask::Raise);
    }
    match WINDOWS.open() {
        Ok(id) => {
            *up = Some(id);
            drop(up);
            WINDOWS.show(id, View::Settings(settings::values()));
        }
        Err(e) => note(&format!("surface: could not open Settings: {e}")),
    }
}

/// Asks for a dictionary window, which shows nothing until `show_dictionary`; it waits for nothing. Return: its generation, which every `Event::Surface` of it names, or why the window process cannot be started now.
pub fn open_dictionary() -> Result<u64, String> {
    WINDOWS.open()
}

/// Has the dictionary window built and shown. Inputs: its generation and what it opens on.
pub fn show_dictionary(id: u64, show: Show) {
    WINDOWS.show(id, View::Dictionary(show));
}

/// Closes a window without waiting; nothing when it is no longer the one up. Input: its generation.
pub fn close(id: u64) {
    WINDOWS.close(id);
}

/// Ends the window process and waits, at most 2 s, until it has finished its Looked Up writes; it blocks, so not on the GPUI thread.
pub fn finish() {
    WINDOWS.finish();
}

/// Logs what became of a window and queues it for the app, which knows its own by the generation (on the process's thread); what the Settings window told goes to the settings instead. Inputs: the generation and the update.
fn report(id: u64, update: Update) {
    if settings_told(id, &update) {
        return;
    }
    match &update {
        Update::Told(told) => note(&format!("surface: {id} {told:?}")),
        Update::Ended(Ok(())) => note("surface: its process ended"),
        Update::Ended(Err(why)) => note(&format!("surface: {id} failed: {why}")),
    }
    dictionary::send(Event::Surface(id, update));
}

/// Handles what the Settings window told: a choice is saved in order and its answer sent back (never logged: it is the user's), its end forgets it; anything else of it goes on like any window's. Inputs: the generation and the update. Return: whether it was a choice, which goes no further.
fn settings_told(id: u64, update: &Update) -> bool {
    let mut up = lock(&SETTINGS);
    if *up != Some(id) {
        return false;
    }
    match update {
        Update::Told(Told::Set(key, value)) => {
            settings::save_in_order(key.clone(), value.clone(), move |key, now| WINDOWS.tell(id, &Ask::Setting(key, now)));
            return true;
        }
        Update::Told(Told::Closed) | Update::Ended(_) => *up = None,
        Update::Told(_) => {}
    }
    false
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
