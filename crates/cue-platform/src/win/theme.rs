//! File: theme.rs
//! Purpose: Read the Windows appearance settings Cue follows: dark mode for apps (which the tray menu and the "System" theme follow, and hear when it changes) and whether windows may animate.
//! Contents: system_uses_dark_theme — registry `AppsUseLightTheme`; dark when it is 0 (light when unreadable is the OS default); watch_dark_theme / follow — call back at each change of its key, from a thread asleep in the kernel; animations_on — the system animation setting; tests.

use windows::core::{w, Error, Owned, Result, BOOL, PCWSTR};
use windows::Win32::Foundation::WAIT_OBJECT_0;
use windows::Win32::System::Registry::{
    RegGetValueW, RegNotifyChangeKeyValue, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, RRF_RT_REG_DWORD,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject, INFINITE};
use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS};

/// The key that holds the user's light or dark choice.
const PERSONALIZE: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");

/// Whether Windows is set to dark mode for apps (the AppsUseLightTheme value is 0). Return: false when it cannot be read. Safety: a registry read into a buffer of the size passed.
pub fn system_uses_dark_theme() -> bool {
    let (mut light, mut size) = (1u32, size_of::<u32>() as u32);
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PERSONALIZE,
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

/// Calls `on_change` once now and after every change of Windows' personalization key (dark mode among its values, so the callee compares), on a thread of its own that sleeps in the kernel in between and lives as long as the process. Input: the callback. A failure is logged: changes are then not heard.
pub fn watch_dark_theme(on_change: fn()) {
    let watch = move || {
        if let Err(e) = follow(PERSONALIZE, on_change) {
            cue_runtime::log::note(&format!("theme: Windows' dark mode is not watched any more: {e}"));
        }
    };
    if let Err(e) = cue_runtime::guard::spawn("theme-watch", 256 * 1024, watch) {
        cue_runtime::log::note(&format!("theme: Windows' dark mode cannot be watched: {e}"));
    }
}

/// The watch: each round asks for the next change before it calls back, so none between two rounds is missed. Inputs: the key under the current user and the callback. Return: only the failure that ended it. Safety: the key and the event are owned here and outlive every call that uses them.
fn follow(path: PCWSTR, on_change: impl Fn()) -> Result<()> {
    let mut key = HKEY::default();
    unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path, None, KEY_NOTIFY, &mut key) }.ok()?;
    let (key, changed) = unsafe { (Owned::new(key), Owned::new(CreateEventW(None, false, false, None)?)) };
    loop {
        unsafe { RegNotifyChangeKeyValue(*key, false, REG_NOTIFY_CHANGE_LAST_SET, Some(*changed), true) }.ok()?;
        on_change();
        if unsafe { WaitForSingleObject(*changed, INFINITE) } != WAIT_OBJECT_0 {
            return Err(Error::from_win32());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use windows::core::{w, PCWSTR};
    use windows::Win32::System::Registry::{RegDeleteKeyW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_DWORD};

    use super::follow;

    /// A key of the test's own, so the user's theme is never touched.
    const KEY: PCWSTR = w!(r"Software\dev.cue.test.theme");

    /// Writes a number into the test's key, made when missing. Input: the number.
    fn write(value: u32) {
        let data = std::ptr::from_ref(&value).cast();
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, KEY, w!("Light"), REG_DWORD.0, Some(data), 4) }.ok().expect("write the key");
    }

    /// The watch calls back at its start and once a value of the key is written, not in between, and ends with an error when it cannot go on.
    #[test]
    fn each_change_of_the_key_calls_back() {
        write(0);
        let (tx, heard) = channel();
        let watch = std::thread::spawn(move || follow(KEY, move || tx.send(()).expect("the test hears")));
        let soon = Duration::from_secs(10);
        heard.recv_timeout(soon).expect("the call at the start");
        for value in [1, 0] {
            assert!(heard.recv_timeout(Duration::from_millis(100)).is_err(), "called without a change");
            write(value);
            heard.recv_timeout(soon).expect("the call at a change");
        }
        unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, KEY) }.ok().expect("delete the key");
        assert!(watch.join().expect("the watch").is_err());
    }
}
