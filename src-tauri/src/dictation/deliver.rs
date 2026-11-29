//! File: deliver.rs
//! Purpose: Delivers a finished dictation: cleaning and rules on their own thread, then pasting at the cursor, or the clipboard when that cannot be done. The text is never dropped: when it can be neither inserted nor copied it waits in the session recovery slot (`recovery`).
//! Contents: insert_off_thread — the entry from the speech thread (with the length and window of that dictation); rescue_partial — copy the words kept before an engine failure; rescue — copy when delivery itself broke down; copy_or_keep — copy, or keep the text for the session when the copy fails; insert — clean, run the rules (each timed), route (preview, copy or insert); on_target — whether focus is still in the window dictation started in; deliver — where the text goes; insert_options — the delivery options of a dictation; submit_of — the setting as a key; insert_text — one platform delivery that checks the target window, fits the text to the field it lands in, pastes, copies and presses the submit key.

use tauri::AppHandle;

use super::{context, is_recording, recovery, Spoken};
use crate::platform::{self, overlay, InsertOptions, Submit, Target};
use crate::prefs::Prefs;
use crate::rules::model::{Output, Trigger};
use crate::{rules, status};

/// Cleaning, rules (which may wait for the text model for a long time) and delivery run on their own thread, so the speech thread keeps serving the next dictation. A panic in them
/// still delivers what was said, to the clipboard.
pub(super) fn insert_off_thread(app: &AppHandle, text: String, spoken: Spoken) {
    let (handle, backup, earlier) = (app.clone(), text.clone(), spoken.clone());
    let (in_thread, in_panic) = (spoken.clone(), spoken);
    let spawned = crate::guard::spawn("dictation-rules", 512 * 1024, move || {
        let (h, kept) = (handle.clone(), text.clone());
        if crate::guard::contain(move || insert(&h, kept, in_thread)).is_none() {
            rescue(&handle, &text, in_panic);
        }
    });
    if spawned.is_err() {
        rescue(app, &backup, earlier);
    }
}

/// Copies the words recognised before the engine failed to the clipboard and tells the user why; they are never inserted or submitted as a finished dictation. Inputs: the app handle, the failure message, the kept text and the timing of that dictation.
pub(super) fn rescue_partial(app: &AppHandle, message: &str, kept: &str, mut spoken: Spoken) {
    match copy_or_keep(kept) {
        Ok(()) => status::report(app, &format!("{message} What was recognised so far was copied to the clipboard. Paste it with Ctrl+V.")),
        Err(e) => status::report(app, &format!("{message} What was recognised so far: {e}")),
    }
    spoken.log("rescued");
}

/// Copies the text to the clipboard and tells the user, for when delivery itself broke down, then logs the stages reached. A copy that fails keeps the text for the session. Inputs: the app handle, the text and the timing of that dictation.
fn rescue(app: &AppHandle, text: &str, mut spoken: Spoken) {
    match copy_or_keep(text) {
        Ok(()) => {
            status::report(app, "Something went wrong while inserting, so the text was copied to the clipboard. Paste it with Ctrl+V.")
        }
        Err(e) => status::report(app, &format!("Something went wrong while inserting, and {e}")),
    }
    spoken.log("rescued");
}

/// Copies `text` to the clipboard. When that fails the text is kept in the recovery slot and the error says so (it also says when an earlier unrecovered text was replaced). Input: the dictated text. Returns Ok when copied, else the sentence to show after "and".
fn copy_or_keep(text: &str) -> Result<(), String> {
    match platform::copy_text(text) {
        Ok(()) => {
            recovery::copied(text);
            Ok(())
        }
        Err(e) => {
            let earlier = recovery::hold_note(text);
            Err(format!("the text could not be copied ({e}). Cue is keeping it for this session.{earlier}"))
        }
    }
}

/// Cleans a finished dictation, runs the rules on it and sends it where it goes: the preview, the clipboard or the focused app (`deliver`). Inputs: the app handle, the recognised text and the length and window of that dictation. Returns nothing.
/// Silence, noise or only filler sounds are answered with a "Didn't catch any speech" pill (not when the next dictation already owns the overlay), so the user can tell this from a failure.
fn insert(app: &AppHandle, text: String, mut spoken: Spoken) {
    let prefs = Prefs::load();
    let text = spoken.cleaner.clean(&text);
    spoken.timeline.mark("clean");
    if text.is_empty() {
        if is_recording() {
            return;
        }
        return overlay::notice("Didn't catch any speech", prefs.overlay_top, prefs.theme());
    }
    crate::stats::record(app, text.split_whitespace().count() as u32, spoken.ms as f32 / 1000.0);
    let routed = rules::run(Trigger::Dictation, &text);
    if routed.skipped {
        status::report(app, "Text too long; some actions skipped.");
    }
    if routed.text.is_empty() {
        return overlay::notice("Your rules left no text", prefs.overlay_top, prefs.theme());
    }
    let (original, text, output, via) = (text, routed.text, routed.output, routed.matched.join(", "));
    spoken.timeline.mark("rules");
    if output == Output::Preview {
        spoken.log("preview");
        return crate::preview::show(app, original, text, via, spoken.target);
    }
    deliver(app, text, output == Output::Copy || prefs.output_copy, &prefs, spoken.target.clone());
    spoken.log("delivered");
}

/// Whether focus is still in the window dictation started in (or cannot be told).
fn on_target(target: &Target) -> bool {
    let now = platform::foreground_window();
    target.window == 0 || now == 0 || target.window == now
}

/// Sends the text where it belongs. Inputs: the app handle, the text, whether to copy instead of insert (a rule's output or the Output Action setting), the preferences and the window and field dictation started in. Returns nothing.
/// The text goes to the clipboard when copying is asked for or when focus has moved to another window since dictation started, so it never lands in the wrong app and is never lost (a failed copy keeps it for the session). Otherwise it is inserted into the focused app on this thread (already the dictation's own, off the speech thread, so waiting a few seconds for modifier keys to be released holds nothing up); focus is checked again at the moment of delivery.
fn deliver(app: &AppHandle, text: String, copy: bool, prefs: &Prefs, target: Target) {
    if !on_target(&target) {
        match copy_or_keep(&text) {
            Ok(()) => status::report(app, "You switched windows, so the text was copied to the clipboard. Paste it with Ctrl+V."),
            Err(e) => status::report(app, &format!("You switched windows and {e}")),
        }
        return;
    }
    if copy {
        match copy_or_keep(&text) {
            Ok(()) => overlay::notice("Copied to clipboard", prefs.overlay_top, prefs.theme()),
            Err(e) => status::report(app, &format!("Could not copy: {e}")),
        }
        return;
    }
    insert_text(app, text, &insert_options(prefs, target));
}

/// The delivery options of a dictation: restore and Insert and Copy as set, the target window and field it started in, a trailing space, the submit key, and Match Surrounding Text. Inputs: the preferences and the target. Return: the options.
pub(super) fn insert_options(prefs: &Prefs, target: Target) -> InsertOptions {
    InsertOptions {
        restore_clipboard: prefs.restore_clipboard,
        target: target.window,
        token: (target.window != 0).then_some(target),
        keep_copy: prefs.keep_copy,
        separator: " ",
        submit: submit_of(&prefs.auto_submit),
        fit: prefs.context_paste.then_some(context::fit as fn(&str, &str) -> String),
        ..Default::default()
    }
}

/// The Auto Submit setting as the key to press.
fn submit_of(setting: &str) -> Submit {
    match setting {
        "Enter" => Submit::Enter,
        "Ctrl+Enter" => Submit::CtrlEnter,
        _ => Submit::None,
    }
}

/// Match Surrounding Text (`options.fit`) fits the text to the few characters before the cursor, read by the delivery itself under its lock against the field the text lands in. Insert and Copy and Auto Submit are part of `options` and run inside the platform delivery, after the text really went in; both are off by default.
/// A delivery that did not put the text in and could not copy it either keeps it in the recovery slot; a success never touches a text that is waiting there. A delivery that panics is contained and the text is copied (or kept) like any other failure, so it is never lost with the thread.
fn insert_text(app: &AppHandle, text: String, options: &InsertOptions) {
    let Some(inserted) = crate::guard::contain(|| platform::insert(&text, options)) else {
        return match copy_or_keep(&text) {
            Ok(()) => status::report(app, "Inserting the text hit a problem, so it is on your clipboard. Paste it with Ctrl+V."),
            Err(e) => status::report(app, &format!("Inserting the text hit a problem and {e}")),
        };
    };
    match inserted {
        Ok(()) => {}
        Err(e) => recovery::report_failure(app, &text, &e),
    }
}
