//! File: crates/cue-platform/src/lib.rs
//! Purpose: cue-platform, the OS calls both hosts (the Tauri app's `cue_lib` and the GPUI port) share, behind one API so neither mentions Win32: `win` is the real backend, `stub` keeps other targets compiling until their twins exist. No Tauri, no GPUI.
//! Contents: work_area_of — the work area and scale of the monitor a window or the pointer is on (`monitor` on Windows: the monitor under a point, a window or the pointer); system_uses_dark_theme — whether Windows is set to dark apps; watch_dark_theme — hear when that may have changed; animations_on — whether it lets windows animate; display_at / normal_bounds — the monitor holding a point, and a window's bounds as neither minimized, maximized nor snapped; float_window / place_window / move_window / hide_window — a window above the others, moved and sized in one step (in the topmost band or, `move_window`, where it is), and hidden without activating anything; allow_foreground — let another process bring its window to the front; in_front / watch_front / FrontWatch / roots / class_and_owner — whether the word's window is still in front, the hooks that close a window when the user clicks away, and a window's root and class for the log; end_with_parent / TiedChild / process_parents / ProcessExit / end_self — a child that must not outlive Cue, one created so that it cannot, who started whom, waiting for a child's end, ending this process at once; PipeServer / PipeEnd — the named pipe between Cue and one child; random_key — an unguessable name or key.

mod random;
pub use random::random_key;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;

#[cfg(not(windows))]
mod stub;
#[cfg(not(windows))]
pub use stub::*;
