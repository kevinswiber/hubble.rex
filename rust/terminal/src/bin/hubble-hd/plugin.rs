//! Hubble as a Rex block. Rex starts `hubble-hd rex-plugin` and speaks JSON
//! lines over two pipes. For each block with an open terminal, the plugin
//! runs this same program on a pseudoterminal and relays it.
mod block;
mod child;
mod hold;
mod protocol;

use block::{Block, Event, Open, State};
use child::{Children, PATIENCE};
use hold::Lease;
use protocol::{Method, Size};
use rustix::io::{FdFlags, fcntl_setfd};
use serde_json::{Value, json};
use signal_hook::{
    consts::{SIGHUP, SIGINT, SIGTERM},
    iterator::Signals,
    low_level::emulate_default_handler,
};
use std::{
    collections::HashMap,
    env,
    fs::{self, File},
    io::{self, BufRead, BufReader, Write},
    ops::ControlFlow,
    os::fd::{BorrowedFd, FromRawFd, RawFd},
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{
        Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError,
        mpsc::{Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

/// The two descriptors that Rex hands over, the one to read first.
const PIPES: &str = "REX_PLUGIN_PIPES";
const USAGE: &str = "usage: hubble-hd rex-plugin [--program PATH]";

/// Rex keeps a plugin's standard error in the server log.
fn log(text: &str) {
    let _ = writeln!(io::stderr(), "hubble-hd: {text}");
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The pipe to the server. Several threads write, one whole line at a time.
struct Control(Mutex<File>);

impl Control {
    /// If this fails, the server has gone and the other pipe ends too.
    fn send(&self, message: &Value) {
        let line = format!("{message}\n");
        let _ = lock(&self.0).write_all(line.as_bytes());
    }

    /// Rex's own plugins leave the result out when there is nothing to say.
    fn reply(&self, id: &Value, result: Option<Value>) {
        let mut reply = json!({ "type": "reply", "id": id });
        if let Some(result) = result {
            reply["result"] = result;
        }
        self.send(&reply);
    }

    fn refuse(&self, id: &Value, code: &str, message: &str) {
        let error = json!({ "code": code, "message": message });
        self.send(&json!({ "type": "reply", "id": id, "error": error }));
    }
}

/// What the server's greeting settles for every block.
struct Host {
    endpoint: PathBuf,
    /// Where pause files go.
    scratch: PathBuf,
}

impl Host {
    fn new(hello: &Value) -> Self {
        let named = ["scratch_dir", "state_dir"]
            .into_iter()
            .filter_map(|name| hello[name].as_str().map(PathBuf::from));
        Self {
            endpoint: hello["data_endpoint"].as_str().unwrap_or_default().into(),
            scratch: named
                .filter(|folder| folder.is_absolute())
                .find(|folder| fs::create_dir_all(folder).is_ok())
                .unwrap_or_else(env::temp_dir),
        }
    }
}

struct Plugin {
    control: Control,
    children: Children,
    program: PathBuf,
    host: OnceLock<Host>,
    blocks: Mutex<HashMap<String, Sender<Event>>>,
    /// Block threads that have not finished, with the ones told to close.
    busy: Mutex<usize>,
    idle: Condvar,
    stopping: Mutex<()>,
}

/// Counts a block's thread out however it ends.
struct Busy(Arc<Plugin>);

impl Busy {
    fn new(plugin: &Arc<Plugin>) -> Self {
        *lock(&plugin.busy) += 1;
        Self(plugin.clone())
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        *lock(&self.0.busy) -= 1;
        self.0.idle.notify_all();
    }
}

impl Plugin {
    /// Answer one message. Nothing here waits for Hubble or for a terminal,
    /// because the server restarts a plugin that is late to answer a ping.
    fn handle(self: &Arc<Self>, message: &Value) -> ControlFlow<()> {
        let id = &message["id"];
        match message["type"].as_str().unwrap_or_default() {
            "hello" => {
                self.host.get_or_init(|| Host::new(message));
                self.control.send(&protocol::welcome(message));
            }
            "ping" | "block.snapshot" => self.control.reply(id, None),
            "block.event" => self.control.send(&json!({
                "type": "ack",
                "block_id": message["block_id"],
                "seq": message["seq"],
            })),
            "block.create" | "block.restore" => match self.create(message) {
                Ok(()) => self.control.reply(id, None),
                Err((code, text)) => self.control.refuse(id, code, &text),
            },
            "terminal.open" => {
                let env = message["env"].as_array().into_iter().flatten();
                let open = Open {
                    id: id.clone(),
                    stream: message["stream_id"].clone(),
                    token: message["token"].as_str().and_then(protocol::token),
                    size: Size::from_json(&message["size"]),
                    env: env
                        .filter_map(|pair| pair.as_str()?.split_once('='))
                        .map(|(name, value)| (name.to_owned(), value.to_owned()))
                        .collect(),
                };
                self.tell(message, Event::Open(open));
            }
            "block.call" => {
                let name = message["method"].as_str().unwrap_or_default();
                match Method::named(name) {
                    Some(method) => {
                        let id = id.clone();
                        self.tell(message, Event::Call { id, method });
                    }
                    None => {
                        let text = format!("this block has no method {name:?}");
                        self.control.refuse(id, "not_found", &text);
                    }
                }
            }
            "block.close" => {
                let block = message["block_id"].as_str().unwrap_or_default();
                let closing = lock(&self.blocks).remove(block);
                let close = Event::Close {
                    id: Some(id.clone()),
                    limit: PATIENCE,
                };
                if closing.is_none_or(|events| events.send(close).is_err()) {
                    self.control.reply(id, None);
                }
            }
            "shutdown" => {
                let grace = message["grace_ms"].as_u64().unwrap_or(5000);
                self.stop(Duration::from_millis(grace / 2).min(PATIENCE));
                self.control
                    .send(&json!({ "type": "bye", "reason": "shutdown" }));
                return ControlFlow::Break(());
            }
            // The plugin asks the server for nothing.
            "reply" => {}
            other if !id.is_null() => {
                let text = format!("this plugin does not answer {other:?}");
                self.control.refuse(id, "unsupported", &text);
            }
            _ => {}
        }
        ControlFlow::Continue(())
    }

    fn create(self: &Arc<Self>, message: &Value) -> Result<(), (&'static str, String)> {
        let host = self
            .host
            .get()
            .ok_or_else(|| ("internal", "there was no hello".to_owned()))?;
        let text = |name: &str| message[name].as_str().unwrap_or_default();
        let kind = (text("creator"), text("flavor"));
        if kind != (protocol::CREATOR, protocol::FLAVOR) {
            let text = format!("this plugin has no block type {}.{}", kind.0, kind.1);
            return Err(("not_found", text));
        }
        let args = protocol::arguments(&message["options"]).map_err(|e| ("invalid_argument", e))?;
        let (events, inbox) = channel();
        let block = Block {
            plugin: self.clone(),
            id: message["block_id"].clone(),
            args,
            endpoint: host.endpoint.clone(),
            lease: Lease::new(&host.scratch),
            events: events.clone(),
            state: State::default(),
        };
        let busy = Busy::new(self);
        thread::Builder::new()
            .name("hubble-block".to_owned())
            .spawn(move || {
                let _busy = busy;
                block.serve(&inbox);
            })
            .map_err(|e| ("internal", e.to_string()))?;
        let old = lock(&self.blocks).insert(text("block_id").to_owned(), events);
        if let Some(old) = old {
            let _ = old.send(Event::Close {
                id: None,
                limit: PATIENCE,
            });
        }
        Ok(())
    }

    /// Hand a request to its block, which answers it.
    fn tell(&self, message: &Value, event: Event) {
        let block = message["block_id"].as_str().unwrap_or_default();
        let sent = lock(&self.blocks)
            .get(block)
            .is_some_and(|events| events.send(event).is_ok());
        if !sent {
            self.control
                .refuse(&message["id"], "not_found", "there is no such block");
        }
    }

    /// End every block at once. Each asks its Hubble to stop and removes its
    /// pause file. Whatever is left after the limit is killed.
    fn stop(&self, limit: Duration) {
        // A signal and the end of the pipe can come together.
        let _one = lock(&self.stopping);
        for (_, events) in lock(&self.blocks).drain() {
            let _ = events.send(Event::Close { id: None, limit });
        }
        self.settle(limit + limit / 4);
        self.children.kill_all();
        // A block that was busy with something else still has to clean up.
        self.settle(Duration::from_millis(200));
    }

    /// Wait for the threads of all blocks to finish.
    fn settle(&self, limit: Duration) {
        let end = Instant::now() + limit;
        let mut busy = lock(&self.busy);
        while *busy > 0 {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            busy = self
                .idle
                .wait_timeout(busy, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

/// Take the pipes named in the environment. Rex leaves them open to child
/// processes, and a Hubble that held one would hide the plugin's end.
fn pipes() -> Option<Result<(File, File), String>> {
    let named = env::var(PIPES).ok()?;
    let numbers = named.split_once(',').and_then(|(read, write)| {
        let (read, write) = (read.trim().parse().ok()?, write.trim().parse().ok()?);
        // Standard streams belong to the Rust library.
        (read > 2 && write > 2 && read != write).then_some((read, write))
    });
    let Some((read, write)) = numbers else {
        return Some(Err(format!("{PIPES}={named} does not name two pipes")));
    };
    let take = |fd: RawFd| {
        // SAFETY: this runs first, before the program opens anything. Nobody
        // else owns the descriptor, and setting its flag fails if it is closed.
        unsafe {
            fcntl_setfd(BorrowedFd::borrow_raw(fd), FdFlags::CLOEXEC)
                .map(|()| File::from_raw_fd(fd))
                .map_err(|e| format!("{PIPES}={named}: {e}"))
        }
    };
    Some(take(read).and_then(|read| Ok((read, take(write)?))))
}

fn program(args: &[String]) -> Result<PathBuf, String> {
    match args {
        [] => env::current_exe().map_err(|e| e.to_string()),
        [flag, path] if flag == "--program" => Ok(Path::new(path).to_owned()),
        _ => Err(USAGE.to_owned()),
    }
}

pub fn run(args: &[String]) -> ExitCode {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}\n\nRex starts this. It runs Hubble in a block and relays its terminal.");
        return ExitCode::SUCCESS;
    }
    let refuse = |why: &str| {
        log(why);
        ExitCode::from(2)
    };
    let program = match program(args) {
        Ok(program) => program,
        Err(why) => return refuse(&why),
    };
    let (input, output) = match pipes() {
        Some(Ok(pipes)) => pipes,
        Some(Err(why)) => return refuse(&why),
        None => return refuse("Rex starts rex-plugin itself, from rex.plugin in its config"),
    };
    let plugin = Arc::new(Plugin {
        control: Control(Mutex::new(output)),
        children: Children::default(),
        program,
        host: OnceLock::new(),
        blocks: Mutex::default(),
        busy: Mutex::default(),
        idle: Condvar::new(),
        stopping: Mutex::default(),
    });
    let mut signals = match Signals::new([SIGHUP, SIGINT, SIGTERM]) {
        Ok(signals) => signals,
        Err(e) => {
            log(&e.to_string());
            return ExitCode::FAILURE;
        }
    };
    let signaled = plugin.clone();
    thread::spawn(move || {
        if let Some(signal) = signals.forever().next() {
            signaled.stop(PATIENCE);
            let _ = emulate_default_handler(signal);
        }
    });
    for line in BufReader::new(input).split(b'\n') {
        let Ok(line) = line else { break };
        match serde_json::from_slice(&line) {
            Ok(message) => {
                if plugin.handle(&message).is_break() {
                    return ExitCode::SUCCESS;
                }
            }
            Err(e) => log(&format!("could not read a message from Rex: {e}")),
        }
    }
    plugin.stop(PATIENCE);
    ExitCode::SUCCESS
}
