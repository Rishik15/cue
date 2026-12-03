//! File: crates/cue-app/src/main.rs
//! Purpose: `cue-gpui`, the GPUI experiment: Cue's dictionary Card and Search window drawn with GPUI instead of a webview, as a separate executable on `cue_lib` and Cue's own data. It runs instead of Cue (both would fight over the shortcut), resident in the tray with no window until the Dictionary shortcut is pressed.
//! Contents: the modules (the composition root: windows, tray, Win32, the dev Kit window and the views' wiring; the dictionary's behaviour is `cue_features::dictionary`, its drawing `cue_ui::dictionary`); main — harden the process, set up cue_lib, run GPUI until Quit (`--kit` opens only the dev Kit window).
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod card;
mod kit;
mod platform;
mod popup;
mod search;
mod tray;
mod views;

/// Starts cue-gpui: DLL search hardened first, then Cue's data folders, log and settings, then GPUI with no window and headless (no DirectX device, no vsync thread: idle costs nothing), kept alive until Quit. Return: the exit code, 1 when Windows names no data folder.
fn main() -> std::process::ExitCode {
    cue_lib::harden_process();
    if let Err(e) = cue_lib::host::start("cue.log") {
        eprintln!("cue-gpui: {e}");
        return std::process::ExitCode::FAILURE;
    }
    cue_lib::host::note("gpui: started");
    let kit = std::env::args().any(|a| a == "--kit");
    let windowing = if kit {
        gpui_kit::WindowingRequest::Windowed(gpui_kit::GraphicalEnvironment::detect())
    } else {
        gpui_kit::WindowingRequest::Headless
    };
    gpui_kit::application().with_quit_mode(gpui_kit::QuitMode::Explicit).with_windowing(windowing).run(move |cx| {
        if kit {
            app::launch_kit(cx)
        } else {
            app::launch(cx)
        }
    });
    std::process::ExitCode::SUCCESS
}
