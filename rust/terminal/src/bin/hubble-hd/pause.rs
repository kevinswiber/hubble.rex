//! A launcher may refresh an empty file while the pane has no viewers.
//! Never read its contents. Missing, stale or invalid signals mean play.
use std::{
    env, fs,
    path::PathBuf,
    time::{Duration, Instant},
};

pub const CHECK: Duration = Duration::from_millis(200);
const LEASE: Duration = Duration::from_secs(8);

#[derive(Default)]
pub struct Pause {
    path: Option<PathBuf>,
    next: Option<Instant>,
    paused: bool,
}

impl Pause {
    pub fn from_env() -> Self {
        Self {
            path: env::var_os("SCREENSAVER_PAUSE_FILE")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute()),
            ..Self::default()
        }
    }

    pub fn requested(&mut self) -> bool {
        let Some(path) = &self.path else { return false };
        let now = Instant::now();
        if self.next.is_none_or(|check| now >= check) {
            self.next = Some(now + CHECK);
            self.paused = fs::symlink_metadata(path)
                .ok()
                .filter(|m| m.is_file() && m.len() == 0)
                .and_then(|m| m.modified().ok()?.elapsed().ok())
                .is_some_and(|age| age < LEASE);
        }
        self.paused
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_fresh_empty_file_can_hold_the_camera() {
        let path = env::temp_dir().join(format!("hubble-lease-{}", std::process::id()));
        let mut lease = Pause {
            path: Some(path.clone()),
            ..Pause::default()
        };
        let file = fs::File::create_new(&path).unwrap();
        assert!(lease.requested());
        file.set_modified(std::time::SystemTime::now() - LEASE * 2)
            .unwrap();
        lease.next = None;
        assert!(!lease.requested());
        drop(file);
        fs::write(&path, b"invalid").unwrap();
        lease.next = None;
        assert!(!lease.requested());
        fs::remove_file(path).unwrap();
        lease.next = None;
        assert!(!lease.requested());
    }
}
