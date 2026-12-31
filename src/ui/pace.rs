//! Slows down simulated backups, so that each phase can be seen even with a few small files.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

const TICK: Duration = Duration::from_millis(50);
/// Progress is sent in thousandths: a small file has too few bytes for a smooth bar.
pub const SCALE: u64 = 1000;

pub struct Pace {
    search: Duration,
    /// Duration of the whole copy, all disks included.
    copy: Duration,
    cancel: Arc<AtomicBool>,
    /// When the copy to the current disk started, and the share already done at that time.
    start: Cell<(Instant, f64)>,
    /// Share that is really done, before and after the last block.
    previous: Cell<f64>,
    done: Cell<f64>,
    disk_started: Cell<bool>,
}

impl Pace {
    pub fn new(duration: Duration, cancel: Arc<AtomicBool>) -> Self {
        Self {
            search: duration / 5,
            copy: duration * 4 / 5,
            cancel,
            start: Cell::new((Instant::now(), 0.0)),
            previous: Cell::new(0.0),
            done: Cell::new(0.0),
            disk_started: Cell::new(false),
        }
    }

    pub fn search(&self) {
        let start = Instant::now();
        while start.elapsed() < self.search && !self.cancel.load(Ordering::Relaxed) {
            thread::sleep(TICK);
        }
    }

    pub fn disk_started(&self) {
        self.disk_started.set(true);
    }

    /// Records what is done. Returns whether to show it at once, rather than in [`Self::catch_up`].
    pub fn progress(&self, done: u64, total: u64) -> bool {
        let share = if total == 0 { 1.0 } else { done as f64 / total as f64 };
        self.previous.set(self.done.replace(share));
        let first = self.disk_started.replace(false);
        if first {
            self.previous.set(share);
            self.start.set((Instant::now(), share));
        }
        first
    }

    /// Waits until the time planned for what is done, and shows the progress meanwhile. Stops
    /// early if the backup is cancelled or if the disk is unplugged.
    ///
    /// While the file is `open`, the last block is left for later: Windows does not allow renaming
    /// a folder with an open file, which is how a disk is unplugged.
    pub fn catch_up(&self, open: bool, disk: Option<&PathBuf>, show: impl Fn(u64)) {
        let target = if open { self.previous.get() } else { self.done.get() };
        let (start, base) = self.start.get();
        let is_connected = || disk.is_none_or(|root| Path::is_dir(root));
        loop {
            let elapsed = start.elapsed().as_secs_f64() / self.copy.as_secs_f64();
            let share = (base + elapsed).min(target);
            show((share * SCALE as f64) as u64);
            if share >= target || self.cancel.load(Ordering::Relaxed) || !is_connected() {
                return;
            }
            thread::sleep(TICK);
        }
    }
}
