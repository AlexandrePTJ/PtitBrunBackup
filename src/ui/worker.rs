//! Runs a backup in its own thread, so that the windows stay responsive.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use chrono::Local;

use crate::engine::config::{Config, Disk};
use crate::engine::report::{DiskReport, Failure};
use crate::engine::run::{Event, Job, MassiveChange, Observer, Target, run};
use crate::platform::{DiskStatus, Platform, disk_status};

pub enum Message {
    Event(Event),
    /// The backup waits for [`Backup::answer`].
    Confirm {
        disk: String,
        changes: Vec<MassiveChange>,
    },
    Finished(Vec<DiskReport>),
}

/// A backup in progress. If `messages` is disconnected before `Finished`, it crashed.
pub struct Backup {
    pub messages: Receiver<Message>,
    answers: Sender<bool>,
    cancel: Arc<AtomicBool>,
}

struct Link {
    messages: Sender<Message>,
    answers: Receiver<bool>,
}

impl Observer for Link {
    fn event(&self, event: Event) {
        let _ = self.messages.send(Message::Event(event));
    }

    fn confirm(&self, disk: &str, changes: &[MassiveChange]) -> bool {
        let message = Message::Confirm { disk: disk.to_owned(), changes: changes.to_vec() };
        self.messages.send(message).is_ok() && self.answers.recv().unwrap_or(false)
    }
}

impl Backup {
    /// Backs up to `disks`, which were connected when the user clicked.
    pub fn start(platform: Arc<dyn Platform>, config: &Config, disks: Vec<Disk>) -> Self {
        let (message_sender, messages) = channel();
        let (answers, answer_receiver) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let config = config.clone();
        let thread_cancel = cancel.clone();
        thread::spawn(move || {
            let link = Link { messages: message_sender, answers: answer_receiver };
            let reports = back_up(&*platform, &config, &disks, &thread_cancel, &link);
            let _ = link.messages.send(Message::Finished(reports));
        });
        Self { messages, answers, cancel }
    }

    pub fn answer(&self, accepted: bool) {
        let _ = self.answers.send(accepted);
    }

    /// Asks the backup to stop. It is over when `Finished` is received.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.answer(false);
    }
}

fn back_up(
    platform: &dyn Platform,
    config: &Config,
    disks: &[Disk],
    cancel: &AtomicBool,
    link: &Link,
) -> Vec<DiskReport> {
    // Drive letters may have changed since the last refresh of the window.
    let volumes = platform.external_volumes();
    let mut targets = Vec::new();
    let mut lost = Vec::new();
    for disk in disks {
        if let DiskStatus::Connected(volume) = disk_status(disk, &volumes) {
            targets.push(Target {
                volume_id: volume.id,
                name: volume.name,
                root: volume.root,
                free_bytes: volume.free_bytes,
            });
        } else {
            lost.push(DiskReport {
                volume_id: disk.volume_id.clone(),
                name: disk.name.clone(),
                failure: Some(Failure::DiskLost),
                issues: Vec::new(),
                missing_folders: Vec::new(),
                links: Vec::new(),
                copied_files: 0,
                archived_files: 0,
            });
        }
    }
    let job = Job {
        folders: config.folders.clone(),
        retention_days: config.retention_days,
        // Cannot fail: this configuration was read from a file or saved to one.
        config_text: config.to_toml().unwrap_or_default(),
        targets,
    };
    let mut reports = run(&job, &Local::now, cancel, link);
    reports.extend(lost);
    reports
}
