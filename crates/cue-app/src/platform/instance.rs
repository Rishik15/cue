//! File: crates/cue-app/src/platform/instance.rs
//! Purpose: One cue-gpui per session (the Tauri app's single-instance guard, whose plugin is Tauri's own): the first launch creates two named auto-reset events, and a later launch only signals one and exits, so no second keyboard hook ever starts. `activate` asks the first to open its window (the Tauri app opens Settings; cue-gpui has only Search yet), `quit` asks it to quit as the tray's Quit does, `kit` (dev) asks it to open the Kit window in a process of its own. One named small thread waits on all, blocked in the kernel, so idle costs nothing.
//! Contents: ACTIVATE / QUIT / KIT — the event names; Ask — what a later launch asks; Instance — the first launch's events; claim — be the first or ask it to activate; ask — ask a running one something; listen / wait — the thread that hands each ask on.

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateEventW, OpenEventW, SetEvent, WaitForMultipleObjects, EVENT_MODIFY_STATE, INFINITE};

/// The event a later launch sets to ask for the window; it also marks the first launch, in the session's namespace.
const ACTIVATE: PCWSTR = w!("Local\\dev.cue.gpui.activate");
/// The event `--quit` sets to end the running one.
const QUIT: PCWSTR = w!("Local\\dev.cue.gpui.quit");
/// The event `--open-kit` sets to open the Kit window in its own process.
const KIT: PCWSTR = w!("Local\\dev.cue.gpui.kit");

/// What a later launch asks of the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Activate,
    Quit,
    Kit,
}

/// The first launch's events, as raw handles so the listening thread can own them; they live as long as the process.
pub struct Instance {
    activate: isize,
    quit: isize,
    kit: isize,
}

/// Makes this launch the first, or, when one runs already, asks it to activate. Return: the events for the first launch, None when another runs (it was asked), Err with the reason when the events could not be made. Safety: plain kernel object calls; the handles are closed or kept for the life of the process.
pub fn claim() -> Result<Option<Instance>, String> {
    let activate = unsafe { CreateEventW(None, false, false, ACTIVATE) }.map_err(|e| e.to_string())?;
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            let _ = SetEvent(activate);
            let _ = CloseHandle(activate);
        }
        return Ok(None);
    }
    let quit = unsafe { CreateEventW(None, false, false, QUIT) }.map_err(|e| e.to_string())?;
    let kit = unsafe { CreateEventW(None, false, false, KIT) }.map_err(|e| e.to_string())?;
    Ok(Some(Instance { activate: activate.0 as isize, quit: quit.0 as isize, kit: kit.0 as isize }))
}

/// Asks the running cue-gpui something. Input: what. Return: whether one was running and was asked. Safety: as `claim`.
pub fn ask(what: Ask) -> bool {
    let name = match what {
        Ask::Activate => ACTIVATE,
        Ask::Quit => QUIT,
        Ask::Kit => KIT,
    };
    let Ok(event) = (unsafe { OpenEventW(EVENT_MODIFY_STATE, false, name) }) else {
        return false;
    };
    unsafe {
        let asked = SetEvent(event).is_ok();
        let _ = CloseHandle(event);
        asked
    }
}

/// Starts the thread that hands each ask of a later launch to `on`. Input: the first launch's events and the handler (it runs on that thread, so it must only queue). Return: Err with the reason when the thread could not start.
pub fn listen(instance: Instance, on: fn(Ask)) -> Result<(), String> {
    std::thread::Builder::new()
        .name("cue-instance".into())
        .stack_size(64 * 1024)
        .spawn(move || wait(&instance, on))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Waits on the events for the life of the process, calling `on` for each signal; a failed wait ends the thread (logged). Input: the events and the handler. Safety: the handles stay open for the life of the process.
fn wait(instance: &Instance, on: fn(Ask)) {
    let handles = [HANDLE(instance.activate as _), HANDLE(instance.quit as _), HANDLE(instance.kit as _)];
    loop {
        let signalled = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
        match signalled.0.wrapping_sub(WAIT_OBJECT_0.0) {
            0 => on(Ask::Activate),
            1 => on(Ask::Quit),
            2 => on(Ask::Kit),
            _ => return cue_runtime::log::note("gpui: the second-launch wait failed; a later launch can no longer reach this one"),
        }
    }
}
