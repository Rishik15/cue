/**
 * File: search.ts
 * Purpose: Search over the actual settings, not only the pages: every setting a user can change, with the page it lives on, and the matching
 * that the sidebar search uses.
 * Contents: SETTINGS — the index (an id per setting, the same id is on its row as `data-setting`); SettingId — the union of ids, so a row
 * cannot use an id that is not indexed; search — pages and settings matching a query, grouped by page; parts — a label split for highlighting;
 * openSetting — go to a setting's page, wait for its row to be on screen (no polling), scroll to it and flash it.
 */
import { current, go } from "./nav";
import type { PageId } from "./pages/catalog";

type Entry = { id: string; page: PageId; label: string; words?: string };

export const SETTINGS = [
  { id: "launch-login", page: "general", label: "Launch at Login", words: "startup autostart tray boot" },
  { id: "open-on-launch", page: "general", label: "Open Settings on Launch", words: "window start" },
  { id: "dictation-shortcut", page: "shortcuts", label: "Dictation Shortcut", words: "hotkey key keyboard record" },
  { id: "selection-shortcut", page: "shortcuts", label: "Transform Text Shortcut", words: "hotkey key keyboard rules selection" },
  { id: "grab-shortcut", page: "shortcuts", label: "Grab Text Shortcut", words: "hotkey key keyboard ocr screen capture" },
  { id: "define-shortcut", page: "shortcuts", label: "Dictionary Shortcut", words: "hotkey key keyboard define word meaning lookup" },
  { id: "notes-shortcut", page: "shortcuts", label: "Notes Shortcut", words: "hotkey key keyboard note scratchpad quick" },
  { id: "settings-shortcut", page: "shortcuts", label: "Settings Shortcut", words: "hotkey key keyboard open preferences window" },
  { id: "ocr-languages", page: "text", label: "Installed in Windows", words: "recognition languages ocr language install windows text recognition" },
  { id: "snippets-expand", page: "snippets", label: "Expand Snippets While Typing", words: "trigger text expander abbreviation shortcode type replace" },
  { id: "snippets-undo", page: "snippets", label: "Undo With Backspace", words: "backspace restore take back trigger" },
  { id: "snippets-skip", page: "snippets", label: "Don't Expand In", words: "programs apps exclude ignore skip" },
  { id: "dictation-mode", page: "dictation", label: "Shortcut Behavior", words: "hold toggle talk long session lecture short phrase" },
  { id: "appearance-mode", page: "general", label: "Color Mode", words: "light dark system" },
  { id: "theme", page: "general", label: "Theme", words: "colors appearance catppuccin tokyo gruvbox solarized" },
  { id: "unload-models", page: "general", label: "Unload Models When Idle", words: "memory idle performance ram" },
  { id: "statistics", page: "dictation", label: "Statistics", words: "wpm words time saved activity heatmap overview" },
  { id: "mic-device", page: "dictation", label: "Microphone", words: "input device default mic" },
  { id: "mic-linger", page: "dictation", label: "Keep Microphone Open", words: "microphone mic indicator" },
  { id: "mute", page: "dictation", label: "Mute While Recording", words: "speakers volume sound silence" },
  { id: "max-length", page: "dictation", label: "Maximum Recording Length", words: "recording seconds limit" },
  { id: "min-tap", page: "dictation", label: "Ignore Short Taps", words: "recording accidental" },
  { id: "overlay-show", page: "dictation", label: "Recording Overlay", words: "pill caption" },
  { id: "overlay-position", page: "dictation", label: "Overlay Position", words: "top bottom pill caption" },
  { id: "output-action", page: "dictation", label: "Send Text To", words: "insert copy clipboard paste both output" },
  { id: "insert-method", page: "dictation", label: "Insert By", words: "type paste typing pasting always" },
  { id: "restore-clipboard", page: "dictation", label: "Restore Clipboard", words: "paste copy" },
  { id: "context-paste", page: "dictation", label: "Match Surrounding Text", words: "capitalization space cursor" },
  { id: "auto-submit", page: "dictation", label: "Submit After Inserting", words: "enter send submit" },
  { id: "filler", page: "dictation", label: "Remove Filler Words", words: "um uh vocabulary" },
  { id: "vocabulary", page: "dictation", label: "Custom Words", words: "vocabulary names replace spelling" },
  { id: "speech-models", page: "models", label: "Speech Models", words: "download parakeet whisper canary language" },
  { id: "text-models", page: "models", label: "Text Model", words: "correct rewrite shorter formal friendly qwen download ai" },
  { id: "dictionaries", page: "words", label: "Language Packs", words: "dictionary word meaning definition language download english wiktionary" },
  { id: "saved-words", page: "words", label: "Looked Up", words: "history vocabulary dictionary words searched looked up define recent" },
  { id: "dictation-rules", page: "dictation", label: "Inserted Text Actions", words: "automation text actions after finish" },
  { id: "text-rules", page: "text", label: "Transform Text Actions", words: "transform automation actions selection correct rewrite shorter formal links" },
  { id: "notes-expire", page: "notes", label: "Delete Unpinned Notes", words: "auto delete old clean up expire days trash" },
  { id: "notes-checked", page: "notes", label: "Checked Items", words: "checkbox list done stay move bottom delete" },
  { id: "notes-paper", page: "notes", label: "Paper", words: "dots dotted small medium grid squares plain background" },
  { id: "notes-size", page: "notes", label: "Text Size", words: "font bigger smaller note" },
  { id: "notes-countdown-alert", page: "notes", label: "When a Countdown Finishes", words: "timer alert notification sound full screen" },
  { id: "notes-pomodoro-alert", page: "notes", label: "When a Pomodoro Ends", words: "timer alert break notification sound full screen rest" },
  { id: "notes-alert-volume", page: "notes", label: "Alert Volume", words: "timer sound loud quiet beep" },
  { id: "notes-digits", page: "notes", label: "Decimal Places", words: "math digits precision round" },
  { id: "notes-thousands", page: "notes", label: "Thousands Separator", words: "math comma number format" },
  { id: "snippets-list", page: "snippets", label: "Snippets", words: "saved text paste import export keyword templates" },
  { id: "updates", page: "about", label: "Update Cue", words: "update upgrade version check install new release" },
  { id: "check-updates", page: "about", label: "Check on Launch", words: "update automatic startup network" },
  { id: "changelog", page: "about", label: "Open Changelog", words: "release notes new version history" },
  { id: "github", page: "about", label: "Source Code", words: "star repo repository source code" },
  { id: "feedback", page: "about", label: "Send Feedback", words: "feedback comments suggestion github" },
  { id: "report-issue", page: "about", label: "Report an Issue", words: "bugs bug problem github" },
  { id: "remove-data", page: "about", label: "Remove All Cue Data", words: "delete reset uninstall" },
  { id: "crash-log", page: "about", label: "Open Problem Log", words: "problem log crash error bug log recovered" },
  { id: "license", page: "about", label: "License", words: "mit version" },
] as const satisfies readonly Entry[];

export type SettingId = (typeof SETTINGS)[number]["id"];
export type Group<P> = { page: P; pageHit: boolean; items: readonly Entry[] };

const matches = (text: string, q: string) => text.toLowerCase().includes(q);

/** Pages whose name matches, and settings whose name or keywords match, grouped under their page in page order. */
export function search<P extends { id: string; label: string }>(query: string, pages: readonly P[]): Group<P>[] {
  const q = query.trim().toLowerCase();
  if (!q) return [];
  return pages
    .map((page) => ({
      page,
      pageHit: matches(page.label, q),
      items: SETTINGS.filter((s) => s.page === page.id && (matches(s.label, q) || matches(s.words ?? "", q))),
    }))
    .filter((g) => g.pageHit || g.items.length > 0);
}

/** The first match of `query` in `text` as separate pieces, so the match can be highlighted. */
export function parts(text: string, query: string): { text: string; hit: boolean }[] {
  const q = query.trim().toLowerCase();
  const at = q ? text.toLowerCase().indexOf(q) : -1;
  if (at < 0) return [{ text, hit: false }];
  return [
    { text: text.slice(0, at), hit: false },
    { text: text.slice(at, at + q.length), hit: true },
    { text: text.slice(at + q.length), hit: false },
  ].filter((p) => p.text);
}

/** Stops the watch of an earlier `openSetting` that never found its row. */
let stopWatching: (() => void) | undefined;

/** Scrolls the row to the middle of its page (the `main` element) and flashes it for a moment. Input: the row. */
function reveal(row: Element) {
  const page = row.closest("main");
  if (page) {
    const offset = row.getBoundingClientRect().top - page.getBoundingClientRect().top;
    const calm = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    page.scrollTo({ top: page.scrollTop + offset - (page.clientHeight - row.clientHeight) / 2, behavior: calm ? "auto" : "smooth" });
  }
  row.setAttribute("data-flash", "");
  setTimeout(() => row.removeAttribute("data-flash"), 1400);
}

/** Opens the setting's page and scrolls its row to the middle of the page with a short flash (`data-flash`, see styles.css).
 *  Only the page scrolls: `scrollIntoView` would also move the window's own hidden scroll position, which drags the whole app up.
 *  A row that mounts late (a lazy page, a section that loads data first) is waited for with a DOM observer, not a timer: it costs nothing while the DOM is still,
 *  and it stops when the row appears, when the user goes to another page, or when another setting is opened. */
export function openSetting(id: string, page: PageId) {
  stopWatching?.();
  go(page);
  const selector = `[data-setting="${id}"]`;
  /** Reveals the row when it is on screen. Return: whether it was. */
  const found = () => {
    const row = document.querySelector(selector);
    if (row) { stop(); requestAnimationFrame(() => reveal(row)); } // a frame later the page has its final height
    return !!row;
  };
  const watch = new MutationObserver(() => { if (!found() && current().page !== page) stop(); });
  const stop = () => { watch.disconnect(); if (stopWatching === stop) stopWatching = undefined; };
  stopWatching = stop;
  watch.observe(document.body, { childList: true, subtree: true });
  found();
}
