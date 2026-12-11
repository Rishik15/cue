//! File: theme.rs
//! Purpose: Read the Windows appearance settings Cue follows: dark mode for apps and whether windows may animate.
//! Contents: system_uses_dark_theme — registry `AppsUseLightTheme`; dark when it is 0 (light when unreadable is the OS default); animations_on — the system animation setting.

use windows::core::{w, BOOL};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS};

/// Whether Windows is set to dark mode for apps (the AppsUseLightTheme value is 0). Return: false when it cannot be read. Safety: a registry read into a buffer of the size passed.
pub fn system_uses_dark_theme() -> bool {
    let (mut light, mut size) = (1u32, size_of::<u32>() as u32);
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut light as *mut u32 as *mut _),
            Some(&mut size),
        )
    };
    status.0 == 0 && light == 0
}

/// Whether the system lets windows animate (Settings, Accessibility, Visual effects, Animation effects). Read afresh each time a window opens. Return: true when it cannot be read.
///
/// Safety: `on` is a valid BOOL out-parameter of the size the query writes.
pub fn animations_on() -> bool {
    let mut on = BOOL(1);
    let read =
        unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    read.is_err() || on.as_bool()
}
