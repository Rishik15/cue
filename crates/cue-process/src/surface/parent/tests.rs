//! File: surface/parent/tests.rs
//! Purpose: The window process end to end, with real processes over the real pipe: this test executable starts itself again as the child (and, for a dying Cue, as the parent).
//! Contents: the children (`child_process` and its parts), Owner — the parent's side of a test, the witness that sees a process end (`witness` / `ended`), the tests of windows, failures and restarts, quitting, parents that die, the frame tests.

use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use cue_domain::geometry::Rect;
use cue_platform::{random_key, PipeEnd, PipeServer};
use cue_runtime::lock::lock;
use proptest::prelude::*;

use super::{Lane, Stage, Surfaces, Up, Update};
use crate::child::reap;
use crate::frame::put_block;
use crate::surface::wire::{encode, read, write, Reader, MAX_FRAME, VERSION};
use crate::surface::{attach, Ask, Peer, Show, Theme, Told, View, CONNECT, FIRST, GRACE, PIPE};

/// What the child process does, by name.
const CHILD: &str = "CUE_TEST_CHILD";
/// Where the child connects so the test sees its end.
const WITNESS: &str = "CUE_TEST_WITNESS";
/// Set for a window child that tells it is ready only once its witness connection gets a byte.
const GATE: &str = "CUE_TEST_GATE";
/// Longer than any step takes, limits of the surface included.
const SOON: Duration = Duration::from_secs(20);
/// How long a `slow` Card takes to close, well within `GRACE`.
const SLOW: Duration = Duration::from_millis(800);

/// A command that starts this executable as a child doing `what`.
fn child(what: &str) -> Command {
    let mut command = Command::new(std::env::current_exe().expect("this executable"));
    command.args(["surface::parent::tests::child_process", "--exact", "--nocapture"]).env(CHILD, what);
    command
}

/// Not a test of its own: the body of every child process; without `CHILD` it does nothing.
#[test]
fn child_process() {
    let Ok(what) = std::env::var(CHILD) else { return };
    match what.as_str() {
        "dies" => std::process::exit(3),
        "parent" | "parent of wedged" => {
            let what = if what == "parent" { "windows" } else { "wedged" };
            Box::leak(Box::new(Surfaces::with(move || Ok(child(what)), || theme(false), |_, _| {}))).start();
            std::thread::sleep(SOON * 3);
        }
        "untied parent of stalled" | "untied parent of late" => {
            let _server = PipeServer::create(&std::env::var(PIPE).expect("a key")).expect("the pipe");
            child(what.trim_start_matches("untied parent of ")).status().expect("start the child");
        }
        "wedged" => {
            let _seen = std::env::var(WITNESS).map(|at| TcpStream::connect(at).expect("the witness"));
            std::thread::sleep(SOON * 3);
        }
        "stalled" | "late" => starting_child(what == "late"),
        "windows" => window_child(),
        "hung" => {
            attach(|_, _| {}).expect("attach").join().expect("join").tell(0, &Told::Ready);
            std::thread::sleep(SOON * 3);
        }
        raw => raw_child(raw),
    }
}

/// A child stuck in its start, which a byte on its witness connection marks: it never gets to its go-ahead. Input: whether its parent is gone (the test says so with a byte) before it attaches, or dies after.
fn starting_child(late: bool) {
    let mut seen = TcpStream::connect(std::env::var(WITNESS).expect("a witness")).expect("the witness");
    if late {
        seen.read_exact(&mut [0]).expect("the word that the parent is gone");
    }
    let Ok(_attached) = attach(|_, _| {}) else { std::process::exit(1) };
    seen.write_all(&[1]).expect("tell the witness");
    std::thread::sleep(SOON * 3);
}

/// What a dictionary window opens on. Input: the Card's word, None for the Search window.
fn opening(word: Option<&str>) -> View {
    let work = Rect { left: -1920, top: 0, right: 0, bottom: 1040 };
    let lines = vec![Rect { left: -900, top: 500, right: -840, bottom: 524 }];
    let word = word.map(Into::into);
    View::Dictionary(Show { word, lines, work, scale: 1.5, rtl: false, source: 0x1_0F2A, pressed: SystemTime::now() })
}

/// The theme with Windows dark or not. Input: whether it is.
fn theme(dark: bool) -> Theme {
    Theme { mode: "System".into(), family: "default".into(), dark }
}

/// A child as the app's: it gets ready for a window, shows it (what the Card's word asks for: see `show`), closes it and lives on; a new theme is told as Focused of the window last shown; told to quit it finishes a slow write, which a byte on its witness connection marks, and ends.
fn window_child() {
    let (tx, asks) = channel();
    let mut seen = std::env::var(WITNESS).map(|at| TcpStream::connect(at).expect("the witness"));
    let peer = attach(move |id, ask| drop(tx.send((id, ask)))).expect("attach").join().expect("join");
    if let (Ok(_), Ok(seen)) = (std::env::var(GATE), &mut seen) {
        seen.read_exact(&mut [0]).expect("the go-ahead");
    }
    peer.tell(0, &Told::Ready);
    let (mut closes, mut up, mut painted) = (Some(Duration::ZERO), None, None);
    for (id, ask) in asks {
        match ask {
            Ask::Open => panic!("opened twice"),
            Ask::Theme(theme) => {
                painted = Some(theme.dark);
                up.iter().for_each(|up| peer.tell(*up, &Told::Focused));
            }
            Ask::Prepare => peer.tell(id, &Told::Ready),
            Ask::Show(View::Dictionary(Show { word: Some(word), .. })) if ["dark", "light"].contains(&word.as_str()) => {
                let right = painted == Some(word == "dark");
                up = right.then_some(id);
                peer.tell(id, if right { &Told::Shown } else { &Told::Closed });
            }
            Ask::Show(View::Dictionary(Show { word: Some(word), .. })) => closes = show(&peer, id, &word),
            Ask::Show(View::Settings(values)) => {
                peer.tell(id, &Told::Shown);
                values.into_iter().for_each(|(key, value)| peer.tell(id, &Told::Set(key, value)));
            }
            Ask::Show(_) => [Told::Shown, Told::Focused].iter().for_each(|told| peer.tell(id, told)),
            Ask::Setting(key, value) => peer.tell(id, &Told::Set(format!("{key} saved"), value)),
            Ask::Raise => peer.tell(id, &Told::Focused),
            Ask::Close => {
                up = None;
                if let Some(wait) = closes {
                    std::thread::sleep(wait);
                    peer.tell(id, &Told::Closed);
                }
            }
            Ask::Quit => {
                std::thread::sleep(Duration::from_millis(300));
                if let Ok(seen) = &mut seen {
                    seen.write_all(&[1]).expect("tell the witness");
                    seen.shutdown(Shutdown::Write).expect("end the witness stream");
                }
                std::process::exit(0);
            }
        }
    }
}

/// Shows a Card as its word says: `hide` never shows, `crash` ends the process, `leave` closes by itself once shown, `nothing` closes unseen, `late` first speaks of windows that are not up, `stick` shows and never closes, `slow` takes `SLOW` to close; any other word just shows. Inputs: the way to the parent, the generation and the word. Return: how long its close takes, None when it will not close.
fn show(peer: &Peer, id: u64, word: &str) -> Option<Duration> {
    let told: &[(u64, Told)] = match word {
        "hide" => &[],
        "crash" => std::process::exit(3),
        "leave" => &[(id, Told::Shown), (id, Told::Closed)],
        "nothing" => &[(id, Told::Closed)],
        "late" => &[
            (id - 1, Told::Shown),
            (id - 1, Told::Focused),
            (id - 1, Told::Closed),
            (id, Told::Focused),
            (id + 1, Told::Shown),
            (id + 1, Told::Closed),
            (0, Told::Ready),
            (id, Told::Shown),
            (id, Told::Shown),
        ],
        _ => &[(id, Told::Shown)],
    };
    told.iter().for_each(|(id, told)| peer.tell(*id, told));
    (word != "stick").then_some(if word == "slow" { SLOW } else { Duration::ZERO })
}

/// A child that runs, stops reading and keeps its own direction open: only the parent's writes fail. A named pipe has no such half, so this one is for the socket twin.
#[cfg(unix)]
fn half_closed_child() {
    let at = std::env::temp_dir().join(format!("cue-surface-{}", std::env::var(PIPE).expect("a pipe")));
    let mut end = std::os::unix::net::UnixStream::connect(at).expect("connect");
    read::<Ask>(&mut end).expect("the go-ahead");
    end.shutdown(Shutdown::Read).expect("stop reading");
    end.write_all(&encode(0, &Told::Ready).expect("a frame")).expect("write");
    std::thread::sleep(SOON * 3);
}

/// A child that talks to the pipe by hand, once it has its go-ahead. Input: what it sends: `deaf` says it is ready, `early` speaks of a window first, `ready then` a good message before the bad; then it never reads, or ends well.
fn raw_child(what: &str) {
    #[cfg(unix)]
    if what == "half closed" {
        return half_closed_child();
    }
    let (ready, what) = what.strip_prefix("ready then ").map_or((false, what), |bad| (true, bad));
    let mut end = PipeEnd::to_parent(&std::env::var(PIPE).expect("a pipe")).expect("connect");
    Reader::new(end.other().expect("its reader")).next::<Ask>(Some(SOON)).expect("the go-ahead");
    let good = encode(0, &Told::Ready).expect("a frame");
    let mut other = good.clone();
    other[4] ^= 1;
    let mut wrong = Vec::new();
    put_block(&mut wrong, &[&VERSION.to_le_bytes()[..], b"{\"id\":0,\"message\":\"Nonsense\"}"].concat());
    let bytes = match what {
        "deaf" => good.clone(),
        "early" => encode(1, &Told::Shown).expect("a frame"),
        "oversize" => u32::MAX.to_le_bytes().to_vec(),
        "truncated" => good[..good.len() - 1].to_vec(),
        "cut length" => good[..2].to_vec(),
        "halted" => good[..good.len() - 1].to_vec(),
        "malformed" => wrong,
        "version" => other,
        "nothing" => Vec::new(),
        _ => panic!("no such child"),
    };
    if ready {
        write(&mut end, &good).expect("write");
    }
    write(&mut end, &bytes).expect("write");
    if ready || ["truncated", "cut length"].contains(&what) {
        std::process::exit(0);
    }
    std::thread::sleep(SOON * 3);
}

/// A parent with the updates it is told, how often it started its process and whether its theme is dark; dropping it ends the process.
struct Owner {
    surfaces: &'static Surfaces,
    told: Receiver<(u64, Update)>,
    starts: Arc<AtomicU32>,
    dark: Arc<AtomicBool>,
}

impl Drop for Owner {
    /// As Cue quits.
    fn drop(&mut self) {
        self.surfaces.finish();
    }
}

impl Owner {
    /// A parent over any command, its process not started. Input: what makes the command.
    fn over(command: impl Fn() -> Command + Send + Sync + 'static) -> Owner {
        let ((tx, told), starts) = (channel(), Arc::new(AtomicU32::new(0)));
        let counted = starts.clone();
        let start = move || {
            counted.fetch_add(1, Ordering::SeqCst);
            Ok(command())
        };
        let dark = Arc::new(AtomicBool::new(false));
        let now = dark.clone();
        let on = move |id, update| drop(tx.send((id, update)));
        let surfaces = Surfaces::with(start, move || theme(now.load(Ordering::SeqCst)), on);
        Owner { surfaces: Box::leak(Box::new(surfaces)), told, starts, dark }
    }

    /// A parent whose process is started at once. Input: what the child does.
    fn of(what: &'static str) -> Owner {
        let owner = Owner::over(move || child(what));
        owner.surfaces.start();
        owner
    }

    /// The next update.
    fn next(&self) -> (u64, Update) {
        self.told.recv_timeout(SOON).expect("an update in time")
    }

    /// Opens a window and has it show once its process is ready. Input: the Card's word, None for the Search window. Return: its generation.
    fn show(&self, word: Option<&str>) -> u64 {
        let id = self.surfaces.open(Lane::Popup).expect("open");
        assert_eq!(self.next(), (id, Update::Told(Told::Ready)));
        self.surfaces.show(id, opening(word));
        id
    }

    /// Opens a Card that shows. Return: its generation.
    fn card(&self) -> u64 {
        let id = self.show(Some("serene"));
        assert_eq!(self.next(), (id, Update::Told(Told::Shown)));
        id
    }

    /// Why the process died, the next update being its end. Input: the generation of the window that went with it.
    fn failure(&self, id: u64) -> String {
        match self.next() {
            (from, Update::Ended(Err(why))) if from == id => why,
            other => panic!("not a failure of {id}: {other:?}"),
        }
    }

    /// The id of the process that runs its app; it waits for it.
    fn process(&self) -> u32 {
        let began = Instant::now();
        loop {
            let current = lock(&self.surfaces.current);
            if let Some(process) = current.process.as_ref().filter(|_| current.ready) {
                return lock(&process.hold.0).process.as_ref().expect("a process").id();
            }
            drop(current);
            assert!(began.elapsed() < SOON, "no process runs");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Kills the process from outside, as a crash does.
    fn kill(&self) {
        self.process();
        let current = lock(&self.surfaces.current);
        let hold = current.process.as_ref().expect("a process").hold.clone();
        drop(current);
        lock(&hold.0).process.as_mut().expect("a process").terminate();
    }

    /// How often the process was started.
    fn started(&self) -> u32 {
        self.starts.load(Ordering::SeqCst)
    }
}

/// Windows open, show and close one after another, by Cue or by themselves, all in the one process that was started ahead; a window with nothing to show is no failure.
#[test]
fn one_process_shows_every_window() {
    let owner = Owner::of("windows");
    let process = owner.process();
    for round in 0..10 {
        let id = owner.card();
        assert_eq!(id, round * 4 + 1);
        owner.surfaces.close(id);
        let id = owner.show(None);
        assert_eq!(owner.next(), (id, Update::Told(Told::Shown)));
        assert_eq!(owner.next(), (id, Update::Told(Told::Focused)));
        owner.surfaces.close(id);
        let id = owner.show(Some("leave"));
        assert_eq!(owner.next(), (id, Update::Told(Told::Shown)));
        assert_eq!(owner.next(), (id, Update::Told(Told::Closed)));
        let id = owner.show(Some("nothing"));
        assert_eq!(owner.next(), (id, Update::Told(Told::Closed)));
    }
    assert_eq!((owner.process(), owner.started()), (process, 1));
}

/// A Settings window's choice reaches its owner, the owner's answer reaches the window, and a raise reaches it too; neither reaches a window that is no longer up.
#[test]
fn a_settings_window_and_its_owner_talk_both_ways() {
    let owner = Owner::of("windows");
    let id = owner.surfaces.open(Lane::Popup).expect("open");
    let values = [("open_on_launch".to_owned(), serde_json::Value::Bool(true))].into_iter().collect();
    owner.surfaces.show(id, View::Settings(values));
    assert_eq!(owner.next(), (id, Update::Told(Told::Shown)));
    assert_eq!(owner.next(), (id, Update::Told(Told::Set("open_on_launch".into(), true.into()))));
    owner.surfaces.tell(id, &Ask::Setting("open_on_launch".into(), false.into()));
    assert_eq!(owner.next(), (id, Update::Told(Told::Set("open_on_launch saved".into(), false.into()))));
    owner.surfaces.tell(id, &Ask::Raise);
    assert_eq!(owner.next(), (id, Update::Told(Told::Focused)));
    owner.surfaces.close(id);
    owner.surfaces.tell(id, &Ask::Raise);
    assert!(owner.told.recv_timeout(SLOW / 2).is_err(), "told a window that is gone");
}

/// Settings lives beside a dictionary window, as Tauri's settings window: opening, showing and closing either leaves the other up and told, asking for Settings again only brings it forward, and a process that dies tells the owner of both.
#[test]
fn settings_and_a_dictionary_window_are_up_together() {
    let owner = Owner::of("windows");
    let settings = owner.surfaces.raise_or_open(Lane::Settings).expect("open").expect("a new window");
    assert_eq!(owner.next(), (settings, Update::Told(Told::Ready)));
    owner.surfaces.show(settings, View::Settings(Default::default()));
    assert_eq!(owner.next(), (settings, Update::Told(Told::Shown)));
    let card = owner.card();
    assert_eq!(owner.surfaces.raise_or_open(Lane::Settings), Ok(None));
    assert_eq!(owner.next(), (settings, Update::Told(Told::Focused)));
    owner.surfaces.close(card);
    let search = owner.show(None);
    assert_eq!(owner.next(), (search, Update::Told(Told::Shown)));
    assert_eq!(owner.next(), (search, Update::Told(Told::Focused)));
    owner.surfaces.tell(settings, &Ask::Setting("open_on_launch".into(), true.into()));
    assert_eq!(owner.next(), (settings, Update::Told(Told::Set("open_on_launch saved".into(), true.into()))));
    owner.kill();
    let mut ended = [owner.next(), owner.next()].map(|(id, update)| (id, matches!(update, Update::Ended(Err(_)))));
    ended.sort_unstable();
    assert_eq!(ended, [(settings, true), (search, true)]);
}

/// Settings asked for from two threads at once (the tray and its shortcut) is one window: the other call only brings it forward.
#[test]
fn settings_asked_for_twice_at_once_is_one_window() {
    let owner = Owner::of("windows");
    owner.process();
    let surfaces = owner.surfaces;
    let both = [(); 2].map(|()| std::thread::spawn(move || surfaces.raise_or_open(Lane::Settings).expect("open")));
    let opened: Vec<u64> = both.into_iter().filter_map(|call| call.join().expect("the call")).collect();
    assert_eq!(opened.len(), 1, "{opened:?}");
}

/// A changed theme reaches the window up once, every later window is built in it, and a process started again has it before its first window; a theme that did not change is not told again.
#[test]
fn a_theme_reaches_the_window_up_and_every_later_one() {
    let owner = Owner::of("windows");
    let id = owner.show(Some("light"));
    assert_eq!(owner.next(), (id, Update::Told(Told::Shown)));
    owner.surfaces.theme_changed();
    assert!(owner.told.recv_timeout(SLOW / 2).is_err(), "told a theme it has");
    owner.dark.store(true, Ordering::SeqCst);
    owner.surfaces.theme_changed();
    owner.surfaces.theme_changed();
    assert_eq!(owner.next(), (id, Update::Told(Told::Focused)));
    assert!(owner.told.recv_timeout(SLOW / 2).is_err(), "told twice");
    owner.surfaces.close(id);
    let id = owner.show(Some("dark"));
    assert_eq!(owner.next(), (id, Update::Told(Told::Shown)));
    owner.kill();
    assert!(owner.failure(id).contains("ended early"));
    let id = owner.show(Some("dark"));
    assert_eq!((owner.next(), owner.started()), ((id, Update::Told(Told::Shown)), 2));
}

/// The first window may be asked for before the process runs, shown before it says it is ready, and closed before it was shown.
#[test]
fn a_window_may_be_asked_for_before_the_process_runs() {
    let owner = Owner::over(|| child("windows"));
    let id = owner.surfaces.open(Lane::Popup).expect("open");
    owner.surfaces.show(id, View::Kit);
    owner.surfaces.show(id, View::Kit);
    assert_eq!(owner.next(), (id, Update::Told(Told::Shown)), "ready is told only to who waits for it");
    assert_eq!(owner.next(), (id, Update::Told(Told::Focused)));
    owner.surfaces.close(id);
    let id = owner.surfaces.open(Lane::Popup).expect("open");
    owner.surfaces.close(id);
    owner.surfaces.show(id, opening(None));
    let next = owner.card();
    assert_eq!((next, owner.started()), (id + 1, 1));
}

/// Opening again closes the window up and says so; a close or a show of an older window then changes nothing.
#[test]
fn a_new_window_replaces_the_one_up() {
    let owner = Owner::of("windows");
    let old = owner.card();
    let id = owner.surfaces.open(Lane::Popup).expect("open");
    assert_eq!(owner.next(), (old, Update::Told(Told::Closed)));
    assert_eq!(owner.next(), (id, Update::Told(Told::Ready)));
    owner.surfaces.close(old);
    owner.surfaces.show(old, opening(None));
    owner.surfaces.show(id, opening(Some("serene")));
    assert_eq!(owner.next(), (id, Update::Told(Told::Shown)));
}

/// The owner of a replaced window hears that it closed only once the process has destroyed it, however long that takes.
#[test]
fn a_replaced_window_is_closed_only_once_it_is_gone() {
    let owner = Owner::of("windows");
    let old = owner.show(Some("slow"));
    assert_eq!(owner.next(), (old, Update::Told(Told::Shown)));
    let asked = Instant::now();
    let id = owner.surfaces.open(Lane::Popup).expect("open");
    assert!(owner.told.recv_timeout(SLOW / 2).is_err(), "told while it was still there");
    assert_eq!(owner.next(), (old, Update::Told(Told::Closed)));
    assert!(asked.elapsed() >= SLOW);
    assert_eq!(owner.next(), (id, Update::Told(Told::Ready)));
    assert_eq!(owner.started(), 1);
}

/// A replaced window that never closes is never said to have closed: its process is ended after the limit, which both owners hear, and a new one takes over.
#[test]
fn a_replaced_window_that_hangs_fails_with_its_process() {
    let owner = Owner::of("windows");
    let old = owner.show(Some("stick"));
    assert_eq!(owner.next(), (old, Update::Told(Told::Shown)));
    let asked = Instant::now();
    let id = owner.surfaces.open(Lane::Popup).expect("open");
    assert_eq!(owner.next(), (id, Update::Told(Told::Ready)));
    assert!(owner.failure(old).contains("did not close in time"));
    assert!(asked.elapsed() >= GRACE && asked.elapsed() < FIRST);
    assert!(owner.failure(id).contains("did not close in time"));
    owner.card();
    assert_eq!(owner.started(), 2);
}

/// A window opened, shown and closed before the process runs is still owed its close once it does: one that hangs on it is ended and started again.
#[test]
fn a_close_asked_before_the_process_runs_has_its_limit() {
    let (witness, at) = witness();
    let first = AtomicBool::new(true);
    let owner = Owner::over(move || {
        let mut command = child("windows");
        if first.swap(false, Ordering::SeqCst) {
            command.env(WITNESS, &at).env(GATE, "1");
        }
        command
    });
    let id = owner.surfaces.open(Lane::Popup).expect("open");
    owner.surfaces.show(id, opening(Some("stick")));
    owner.surfaces.close(id);
    let (mut gate, _) = witness.accept().expect("the child");
    assert!(!lock(&owner.surfaces.current).ready);
    gate.write_all(&[1]).expect("let the process go");
    owner.process();
    let ran = Instant::now();
    assert!(owner.failure(0).contains("did not close in time"));
    assert!(ran.elapsed() < FIRST, "it waited for another limit");
    owner.card();
    assert_eq!(owner.started(), 2);
}

/// A process whose hang watch cannot start is ended as failed, with the window it had up, and started again. The refusal of the thread is given here; the process and its end are real.
#[test]
fn a_process_that_cannot_be_watched_is_ended() {
    let owner = Owner::of("windows");
    let id = owner.card();
    Surfaces::watched(&lock(&owner.surfaces.current), Err(ErrorKind::WouldBlock.into()));
    assert!(owner.failure(id).contains("could not be watched"));
    owner.card();
    assert_eq!(owner.started(), 2);
}

/// What the process says of a window that is not up, or out of order, reaches nobody: after a reopen neither the old window's messages nor those of one never asked for touch the new one.
#[test]
fn late_messages_are_dropped_after_a_reopen() {
    let owner = Owner::of("windows");
    owner.surfaces.close(owner.card());
    let id = owner.show(Some("late"));
    assert_eq!(owner.next(), (id, Update::Told(Told::Shown)));
    owner.surfaces.close(id);
    let next = owner.card();
    assert_eq!((next, owner.started()), (id + 1, 1), "nothing else was told, and nothing was ended");
}

/// Many opens in a row leave one window in one process, and only the newest is told of.
#[test]
fn rapid_opens_leave_one_window() {
    let owner = Owner::of("windows");
    owner.process();
    let ids: Vec<u64> = (0..50).map(|_| owner.surfaces.open(Lane::Popup).expect("open")).collect();
    let last = ids[49];
    while owner.next() != (last, Update::Told(Told::Ready)) {}
    owner.surfaces.show(last, opening(Some("serene")));
    assert_eq!(owner.next(), (last, Update::Told(Told::Shown)));
    assert_eq!(owner.started(), 1);
}

/// A process killed with a window up is a failure of that window; killed with none up it is one of no window. Each time it is started again, and the next window shows.
#[test]
fn a_dead_process_is_started_again() {
    let owner = Owner::of("windows");
    let (first, id) = (owner.process(), owner.card());
    owner.kill();
    assert!(owner.failure(id).contains("ended early"));
    let second = owner.process();
    assert_ne!(first, second);
    owner.kill();
    assert!(owner.failure(0).contains("ended early"));
    assert!(![first, second].contains(&owner.process()), "ready before anyone asks");
    let next = owner.card();
    assert_eq!((next, owner.started()), (id + 1, 3));
}

/// A window that crashes the process each time is the user's to ask for again: the process comes back while windows keep working.
#[test]
fn a_window_that_crashes_takes_only_itself_along() {
    let owner = Owner::of("windows");
    for _ in 0..4 {
        owner.surfaces.close(owner.card());
        let id = owner.show(Some("crash"));
        assert!(owner.failure(id).contains("ended early"));
    }
    owner.card();
    assert_eq!(owner.started(), 5);
}

/// A process that cannot run is tried three times, not for ever, and then refused at once when a window is asked for.
#[test]
fn a_crash_loop_ends() {
    let no_such = || Command::new("cue-no-such-window");
    for (owner, why) in [(Owner::of("dies"), "did not connect"), (Owner::over(no_such), "did not start")] {
        let began = Instant::now();
        owner.surfaces.start();
        for _ in 0..3 {
            assert!(owner.failure(0).contains(why));
        }
        assert!(owner.told.recv_timeout(Duration::from_millis(500)).is_err(), "started once more");
        assert!(owner.surfaces.open(Lane::Popup).is_err_and(|e| e.contains("keeps failing")));
        assert!(began.elapsed() < CONNECT, "a failed start waits for no limit");
        assert_eq!(owner.started(), 3);
    }
}

/// A process that does not answer is ended as a crash after its limit, and a new one takes over: for a window it does not get ready for, one that never shows and one that does not close.
#[test]
fn a_hung_process_is_ended() {
    let began = Instant::now();
    let hung = Owner::of("hung");
    hung.process();
    let unready = hung.surfaces.open(Lane::Popup).expect("open");
    let hides = Owner::of("windows");
    let hidden = hides.show(Some("hide"));
    let sticks = Owner::of("windows");
    let stuck = sticks.show(Some("stick"));
    assert_eq!(sticks.next(), (stuck, Update::Told(Told::Shown)));
    let asked = Instant::now();
    sticks.surfaces.close(stuck);
    assert!(asked.elapsed() < Duration::from_millis(250), "closing waited for the child");
    assert!(sticks.failure(0).contains("did not close in time"));
    assert!(asked.elapsed() >= GRACE && asked.elapsed() < FIRST);
    sticks.card();
    assert!(hung.failure(unready).contains("did not get ready"));
    assert!(hides.failure(hidden).contains("did not show in time"));
    assert!(began.elapsed() >= FIRST, "ended too early");
    hides.card();
}

/// A frame that is too large, cut short, stalled, malformed, of another version or before the process is ready ends it with a reason that quotes none of it; so does one after it ran, although the process then ends well.
#[test]
fn a_bad_frame_ends_the_process() {
    let cases = [
        ("oversize", "over the size limit"),
        ("truncated", "its messages failed"),
        ("cut length", "cut short"),
        ("halted", "timed out"),
        ("malformed", "a malformed message"),
        ("version", "another version"),
        ("early", "before it was ready"),
        ("ready then truncated", "its messages failed"),
        ("ready then malformed", "a malformed message"),
        ("ready then version", "another version"),
        ("ready then nothing", "ended early"),
    ];
    for (what, want) in cases {
        let why = Owner::of(what).failure(0);
        assert!(why.contains(want) && !why.contains("Nonsense"), "{what}: {why}");
    }
}

/// A child that stops reading never blocks the caller; it is ended instead.
#[test]
fn a_child_that_does_not_read_is_ended_without_blocking() {
    let owner = Owner::of("deaf");
    owner.process();
    let (began, mut slowest) = (Instant::now(), Duration::ZERO);
    let why = loop {
        assert!(began.elapsed() < SOON, "never ended");
        let asked = Instant::now();
        if let Some(process) = lock(&owner.surfaces.current).process.as_ref() {
            process.ask(0, &Ask::Open);
        }
        slowest = slowest.max(asked.elapsed());
        if let Ok((0, Update::Ended(Err(why)))) = owner.told.try_recv() {
            break why;
        }
    };
    assert!(why.contains("queue is") || why.contains("stopped reading"), "{why}");
    assert!(slowest < Duration::from_secs(1), "an ask took {slowest:?}");
}

/// A child that stops reading while its own direction stays open is noticed by the write that fails.
#[cfg(unix)]
#[test]
fn a_broken_write_alone_ends_the_process() {
    let owner = Owner::of("half closed");
    owner.process();
    let id = owner.surfaces.open(Lane::Popup).expect("open");
    assert!(owner.failure(id).contains("stopped reading"));
}

/// A child the OS does not end (here: one the surface cannot reach) does not keep Cue's quit waiting on its open pipe.
#[test]
fn a_child_that_does_not_end_does_not_hold_the_quit() {
    let owner = Owner::of("hung");
    owner.process();
    let hold = lock(&owner.surfaces.current).process.as_ref().expect("up").hold.clone();
    let process = lock(&hold.0).process.take().expect("a process");
    let asked = Instant::now();
    owner.surfaces.finish();
    let waited = asked.elapsed();
    let lived = !process.exit().expect("its end").within(Duration::ZERO);
    reap(process, Duration::ZERO, SOON);
    assert!(waited < GRACE + Duration::from_secs(1), "waited {waited:?}");
    assert!(lived, "the child was there all along");
}

/// Cue's quit waits for an unfinished write, with a window up or one closed just before, and leaves no process behind; after it nothing is started any more.
#[test]
fn finishing_waits_for_a_pending_write() {
    for closed in [false, true] {
        let (witness, at) = witness();
        let owner = Owner::over(move || {
            let mut command = child("windows");
            command.env(WITNESS, &at);
            command
        });
        let id = owner.card();
        let (mut seen, _) = witness.accept().expect("the child");
        if closed {
            owner.surfaces.close(id);
        }
        let asked = Instant::now();
        owner.surfaces.finish();
        assert!(asked.elapsed() < GRACE, "it waited for the limit, not for the end");
        assert_eq!(owner.next(), (if closed { 0 } else { id }, Update::Ended(Ok(()))));
        seen.set_read_timeout(Some(SOON)).expect("a limit");
        assert_eq!(seen.read(&mut [0]).expect("the write was finished"), 1);
        assert!(ended(&seen, SOON), "the process is still there");
        assert!(owner.surfaces.open(Lane::Popup).is_err_and(|e| e.contains("quitting")));
        assert_eq!(owner.started(), 1);
    }
}

/// While Cue's quit waits for the process, that still is there, no window is opened in it or shown any more.
#[test]
fn nothing_is_asked_while_the_quit_waits() {
    let owner = Owner::of("hung");
    owner.process();
    let id = owner.surfaces.open(Lane::Popup).expect("open");
    let surfaces = owner.surfaces;
    let quit = std::thread::spawn(move || surfaces.finish());
    while !lock(&surfaces.current).quitting {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(surfaces.open(Lane::Popup).is_err_and(|e| e.contains("quitting")));
    surfaces.show(id, opening(None));
    let current = lock(&surfaces.current);
    assert!(current.process.is_some(), "the quit was over too soon for this test");
    assert_eq!(
        (current.up.as_slice(), current.last),
        ([Up { id, lane: Lane::Popup, stage: Stage::Asked }].as_slice(), id),
        "a request got through"
    );
    drop(current);
    quit.join().expect("the quit");
}

/// A process that does not end when asked, or has not got to its app yet, holds Cue's quit no longer than the limit; with none there is no wait.
#[test]
fn finishing_is_bounded() {
    let hung = Owner::of("hung");
    hung.process();
    let starting = Owner::of("wedged");
    let none = Owner::over(|| child("windows"));
    for (owner, limit) in [(&hung, GRACE + Duration::from_secs(1)), (&starting, GRACE), (&none, Duration::from_millis(100))] {
        let asked = Instant::now();
        owner.surfaces.finish();
        let waited = asked.elapsed();
        assert!(waited < limit, "waited {waited:?} of {limit:?}");
    }
    assert_eq!(hung.next(), (0, Update::Ended(Ok(()))));
    assert_eq!(starting.next(), (0, Update::Ended(Ok(()))));
}

/// A place where children are seen to live. Return: it and its address for `WITNESS`.
fn witness() -> (TcpListener, String) {
    let witness = TcpListener::bind("127.0.0.1:0").expect("a port");
    let at = witness.local_addr().expect("its address").to_string();
    (witness, at)
}

/// Whether the process behind a witness connection ends in time: only its closed or reset connection says so, never a wait that ran out. Inputs: the connection and the limit.
fn ended(mut seen: &TcpStream, limit: Duration) -> bool {
    seen.set_read_timeout(Some(limit)).expect("a limit");
    match seen.read(&mut [0]) {
        Ok(n) => n == 0,
        Err(e) => matches!(e.kind(), ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted),
    }
}

/// A process that lives is never taken for one that ended, and is once it was killed.
#[test]
fn a_living_process_is_not_taken_for_ended() {
    let (witness, at) = witness();
    let mut process = child("wedged").env(WITNESS, at).stdout(Stdio::null()).spawn().expect("start the child");
    let (seen, _) = witness.accept().expect("the child");
    assert!(!ended(&seen, Duration::from_millis(300)), "it lives");
    process.kill().expect("kill it");
    process.wait().expect("reap it");
    assert!(ended(&seen, SOON), "it is gone");
}

/// Kills a parent whose child is up and waits for the child's end. Input: what the parent does.
fn kill_parent(what: &str) {
    let (witness, at) = witness();
    let mut parent = child(what).env(WITNESS, at).stdout(Stdio::null()).spawn().expect("start the parent");
    let (seen, _) = witness.accept().expect("the child");
    parent.kill().expect("kill the parent");
    parent.wait().expect("reap the parent");
    assert!(ended(&seen, SOON), "the child is still there");
}

/// A running child that nothing ties to its parent ends with it, though it is stuck in its start: its own watch ends it, whether the parent died after the child attached or before.
#[test]
fn an_untied_child_ends_with_its_parent() {
    for what in ["stalled", "late"] {
        let ((witness, at), key) = (witness(), random_key().expect("a key"));
        let mut command = child(&format!("untied parent of {what}"));
        let mut parent = command.env(WITNESS, at).env(PIPE, &key).stdout(Stdio::null()).spawn().expect("start the parent");
        let (mut seen, _) = witness.accept().expect("the child");
        if what == "stalled" {
            seen.read_exact(&mut [0]).expect("the child is attached");
        }
        parent.kill().expect("kill the parent");
        parent.wait().expect("reap the parent");
        if what == "late" {
            seen.write_all(&[1]).expect("tell the child");
        }
        assert!(ended(&seen, SOON), "{what}: the child is still there");
        let _ = std::fs::remove_file(std::env::temp_dir().join(format!("cue-surface-{key}")));
    }
}

/// A parent that is killed leaves no child: the window process ends too.
#[test]
fn a_killed_parent_leaves_no_child() {
    kill_parent("parent");
}

/// Windows ends even a child that never looks at its pipe when the parent dies (the job object).
#[cfg(windows)]
#[test]
fn a_killed_parent_takes_a_wedged_child_along() {
    kill_parent("parent of wedged");
}

/// A process Cue did not start has no surface.
#[test]
fn a_child_without_a_pipe_does_not_join() {
    assert!(attach(|_, _| {}).is_err_and(|why| why.contains("only Cue")));
    assert!(PipeEnd::to_parent("../elsewhere").is_err_and(|e| e.kind() == std::io::ErrorKind::InvalidInput));
}

/// A message comes back as it was sent; one over the limit is refused before it is sent.
#[test]
fn frames_round_trip_under_the_limit() {
    for ask in [
        Ask::Open,
        Ask::Theme(theme(true)),
        Ask::Prepare,
        Ask::Show(opening(Some("s\u{e9}r\u{e8}ne"))),
        Ask::Show(opening(None)),
        Ask::Show(View::Kit),
        Ask::Close,
        Ask::Quit,
    ] {
        let frame = encode(7, &ask).expect("a frame");
        assert_eq!(read::<Ask>(&mut frame.as_slice()).expect("read"), Some((7, ask)));
    }
    assert!(read::<Ask>(&mut [].as_slice()).expect("the end").is_none());
    assert!(encode(7, &"x".repeat(MAX_FRAME as usize)).is_err());
}

proptest! {
    /// No bytes make the reader panic, and only a whole frame of this version is a message.
    #[test]
    fn any_bytes_are_read_safely(bytes in prop::collection::vec(any::<u8>(), 0..200)) {
        prop_assert!(!matches!(read::<Ask>(&mut bytes.as_slice()), Ok(Some(_))));
    }
}
