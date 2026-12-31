//! Runs a backup in its own thread, so that the windows stay responsive.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use chrono::Local;

use super::pace::{Pace, SCALE};
use crate::engine::config::{Config, Disk};

use crate::engine::report::{DiskReport, Failure};
use crate::engine::run::{
    Decision, DiskSummary, Event, Job, MassiveChange, Observer, Step, Target, run,
};
use crate::platform::{DiskStatus, Platform, disk_status};

pub enum Message {
    Event(Event),
    /// The copy of this file starts.
    File(PathBuf),
    /// The backup waits for [`Backup::answer`].
    Confirm {
        disk: String,
        changes: Vec<MassiveChange>,
    },
    /// The backup waits for [`Backup::start_copy`]. Not sent if there is nothing to do.
    Review(Vec<DiskSummary>),
    Finished(Vec<DiskReport>),
}

enum Answer {
    Confirm(bool),
    /// Copies to all disks except these ones, which were unplugged.
    StartCopy {
        lost: Vec<String>,
    },
}

/// A backup in progress. If `messages` is disconnected before `Finished`, it crashed.
pub struct Backup {
    pub messages: Receiver<Message>,
    answers: Sender<Answer>,
    cancel: Arc<AtomicBool>,
}

struct Link<'a> {
    platform: &'a dyn Platform,
    messages: Sender<Message>,
    answers: Receiver<Answer>,
    /// Only in a simulation.
    pace: Option<Pace>,
    targets: RefCell<Vec<Target>>,
    /// Root of the disk being written, to end the wait of `pace` if it is unplugged.
    current_root: RefCell<Option<PathBuf>>,
    current_file: RefCell<PathBuf>,
}

impl Observer for Link<'_> {
    fn event(&self, event: Event) {
        if let Some(pace) = &self.pace {
            match &event {
                Event::DiskStarted { name, .. } => {
                    // Disks are processed in order, and some may have been set aside.
                    let mut targets = self.targets.borrow_mut();
                    let index = targets.iter().position(|t| t.name == *name);
                    *self.current_root.borrow_mut() = index.map(|i| targets.remove(i).root);
                    pace.disk_started();
                }
                Event::Progress { done, total } if !pace.progress(*done, *total) => return,
                _ => {}
            }
        }
        if matches!(event, Event::DiskStarted { .. }) {
            // The next disk may start with the same file.
            self.current_file.take();
        }
        let is_search = matches!(event, Event::Analyzing);
        let _ = self.messages.send(Message::Event(event));
        if let Some(pace) = self.pace.as_ref().filter(|_| is_search) {
            pace.search();
        }
    }

    fn step(&self, step: Step, source: &Path) {
        if *self.current_file.borrow() != source {
            self.current_file.replace(source.to_owned());
            let _ = self.messages.send(Message::File(source.to_owned()));
        }
        if let Some(pace) = &self.pace {
            pace.catch_up(step == Step::Write, self.current_root.borrow().as_ref(), |done| {
                let progress = Event::Progress { done, total: SCALE };
                let _ = self.messages.send(Message::Event(progress));
            });
        }
    }

    fn confirm(&self, disk: &str, changes: &[MassiveChange]) -> bool {
        let message = Message::Confirm { disk: disk.to_owned(), changes: changes.to_vec() };
        self.messages.send(message).is_ok()
            && matches!(self.answers.recv(), Ok(Answer::Confirm(true)))
    }

    fn review(&self, disks: &[DiskSummary]) -> Vec<Decision> {
        if disks.iter().all(DiskSummary::is_up_to_date) {
            return vec![Decision::Start; disks.len()];
        }
        let _ = self.messages.send(Message::Review(disks.to_vec()));
        // Nobody may be there: the PC can sleep until the copy starts.
        self.platform.keep_awake(false);
        let answer = self.answers.recv();
        let Ok(Answer::StartCopy { lost }) = answer else {
            return vec![Decision::Cancel; disks.len()];
        };
        self.platform.keep_awake(true);
        // Another disk may have taken the same drive letter in the meantime.
        let volumes = self.platform.external_volumes();
        let targets = self.targets.borrow();
        let is_same = |disk: &DiskSummary| {
            let identity = Disk { volume_id: disk.volume_id.clone(), name: disk.name.clone() };
            let target = targets.iter().find(|t| t.volume_id == disk.volume_id);
            match disk_status(&identity, &volumes) {
                DiskStatus::Connected(volume) => target.is_some_and(|t| t.root == volume.root),
                _ => false,
            }
        };
        let decide = |disk: &DiskSummary| {
            let is_lost = lost.contains(&disk.volume_id) || !is_same(disk);
            if is_lost { Decision::DiskLost } else { Decision::Start }
        };
        disks.iter().map(decide).collect()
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
            let _awake = Awake::new(&*platform);
            let link = Link {
                platform: &*platform,
                messages: message_sender,
                answers: answer_receiver,
                pace: platform.simulated_duration().map(|d| Pace::new(d, thread_cancel.clone())),
                targets: RefCell::default(),
                current_root: RefCell::default(),
                current_file: RefCell::default(),
            };
            let reports = back_up(&*platform, &config, &disks, &thread_cancel, &link);
            let _ = link.messages.send(Message::Finished(reports));
        });
        Self { messages, answers, cancel }
    }

    pub fn answer(&self, accepted: bool) {
        let _ = self.answers.send(Answer::Confirm(accepted));
    }

    /// Answers a review. `lost` holds the identifiers of the disks unplugged since.
    pub fn start_copy(&self, lost: Vec<String>) {
        let _ = self.answers.send(Answer::StartCopy { lost });
    }

    /// Asks the backup to stop. It is over when `Finished` is received.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.answer(false);
    }
}

/// Keeps the PC awake until dropped, even if the backup crashes.
struct Awake<'a>(&'a dyn Platform);

impl<'a> Awake<'a> {
    fn new(platform: &'a dyn Platform) -> Self {
        platform.keep_awake(true);
        Self(platform)
    }
}

impl Drop for Awake<'_> {
    fn drop(&mut self) {
        self.0.keep_awake(false);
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
    link.targets.borrow_mut().clone_from(&targets);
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
