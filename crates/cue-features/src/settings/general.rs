//! File: crates/cue-features/src/settings/general.rs
//! Purpose: The General page's choices as the Tauri page defines them (`src/pages/General.tsx`, `src/theme.ts`): the keys it writes, the colour modes, and the unload delays shown as labels but stored as seconds.
//! Contents: the keys; MODES; UNLOAD / unload_label — the delays and the label of a stored one; tests.

use cue_lib::host::UNLOAD_DEFAULT_SECS;

/// Launch at Login: the Run entry, not a key of the settings file (`settings::autostart`).
pub const LOGIN: &str = "launch_at_login";
/// Open Settings on Launch.
pub const OPEN_ON_LAUNCH: &str = "open_on_launch";
/// The colour mode.
pub const MODE: &str = "theme_mode";
/// The theme family.
pub const FAMILY: &str = "theme_family";
/// Unload Models When Idle, in seconds.
pub const UNLOAD_SECS: &str = "unload_after_secs";
/// Every key the General page shows.
pub const KEYS: [&str; 5] = [LOGIN, OPEN_ON_LAUNCH, MODE, FAMILY, UNLOAD_SECS];

/// The colour modes, in the segmented control's order.
pub const MODES: [&str; 3] = ["System", "Light", "Dark"];

/// The unload delays: label and seconds (-1 never, 0 at once), in the menu's order.
pub const UNLOAD: [(&str, i64); 4] = [("After 2 Minutes", 120), ("After 5 Minutes", 300), ("Immediately", 0), ("Never", -1)];

/// Which delay a stored value shows: the one with its seconds, the default when unset, the first when none matches (`useChoice`). Input: the stored seconds. Return: the index into `UNLOAD`.
pub fn unload_label(secs: Option<i64>) -> usize {
    let secs = secs.unwrap_or(UNLOAD_DEFAULT_SECS);
    UNLOAD.iter().position(|(_, s)| *s == secs).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::{unload_label, UNLOAD};

    /// Unset shows the default (2 minutes); each stored delay shows its label; an unknown one shows the first.
    #[test]
    fn a_stored_delay_shows_its_label() {
        assert_eq!(unload_label(None), 0);
        assert_eq!(UNLOAD[unload_label(Some(-1))].0, "Never");
        assert_eq!(UNLOAD[unload_label(Some(0))].0, "Immediately");
        assert_eq!(unload_label(Some(77)), 0);
    }
}
