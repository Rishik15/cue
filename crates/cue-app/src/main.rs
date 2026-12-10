//! File: crates/cue-app/src/main.rs
//! Purpose: `cue-gpui`, the GPUI experiment: Cue's dictionary Card and Search window drawn with GPUI instead of a webview, as a separate executable on `cue_lib` and Cue's own data. It runs instead of Cue (both would fight over the shortcut), resident in the tray with no window until the Dictionary shortcut is pressed.
//! Contents: the modules (the composition root: the WindowHost, the dictionary's windows, tray, Win32, the dev Kit window and the views' wiring; the dictionary's behaviour is `cue_features::dictionary`, its drawing `cue_ui::dictionary`); Launch / launch — what the command line asks for; main — harden the process and do it (one instance; `--quit` and `--open-kit` ask the running one; `--window <role>` is one window's own process, `surface`; `--kit` opens only the dev Kit window); start — set up cue_lib and run GPUI; failed — the start failure; tests.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod card;
mod kit;
mod platform;
mod popup;
mod search;
mod surface;
mod tray;
mod views;
mod window_host;

use platform::{Ask, Instance};

/// What this launch is, by its first word.
#[derive(Debug, PartialEq)]
enum Launch<'a> {
    /// `--window <role>`: the process of one window, started by a running cue-gpui.
    Window(Option<&'a str>),
    /// `--quit` or `--open-kit` (dev): only asks the running one.
    Ask(Ask),
    /// `--kit`: the dev Kit window alone, beside a running one.
    Kit,
    /// The resident app.
    Resident,
}

/// What a command line asks for; a window's process is decided first, so nothing it is started with makes it claim the instance or the tray. Input: the words after the executable. Return: the launch.
fn launch(args: &[String]) -> Launch<'_> {
    let has = |word: &str| args.iter().any(|a| a == word);
    if let Some(at) = args.iter().position(|a| a == "--window") {
        Launch::Window(args.get(at + 1).map(String::as_str))
    } else if has("--quit") {
        Launch::Ask(Ask::Quit)
    } else if has("--open-kit") {
        Launch::Ask(Ask::Kit)
    } else if has("--kit") {
        Launch::Kit
    } else {
        Launch::Resident
    }
}

/// Starts cue-gpui: DLL search hardened first, then what the command line asks for (`Launch`). Return: the exit code, 1 when it could not start.
fn main() -> std::process::ExitCode {
    cue_lib::harden_process();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = match launch(&args) {
        Launch::Window(role) => surface::run(role),
        Launch::Ask(what) => {
            platform::ask(what);
            Ok(())
        }
        Launch::Kit => start(None),
        Launch::Resident => match platform::claim() {
            Ok(Some(first)) => start(Some(first)),
            other => other.map(|_| ()),
        },
    };
    done.map_or_else(|e| failed(&e), |()| std::process::ExitCode::SUCCESS)
}

/// Runs the resident app, or the dev Kit window: Cue's data folders, log and settings, then GPUI. The resident app (one process, one keyboard hook: a launch while one runs only asked it to open its window) has no window and starts headless (no DirectX device, no vsync thread: idle costs nothing), kept alive until Quit. Input: the single-instance events, None for the Kit window. Return: Err when Windows names no data folder.
fn start(instance: Option<Instance>) -> Result<(), String> {
    cue_lib::host::start("cue.log")?;
    cue_runtime::log::note("gpui: started");
    let windowing = if instance.is_none() {
        gpui_kit::WindowingRequest::Windowed(gpui_kit::GraphicalEnvironment::detect())
    } else {
        gpui_kit::WindowingRequest::Headless
    };
    gpui_kit::application().with_quit_mode(gpui_kit::QuitMode::Explicit).with_windowing(windowing).run(move |cx| match instance {
        Some(instance) => app::launch(cx, instance),
        None => {
            app::launch_kit(cx);
        }
    });
    Ok(())
}

/// Reports why cue-gpui could not start. Input: the reason. Return: the failure exit code.
fn failed(reason: &str) -> std::process::ExitCode {
    eprintln!("cue-gpui: {reason}");
    std::process::ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use super::{launch, Ask, Launch};

    /// A window's process is one whatever else is on its command line, so it never reaches the single-instance claim; the other launches keep their words.
    #[test]
    fn a_windows_process_is_decided_first() {
        let words = |line: &str| line.split_whitespace().map(String::from).collect::<Vec<_>>();
        for (line, want) in [
            ("--window kit", Launch::Window(Some("kit"))),
            ("--kit --quit --window kit", Launch::Window(Some("kit"))),
            ("--window", Launch::Window(None)),
            ("--quit", Launch::Ask(Ask::Quit)),
            ("--open-kit", Launch::Ask(Ask::Kit)),
            ("--kit", Launch::Kit),
            ("--background", Launch::Resident),
            ("", Launch::Resident),
        ] {
            assert_eq!(launch(&words(line)), want, "{line}");
        }
    }
}
