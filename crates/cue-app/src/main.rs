//! File: crates/cue-app/src/main.rs
//! Purpose: `cue-gpui`, the GPUI experiment: Cue's dictionary Card and Search window drawn with GPUI instead of a webview, as a separate executable on `cue_lib` and Cue's own data. It runs instead of Cue (both would fight over the shortcut), resident in the tray with no window until the Dictionary shortcut is pressed.
//! Contents: the modules (the composition root: the WindowHost, the dictionary's windows, tray, Win32, the dev Kit window and the views' wiring; the dictionary's behaviour is `cue_features::dictionary`, its drawing `cue_ui::dictionary`); main — harden the process, one instance (`--quit` asks the running one to quit), set up cue_lib, run GPUI until Quit (`--kit` opens only the dev Kit window); failed — the start failure.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod card;
mod kit;
mod platform;
mod popup;
mod search;
mod tray;
mod views;
mod window_host;

/// Starts cue-gpui: DLL search hardened first; `--quit` only asks a running cue-gpui to quit; a launch while one runs only asks it to open its window and exits (one process, one keyboard hook); then Cue's data folders, log and settings, then GPUI with no window and headless (no DirectX device, no vsync thread: idle costs nothing), kept alive until Quit. `--kit` opens only the dev Kit window, beside a running cue-gpui. Return: the exit code, 1 when Windows names no data folder or the single-instance events cannot be made.
fn main() -> std::process::ExitCode {
    cue_lib::harden_process();
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--quit") {
        platform::ask_quit();
        return std::process::ExitCode::SUCCESS;
    }
    let kit = args.iter().any(|a| a == "--kit");
    let instance = if kit {
        None
    } else {
        match platform::claim() {
            Ok(Some(first)) => Some(first),
            Ok(None) => return std::process::ExitCode::SUCCESS,
            Err(e) => return failed(&e),
        }
    };
    if let Err(e) = cue_lib::host::start("cue.log") {
        return failed(&e);
    }
    cue_runtime::log::note("gpui: started");
    let windowing = if kit {
        gpui_kit::WindowingRequest::Windowed(gpui_kit::GraphicalEnvironment::detect())
    } else {
        gpui_kit::WindowingRequest::Headless
    };
    gpui_kit::application().with_quit_mode(gpui_kit::QuitMode::Explicit).with_windowing(windowing).run(move |cx| match instance {
        Some(instance) => app::launch(cx, instance),
        None => app::launch_kit(cx),
    });
    std::process::ExitCode::SUCCESS
}

/// Reports why cue-gpui could not start. Input: the reason. Return: the failure exit code.
fn failed(reason: &str) -> std::process::ExitCode {
    eprintln!("cue-gpui: {reason}");
    std::process::ExitCode::FAILURE
}
