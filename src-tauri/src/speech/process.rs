//! File: speech/process.rs
//! Purpose: The speech worker as a child process: start it, talk to it over its pipes without ever blocking the caller, stop it.
//! Contents: Worker — the process plus a writer thread (so a busy worker never stalls the speech thread; its queue holds a bounded amount of
//! audio) and a reader thread (replies arrive through a callback; `None` means the pipe closed); samples — what a queued request counts; SpawnError — why a worker did not start (its Display is the one user message); spawn — start one (`spawn_command` for any command); send / kill;
//! threads — inference thread count. The child, its queue and `Refused` are `cue_process`'s, shared with the GPUI port's window processes.

use std::io::BufReader;
use std::process::{Command, Stdio};
use std::sync::{Arc, OnceLock};

use cue_process::child::{pipe_thread, Process};
pub use cue_process::queue::Refused;
use cue_process::queue::{outbox, Outbox};

use super::protocol::{read_frame, write_frame, Reply, Request};
use crate::audio::RATE;

/// The most audio waiting in the pipe's writer queue: a worker that reads far slower than real time is stuck, and the queue must not grow without
/// bound. A replay after a crash sends each parked dictation's unreleased audio (at most 60 s each, see `take`), so about five full ones fit; with more
/// parked than that the queue overflows, the session fails them with the text recognised so far (Overload), and nothing is lost silently.
const MAX_QUEUED: usize = RATE as usize * 300;

/// A worker process with its writer queue; killing it consumes it.
pub struct Worker {
    process: Process,
    out: Outbox<(Request, Vec<f32>)>,
    pub serial: u64,
}

/// How much a queued request counts against the bound: its samples. Input: the request with its audio.
fn samples((_, audio): &(Request, Vec<f32>)) -> usize {
    audio.len()
}

/// Inference threads: half the physical performance cores, 2 to 4; under 4 logical processors (a small PC or a two-processor virtual machine) 2, and 1 only on a single processor.
/// Measured on a 4 P-core laptop: 2 threads decode 30 % faster than 4 (the int8 matrix work is memory bound and extra threads only wait
/// on each other). One thread decodes about twice as slowly as two, and the engine runs below normal priority, so on a small PC it cannot starve the keyboard hook or the window.
/// shortcut: one machine measured, scale by a benchmark across CPUs when more hardware is available.
pub fn threads() -> i32 {
    static THREADS: OnceLock<i32> = OnceLock::new();
    *THREADS.get_or_init(|| {
        let logical = std::thread::available_parallelism().map_or(1, |n| n.get());
        count(logical, crate::platform::performance_cores())
    })
}

/// The thread count for the given processor counts. Inputs: logical processors and performance cores. Returns the inference thread count.
fn count(logical: usize, performance: usize) -> i32 {
    if logical < 4 {
        return logical.min(2) as i32;
    }
    (performance / 2).clamp(2, 4) as i32
}

/// Why a worker did not start. Its `Display` is the one sentence shown to the user (the pump reports it).
#[derive(Debug)]
pub enum SpawnError {
    /// The executable could not be found.
    Exe(std::io::Error),
    /// The process did not start.
    Start(std::io::Error),
    /// The process started without its pipes.
    Pipes,
    /// A pipe thread did not start.
    Thread(std::io::Error),
}

impl std::fmt::Display for SpawnError {
    /// Writes the sentence to tell the user.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SpawnError::Exe(e) | SpawnError::Thread(e) => write!(f, "{e}"),
            SpawnError::Start(e) => write!(f, "Could not start the speech engine: {e}"),
            SpawnError::Pipes => write!(f, "Could not talk to the speech engine."),
        }
    }
}

/// Starts a worker process and its two pipe threads. Inputs: its serial and the callback for its replies (`None`: the pipe closed). Returns the worker or why it could not start.
pub fn spawn(serial: u64, on_reply: impl Fn(Option<Reply>) + Send + Sync + 'static) -> Result<Worker, SpawnError> {
    let exe = std::env::current_exe().map_err(SpawnError::Exe)?;
    let mut command = Command::new(exe);
    command.arg("--speech-worker");
    crate::platform::background_engine(&mut command);
    spawn_command(command, serial, on_reply)
}

/// Starts `command` as a worker with piped stdin and stdout and its two pipe threads (the seam that lets a test run a real child that breaks its pipe). Inputs: the command, the worker's serial and the callback for its replies. Returns the worker or why it could not start.
fn spawn_command(
    mut command: Command,
    serial: u64,
    on_reply: impl Fn(Option<Reply>) + Send + Sync + 'static,
) -> Result<Worker, SpawnError> {
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut process = Process::start(&mut command).map_err(SpawnError::Start)?; // tied: a worker stuck in a model load must not outlive Cue holding hundreds of MB
    let Some((mut stdin, stdout)) = process.pipes() else {
        process.kill(); // never leave a started worker behind
        return Err(SpawnError::Pipes);
    };
    let (out, queued) = outbox(MAX_QUEUED, samples);
    let on_reply = Arc::new(on_reply);
    let gone = on_reply.clone();
    let write = move || queued.write_all(|(request, audio)| write_frame(&mut stdin, request, audio), |_| gone(None));
    let started = pipe_thread("speech-tx", write).and_then(|_| {
        pipe_thread("speech-rx", move || {
            let mut out = BufReader::new(stdout);
            while let Ok(Some((reply, _))) = read_frame::<Reply>(&mut out) {
                on_reply(Some(reply));
            }
            on_reply(None);
        })
    });
    if let Err(e) = started {
        process.kill();
        return Err(SpawnError::Thread(e));
    }
    Ok(Worker { process, out, serial })
}

impl Worker {
    /// Queues a request for the worker without blocking. Inputs: the request and its audio. Returns Full, sending nothing, when the audio
    /// already waiting is over the limit, and Gone when the writer has ended (it reported that itself; the audio is not left counted).
    pub fn send(&self, request: Request, samples: Vec<f32>) -> Result<(), Refused> {
        self.out.send((request, samples))
    }

    /// Ends the process and waits for it, so its memory and file handles are released when this returns.
    pub fn kill(self) {
        self.process.kill();
    }
}

/// A real child that only sleeps, as a worker for tests of the shell. Input: its serial. Returns the worker; its replies are ignored.
#[cfg(test)]
pub(super) fn idle_worker(serial: u64) -> Worker {
    #[cfg(unix)]
    let mut command = Command::new("sleep");
    #[cfg(unix)]
    command.arg("30");
    #[cfg(windows)]
    let mut command = Command::new("powershell");
    #[cfg(windows)]
    command.args(["-NoProfile", "-Command", "Start-Sleep 30"]);
    spawn_command(command, serial, |_| {}).expect("start the idle child")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::speech::protocol::{Adapter, EngineSpec, Segmented, VERSION};
    use std::sync::mpsc;

    /// PowerShell that closes its own stdin handle (the .NET console cannot) and then waits with stdout still open.
    #[cfg(windows)]
    const CLOSE_STDIN_AND_WAIT: &str = "Add-Type -Name K -Namespace W -MemberDefinition '[DllImport(\"kernel32\")] public static extern bool CloseHandle(System.IntPtr h); [DllImport(\"kernel32\")] public static extern System.IntPtr GetStdHandle(int n);'; [W.K]::CloseHandle([W.K]::GetStdHandle(-10)) | Out-Null; Start-Sleep 30";

    /// A command for a child that closes its stdin at once and keeps its stdout open for a while: the writer's pipe breaks while the reader sees nothing.
    fn child_that_closes_stdin() -> Command {
        #[cfg(unix)]
        let command = {
            let mut c = Command::new("sh");
            c.args(["-c", "exec 0<&-; sleep 30"]);
            c
        };
        #[cfg(windows)]
        let command = {
            let mut c = Command::new("powershell");
            c.args(["-NoProfile", "-Command", CLOSE_STDIN_AND_WAIT]);
            c
        };
        command
    }

    /// A real child whose stdin closes while its stdout stays open: the writer's failure alone tells the session the worker is gone (once), the first Load is the first request sent, and a send after that is refused as Gone, not Full.
    #[test]
    fn a_real_child_that_closes_stdin_is_reported_gone_and_refuses_as_gone() {
        let (told, heard) = mpsc::channel();
        let worker = spawn_command(child_that_closes_stdin(), 7, move |reply| {
            if reply.is_none() {
                let _ = told.send(());
            }
        })
        .expect("start the child");
        let limit = std::time::Instant::now() + std::time::Duration::from_secs(20);
        let load = Request::Load {
            dir: "m".into(),
            vad: "v".into(),
            spec: EngineSpec::int8(Adapter::Segmented(Segmented::Transducer), true, None, None),
            threads: 1,
            version: VERSION,
        };
        let mut first = Some(load);
        let refused = loop {
            let request = first.take().unwrap_or(Request::End { id: 1 });
            if let Err(refused) = worker.send(request, vec![0.0; 1600]) {
                break refused;
            }
            assert!(std::time::Instant::now() < limit, "the broken pipe was never noticed");
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert_eq!(refused, Refused::Gone);
        assert!(heard.recv_timeout(std::time::Duration::from_secs(5)).is_ok(), "the session is told the worker is gone");
        assert!(heard.try_recv().is_err(), "only once: the reader still sees an open stdout");
        worker.kill();
    }

    /// The bound counts samples and is five minutes of them.
    #[test]
    fn the_queue_counts_samples() {
        assert_eq!(samples(&(Request::Audio, vec![0.0; 1600])), 1600);
        assert_eq!(MAX_QUEUED, RATE as usize * 300);
    }

    /// A program that does not exist is a start error whose message is the one the user sees; a missing-pipes error has its own sentence.
    #[test]
    fn a_worker_that_cannot_start_says_why_in_one_sentence() {
        let error = spawn_command(Command::new("cue-no-such-speech-worker"), 1, |_| {}).err().expect("no such program");
        assert!(matches!(error, SpawnError::Start(_)));
        assert!(error.to_string().starts_with("Could not start the speech engine: "));
        assert_eq!(SpawnError::Pipes.to_string(), "Could not talk to the speech engine.");
    }
}
