//! File: surface/parent/tests.rs
//! Purpose: A surface end to end with real processes over the real pipe: this test executable starts itself again as the child (and, for a dying Cue, as the parent).
//! Contents: the children (`child_process` and its parts), the witness that sees a process end, the helpers, the surface tests, the frame tests.

use std::io::Read;
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use cue_platform::PipeEnd;
use cue_runtime::lock::lock;
use proptest::prelude::*;

use super::{Surfaces, Update};
use crate::frame::put_block;
use crate::surface::wire::{encode, read, write, MAX_FRAME, VERSION};
use crate::surface::{join, Ask, Role, Told, CONNECT, PIPE};

/// What the child process does, by name.
const CHILD: &str = "CUE_TEST_CHILD";
/// Where the child connects so the test sees its end.
const WITNESS: &str = "CUE_TEST_WITNESS";
/// Longer than any step takes, limits of the surface included.
const SOON: Duration = Duration::from_secs(20);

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
            static SURFACES: Surfaces = Surfaces::new();
            SURFACES.open_command(child(if what == "parent" { "window" } else { "wedged" }), |_, _| {}).expect("open");
            std::thread::sleep(SOON * 3);
        }
        "wedged" => {
            let _seen = std::env::var(WITNESS).map(|at| TcpStream::connect(at).expect("the witness"));
            std::thread::sleep(SOON * 3);
        }
        "window" | "closes" => {
            let seen = std::env::var(WITNESS).map(|at| TcpStream::connect(at).expect("the witness"));
            join().expect("join").tell(&Told::Shown);
            std::thread::sleep(if what == "closes" { Duration::from_millis(300) } else { SOON * 3 });
            drop(seen);
            std::process::exit(0);
        }
        raw => raw_child(raw),
    }
}

/// A child that talks to the pipe by hand. Input: what it sends: `deaf` sends a good message, `stale` one of another generation; then it never reads.
fn raw_child(what: &str) {
    let mut end = PipeEnd::to_parent(&std::env::var(PIPE).expect("a pipe")).expect("connect");
    let good = encode(1, &Told::Shown).expect("a frame");
    let mut other = good.clone();
    other[4] ^= 1;
    let mut wrong = Vec::new();
    put_block(&mut wrong, &[&VERSION.to_le_bytes()[..], b"{\"id\":1,\"message\":\"Nonsense\"}"].concat());
    let bytes = match what {
        "deaf" => good,
        "stale" => encode(99, &Told::Shown).expect("a frame"),
        "oversize" => u32::MAX.to_le_bytes().to_vec(),
        "truncated" => good[..good.len() - 1].to_vec(),
        "cut length" => good[..2].to_vec(),
        "stalled" => good[..good.len() - 1].to_vec(),
        "malformed" => wrong,
        "version" => other,
        _ => panic!("no such child"),
    };
    write(&mut end, &bytes).expect("write");
    if ["stale", "truncated", "cut length"].contains(&what) {
        std::process::exit(0);
    }
    std::thread::sleep(SOON * 3);
}

/// An owner of surfaces with the updates it is told.
fn owner() -> (&'static Surfaces, Receiver<(u64, Update)>, impl Fn(&str) -> u64) {
    let surfaces: &'static Surfaces = Box::leak(Box::default());
    let (tx, rx) = channel();
    let open = move |what: &str| {
        let tx = tx.clone();
        surfaces.open_command(child(what), move |id, update| drop(tx.send((id, update)))).expect("open")
    };
    (surfaces, rx, open)
}

/// The next update. Input: where it arrives.
fn next(rx: &Receiver<(u64, Update)>) -> (u64, Update) {
    rx.recv_timeout(SOON).expect("an update in time")
}

/// Why surface `id` failed, its window never having shown. Input: where its updates arrive and the generation.
fn failure(rx: &Receiver<(u64, Update)>, id: u64) -> String {
    match next(rx) {
        (from, Update::Ended(Err(why))) if from == id => why,
        other => panic!("not a failed start: {other:?}"),
    }
}

/// Whether no surface is up.
fn none_up(surfaces: &Surfaces) -> bool {
    lock(&surfaces.0).up.is_none()
}

/// A window that shows and closes is told as shown, then ended well; the same owner opens the next one.
#[test]
fn a_window_shows_closes_and_opens_again() {
    let (surfaces, rx, open) = owner();
    for id in 1..=2 {
        assert_eq!(open("closes"), id);
        assert_eq!(next(&rx), (id, Update::Told(Told::Shown)));
        assert_eq!(next(&rx), (id, Update::Ended(Ok(()))));
        assert!(none_up(surfaces));
    }
}

/// Closing ends the process and is no failure.
#[test]
fn closing_ends_the_process() {
    let (surfaces, rx, open) = owner();
    let id = open("window");
    assert_eq!(next(&rx), (id, Update::Told(Told::Shown)));
    surfaces.close();
    assert_eq!(next(&rx), (id, Update::Ended(Ok(()))));
}

/// A child killed while its window is up is a failure, and the next open works.
#[test]
fn a_killed_child_leaves_the_parent_usable() {
    let (surfaces, rx, open) = owner();
    let id = open("window");
    assert_eq!(next(&rx), (id, Update::Told(Told::Shown)));
    let current = lock(&surfaces.0);
    let hold = current.up.as_ref().expect("up").hold.clone();
    lock(&hold.0).process.as_mut().expect("a process").terminate();
    drop(current);
    assert!(failure(&rx, id).contains("ended early"));
    let id = open("closes");
    assert_eq!(next(&rx), (id, Update::Told(Told::Shown)));
}

/// A child that dies before it connects, and a program that does not exist, fail at once, not after the connect limit.
#[test]
fn a_failed_start_is_reported_at_once() {
    let (surfaces, rx, open) = owner();
    let began = Instant::now();
    let id = open("dies");
    assert!(failure(&rx, id).contains("did not connect"));
    assert!(began.elapsed() < CONNECT);
    let (tx, missing) = channel();
    let id = surfaces.open_command(Command::new("cue-no-such-window"), move |id, update| drop(tx.send((id, update)))).expect("open");
    assert!(failure(&missing, id).contains("did not start"));
    assert!(none_up(surfaces));
}

/// A frame that is too large, cut short, stalled, malformed or of another version ends the surface with a reason that quotes none of it.
#[test]
fn a_bad_frame_closes_the_surface() {
    let cases = [
        ("oversize", "over the size limit"),
        ("truncated", "its messages failed"),
        ("cut length", "cut short"),
        ("stalled", "timed out"),
        ("malformed", "a malformed message"),
        ("version", "another version"),
    ];
    for (what, want) in cases {
        let (surfaces, rx, open) = owner();
        let why = failure(&rx, open(what));
        assert!(why.contains(want) && !why.contains("Nonsense"), "{what}: {why}");
        assert!(none_up(surfaces), "{what}");
    }
}

/// A message of another generation is dropped: the window never counts as shown.
#[test]
fn a_stale_message_is_dropped() {
    let (_, rx, open) = owner();
    let id = open("stale");
    assert!(failure(&rx, id).contains("ended early"));
}

/// Opening again ends the surface up; nothing of the replaced one reaches the owner, and every process but the last is gone.
#[test]
fn rapid_opens_leave_one_window() {
    let (surfaces, rx, _) = owner();
    let witness = TcpListener::bind("127.0.0.1:0").expect("a port");
    let at = witness.local_addr().expect("its address").to_string();
    let (tx, told) = channel();
    for _ in 0..5 {
        let tx = tx.clone();
        let mut command = child("window");
        command.env(WITNESS, &at);
        surfaces.open_command(command, move |id, update| drop(tx.send((id, update)))).expect("open");
    }
    while next(&told) != (5, Update::Told(Told::Shown)) {}
    surfaces.close();
    assert_eq!(next(&told), (5, Update::Ended(Ok(()))));
    assert!(rx.try_recv().is_err());
    witness.set_nonblocking(true).expect("nonblocking");
    while let Ok((seen, _)) = witness.accept() {
        seen.set_nonblocking(false).expect("blocking");
        assert_over(seen);
    }
}

/// Waits for the process behind a witness connection to end. Input: the connection.
fn assert_over(mut seen: TcpStream) {
    seen.set_read_timeout(Some(SOON)).expect("a limit");
    let ended = seen.read(&mut [0]);
    assert!(!matches!(&ended, Ok(1)) && !ended.is_err_and(|e| e.kind() == std::io::ErrorKind::WouldBlock), "the process is still there");
}

/// A child that stops reading never blocks the caller; the surface is ended instead.
#[test]
fn a_child_that_does_not_read_is_ended_without_blocking() {
    let (surfaces, rx, open) = owner();
    let id = open("deaf");
    assert_eq!(next(&rx), (id, Update::Told(Told::Shown)));
    let (began, mut slowest) = (Instant::now(), Duration::ZERO);
    while !none_up(surfaces) {
        assert!(began.elapsed() < SOON, "never ended");
        let asked = Instant::now();
        if let Some(surface) = &lock(&surfaces.0).up {
            surface.ask(&Ask::Open);
        }
        slowest = slowest.max(asked.elapsed());
    }
    let why = failure(&rx, id);
    assert!(why.contains("queue is") || why.contains("stopped reading"), "{why}");
    assert!(slowest < Duration::from_secs(1), "an ask took {slowest:?}");
}

/// Kills a parent whose child is up and waits for the child's end. Input: what the parent does.
fn kill_parent(what: &str) {
    let witness = TcpListener::bind("127.0.0.1:0").expect("a port");
    let mut command = child(what);
    command.env(WITNESS, witness.local_addr().expect("its address").to_string()).stdout(Stdio::null());
    let mut parent = command.spawn().expect("start the parent");
    let (seen, _) = witness.accept().expect("the child");
    parent.kill().expect("kill the parent");
    parent.wait().expect("reap the parent");
    assert_over(seen);
}

/// A parent that is killed leaves no child: its window's process ends too.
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
    assert!(join().is_err_and(|why| why.contains("only Cue")));
    assert!(PipeEnd::to_parent("../elsewhere").is_err_and(|e| e.kind() == std::io::ErrorKind::InvalidInput));
}

/// Every role is started by the name it is parsed from.
#[test]
fn roles_have_names() {
    assert_eq!(Role::parse(Role::Kit.name()), Some(Role::Kit));
    assert_eq!(Role::parse("card"), None);
}

/// A message comes back as it was sent; one over the limit is refused before it is sent.
#[test]
fn frames_round_trip_under_the_limit() {
    let frame = encode(7, &Ask::Open).expect("a frame");
    assert_eq!(read::<Ask>(&mut frame.as_slice()).expect("read"), Some((7, Ask::Open)));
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
