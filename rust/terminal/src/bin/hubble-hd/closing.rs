//! End the flight on a signal. This standalone program owns its signals for
//! its lifetime, in every format. The first tick that sees one follows the
//! same path as a key, which removes the images and restores the terminal.
use kitty_graphics::shared;
use signal_hook::{
    consts::{SIGHUP, SIGINT, SIGTERM},
    iterator::Signals,
    low_level::emulate_default_handler,
};
use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

/// Longer than a tick at 1 Hz.
const GRACE: Duration = Duration::from_millis(1500);

pub struct Closing(Arc<AtomicBool>);

impl Closing {
    /// A tick may never come. A write blocks while the terminal reads nothing,
    /// and once the terminal is gone Crossterm retries the end of its input
    /// without returning. Main returns first when the usual path works.
    pub fn watch() -> io::Result<Self> {
        let flag = Arc::new(AtomicBool::new(false));
        let mut signals = Signals::new([SIGHUP, SIGINT, SIGTERM])?;
        let requested = flag.clone();
        thread::Builder::new()
            .name("hubble-signals".to_owned())
            .spawn(move || {
                if let Some(signal) = signals.forever().next() {
                    requested.store(true, Ordering::Relaxed);
                    thread::sleep(GRACE);
                    shared::abandon();
                    let _ = emulate_default_handler(signal);
                }
            })?;
        Ok(Self(flag))
    }

    pub fn requested(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}
