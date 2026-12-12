//! File: crates/cue-app/src/tray.rs
//! Purpose: The experiment's tray icon (Cue's icon) with its items, Settings (as Cue's tray), Open Search and Quit, through the `tray-icon` crate on the GPUI thread: its hidden window is pumped by GPUI's own message loop, and a chosen item goes on the event queue. The icon is what keeps cue-gpui reachable with no window open.
//! Contents: Tray — the icon kept alive as a GPUI global; start — build it; icon — Cue's tray icon decoded from its PNG.

use gpui_kit::{App, Global};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use cue_features::dictionary::{send, Event};

/// The tray icon; dropping it removes it.
struct Tray(#[allow(dead_code)] TrayIcon);

impl Global for Tray {}

/// Cue's 32 px tray icon (16-bit PNG), decoded to 8-bit RGBA. Return: the icon, or why it could not be made.
fn icon() -> Result<Icon, String> {
    let mut decoder = png::Decoder::new(&include_bytes!("../../../src-tauri/icons/tray.png")[..]);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut rgba = vec![0; reader.output_buffer_size()];
    let frame = reader.next_frame(&mut rgba).map_err(|e| e.to_string())?;
    rgba.truncate(frame.buffer_size());
    Icon::from_rgba(rgba, frame.width, frame.height).map_err(|e| e.to_string())
}

/// Builds the tray icon with Settings, Open Search and Quit; Settings opens at once, the others are queued as events. Input: the app. Return: Err with the reason when the icon could not be made.
pub fn start(cx: &mut App) -> Result<(), String> {
    let settings = MenuItem::new("Settings…", true, None);
    let (open, quit) = (MenuItem::new("Open Search", true, None), MenuItem::new("Quit", true, None));
    let menu = Menu::new();
    menu.append_items(&[&settings, &open, &PredefinedMenuItem::separator(), &quit]).map_err(|e| e.to_string())?;
    let (settings_id, open_id, quit_id) = (settings.id().clone(), open.id().clone(), quit.id().clone());
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
        if e.id == settings_id {
            crate::surface::open_settings();
        } else if e.id == open_id {
            send(Event::OpenSearch);
        } else if e.id == quit_id {
            send(Event::Quit);
        }
    }));
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Cue (GPUI experiment)")
        .with_icon(icon()?)
        .build()
        .map_err(|e| e.to_string())?;
    cx.set_global(Tray(tray));
    Ok(())
}
