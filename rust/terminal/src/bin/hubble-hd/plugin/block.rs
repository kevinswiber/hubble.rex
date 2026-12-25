//! One Rex block. A thread owns its state and takes everything in order:
//! requests from the server, the keys of the terminal and the end of Hubble.
//! Stopping Hubble can take a moment, and only this block waits for it.
use super::{
    Plugin,
    child::{BRIEF, Launch, PATIENCE, type_into},
    hold::{Hold, Lease, REFRESH},
    protocol::{self, Frames, Method, Size},
};
use rustix::{
    event::{PollFd, PollFlags, poll},
    io::Errno,
};
use serde_json::{Value, json};
use std::{
    io::{self, Read, Write},
    net::Shutdown,
    os::{fd::OwnedFd, unix::net::UnixStream, unix::process::ExitStatusExt},
    path::PathBuf,
    process::{Child, ExitStatus},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{Receiver, RecvTimeoutError, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

/// How long a blocked write goes without checking whether to give up.
const STALL: Duration = Duration::from_millis(100);
/// How long Hubble's last bytes, or a line of ours, may take to get through.
const DRAIN: Duration = BRIEF;
/// Hubble asks the terminal about graphics as it starts. If it stops before
/// the answers come, the next one reads them and fails. It also ignores keys
/// for this long.
const STARTUP: Duration = Duration::from_millis(500);

pub enum Event {
    Open(Open),
    Call {
        id: Value,
        method: Method,
    },
    Close {
        id: Option<Value>,
        limit: Duration,
    },
    Frame {
        terminal: u64,
        kind: u8,
        payload: Vec<u8>,
    },
    /// The server closed the terminal's stream.
    Hangup {
        terminal: u64,
    },
    /// Hubble let go of its terminal.
    Ended {
        run: u64,
    },
}

pub struct Open {
    pub id: Value,
    pub stream: Value,
    pub token: Option<[u8; 16]>,
    pub size: Size,
    pub env: Vec<(String, String)>,
}

/// The terminal's stream to the server. It carries bare terminal output.
struct Output {
    stream: UnixStream,
    /// Bytes after the token. The server waits for this many before it closes.
    sent: AtomicU64,
}

impl Output {
    /// Waits as long as the server is slow, which slows Hubble in turn.
    fn write(&self, mut bytes: &[u8], give_up: impl Fn() -> bool) {
        while !bytes.is_empty() && !give_up() {
            match (&self.stream).write(bytes) {
                Ok(0) => return,
                Ok(n) => {
                    self.sent.fetch_add(n as u64, Ordering::Relaxed);
                    bytes = &bytes[n..];
                }
                Err(e) if is_brief(&e) => {}
                // The reader of this stream hears about it too.
                Err(_) => return,
            }
        }
    }

    fn say(&self, text: &str) {
        let end = Instant::now() + DRAIN;
        self.write(text.as_bytes(), || Instant::now() >= end);
    }
}

fn is_brief(e: &io::Error) -> bool {
    use io::ErrorKind::{Interrupted, TimedOut, WouldBlock};
    matches!(e.kind(), Interrupted | TimedOut | WouldBlock)
}

struct Terminal {
    name: u64,
    stream: Value,
    output: Arc<Output>,
    size: Size,
    env: Vec<(String, String)>,
}

impl Drop for Terminal {
    fn drop(&mut self) {
        // Wakes both the thread that reads this stream and a blocked write.
        let _ = self.output.stream.shutdown(Shutdown::Both);
    }
}

struct Run {
    name: u64,
    started: Instant,
    child: Child,
    terminal: Arc<OwnedFd>,
    relay: JoinHandle<()>,
    /// Stop passing output on, but keep reading it. A program cannot exit
    /// on macOS while its terminal holds output that nobody takes.
    cut: Arc<AtomicBool>,
}

pub struct Block {
    pub plugin: Arc<Plugin>,
    pub id: Value,
    pub args: Vec<String>,
    pub endpoint: PathBuf,
    pub lease: Lease,
    pub events: Sender<Event>,
    pub state: State,
}

#[derive(Default)]
pub struct State {
    hold: Hold,
    terminal: Option<Terminal>,
    run: Option<Run>,
    /// Hubble failed and its message is on screen, waiting for a key.
    failed: bool,
    /// The next input is a key whose action has already run.
    bound: bool,
    names: u64,
}

impl Block {
    pub fn serve(mut self, inbox: &Receiver<Event>) {
        loop {
            let paused = self.state.run.is_some() && self.state.hold.paused();
            self.lease.set(paused);
            let event = if paused {
                match inbox.recv_timeout(REFRESH) {
                    Err(RecvTimeoutError::Timeout) => continue,
                    event => event.ok(),
                }
            } else {
                inbox.recv().ok()
            };
            match event {
                Some(Event::Open(open)) => self.open(open),
                Some(Event::Call { id, method }) => {
                    let result = self.act(method);
                    self.plugin.control.reply(&id, Some(result));
                }
                Some(Event::Frame {
                    terminal,
                    kind,
                    payload,
                }) if self.is_current(terminal) => self.frame(kind, &payload),
                Some(Event::Hangup { terminal }) if self.is_current(terminal) => {
                    self.end_terminal(PATIENCE);
                }
                Some(Event::Ended { run }) => self.ended(run),
                // From a stream that has been replaced.
                Some(Event::Frame { .. } | Event::Hangup { .. }) => {}
                Some(Event::Close { id, limit }) => {
                    self.end_terminal(limit);
                    if let Some(id) = id {
                        self.plugin.control.reply(&id, None);
                    }
                    return;
                }
                None => return,
            }
        }
    }

    fn is_current(&self, terminal: u64) -> bool {
        self.state
            .terminal
            .as_ref()
            .is_some_and(|t| t.name == terminal)
    }

    fn name(&mut self) -> u64 {
        self.state.names += 1;
        self.state.names
    }

    fn open(&mut self, open: Open) {
        // The last stream may have ended without a word. Never run two.
        self.end_terminal(PATIENCE);
        let Some(token) = open.token else {
            let message = "the terminal's token is not 16 bytes of base64url";
            self.plugin
                .control
                .refuse(&open.id, "invalid_argument", message);
            return;
        };
        let stream = match self.connect(token) {
            Ok(stream) => stream,
            Err(e) => {
                let message = format!("could not connect the terminal's stream: {e}");
                self.plugin.control.refuse(&open.id, "internal", &message);
                return;
            }
        };
        self.plugin.control.reply(&open.id, None);
        let output = Arc::new(Output {
            stream,
            sent: AtomicU64::new(0),
        });
        let name = self.name();
        let (reader, events) = (output.clone(), self.events.clone());
        self.state.terminal = Some(Terminal {
            name,
            stream: open.stream,
            output,
            size: open.size,
            env: open.env,
        });
        thread::spawn(move || listen(&reader.stream, name, &events));
        self.start();
    }

    fn connect(&self, token: [u8; 16]) -> io::Result<UnixStream> {
        let mut stream = self.plugin.children.connect(&self.endpoint)?;
        let mut hello = [1; 17];
        hello[1..].copy_from_slice(&token);
        stream.write_all(&hello)?;
        stream.set_write_timeout(Some(STALL))?;
        Ok(stream)
    }

    fn start(&mut self) {
        let name = self.name();
        let Some(terminal) = &self.state.terminal else {
            return;
        };
        self.state.failed = false;
        let launch = Launch {
            program: &self.plugin.program,
            args: &self.args,
            env: &terminal.env,
            pause_file: self.lease.path(),
            size: terminal.size,
        };
        match self.plugin.children.spawn(&launch) {
            Ok((child, ours)) => {
                let ours = Arc::new(ours);
                let cut = Arc::new(AtomicBool::new(false));
                let relay = {
                    let (ours, cut) = (ours.clone(), cut.clone());
                    let (output, events) = (terminal.output.clone(), self.events.clone());
                    thread::spawn(move || {
                        relay(&ours, &output, &cut);
                        let _ = events.send(Event::Ended { run: name });
                    })
                };
                self.state.run = Some(Run {
                    name,
                    started: Instant::now(),
                    child,
                    terminal: ours,
                    relay,
                    cut,
                });
            }
            Err(e) => {
                let program = launch.program.display();
                self.fail(&format!("Could not start {program}: {e}."));
            }
        }
    }

    /// Leave what is on screen to be read.
    fn fail(&mut self, what: &str) {
        self.state.failed = true;
        if let Some(terminal) = &self.state.terminal {
            terminal
                .output
                .say(&format!("\r\n[{what} Press any key to close this.]\r\n"));
        }
    }

    fn frame(&mut self, kind: u8, payload: &[u8]) {
        match kind {
            protocol::INPUT => self.input(payload),
            protocol::RESIZE => {
                if let (Some(size), Some(terminal)) =
                    (Size::from_frame(payload), &mut self.state.terminal)
                {
                    terminal.size = size;
                    if let Some(run) = &self.state.run {
                        let _ = rustix::termios::tcsetwinsize(&run.terminal, size.window());
                    }
                }
            }
            protocol::WATCHED => {
                if let Some(&watched) = payload.first() {
                    self.state.hold.watched = Some(watched != 0);
                }
            }
            // With only a message on screen, any key closes the block.
            protocol::BOUND if !self.state.failed => {
                if let Some(method) = protocol::bound(payload) {
                    self.act(method);
                    self.state.bound = true;
                }
            }
            _ => {}
        }
    }

    fn input(&mut self, keys: &[u8]) {
        // The terminal can report something at any time, even between a bound
        // key and its notice, or with only a message on screen.
        let report = protocol::is_report(keys);
        if !report && std::mem::take(&mut self.state.bound) {
            return;
        }
        if self.state.failed {
            if !report {
                self.finish();
            }
        } else if let Some(run) = &self.state.run {
            type_into(&run.terminal, keys);
        }
    }

    fn act(&mut self, method: Method) -> Value {
        match method {
            Method::Pause => {
                self.state.hold.asked ^= true;
                json!({ "paused": self.state.hold.asked })
            }
            Method::NewCourse => {
                let run = self.state.run.as_ref();
                if run.is_some_and(|run| run.started.elapsed() < STARTUP) {
                    return json!({ "started": true });
                }
                // The last setting wins, and 0 asks for a new seed.
                const FRESH: &str = "seed=0";
                if self.args.last().is_none_or(|a| a != FRESH) {
                    self.args.push(FRESH.to_owned());
                }
                let was_running = self.state.run.is_some();
                let status = self.stop(BRIEF, true);
                if was_running {
                    self.tidy(status);
                }
                self.start();
                json!({ "started": self.state.run.is_some() })
            }
        }
    }

    /// End Hubble for a reason of ours, so the block stays.
    fn stop(&mut self, limit: Duration, relay_the_rest: bool) -> Option<ExitStatus> {
        let mut run = self.state.run.take()?;
        if !relay_the_rest {
            run.cut.store(true, Ordering::Relaxed);
        }
        let children = &self.plugin.children;
        let status = children.ask(&mut run.child, limit).or_else(|| {
            // What it still has to say no longer matters, and may be what
            // keeps it from exiting.
            run.cut.store(true, Ordering::Relaxed);
            children.insist(&mut run.child)
        });
        // What restores the terminal comes before anything that follows.
        let end = Instant::now() + DRAIN;
        while !run.relay.is_finished() && Instant::now() < end {
            thread::sleep(Duration::from_millis(1));
        }
        run.cut.store(true, Ordering::Relaxed);
        status
    }

    /// Do what a killed Hubble had no chance to: end a graphics command and a
    /// synchronized update, leave its screen, release the mouse and show the
    /// cursor. A mouse left on would type as it moves and close the block.
    fn tidy(&self, status: Option<ExitStatus>) {
        if status.is_none_or(|s| s.signal().is_some())
            && let Some(terminal) = &self.state.terminal
        {
            terminal.output.say(concat!(
                "\x1b\\\x1b[?2026l\x1b[?1049l",
                "\x1b[?1006l\x1b[?1015l\x1b[?1003l\x1b[?1002l\x1b[?1000l",
                "\x1b[?25h"
            ));
        }
    }

    fn end_terminal(&mut self, limit: Duration) {
        // Closing the stream first frees a relay that is stuck on it.
        self.state.terminal = None;
        self.stop(limit, false);
        // Before any answer that says the block is closed.
        self.lease.set(false);
        self.state.failed = false;
        self.state.bound = false;
        self.state.hold.watched = None;
    }

    fn ended(&mut self, name: u64) {
        let Some(mut run) = self.state.run.take_if(|run| run.name == name) else {
            return;
        };
        match self.plugin.children.finish(&mut run.child) {
            Some(status) if status.success() => self.finish(),
            status => {
                self.tidy(status);
                self.fail(&describe(status));
            }
        }
    }

    /// Tell the server that the program is done, so that the block closes.
    fn finish(&mut self) {
        if let Some(terminal) = &self.state.terminal {
            self.plugin.control.send(&json!({
                "type": "data.closed",
                "block_id": self.id,
                "stream_id": terminal.stream,
                "count": terminal.output.sent.load(Ordering::Relaxed),
                "terminal_result": "done",
            }));
        }
        self.end_terminal(PATIENCE);
    }
}

fn describe(status: Option<ExitStatus>) -> String {
    match status.map(|s| (s.code(), s.signal())) {
        Some((Some(code), _)) => format!("Hubble ended with status {code}."),
        Some((_, Some(signal))) => format!("Hubble was stopped by signal {signal}."),
        _ => "Hubble stopped responding.".to_owned(),
    }
}

fn listen(mut stream: &UnixStream, terminal: u64, events: &Sender<Event>) {
    let mut frames = Frames::default();
    let mut buffer = [0; 4096];
    'stream: loop {
        match stream.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => frames.push(&buffer[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
        loop {
            match frames.next() {
                Ok(Some((kind, payload))) => {
                    let frame = Event::Frame {
                        terminal,
                        kind,
                        payload,
                    };
                    if events.send(frame).is_err() {
                        return;
                    }
                }
                Ok(None) => break,
                Err(()) => {
                    super::log("the terminal's stream makes no sense, so it is closed");
                    break 'stream;
                }
            }
        }
    }
    let _ = events.send(Event::Hangup { terminal });
}

/// Copy what Hubble writes until it lets go of its terminal. That reads as
/// the end of a file on macOS and as an error on Linux.
fn relay(ours: &OwnedFd, output: &Output, cut: &AtomicBool) {
    let mut buffer = vec![0; 64 << 10];
    loop {
        match rustix::io::read(ours, &mut buffer) {
            Ok(0) => return,
            Ok(n) => output.write(&buffer[..n], || cut.load(Ordering::Relaxed)),
            Err(Errno::INTR) => {}
            Err(Errno::AGAIN) => {
                let _ = poll(&mut [PollFd::new(ours, PollFlags::IN)], None);
            }
            Err(_) => return,
        }
    }
}
