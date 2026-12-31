//! Follows an update that runs in a thread.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread;

use crate::update::{self, Description, Installer, Key, Source, Version};

/// What the application needs to update itself.
pub struct Updates {
    pub source: Box<dyn Source>,
    pub keys: Vec<Key>,
    pub current: Version,
    pub installer: Installer,
    /// Opens the page where the program can be downloaded by hand.
    pub open_page: fn(),
}

pub enum Message {
    /// From 0 to 1.
    Downloaded(f32),
    /// The program is being replaced: it is too late to stop.
    Installing,
    Finished(Outcome),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Outcome {
    /// The new version is running.
    Updated,
    Failed,
    FolderNotWritable,
}

const DOWNLOADING: u8 = 0;
const INSTALLING: u8 = 1;
const CANCELLED: u8 = 2;

pub struct Updater {
    updates: Arc<Updates>,
    checked: Receiver<Description>,
    pub available: Option<Description>,
}

impl Updater {
    /// Looks for a newer version in a thread.
    pub fn new(updates: Updates) -> Self {
        let updates = Arc::new(updates);
        let (sender, checked) = channel();
        let shared = updates.clone();
        thread::spawn(move || {
            if let Some(found) = update::check(&*shared.source, &shared.keys, shared.current) {
                let _ = sender.send(found);
            }
        });
        Self { updates, checked, available: None }
    }

    /// Returns whether a newer version has just been found.
    pub fn receive(&mut self) -> bool {
        let found = self.checked.try_recv().ok();
        let is_new = found.is_some();
        self.available = found.or(self.available.take());
        is_new
    }

    pub fn start(&self) -> Option<Update> {
        let description = self.available.clone()?;
        let updates = self.updates.clone();
        let phase = Arc::new(AtomicU8::new(DOWNLOADING));
        let (sender, messages) = channel();
        let shared = phase.clone();
        thread::spawn(move || {
            let outcome = run(&updates, &description, &shared, &sender);
            let _ = sender.send(Message::Finished(outcome));
        });
        Some(Update { messages, phase })
    }

    pub fn open_page(&self) {
        (self.updates.open_page)();
    }
}

fn run(
    updates: &Updates,
    description: &Description,
    phase: &AtomicU8,
    messages: &Sender<Message>,
) -> Outcome {
    if !updates.installer.is_folder_writable() {
        return Outcome::FolderNotWritable;
    }
    let program = update::download(&*updates.source, description, |progress| {
        let _ = messages.send(Message::Downloaded(progress));
        phase.load(Ordering::SeqCst) == DOWNLOADING
    });
    let Ok(program) = program else { return Outcome::Failed };
    let begin = phase.compare_exchange(DOWNLOADING, INSTALLING, Ordering::SeqCst, Ordering::SeqCst);
    if begin.is_err() {
        return Outcome::Failed;
    }
    let _ = messages.send(Message::Installing);
    match updates.installer.install(&program, description.version) {
        Ok(()) => Outcome::Updated,
        Err(_) => Outcome::Failed,
    }
}

/// An update in progress.
pub struct Update {
    messages: Receiver<Message>,
    phase: Arc<AtomicU8>,
}

impl Update {
    pub fn try_recv(&self) -> Option<Message> {
        match self.messages.try_recv() {
            Ok(message) => Some(message),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Message::Finished(Outcome::Failed)),
        }
    }

    /// Returns `false` if it is too late. Otherwise, nothing will be changed on the PC.
    pub fn cancel(&self) -> bool {
        let phase = &self.phase;
        phase.compare_exchange(DOWNLOADING, CANCELLED, Ordering::SeqCst, Ordering::SeqCst).is_ok()
    }
}
