//! File: preview/route.rs
//! Purpose: Where a chosen preview or strip result goes and what delivery does with it, with no app handle, so every route is tested without the OS: the grab palette copies, a saved Copy action or a changed action copies, everything else pastes; a strip Paste replaces the selection (`replace`) and always ends once.
//! Contents: Handed — a strip Paste being delivered; Action / Route / route — where a chosen result goes; Outlet — what delivery asks of the world; send — deliver along a route and end a strip Paste once; ended — the strip Paste's replace line and its end (window destroyed, session dropped).

use std::time::Duration;

use crate::rules::model::Output;
use crate::text_log::{End, Reason, Replace};

/// A strip Paste on its way: its timer, how long the app took to be in front again (None when it did not come back), the text exactly as copied at the press (the re-read must find it again), and its end, which holds the retired session and the hidden strip window until delivery ends and then drops and destroys them.
pub struct Handed {
    pub replace: Replace,
    pub handback: Option<Duration>,
    pub raw: String,
    pub end: Box<dyn FnOnce() + Send>,
}

/// Which saved action a chosen row is.
pub(super) enum Action {
    /// Not a saved action (a built-in action, or a dictation result).
    Plain,
    /// A saved action that is no longer there (the actions changed while the window was open).
    Gone,
    /// A saved action, with its output.
    Saved(Output),
}

/// Where a chosen result goes.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Route {
    /// Grab Text's palette: copied, with the "Copied" pill.
    CopyNotice,
    /// Copied with the note, ending for the replace line with the reason.
    Copy(&'static str, Reason),
    /// Pasted into the app it came from.
    Paste,
}

/// What delivery asks of the world: a copy with a note, a grab's copy, the preview's way back to the app, the insert, and a strip Paste's replace of the selection. Production uses `App`; tests record the calls.
pub(super) trait Outlet {
    /// Copies the result and shows `note` (a dictated text that cannot be copied is kept in the recovery slot). Input: the note.
    fn copy(&self, note: &'static str);
    /// Copies the result with the "Copied" pill.
    fn copy_notice(&self);
    /// Brings the app back for a preview paste. Return: Err with the sentence the copy shows.
    fn come_back(&self) -> Result<(), &'static str>;
    /// Inserts the result into the app, which is in front. Return: how it ended, for the replace line.
    fn insert(&self) -> (End, Reason);
    /// Replaces the selection with the result (`replace::replace`), the app back in front when `back`. Input: the press-time raw text and `back`. Return: how it ended, for the replace line.
    fn replace(&self, raw: &str, back: bool) -> (End, Reason);
}

/// Where a chosen result goes: Grab Text's palette (`grab`) copies with the pill; a saved action that changed meanwhile, or whose output is Copy, copies with a note; everything else pastes. Input: whether it is the grab palette and the row's saved action. Return: the route.
pub(super) fn route(grab: bool, action: Action) -> Route {
    match action {
        _ if grab => Route::CopyNotice,
        Action::Gone => Route::Copy(
            "Your saved actions changed while this was open, so the result was copied instead of pasted.",
            Reason::ActionsChanged,
        ),
        Action::Saved(Output::Copy) => Route::Copy("The result was copied to the clipboard.", Reason::CopyOutput),
        _ => Route::Paste,
    }
}

/// Delivers a result along `route` through `out` on the calling thread, then ends a strip Paste (`ended`) once, whatever the route. A paste of a strip Paste replaces the selection (`Outlet::replace`, which copies when its app did not take the foreground back at Paste; no wait for a window and no refocus); a preview paste first comes back (`Outlet::come_back`). Input: the outlet, the route and the strip Paste.
pub(super) fn send(out: &impl Outlet, route: Route, strip: Option<Handed>) {
    let end = match route {
        Route::CopyNotice => {
            out.copy_notice();
            (End::NotDone, Reason::CopyOutput)
        }
        Route::Copy(note, reason) => {
            out.copy(note);
            (End::NotDone, reason)
        }
        Route::Paste => match &strip {
            Some(s) => out.replace(&s.raw, s.handback.is_some()),
            None => out.come_back().map_or_else(
                |note| {
                    out.copy(note);
                    (End::NotDone, Reason::Focus)
                },
                |()| out.insert(),
            ),
        },
    };
    ended(strip, end);
}

/// A strip Paste's delivery ended: logs its `text: replace` line, then runs its end (the strip window destroyed, the retired session dropped). A delivery that is not one (`None`) does nothing. Input: the strip Paste and how it ended.
fn ended(strip: Option<Handed>, (sent, reason): (End, Reason)) {
    let Some(s) = strip else { return };
    s.replace.note(sent, reason, s.handback);
    (s.end)();
}
