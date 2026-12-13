//! File: crates/cue-app/src/child.rs
//! Purpose: What runs in the window process (`surface::run`): GPUI loaded once and headless while no window is up, then the windows Cue asks for (one dictionary window or the Kit at a time, Settings beside them), each built when Cue asks for it and destroyed on close with everything it held. It reads the packs and Looked Up itself and owns everything a window does. A window's own reasons to close (a click away, Escape, the keyboard lost) and Cue's arrive on one queue, each naming the window it means.
//! Contents: FONTS / prepare — the kit and the bundled Inter faces; Look — the theme the windows are painted in (palette, tokens, skin); kit — the dev Kit window alone; ASKS / asks / send / close — the queue; Tell / Child / tell — the way back to Cue and the windows up; start / run_asks / handle — the process's events; LATE / gone / faded / dismiss — the end of a window; Content / load — what the dictionary's window shows; open / open_kit / open_dictionary — open one; WRITES / record / finish_writes — the Looked Up writes the process waits for; light / darken — the themes of the views' tests; tests.

use std::borrow::Cow;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cue_data::dictionary::book::{Book, Entry};
use cue_data::dictionary::looked_up::Recent;
use cue_features::dictionary as dict;
use cue_process::surface::{Ask, Peer, Show, Theme, Told, View};
use cue_runtime::lock::lock;
use cue_runtime::log::note;
use cue_ui::motion::SURFACE_OUT;
use cue_ui::settings::{skin, Skin};
use cue_ui::theme::{palette, Palette};
use cue_ui::tokens::{tokens, Tokens};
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

/// Tells Cue something about a window: its generation and the message (`Peer::tell`).
type Tell = Box<dyn Fn(u64, &Told)>;

/// The way back to Cue and the windows asked for and not gone: each generation and, while it is being opened, the task that does it (dropping it stops it). A GPUI global.
struct Child {
    told: Tell,
    up: Vec<(u64, Option<Task<()>>)>,
}

impl Global for Child {}

/// The theme the windows are painted in; a view reads it when it is built and observes it, so a change repaints the window up. A GPUI global.
pub struct Look(pub Theme);

impl Global for Look {}

impl Look {
    /// The dictionary windows' colours. Return: them.
    pub fn palette(&self) -> Palette {
        palette(&self.0.mode, &self.0.family, self.0.dark)
    }

    /// The kit's colours. Return: them.
    pub fn tokens(&self) -> Tokens {
        tokens(&self.0.mode, &self.0.family, self.0.dark)
    }

    /// The Settings window's colours. Return: them.
    pub fn skin(&self) -> Skin {
        skin(&self.0.mode, &self.0.family, self.0.dark)
    }
}

/// Sets GPUI up for this process's windows: the kit, the fonts and the theme as it is now (Cue sends every later one). Input: the app.
fn prepare(cx: &mut App) {
    gpui_kit::base::init(cx);
    cx.set_global(Look(crate::surface::theme()));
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

/// Window `id` wants to close, or its click-away watch saw the user leave (on the watch's thread); nothing when it is no longer up. Input: its generation.
pub fn close(id: u64) {
    send(id, Ask::Close);
}

/// Tells Cue something about window `id`. Inputs: the app, the generation and the message.
pub fn tell(cx: &App, id: u64, told: &Told) {
    (cx.global::<Child>().told)(id, told);
}

/// Sets the window process up on GPUI's first turn, all that windows share and no window, then tells Cue it runs. Inputs: the app, the queue and the way back to Cue.
pub fn start(cx: &mut App, asks: UnboundedReceiver<(u64, Ask)>, peer: Peer) {
    prepare(cx);
    crate::search::bind(cx);
    cx.on_window_closed(|cx, window| {
        window_host::closed(cx, window);
        crate::settings::closed(cx, window);
    })
    .detach();
    cx.set_global(Child { told: Box::new(move |id, told| peer.tell(id, told)), up: Vec::new() });
    cx.spawn(async move |cx| run_asks(asks, cx).await).detach();
    tell(cx, 0, &Told::Ready);
}

/// Runs each ask on the GPUI thread; the task sleeps until one arrives. Inputs: the queue and the async app.
async fn run_asks(mut asks: UnboundedReceiver<(u64, Ask)>, cx: &mut AsyncApp) {
    while let Some((id, ask)) = asks.next().await {
        cx.update(|cx| handle(id, ask, cx));
    }
}

/// One ask: paint in another theme, get ready for a window (GPUI attaches to the display while the selection is still read), open it (Settings at once, so a saved value that follows finds it), give the Settings window a saved value or bring it forward, close a window, or close what is up and end. An ask about a window not asked for or gone does nothing. Inputs: the generation, the ask and the app.
fn handle(id: u64, ask: Ask, cx: &mut App) {
    match ask {
        Ask::Open => {}
        Ask::Theme(theme) => cx.set_global(Look(theme)),
        Ask::Prepare => {
            cx.global_mut::<Child>().up.push((id, None));
            window_host::windowed(cx);
            tell(cx, id, &Told::Ready);
        }
        Ask::Show(_) if !cx.global::<Child>().up.iter().any(|(up, _)| *up == id) => {}
        Ask::Show(View::Settings(values)) => {
            if !crate::settings::open(cx, id, values) {
                gone(cx, id);
            }
        }
        Ask::Show(view) => {
            let opening = cx.spawn(async move |cx| open(id, view, cx).await);
            if let Some((_, task)) = cx.global_mut::<Child>().up.iter_mut().find(|(up, _)| *up == id) {
                *task = Some(opening);
            }
        }
        Ask::Setting(key, now) => crate::settings::saved(cx, id, &key, now),
        Ask::Raise => crate::settings::raise(cx, id),
        Ask::Close => gone(cx, id),
        Ask::Quit => {
            for (up, _) in std::mem::take(&mut cx.global_mut::<Child>().up) {
                crate::settings::close(cx, up);
            }
            window_host::close(cx);
            cx.quit();
        }
    }
}

/// How long a closing window may take to draw its fade before it is destroyed anyway: far more than the fade, for a window Windows draws no frames of (a locked screen).
const LATE: Duration = Duration::from_millis(5 * SURFACE_OUT.ms);

/// Ends window `id` if it is up. Cue is told first, as Tauri's `dismiss` retires its state before it destroys the window, so a press or the tray's Open Search right after opens a new one: an open still reading its words is dropped, so nothing shows after it, and its window is destroyed with all it holds; a window on the screen takes no more input and is destroyed once its last faded frame was drawn (`faded`), or after `LATE` (a window opened meanwhile replaces it at once), a wait the window owns (`window_host::end_late`), so none outlives it; the Settings window first tells Cue its bounds to save, has no fade and is destroyed at once. Inputs: the app and the generation.
pub fn gone(cx: &mut App, id: u64) {
    let up = &mut cx.global_mut::<Child>().up;
    let Some(at) = up.iter().position(|(up, _)| *up == id) else { return };
    drop(up.remove(at));
    crate::settings::remember(cx, id);
    tell(cx, id, &Told::Closed);
    if crate::settings::close(cx, id) {
        return faded(cx, id);
    }
    if !window_host::leave(cx, id) {
        window_host::close_if(cx, id);
        return window_host::headless_when_empty(cx);
    }
    let late = cx.spawn(async move |cx| {
        cx.background_executor().timer(LATE).await;
        cx.update(|cx| faded(cx, id));
    });
    window_host::end_late(cx, id, late);
}

/// Destroys window `id`, whose fade is over, once the current update ends (it may be one of its own), and lets GPUI go headless when no window is up or coming; nothing when it is already gone. Inputs: the app and the generation.
pub fn faded(cx: &mut App, id: u64) {
    cx.defer(move |cx| {
        window_host::close_if(cx, id);
        if cx.global::<Child>().up.is_empty() {
            window_host::headless_when_empty(cx);
        }
    });
}

/// Ends window `id` from one of its own handlers, as soon as GPUI has finished with the event, so no later key or answer still finds it open. Inputs: the app and the generation.
pub fn dismiss(cx: &mut App, id: u64) {
    cx.defer(move |cx| gone(cx, id));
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

/// Opens window `id` (the Kit, Settings or a dictionary window); one with nothing to show is gone at once. Inputs: the generation, what it shows and the async app.
async fn open(id: u64, view: View, cx: &mut AsyncApp) {
    let opened = match view {
        View::Kit => cx.update(|cx| open_kit(cx, id)),
        View::Settings(values) => cx.update(|cx| crate::settings::open(cx, id, values)),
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

/// A light theme for a test's windows, as `prepare` sets one. Input: the test's app.
#[cfg(test)]
pub fn light(cx: &mut gpui_kit::TestAppContext) {
    cx.update(|cx| {
        gpui_kit::base::init(cx);
        cx.set_global(Look(Theme { mode: "Light".into(), family: "default".into(), dark: false }));
    });
}

/// Cue's message that the theme is dark from now on, handled as `run_asks` does. Input: the test's app.
#[cfg(test)]
pub fn darken(cx: &mut gpui_kit::TestAppContext) {
    cx.update(|cx| handle(0, Ask::Theme(Theme { mode: "Dark".into(), family: "default".into(), dark: false }), cx));
}

#[cfg(test)]
pub mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::Duration;

    use gpui_kit::{AnyWindowHandle, Empty, TestAppContext};

    use super::{faded, gone, handle, light, window_host, Ask, Child, LATE};

    /// What became of the windows, in order.
    pub type Log = Rc<RefCell<Vec<String>>>;

    /// Sets the window process's state up in a test app. Input: the context. Return: the log of every window destroyed and everything Cue is told.
    pub fn process(cx: &mut TestAppContext) -> Log {
        let log = Log::default();
        let (told, destroyed) = (log.clone(), log.clone());
        cx.update(|cx| {
            cx.set_global(Child { told: Box::new(move |id, what| told.borrow_mut().push(format!("{id} {what:?}"))), up: Vec::new() });
            cx.on_window_closed(move |cx, window| {
                destroyed.borrow_mut().push("destroyed".into());
                window_host::closed(cx, window);
            })
            .detach();
        });
        log
    }

    /// Makes a window a dictionary window up and on the screen. Inputs: the context, its generation and the window.
    pub fn show(cx: &mut TestAppContext, id: u64, window: AnyWindowHandle) {
        cx.update(|cx| {
            cx.global_mut::<Child>().up.push((id, None));
            window_host::shown(cx, id, window);
        });
    }

    /// Opens an empty window `id` on the screen. Inputs: the context and the generation.
    fn open(cx: &mut TestAppContext, id: u64) {
        let window = cx.add_window(|_, _| Empty).into();
        show(cx, id, window);
    }

    /// Lets time pass and runs what is due. Inputs: the context and the milliseconds.
    fn pass(cx: &mut TestAppContext, ms: u64) {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
    }

    /// Cue is told of a close at once, and once however often it is closed; the window stays until its fade was drawn, and one that draws none is destroyed in the end.
    #[gpui_kit::test]
    fn a_closed_window_is_told_then_fades_then_is_destroyed(cx: &mut TestAppContext) {
        let log = process(cx);
        open(cx, 3);
        cx.update(|cx| gone(cx, 3));
        assert_eq!(*log.borrow(), ["3 Closed"]);
        cx.update(|cx| gone(cx, 3));
        pass(cx, LATE.as_millis() as u64 - 1);
        assert_eq!((cx.windows().len(), log.borrow().len()), (1, 1));
        assert!(cx.update(|cx| window_host::leaving(cx, 3)));
        pass(cx, 1);
        pass(cx, 1000);
        assert_eq!(cx.windows().len(), 0);
        assert_eq!(*log.borrow(), ["3 Closed", "destroyed"]);
    }

    /// A window asked for during the fade is got ready for at once and replaces the fading one when it opens, and the old fade's end says nothing and leaves the new one up.
    #[gpui_kit::test]
    fn a_replacement_outlives_the_old_fade(cx: &mut TestAppContext) {
        let log = process(cx);
        open(cx, 3);
        cx.update(|cx| gone(cx, 3));
        pass(cx, 40);
        cx.update(|cx| handle(4, Ask::Prepare, cx));
        assert_eq!((cx.windows().len(), log.borrow().join(",")), (1, "3 Closed,4 Ready".into()));
        open(cx, 4);
        assert_eq!((cx.windows().len(), log.borrow().join(",")), (1, "3 Closed,4 Ready,destroyed".into()));
        pass(cx, 1000);
        assert_eq!((cx.windows().len(), log.borrow().join(",")), (1, "3 Closed,4 Ready,destroyed".into()));
        assert!(!cx.update(|cx| window_host::leaving(cx, 4)));
        cx.update(|cx| gone(cx, 4));
        cx.update(|cx| faded(cx, 4));
        assert_eq!((cx.windows().len(), log.borrow().join(",")), (0, "3 Closed,4 Ready,destroyed,4 Closed,destroyed".into()));
    }

    /// The wait for a fade that is not drawn wakes the app only while its window is still there: closed by its fade, by the system or by a replacement, the window takes the wait with it.
    #[gpui_kit::test]
    fn a_window_gone_leaves_no_wait_behind(cx: &mut TestAppContext) {
        process(cx);
        for (id, how) in [(3, "late"), (4, "faded"), (5, "system"), (6, "replaced")] {
            open(cx, id);
            cx.update(|cx| gone(cx, id));
            cx.run_until_parked();
            match how {
                "faded" => cx.update(|cx| faded(cx, id)),
                "system" => cx.windows()[0].update(cx, |_, window, _| window.remove_window()).expect("the window"),
                "replaced" => open(cx, 7),
                _ => {}
            }
            cx.run_until_parked();
            assert!(cx.dispatcher.advance_clock_to_next_timer(), "{how}");
            assert!(cx.dispatcher.tick(false), "{how}: the timer is due");
            assert_eq!(cx.dispatcher.tick(false), how == "late", "{how}: something woke");
            cx.run_until_parked();
            assert_eq!(cx.windows().len(), usize::from(how == "replaced"), "{how}");
        }
    }

    /// Quit during the fade destroys the window without waiting for it, and the fade's end finds nothing to destroy.
    #[gpui_kit::test]
    fn quit_does_not_wait_for_the_fade(cx: &mut TestAppContext) {
        let log = process(cx);
        open(cx, 3);
        cx.update(|cx| gone(cx, 3));
        cx.update(|cx| handle(0, Ask::Quit, cx));
        assert_eq!((cx.windows().len(), log.borrow().join(",")), (0, "3 Closed,destroyed".into()));
        pass(cx, 1000);
        assert_eq!(*log.borrow(), ["3 Closed", "destroyed"]);
    }

    /// Settings lives beside the dictionary's windows, as Tauri's: a dictionary window closing, or a new one opening, leaves it up, and its own close leaves the dictionary window up.
    #[gpui_kit::test]
    fn settings_and_a_dictionary_window_live_side_by_side(cx: &mut TestAppContext) {
        let log = process(cx);
        light(cx);
        open(cx, 3);
        cx.update(|cx| handle(4, Ask::Prepare, cx));
        crate::settings::shown(cx, 4);
        assert_eq!((cx.windows().len(), log.borrow().join(",")), (2, "4 Ready,4 Shown".into()));
        cx.update(|cx| handle(6, Ask::Prepare, cx));
        cx.update(|cx| gone(cx, 6));
        assert_eq!(cx.windows().len(), 2, "a window that never opened closed nothing else");
        cx.update(|cx| gone(cx, 3));
        cx.update(|cx| faded(cx, 3));
        assert_eq!(cx.windows().len(), 1, "the dictionary window's close left Settings");
        open(cx, 5);
        assert_eq!(cx.windows().len(), 2, "a new dictionary window left Settings");
        cx.update(|cx| handle(4, Ask::Close, cx));
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1, "Settings' close left the dictionary window");
        assert!(log.borrow().ends_with(&["4 Closed".to_owned(), "destroyed".to_owned()]), "{:?}", log.borrow());
    }

    /// Every window is built with Windows' animation setting as it is when Cue asks for it, Settings' too, whichever window came before.
    #[gpui_kit::test]
    fn a_window_asked_for_follows_the_animation_setting(cx: &mut TestAppContext) {
        process(cx);
        let reduce = !cue_platform::animations_on();
        cx.update(|cx| cx.set_reduce_motion(!reduce));
        cx.update(|cx| handle(4, Ask::Prepare, cx));
        assert_eq!(cx.update(|cx| cx.reduce_motion()), reduce);
    }
}
