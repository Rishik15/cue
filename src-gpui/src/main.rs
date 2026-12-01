//! File: main.rs
//! Purpose: `cue-gpui`, the GPUI experiment: Cue's dictionary Card and Search window drawn with GPUI instead of a webview, as a separate executable on `cue_lib` and Cue's own data. It runs instead of Cue (both would fight over the shortcut), resident in the tray with no window until the Dictionary shortcut is pressed.
//! Contents: the modules; main — harden the process, set up cue_lib, run GPUI until Quit.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod card;
mod entry;
mod events;
mod glyphs;
mod lookup;
mod nav;
mod platform;
mod popup;
mod search;
mod search_ui;
mod surface;
mod theme;
mod tray;

/// Starts cue-gpui: DLL search hardened first, then Cue's data folders, log and settings, then GPUI with no window and headless (no DirectX device, no vsync thread: idle costs nothing), kept alive until Quit. Return: the exit code, 1 when Windows names no data folder.
fn main() -> std::process::ExitCode {
    cue_lib::harden_process();
    if let Err(e) = cue_lib::host::start("cue.log") {
        eprintln!("cue-gpui: {e}");
        return std::process::ExitCode::FAILURE;
    }
    cue_lib::host::note("gpui: started");
    gpui_kit::application()
        .with_quit_mode(gpui_kit::QuitMode::Explicit)
        .with_windowing(gpui_kit::WindowingRequest::Headless)
        .run(app::launch);
    std::process::ExitCode::SUCCESS
}
