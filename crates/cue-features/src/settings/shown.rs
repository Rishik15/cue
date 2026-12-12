//! File: crates/cue-features/src/settings/shown.rs
//! Purpose: The values a Settings window shows, kept as the Tauri window keeps them (`src/settings.ts` `useSetting`): a choice shows at once; while saves of a key are in flight the newest choice stays shown; when the last one is answered the window shows the value Cue has now, so a refused save rolls back and an older answer never undoes a newer choice.
//! Contents: Shown — the values, the confirmed ones and the saves in flight; tests.

use std::collections::HashMap;

use cue_process::surface::Values;
use serde_json::Value;

/// The window's values: what it shows, what Cue last confirmed, and how many saves of each key are still unanswered.
#[derive(Debug, Default)]
pub struct Shown {
    values: Values,
    confirmed: Values,
    pending: HashMap<String, u32>,
}

impl Shown {
    /// The values a window opens on, all confirmed. Input: them. Return: the store.
    pub fn new(values: Values) -> Self {
        Shown { confirmed: values.clone(), values, pending: HashMap::new() }
    }

    /// What a key shows. Input: the key. Return: its value, None when Cue has none (its default is shown).
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.values.get(key).filter(|v| !v.is_null())
    }

    /// The user chose a value: it shows at once and a save of it is in flight. Inputs: the key and the value.
    pub fn choose(&mut self, key: &str, value: Value) {
        *self.pending.entry(key.to_owned()).or_default() += 1;
        self.values.insert(key.to_owned(), value);
    }

    /// Cue answered a save: the value it has now is confirmed, and shown once no other save of the key is in flight. Inputs: the key and the value.
    pub fn saved(&mut self, key: &str, now: Value) {
        let left = self.pending.get_mut(key).map_or(0, |n| {
            *n = n.saturating_sub(1);
            *n
        });
        if left == 0 {
            self.pending.remove(key);
            self.values.insert(key.to_owned(), now.clone());
        }
        self.confirmed.insert(key.to_owned(), now);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::Shown;

    /// A choice shows at once; with two saves in flight the first answer does not undo the newer choice; the last answer shows what Cue has, so a refused save rolls back.
    #[test]
    fn a_choice_shows_until_the_last_answer() {
        let mut s = Shown::new([("theme_mode".to_owned(), json!("System"))].into_iter().collect());
        s.choose("theme_mode", json!("Dark"));
        s.choose("theme_mode", json!("Light"));
        assert_eq!(s.get("theme_mode"), Some(&json!("Light")));
        s.saved("theme_mode", json!("Dark"));
        assert_eq!(s.get("theme_mode"), Some(&json!("Light")));
        s.saved("theme_mode", json!("Dark"));
        assert_eq!(s.get("theme_mode"), Some(&json!("Dark")));
        s.choose("open_on_launch", json!(true));
        s.saved("open_on_launch", json!(null));
        assert_eq!(s.get("open_on_launch"), None);
    }
}
