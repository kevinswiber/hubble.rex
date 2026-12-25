//! The other end of the lease in `pause.rs`: when a block's Hubble should
//! hold still, and the empty file that tells it to.
use std::{
    fs, io,
    path::{Path, PathBuf},
    process,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime},
};

/// Hubble goes on by itself once the file is 8 seconds old.
pub const REFRESH: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct Hold {
    /// None until the server says. A viewer who opens the terminal may be
    /// watching without any word from the server.
    pub watched: Option<bool>,
    pub asked: bool,
}

impl Hold {
    pub fn paused(&self) -> bool {
        self.asked || self.watched == Some(false)
    }
}

pub struct Lease {
    path: PathBuf,
    held: bool,
}

impl Lease {
    pub fn new(folder: &Path) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        Self {
            path: folder.join(format!("hubble-{}-{n}.pause", process::id())),
            held: false,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn set(&mut self, paused: bool) {
        if paused {
            self.held = true;
            // Without the file Hubble plays on, which costs power and no more.
            let _ = self.refresh();
        } else if self.held {
            self.held = false;
            let _ = fs::remove_file(&self.path);
        }
    }

    fn refresh(&self) -> io::Result<()> {
        // Opening an empty file for writing need not change its time.
        fs::File::create(&self.path)?.set_modified(SystemTime::now())
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        self.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hold_while_unwatched_or_asked() {
        for (watched, asked, paused) in [
            (None, false, false),
            (Some(true), false, false),
            (Some(false), false, true),
            (None, true, true),
            (Some(true), true, true),
            (Some(false), true, true),
        ] {
            assert_eq!(Hold { watched, asked }.paused(), paused);
        }
    }

    #[test]
    fn the_lease_stays_fresh_and_empty_and_ends_with_the_block() {
        let folder = std::env::temp_dir();
        let mut lease = Lease::new(&folder);
        let other = Lease::new(&folder);
        assert_ne!(lease.path(), other.path());
        let path = lease.path().to_owned();
        assert!(path.is_absolute());
        lease.set(false);
        assert!(!path.exists());
        lease.set(true);
        let old = SystemTime::now() - Duration::from_secs(60);
        let file = fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(old).unwrap();
        lease.set(true);
        let now = fs::metadata(&path).unwrap();
        assert_eq!(now.len(), 0);
        assert!(now.modified().unwrap() > old + Duration::from_secs(50));
        lease.set(false);
        assert!(!path.exists());
        lease.set(true);
        drop(lease);
        assert!(!path.exists());
    }
}
