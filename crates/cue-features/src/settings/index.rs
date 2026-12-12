//! File: crates/cue-features/src/settings/index.rs
//! Purpose: Search over the actual settings, not only the pages, as the Tauri window's sidebar does (`src/search.ts`, ported as is): every setting a user can change with the page it lives on and its extra words, the matching (the query trimmed and lowercased, found anywhere in a page's name, a setting's name or its words), and a label split around its first match for the mark.
//! Contents: Entry / SETTINGS — the index; Page / PAGES — a page as search sees it, and the pages there are; Group — a page's matches; search — pages and settings matching a query, grouped by page in page order; picks — the results in order, as Enter and the arrows walk them; parts — a label split around its match; tests.

/// One indexed setting: its id (the row it opens), its page's id, its label and the extra words it is found by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: &'static str,
    pub page: &'static str,
    pub label: &'static str,
    pub words: &'static str,
}

/// Every setting a user can change, in `src/search.ts`'s order.
pub const SETTINGS: &[Entry] = &[
    Entry { id: "launch-login", page: "general", label: "Launch at Login", words: "startup autostart tray boot" },
    Entry { id: "open-on-launch", page: "general", label: "Open Settings on Launch", words: "window start" },
    Entry { id: "dictation-shortcut", page: "shortcuts", label: "Dictation Shortcut", words: "hotkey key keyboard record" },
    Entry { id: "selection-shortcut", page: "shortcuts", label: "Transform Text Shortcut", words: "hotkey key keyboard rules selection" },
    Entry { id: "grab-shortcut", page: "shortcuts", label: "Grab Text Shortcut", words: "hotkey key keyboard ocr screen capture" },
    Entry {
        id: "define-shortcut",
        page: "shortcuts",
        label: "Dictionary Shortcut",
        words: "hotkey key keyboard define word meaning lookup",
    },
    Entry { id: "notes-shortcut", page: "shortcuts", label: "Notes Shortcut", words: "hotkey key keyboard note scratchpad quick" },
    Entry { id: "settings-shortcut", page: "shortcuts", label: "Settings Shortcut", words: "hotkey key keyboard open preferences window" },
    Entry {
        id: "ocr-languages",
        page: "text",
        label: "Installed in Windows",
        words: "recognition languages ocr language install windows text recognition",
    },
    Entry {
        id: "snippets-expand",
        page: "snippets",
        label: "Expand Snippets While Typing",
        words: "trigger text expander abbreviation shortcode type replace",
    },
    Entry { id: "snippets-undo", page: "snippets", label: "Undo With Backspace", words: "backspace restore take back trigger" },
    Entry { id: "snippets-skip", page: "snippets", label: "Don't Expand In", words: "programs apps exclude ignore skip" },
    Entry {
        id: "dictation-mode",
        page: "dictation",
        label: "Shortcut Behavior",
        words: "hold toggle talk long session lecture short phrase",
    },
    Entry { id: "appearance-mode", page: "general", label: "Color Mode", words: "light dark system" },
    Entry { id: "theme", page: "general", label: "Theme", words: "colors appearance catppuccin tokyo gruvbox solarized" },
    Entry { id: "unload-models", page: "general", label: "Unload Models When Idle", words: "memory idle performance ram" },
    Entry { id: "statistics", page: "dictation", label: "Statistics", words: "wpm words time saved activity heatmap overview" },
    Entry { id: "mic-device", page: "dictation", label: "Microphone", words: "input device default mic" },
    Entry { id: "mic-linger", page: "dictation", label: "Keep Microphone Open", words: "microphone mic indicator" },
    Entry { id: "mute", page: "dictation", label: "Mute While Recording", words: "speakers volume sound silence" },
    Entry { id: "max-length", page: "dictation", label: "Maximum Recording Length", words: "recording seconds limit" },
    Entry { id: "min-tap", page: "dictation", label: "Ignore Short Taps", words: "recording accidental" },
    Entry { id: "overlay-show", page: "dictation", label: "Recording Overlay", words: "pill caption" },
    Entry { id: "overlay-position", page: "dictation", label: "Overlay Position", words: "top bottom pill caption" },
    Entry { id: "output-action", page: "dictation", label: "Send Text To", words: "insert copy clipboard paste both output" },
    Entry { id: "restore-clipboard", page: "dictation", label: "Restore Clipboard", words: "paste copy" },
    Entry { id: "context-paste", page: "dictation", label: "Match Surrounding Text", words: "capitalization space cursor" },
    Entry { id: "auto-submit", page: "dictation", label: "Submit After Inserting", words: "enter send submit" },
    Entry { id: "filler", page: "dictation", label: "Remove Filler Words", words: "um uh vocabulary" },
    Entry { id: "vocabulary", page: "dictation", label: "Custom Words", words: "vocabulary names replace spelling" },
    Entry { id: "speech-models", page: "models", label: "Speech Models", words: "download parakeet whisper canary language" },
    Entry { id: "text-models", page: "models", label: "Text Model", words: "correct rewrite shorter formal friendly qwen download ai" },
    Entry {
        id: "dictionaries",
        page: "words",
        label: "Language Packs",
        words: "dictionary word meaning definition language download english wiktionary",
    },
    Entry {
        id: "saved-words",
        page: "words",
        label: "Looked Up",
        words: "history vocabulary dictionary words searched looked up define recent",
    },
    Entry { id: "dictation-rules", page: "dictation", label: "Inserted Text Actions", words: "automation text actions after finish" },
    Entry {
        id: "text-rules",
        page: "text",
        label: "Transform Text Actions",
        words: "transform automation actions selection correct rewrite shorter formal links",
    },
    Entry { id: "notes-expire", page: "notes", label: "Delete Unpinned Notes", words: "auto delete old clean up expire days trash" },
    Entry { id: "notes-checked", page: "notes", label: "Checked Items", words: "checkbox list done stay move bottom delete" },
    Entry { id: "notes-paper", page: "notes", label: "Paper", words: "dots dotted small medium grid squares plain background" },
    Entry { id: "notes-size", page: "notes", label: "Text Size", words: "font bigger smaller note" },
    Entry {
        id: "notes-countdown-alert",
        page: "notes",
        label: "When a Countdown Finishes",
        words: "timer alert notification sound full screen",
    },
    Entry {
        id: "notes-pomodoro-alert",
        page: "notes",
        label: "When a Pomodoro Ends",
        words: "timer alert break notification sound full screen rest",
    },
    Entry { id: "notes-alert-volume", page: "notes", label: "Alert Volume", words: "timer sound loud quiet beep" },
    Entry { id: "notes-digits", page: "notes", label: "Decimal Places", words: "math digits precision round" },
    Entry { id: "notes-thousands", page: "notes", label: "Thousands Separator", words: "math comma number format" },
    Entry { id: "snippets-list", page: "snippets", label: "Snippets", words: "saved text paste import export keyword templates" },
    Entry { id: "updates", page: "about", label: "Update Cue", words: "update upgrade version check install new release" },
    Entry { id: "check-updates", page: "about", label: "Check on Launch", words: "update automatic startup network" },
    Entry { id: "changelog", page: "about", label: "Open Changelog", words: "release notes new version history" },
    Entry { id: "github", page: "about", label: "Source Code", words: "star repo repository source code" },
    Entry { id: "feedback", page: "about", label: "Send Feedback", words: "feedback comments suggestion github" },
    Entry { id: "report-issue", page: "about", label: "Report an Issue", words: "bugs bug problem github" },
    Entry { id: "remove-data", page: "about", label: "Remove All Cue Data", words: "delete reset uninstall" },
    Entry { id: "crash-log", page: "about", label: "Open Problem Log", words: "problem log crash error bug log recovered" },
    Entry { id: "license", page: "about", label: "License", words: "mit version" },
];

/// A page as search sees it: its id and its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page {
    pub id: &'static str,
    pub label: &'static str,
}

/// The pages the GPUI Settings window has, in the sidebar's order; search finds only these. shortcut: General alone; each ported page adds itself here.
pub const PAGES: &[Page] = &[Page { id: "general", label: "General" }];

/// A page with a match: the page, whether its own name matched, and its settings that matched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub page: Page,
    pub page_hit: bool,
    pub items: Vec<Entry>,
}

/// Whether a lowercased query is in a text, case ignored. Input: the text and the query. Return: the answer.
fn matches(text: &str, q: &str) -> bool {
    text.to_lowercase().contains(q)
}

/// Pages whose name matches, and settings whose name or words match, grouped under their page in page order; nothing for a blank query. Input: the query and the pages there are. Return: the groups.
pub fn search(query: &str, pages: &[Page]) -> Vec<Group> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    pages
        .iter()
        .map(|page| Group {
            page: *page,
            page_hit: matches(page.label, &q),
            items: SETTINGS.iter().filter(|s| s.page == page.id && (matches(s.label, &q) || matches(s.words, &q))).copied().collect(),
        })
        .filter(|g| g.page_hit || !g.items.is_empty())
        .collect()
}

/// The results in the order the list shows them, each group's page first, then its settings: what Enter opens and the arrows walk (`Sidebar.tsx` `picks`). Input: the groups. Return: each result's page and, for a setting, its id.
pub fn picks(groups: &[Group]) -> Vec<(&'static str, Option<&'static str>)> {
    groups.iter().flat_map(|g| std::iter::once((g.page.id, None)).chain(g.items.iter().map(|i| (g.page.id, Some(i.id))))).collect()
}

/// A label split around the first match of a query, case ignored, so the match can be marked: before, the match, after (all of it before when nothing matches or the query is blank). Input: the label and the query. Return: the three parts.
pub fn parts(text: &str, query: &str) -> [String; 3] {
    let q = query.trim().to_lowercase();
    let lower = text.to_lowercase();
    let at = (!q.is_empty() && lower.len() == text.len()).then(|| lower.find(&q)).flatten();
    match at {
        Some(at) => [text[..at].to_owned(), text[at..at + q.len()].to_owned(), text[at + q.len()..].to_owned()],
        None => [text.to_owned(), String::new(), String::new()],
    }
}

#[cfg(test)]
mod tests {
    use super::{parts, picks, search, Page, SETTINGS};

    const GENERAL: Page = Page { id: "general", label: "General" };
    const MODELS: Page = Page { id: "models", label: "Models" };

    /// "mo" finds the General page's Color Mode (its name) and Unload Models When Idle, and the Models page by its own name with its two settings, in page order; a blank query finds nothing.
    #[test]
    fn a_query_groups_matches_under_their_page() {
        let groups = search("  Mo ", &[GENERAL, MODELS]);
        let ids: Vec<_> = picks(&groups).into_iter().map(|(page, id)| id.unwrap_or(page)).collect();
        assert_eq!(ids, ["general", "appearance-mode", "unload-models", "models", "speech-models", "text-models"]);
        assert!(!groups[0].page_hit && groups[1].page_hit);
        assert!(search("   ", &[GENERAL]).is_empty());
    }

    /// A setting is found by its extra words too ("autostart" is Launch at Login), and only on the pages given.
    #[test]
    fn words_find_a_setting_on_the_pages_there_are() {
        let groups = search("autostart", &[GENERAL]);
        assert_eq!(groups[0].items[0].id, "launch-login");
        assert!(search("parakeet", &[GENERAL]).is_empty());
    }

    /// The match is split out as typed in the label's own case; no match leaves the label whole; the index has the Tauri window's 55 settings with unique ids.
    #[test]
    fn a_label_splits_around_its_match() {
        assert_eq!(parts("Color Mode", "mO"), ["Color ".to_owned(), "Mo".into(), "de".into()]);
        assert_eq!(parts("Theme", "zz"), ["Theme".to_owned(), String::new(), String::new()]);
        let mut ids: Vec<_> = SETTINGS.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 55);
    }
}
