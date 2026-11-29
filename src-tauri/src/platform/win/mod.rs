//! File: win/mod.rs
//! Purpose: Windows backend for `platform`.
//! Contents: watch_typing / stop_typing — the keyboard watcher for snippet expansion; watch_clipboard / stop_clipboard_watch — copied text, for a note collecting it; local_time; play_wav (the OS end of `sound`); float_window / place_window; foreground_app name, insert (typing and paste), selection read (`read`, `text_read`: the one Transform Text read, with its `Grace`; `capture` for the dictionary until ticket 04; `press_target` at the press, `menu_open_at_press` on the worker, `wake_clipboard_waits` for a cancel, which also ends a grace), speaker mute, text before the cursor, submit key, clipboard primitives, elevation and IME checks, overlay window (made on first use, `host`), `front_watch` (what closes the dictionary window when the user clicks or switches away), tray popup menu, working-set trim, deferred directory removal, process helpers for the speech worker, zip unpacking, the pointer and monitor work area (`monitor`, the one placement path), start_input_pump / wake_input / send_keys / send_menu_mask / os_modifiers (the keyboard thread of the `input` module and its marked key sending).

mod app_ids;
mod app_name;
mod archive;
mod audio_mute;
mod borrow;
mod cf_html;
mod cleanup;
mod clip_watch;
mod clipboard;
mod clipboard_tx;
mod clock;
mod com;
mod context;
mod disk;
mod elevation;
mod focus;
mod fonts;
mod front_watch;
mod grab;
mod hardware;
mod host;
mod ime;
mod input;
mod insert;
mod installed_apps;
mod mem;
mod menu;
mod monitor;
mod open;
pub mod overlay;
mod palette;
mod paste;
mod popup;
mod port_owner;
mod process;
mod screen;
mod selection;
mod shape;
mod sound;
mod text_read;
mod theme;
mod topmost;
mod typing;
mod watcher;

pub use app_name::{foreground_app, list_apps};
pub use archive::extract_zip;
pub use audio_mute::{mute_output, unmute_output};
pub use cleanup::{remove_dirs_after_exit, run_job as run_cleanup_job, wait_for_pending_cleanup};
pub use clip_watch::{stop as stop_clipboard_watch, watch as watch_clipboard};
pub use clipboard::set_plain_text as copy_text;
pub use clipboard::unicode_text as clipboard_text;
pub use clock::local_time;
pub use context::{focused_is_password, uia_selection};
pub use disk::free_bytes;
pub use focus::{capture_target, focus_window, foreground_window, press_target, raise_window, window_owner};
pub use front_watch::{class_and_owner, in_front, roots, watch as watch_front, FrontWatch};
pub use grab::{
    close_selector, grab_region, ocr::languages as ocr_languages, ocr::recognize as recognize_text,
    ocr::recognize_file as recognize_image_file,
};
pub use hardware::{summary as machine_summary, total_ram_mb, weak_machine};
pub use input::{lift_blocked, os_modifiers, send_keys, send_menu_mask, start_input_pump, wake_input};
pub use insert::{insert, replace, replace_rich};
pub use mem::trim_working_set;
pub use menu::menu_open_at_press;
pub use monitor::{displays, work_area_of};
pub use open::{open_url, run_installer};
pub use popup::show_menu;
pub use port_owner::port_owner;
pub use process::{
    background_engine, background_thread, disable_power_throttling, end_with_parent, harden_process, hide_console, performance_cores,
    process_killer,
};
pub use screen::{caret_in, pointer_box, selection_anchor};
pub use selection::{capture, uia_selection_for};
pub use sound::play_wav;
pub use text_read::{read, wake as wake_clipboard_waits, Grace};
pub use theme::system_uses_dark_theme;
pub use topmost::{float_window, place_window};
pub use typing::{stop as stop_typing, watch as watch_typing};

/// Whether the focused app is one Cue's input cannot reach (it runs as administrator while Cue does not).
pub fn input_blocked() -> bool {
    elevation::target_blocks_input()
}
