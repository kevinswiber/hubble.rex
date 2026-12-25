//! Programs on pseudoterminals, and the promise that none outlives the
//! plugin. If the plugin is killed outright, its side of each pseudoterminal
//! closes and the kernel hangs up on the program.
use super::protocol::Size;
use rustix::{
    fs::{Mode, OFlags, fcntl_getfl, fcntl_setfl},
    io::{Errno, FdFlags, fcntl_setfd},
    process::{Pid, Signal, ioctl_tiocsctty, kill_process_group, setsid},
    pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt},
    termios::tcsetwinsize,
};
use std::{
    io,
    os::{
        fd::{AsFd, OwnedFd},
        unix::{net::UnixStream, process::CommandExt},
    },
    path::Path,
    process::{Child, Command, ExitStatus},
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

/// Hubble gives a blocked write 1.5 seconds before it ends without cleanup.
pub const PATIENCE: Duration = Duration::from_secs(2);
/// For a wait that other requests to the same block may be queued behind.
pub const BRIEF: Duration = Duration::from_millis(500);
const POLL: Duration = Duration::from_millis(5);

pub struct Launch<'a> {
    pub program: &'a Path,
    pub args: &'a [String],
    pub env: &'a [(String, String)],
    pub pause_file: &'a Path,
    pub size: Size,
}

/// Every program that has not been reaped. A process ID stays taken until
/// then, so a signal sent under this lock cannot reach a stranger.
#[derive(Default)]
pub struct Children(Mutex<Roster>);

#[derive(Default)]
struct Roster {
    running: Vec<Pid>,
    closed: bool,
}

impl Children {
    fn roster(&self) -> MutexGuard<'_, Roster> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Start a program as the leader of its own session, with the terminal
    /// as its standard streams. Returns our side, which never blocks.
    pub fn spawn(&self, launch: &Launch) -> io::Result<(Child, OwnedFd)> {
        // macOS has no way to open these already closed to children. Holding
        // the lock keeps another block from forking in between.
        let mut roster = self.roster();
        if roster.closed {
            return Err(io::Error::other("the plugin is closing"));
        }
        let ours = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY)?;
        fcntl_setfd(&ours, FdFlags::CLOEXEC)?;
        fcntl_setfl(&ours, fcntl_getfl(&ours)? | OFlags::NONBLOCK)?;
        grantpt(&ours)?;
        unlockpt(&ours)?;
        let theirs = rustix::fs::open(
            ptsname(&ours, Vec::new())?,
            OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        tcsetwinsize(&theirs, launch.size.window())?;
        let mut command = Command::new(launch.program);
        command
            .args(launch.args)
            .env_remove(super::PIPES)
            .envs(launch.env.iter().map(|(name, value)| (name, value)))
            .env("SCREENSAVER_PAUSE_FILE", launch.pause_file)
            .stdin(theirs.try_clone()?)
            .stdout(theirs.try_clone()?)
            .stderr(theirs);
        // SAFETY: this runs in the forked child, where only async-signal-safe
        // calls are allowed. It makes two system calls and allocates nothing.
        // The standard streams are already in place by then.
        unsafe {
            command.pre_exec(|| {
                setsid()?;
                Ok(ioctl_tiocsctty(rustix::stdio::stdin())?)
            });
        }
        let child = command.spawn()?;
        roster.running.push(Pid::from_child(&child));
        Ok((child, ours))
    }

    /// See `spawn` for why this shares its lock.
    pub fn connect(&self, path: &Path) -> io::Result<UnixStream> {
        let _roster = self.roster();
        UnixStream::connect(path)
    }

    fn reap(&self, child: &mut Child) -> Option<ExitStatus> {
        let mut roster = self.roster();
        let status = match child.try_wait() {
            Ok(None) => return None,
            Ok(Some(status)) => status,
            // Nothing is left to wait for.
            Err(_) => ExitStatus::default(),
        };
        let pid = Pid::from_child(child);
        roster.running.retain(|p| *p != pid);
        Some(status)
    }

    fn wait(&self, child: &mut Child, limit: Duration) -> Option<ExitStatus> {
        let end = Instant::now() + limit;
        loop {
            let status = self.reap(child);
            if status.is_some() || Instant::now() >= end {
                return status;
            }
            thread::sleep(POLL);
        }
    }

    /// Hubble restores the terminal and exits when asked. None if it has not
    /// by the end of the limit.
    pub fn ask(&self, child: &mut Child, limit: Duration) -> Option<ExitStatus> {
        self.signal(child, Signal::TERM, limit)
    }

    pub fn insist(&self, child: &mut Child) -> Option<ExitStatus> {
        self.signal(child, Signal::KILL, PATIENCE)
    }

    fn signal(&self, child: &mut Child, signal: Signal, limit: Duration) -> Option<ExitStatus> {
        // Only this thread reaps this child, so the ID is still its own.
        let _ = kill_process_group(Pid::from_child(child), signal);
        self.wait(child, limit)
    }

    /// The status of a program that has let go of its terminal.
    pub fn finish(&self, child: &mut Child) -> Option<ExitStatus> {
        self.wait(child, BRIEF)
            .or_else(|| self.ask(child, BRIEF))
            .or_else(|| self.insist(child))
    }

    /// The last resort before the plugin exits. Nothing starts after this.
    pub fn kill_all(&self) {
        let mut roster = self.roster();
        roster.closed = true;
        for pid in &roster.running {
            let _ = kill_process_group(*pid, Signal::KILL);
        }
    }
}

/// Pass keys on. A program that has stopped reading already has a full queue
/// of them, and waiting for it would hold up everything else in the block.
pub fn type_into(terminal: impl AsFd, mut keys: &[u8]) {
    while !keys.is_empty() {
        match rustix::io::write(&terminal, keys) {
            Ok(n) => keys = &keys[n..],
            Err(Errno::INTR) => {}
            Err(_) => return,
        }
    }
}
