//! File: dictation/tests/deliver.rs
//! Purpose: Protect what a finished dictation puts into the app: short single-line text is pasted whole (fitted to the text before the cursor, with its trailing space), with no HTML, nothing erased and no caret move.
//! Contents: tests of the delivery plan (`platform::plan::Plan`) built from dictation's own options (`insert_options`).

use crate::dictation::deliver::insert_options;
use crate::platform::plan::Plan;
use crate::platform::{Placement, Target};
use crate::prefs::Prefs;

/// The preferences of a default install, with Match Surrounding Text set as given.
fn prefs(context_paste: bool) -> Prefs {
    Prefs {
        max_record_secs: 1200,
        mic_linger_secs: 5,
        mic: None,
        show_overlay: true,
        overlay_top: false,
        restore_clipboard: true,
        speech_model: String::new(),
        theme_family: "default".into(),
        theme_mode: "System".into(),
        vocabulary: String::new(),
        remove_fillers: true,
        output_copy: false,
        keep_copy: false,
        context_paste,
        auto_submit: "Disabled".into(),
    }
}

/// A short single-line dictation is one paste of the fitted text and its separator; the clipboard copy (Insert and Copy) leaves the separator out; nothing is erased, no HTML goes with it and the caret stays.
#[test]
fn a_short_single_line_dictation_is_pasted_whole() {
    let options = insert_options(&prefs(true), Target::default());
    let plan = Plan::new("hello world".into(), None, &options, 0, 0, || Some("Dear Sam,".into()));
    assert_eq!((plan.text.as_str(), plan.copy.as_str()), (" hello world ", " hello world"));
    assert_eq!((plan.html.as_deref(), plan.erase), (None, 0));
    assert_eq!(plan.caret_after(Placement::Sent), 0);
}

/// With Match Surrounding Text off the text before the cursor is never read and the words go in as spoken.
#[test]
fn without_context_the_text_before_the_cursor_is_never_read() {
    let options = insert_options(&prefs(false), Target::default());
    let plan = Plan::new("hello".into(), None, &options, 0, 0, || panic!("read the text before the cursor"));
    assert_eq!(plan.text, "hello ");
}
