//! File: platform/plan.rs
//! Purpose: What one delivery puts into the app, as pure logic the Windows delivery follows and tests can read: the pasted text (fitted to the text before the cursor, with its separator), what Insert and Copy leaves on the clipboard, the HTML pasted beside it, the characters erased in the same paste and how far the caret moves back after a sent paste. Every delivery is one paste; there is no typed mode.
//! Contents: Plan — the delivery's content; Plan::new — build it from the text and the options; Plan::caret_after — the caret move a placement allows.

use super::{InsertOptions, Placement};

/// The content of one delivery.
#[derive(Debug)]
pub struct Plan {
    /// What is pasted: the text, fitted when the options ask for it, then the separator.
    pub text: String,
    /// What `keep_copy` leaves on the clipboard: the fitted text without the separator.
    pub copy: String,
    /// The HTML fragment pasted beside the text (a formatted snippet), if any.
    pub html: Option<String>,
    /// Characters erased before the paste, in the same batch as Ctrl+V (a typed trigger).
    pub erase: usize,
    /// Characters the caret moves left after the paste (a `{cursor}`).
    pub back: usize,
}

impl Plan {
    /// Builds the plan. Inputs: the cleaned text and HTML, the options (separator, fit), the characters to erase and the caret move, and `before`, which reads the text before the cursor; it is called only when the options fit the text. Return: the plan.
    pub fn new(
        text: String,
        html: Option<String>,
        options: &InsertOptions,
        erase: usize,
        back: usize,
        before: impl FnOnce() -> Option<String>,
    ) -> Plan {
        let copy = match options.fit.and_then(|fit| before().map(|before| fit(&text, &before))) {
            Some(fitted) => fitted,
            None => text,
        };
        Plan { text: format!("{copy}{}", options.separator), copy, html, erase, back }
    }

    /// How far the caret may move back after a paste that ended with `placement`: the planned move after a sent paste, none otherwise (an unread or refused paste never moves it). Input: the placement. Return: the characters.
    pub fn caret_after(&self, placement: Placement) -> usize {
        if placement == Placement::Sent {
            self.back
        } else {
            0
        }
    }
}
