//! File: snippets/tests/delivery.rs
//! Purpose: Protect what a formatted snippet puts into the app: its plain text pasted with the HTML beside it, the trigger erased in the same paste, and the caret moved back to the `{cursor}` only after the paste went out.
//! Contents: tests of the delivery plan (`platform::plan::Plan`) built from the expander's own options and Markdown conversion.

use std::time::Duration;

use crate::platform::plan::Plan;
use crate::platform::{Placement, Target};
use crate::snippets::expand::output::{options, Hooks};
use crate::snippets::expand::richtext::{to_html, to_plain};

/// A formatted snippet replacing a 4-character trigger, with its `{cursor}` 3 characters before the end: the plain text is pasted as it is with the HTML kept beside it, 4 characters are erased, nothing is fitted or added, and the caret moves back 3 only after a sent paste.
#[test]
fn a_formatted_snippet_pastes_its_html_erases_the_trigger_and_moves_the_caret() {
    let md = "See **this** now";
    let options = options(&Target::default(), Duration::ZERO, Hooks::default());
    let plan = Plan::new(to_plain(md), Some(to_html(md)), &options, 4, 3, || panic!("a snippet never reads the text before the cursor"));
    assert_eq!((plan.text.as_str(), plan.copy.as_str()), ("See this now", "See this now"));
    assert_eq!(plan.html.as_deref(), Some("<p>See <b>this</b> now</p>"));
    assert_eq!(plan.erase, 4);
    assert_eq!(plan.caret_after(Placement::Sent), 3);
    assert_eq!(plan.caret_after(Placement::Uncertain), 0, "an unread paste never moves the caret");
    assert_eq!(plan.caret_after(Placement::NotDone), 0);
}
