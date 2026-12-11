//! File: crates/cue-app/src/child.rs
//! Purpose: What runs in the window process (`surface::run`): GPUI loaded once and headless while no window is up, then one window after another, each built when Cue asks for it and destroyed on close with everything it held. It reads the packs and Looked Up itself and owns everything a window does. A window's own reasons to close (a click away, Escape, the keyboard lost) and Cue's arrive on one queue, each naming the window it means.
//! Contents: FONTS / prepare — the kit and the bundled Inter faces; kit — the dev Kit window alone; ASKS / asks / send / close — the queue; Child / tell — the way back to Cue and the window up; start / run_asks / handle — the process's events; gone / told_closed — the end of a window; Content / load — what the dictionary's window shows; open / open_kit / open_dictionary — open one; WRITES / record / finish_writes — the Looked Up writes the process waits for.
//! shortcut: the settings (a window's theme among them) are read once, at the process's start; send the theme in `Show` once Cue can change settings while it runs.

use std::borrow::Cow;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cue_data::dictionary::book::{Book, Entry};
use cue_data::dictionary::looked_up::Recent;
use cue_features::dictionary as dict;
use cue_process::surface::{Ask, Peer, Show, Told, View};
use cue_runtime::lock::lock;
use cue_runtime::log::note;
use cue_ui::motion::SURFACE_OUT;
use futures::channel::mpsc::{unbounded, UnboundedReceiver, UnboundedSender};
use futures::StreamExt;
use gpui_kit::{App, AppContext, AsyncApp, Global, Task};

use crate::{popup, window_host};

/// Inter as Cue bundles it for its native windows (`src-tauri/assets/fonts`): 400, 500 and 600, and the true 400 italic, so `.italic()` text is Inter's drawn italic rather than a slanted roman.
const FONTS: [&[u8]; 4] = [
    include_bytes!("../../../src-tauri/assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../../../src-tauri/assets/fonts/Inter-Italic.ttf"),
    include_bytes!("../../../src-tauri/assets/fonts/Inter-Medium.ttf"),
    include_bytes!("../../../src-tauri/assets/fonts/Inter-SemiBold.ttf"),
];

/// The stack of a thread that writes to Looked Up.
const STACK: usize = 512 * 1024;

/// The sending side of the queue; set once at start.
static ASKS: OnceLock<UnboundedSender<(u64, Ask)>> = OnceLock::new();
/// The Looked Up writes started and not waited for yet.
static WRITES: Mutex<Vec<JoinHandle<()>>> = Mutex::new(Vec::new());

/// The way back to Cue and the window asked for: its generation and, while it is being opened, the task that does it (dropping it stops it). A GPUI global.
struct Child {
    peer: Peer,
    up: Option<(u64, Option<Task<()>>)>,
}

impl Global for Child {}

/// Sets GPUI up for this process's windows: the kit and the fonts. Input: the app.
fn prepare(cx: &mut App) {
    gpui_kit::base::init(cx);
    if let Err(e) = cx.text_system().add_fonts(FONTS.iter().map(|f| Cow::Borrowed(*f)).collect()) {
        note(&format!("gpui: Inter could not be loaded: {e}"));
    }
}

/// Runs the dev Kit window alone (`--kit`), which ends the process when closed. Input: the app.
pub fn kit(cx: &mut App) {
    prepare(cx);
    cx.on_window_closed(|cx, _| cx.quit()).detach();
    if crate::kit::open(cx).is_none() {
        cx.quit();
    }
}

/// Makes the queue. Return: the receiving side, for the GPUI thread.
pub fn asks() -> UnboundedReceiver<(u64, Ask)> {
    let (tx, rx) = unbounded();
    let _ = ASKS.set(tx);
    rx
}

/// Queues what Cue or a window itself asks, from any thread. Inputs: the window's generation and the ask.
pub fn send(id: u64, ask: Ask) {
    if let Some(queue) = ASKS.get() {
        let _ = queue.unbounded_send((id, ask));
    }
}

/// Window `id` wants to close, or its click-away watch saw the user leave (on the watch's thread); nothing when it is no longer the one up. Input: its generation.
pub fn close(id: u64) {
    send(id, Ask::Close);
}

/// Tells Cue something about window `id`. Inputs: the app, the generation and the message.
pub fn tell(cx: &App, id: u64, told: &Told) {
    cx.global::<Child>().peer.tell(id, told);
}

/// Sets the window process up on GPUI's first turn, all that windows share and no window, then tells Cue it runs. Inputs: the app, the queue and the way back to Cue.
pub fn start(cx: &mut App, asks: UnboundedReceiver<(u64, Ask)>, peer: Peer) {
    prepare(cx);
    crate::search::bind(cx);
    cx.on_window_closed(window_host::closed).detach();
    cx.set_global(Child { peer, up: None });
    cx.spawn(async move |cx| run_asks(asks, cx).await).detach();
    tell(cx, 0, &Told::Ready);
}

/// Runs each ask on the GPUI thread; the task sleeps until one arrives. Inputs: the queue and the async app.
async fn run_asks(mut asks: UnboundedReceiver<(u64, Ask)>, cx: &mut AsyncApp) {
    while let Some((id, ask)) = asks.next().await {
        cx.update(|cx| handle(id, ask, cx));
    }
}

/// One ask: get ready for a window (GPUI attaches to the display while the selection is still read), open it, close it, or close what is up and end. Inputs: the generation, the ask and the app.
fn handle(id: u64, ask: Ask, cx: &mut App) {
    match ask {
        Ask::Open => {}
        Ask::Prepare => {
            cx.global_mut::<Child>().up = Some((id, None));
            window_host::windowed(cx);
            tell(cx, id, &Told::Ready);
        }
        Ask::Show(view) => {
            let opening = cx.spawn(async move |cx| open(id, view, cx).await);
            if let Some((_, task)) = cx.global_mut::<Child>().up.as_mut().filter(|(up, _)| *up == id) {
                *task = Some(opening);
            }
        }
        Ask::Close => gone(cx, id),
        Ask::Quit => {
            drop(cx.global_mut::<Child>().up.take());
            window_host::close(cx);
            cx.quit();
        }
    }
}

/// Ends window `id` if it is the one up: an open still reading its words is dropped, so nothing shows after it, and its window is destroyed with all it holds, a window on the screen once it has faded out (a window opened meanwhile replaces it at once). Inputs: the app and the generation.
pub fn gone(cx: &mut App, id: u64) {
    if cx.global_mut::<Child>().up.take_if(|(up, _)| *up == id).is_none() {
        return;
    }
    if !window_host::leave(cx, id) {
        window_host::close(cx);
        return told_closed(cx, id);
    }
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_millis(SURFACE_OUT.ms)).await;
        cx.update(|cx| {
            window_host::close_if(cx, id);
            if cx.global::<Child>().up.is_none() {
                window_host::headless_when_empty(cx);
            }
            told_closed(cx, id);
        });
    })
    .detach();
}

/// Tells Cue window `id` is closed once GPUI has destroyed it (a task GPUI queued before this one). Inputs: the app and the generation.
fn told_closed(cx: &App, id: u64) {
    cx.spawn(async move |cx| cx.update(|cx| tell(cx, id, &Told::Closed))).detach();
}

/// What the dictionary's window shows, read in this process: a word's entry, or the recent words and the installed packs.
enum Content {
    Card(Entry),
    Search(Vec<Recent>, Arc<Book>),
}

/// Reads what the window shows; it waits on the disk, so not on the GPUI thread. Input: the Card's word, None for the Search window. Return: it, or why there is nothing (never naming the word).
fn load(word: Option<&str>) -> Result<Content, String> {
    let book = dict::book();
    let Some(word) = word else {
        return Ok(Content::Search(dict::recent(), Arc::new(book)));
    };
    dict::define(&book, word)?.map(Content::Card).ok_or_else(|| "no pack has the word any more".into())
}

/// Opens window `id`; one with nothing to show is gone at once. Inputs: the generation, what it shows and the async app.
async fn open(id: u64, view: View, cx: &mut AsyncApp) {
    let opened = match view {
        View::Kit => cx.update(|cx| open_kit(cx, id)),
        View::Dictionary(show) => open_dictionary(id, show, cx).await,
    };
    if !opened {
        cx.update(|cx| gone(cx, id));
    }
}

/// Opens the dev Kit window as window `id`. Inputs: the app and the generation. Return: whether it is up.
fn open_kit(cx: &mut App, id: u64) -> bool {
    let Some(window) = window_host::windowed(cx).then(|| crate::kit::open(cx)).flatten() else {
        return false;
    };
    window_host::keep(cx, id, window);
    tell(cx, id, &Told::Shown);
    true
}

/// Opens a Card or the Search window as window `id`. Inputs: the generation, what it opens on and the async app. Return: whether it was built (a Card shows itself once it is laid out).
async fn open_dictionary(id: u64, show: Show, cx: &mut AsyncApp) -> bool {
    let pressed = show.pressed.elapsed().ok().and_then(|ago| Instant::now().checked_sub(ago)).unwrap_or_else(Instant::now);
    popup::phase("decision reached the window process", pressed);
    let word = show.word.clone();
    let content = cx.background_spawn(async move { load(word.as_deref()) }).await;
    cx.update(|cx| match content {
        Ok(Content::Card(entry)) => popup::open_card(cx, id, entry, show, pressed),
        Ok(Content::Search(recent, book)) => popup::open_search(cx, id, show, (recent, book), pressed),
        Err(why) => {
            note(&format!("dictionary: nothing to show: {why}"));
            false
        }
    })
}

/// Adds an entry the user was shown to Looked Up, on a thread of its own (the write waits on the database) that the process waits for before it ends, so quitting at once loses no word; the writes that are over are forgotten. Input: the entry.
pub fn record(entry: Entry) {
    match std::thread::Builder::new().name("looked-up".into()).stack_size(STACK).spawn(move || dict::record(&entry)) {
        Ok(write) => {
            let mut writes = lock(&WRITES);
            writes.retain(|write| !write.is_finished());
            writes.push(write);
        }
        Err(e) => note(&format!("dictionary: could not start writing to Looked Up: {e}")),
    }
}

/// Waits for the Looked Up writes still under way; Cue ends a process that takes too long over it.
pub fn finish_writes() {
    let writes = std::mem::take(&mut *lock(&WRITES));
    for write in writes {
        let _ = write.join();
    }
}
