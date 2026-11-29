//! File: strip/commands.rs
//! Purpose: The strip page's commands, one per user action, each checked against the open session so a late or foreign call changes nothing: the page is ready for the open event, place the window, run a row, cancel that run, paste a row's result, close.
//! Contents: PROBLEM_CHARS; strip_ready; strip_place; strip_run; strip_cancel; strip_paste; strip_close.

use tauri::AppHandle;

use super::bounds::{Card, Frame};
use super::{dismiss, send, state, window, Retired};
use crate::{palette, sanitize, status};
use std::time::Instant;

/// The longest sentence a page may show when it closes on a malformed reply.
const PROBLEM_CHARS: usize = 200;

/// The page has registered for the open event: it is sent now if the text is already copied, else as soon as it is.
#[tauri::command]
pub fn strip_ready(app: AppHandle) {
    let mut s = state();
    if s.page_ready() {
        send(&app, &mut s);
    }
}

/// The page measured its card for the view it now shows (`card`, dip): Rust places the window round it at the card's place (`State::place`) and tells the page the side, the room and the window's size. The first call shows the window and gives it the keyboard; the timing of both is logged. A window that cannot take the keyboard is closed, since it could neither be used nor clicked away. Input: the session and the card. Return: the frame; Err for a request that is not the open session's or not a sane size, or when the window could not be shown.
#[tauri::command]
pub fn strip_place(app: AppHandle, session: u64, card: Card) -> Result<Frame, String> {
    let found = state().place(session, card);
    let Some((physical, frame, first, pressed)) = found else {
        crate::log::note("strip: placement refused");
        return Err("This strip is closed or the size is not valid.".into());
    };
    if first {
        crate::log::note(&format!("strip: first paint reported at {} ms", pressed.elapsed().as_millis()));
    }
    if !window::place(&app, physical, first) {
        dismiss(&app);
        return Err("The strip could not be shown.".into());
    }
    if first {
        crate::log::note(&format!("strip: visible at {} ms", pressed.elapsed().as_millis()));
    }
    Ok(frame)
}

/// Runs row `id` as request `seq` of the session. A row with an exact result answers with it at once (the open event leaves results out for a long text); a text-model row runs, and a newer request, a cancel or a close makes it give up; its result is kept, checked against the current run under the state lock, so a run that finishes after a cancel or a newer run is dropped and Paste delivers exactly the run the page names. Each answer is logged ("strip: result ready") for the harnesses. Input: the session, the row id and the request number. A run for a closed (or pasted) strip is ignored and logged. Return: the result, or None when it changes nothing, failed (already reported) or is no longer wanted.
#[tauri::command]
pub async fn strip_run(session: u64, id: String, seq: u64) -> Option<String> {
    let looked = {
        let mut s = state();
        let Some(found) = s.session(session).filter(|x| x.has_row(&id)) else {
            crate::log::note("strip: run for a closed strip or an unknown row ignored");
            return None;
        };
        found.exact(&id).ok_or_else(|| (found.text.clone(), found.program.clone(), found.epoch))
    };
    let answer = match looked {
        Ok(exact) => exact,
        Err((text, program, epoch)) => {
            let row = id.clone();
            let out =
                tauri::async_runtime::spawn_blocking(move || palette::compute(&row, &text, &program, epoch, seq)).await.ok().flatten()?;
            let kept = state().session(session)?.publish(id, epoch, seq, palette::wanted(epoch, seq), out.clone());
            kept.then_some(out)?
        }
    };
    crate::log::note("strip: result ready");
    Some(answer)
}

/// The user stepped back from a running text-model row: it stops, and later runs belong to a new palette session. The page waits for this before it starts another run; a cancel for a closed (or pasted) strip is ignored and logged. Input: the session.
#[tauri::command]
pub fn strip_cancel(session: u64) {
    let mut s = state();
    if s.session(session).is_none() {
        return crate::log::note("strip: cancel for a closed strip ignored");
    }
    palette::cancel();
    s.renew(session, palette::open());
}

/// Pastes row `id`'s result from run `seq` into the field the text came from (copied instead when the app does not come back or the saved action says Copy) and remembers the row as the last action used once delivery ends; its `text: replace` line is timed from the moment this command came. The session and the strip's window number are retired under the state lock first (`State::paste`), so a second Paste, a late run or a blur of this strip does nothing (logged); the app gets the foreground back at once (`super::paste`). The text is the one Rust holds for that row and run, never text from the page; an empty or missing result (another run's included) pastes nothing and the strip stays. Input: the session, the row id and the run number the page accepted. Return: Err when there is nothing to paste.
#[tauri::command]
pub fn strip_paste(app: AppHandle, session: u64, id: String, seq: u64) -> Result<(), String> {
    let asked = Instant::now();
    let (pasted, strip) = {
        let mut s = state();
        (s.paste(session, &id, seq), window::get(&app))
    };
    let (session, text, owner) = pasted.map_err(|e| {
        crate::log::note(&format!("strip: paste ignored: {e}"));
        e.to_string()
    })?;
    super::paste(&app, (Retired { session, row: id, owner }, strip, text), asked);
    Ok(())
}

/// The page closes the strip (Escape on the strip, a malformed reply or a page error): nothing is pasted, and `problem`, the sentence for a malformed reply, is shown (hidden characters removed, at most `PROBLEM_CHARS`). A close from a strip already pasted is ignored and logged: its window goes when its delivery ends. Input: the app and the sentence, if any.
#[tauri::command]
pub fn strip_close(app: AppHandle, problem: Option<String>) {
    if !state().live() {
        return crate::log::note("strip: close of a pasted strip ignored");
    }
    if let Some(problem) = problem.map(|p| sanitize::strip_hidden(&p).chars().take(PROBLEM_CHARS).collect::<String>()) {
        status::report(&app, &problem);
    }
    dismiss(&app);
}
