//! State of the application. Every change ends with [`App::refresh`], which recomputes all that
//! is displayed; this is also what makes a change of language immediate.

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread;
use std::time::{Duration, Instant};

use chrono::Local;
use slint::{
    CloseRequestResponse, ComponentHandle, Model, ModelRc, PlatformError, SharedString, Timer,
    TimerMode, VecModel, Window,
};

use super::estimate::Estimate;
use super::screen::{self, Copying, End, Situation};
use super::updater::{self, Outcome, Update, Updater, Updates};
use super::worker::{Backup, Message};
use super::{Command, MainWindow, Page, SettingsRow, Texts, Theme, texts};
use crate::engine::config::{Config, Disk, FolderRejection, LanguageChoice, Unreadable};
use crate::engine::fsutil::is_within;
use crate::engine::run::{DiskSummary, Event, MassiveChange};
use crate::engine::state::State;
use crate::platform::{DiskStatus, Language, Platform, Volume, disk_status};

const DISK_POLLING: Duration = Duration::from_secs(2);
const REFRESH: Duration = Duration::from_millis(50);

/// Opens a folder picker without blocking, then sends its result.
pub type FolderPicker = Box<dyn Fn(&Window, Sender<Option<PathBuf>>)>;

/// Files of the application on the PC.
pub struct Paths {
    pub config: PathBuf,
    pub state: PathBuf,
}

pub struct App {
    pub main: MainWindow,
    platform: Arc<dyn Platform>,
    paths: Paths,
    picker: FolderPicker,
    volumes: Receiver<Vec<Volume>>,
    data: RefCell<Data>,
    /// Called once the window is shown.
    on_shown: RefCell<Option<Box<dyn FnOnce()>>>,
}

struct Data {
    /// As saved on the PC.
    config: Result<Config, Unreadable>,
    language: LanguageChoice,
    state: State,
    volumes: Vec<Volume>,
    draft: Option<Draft>,
    running: Option<Running>,
    /// How the last backup ended, until the user acts or a disk is connected.
    end: Option<End>,
    list_shown: bool,
    /// Whether the connected disks are known. They are not at the very beginning.
    volumes_known: bool,
    updater: Option<Updater>,
    updating: Option<Updating>,
    /// How the last update ended, until the user acts or a disk is connected.
    updated: Option<screen::Updated>,
}

struct Updating {
    update: Update,
    progress: f32,
    installing: bool,
}

/// Settings being edited.
struct Draft {
    config: Config,
    notice: Option<Notice>,
    picked: Option<Receiver<Option<PathBuf>>>,
}

enum Notice {
    Folder(PathBuf, FolderRejection),
    DiskHasFolder {
        disk: Volume,
        folder: PathBuf,
    },
    /// Simulated disk inside a folder to back up: the backup would copy itself.
    DiskInFolder {
        disk: Volume,
        folder: PathBuf,
        adding_disk: bool,
    },
    SaveFailed,
}

struct Running {
    backup: Backup,
    /// Names of the disks of this backup.
    disks: Vec<String>,
    /// Names of those on which writing has started. The last one is being written.
    started: Vec<String>,
    copying: Copying,
    estimate: Estimate,
    question: Option<Question>,
    /// What will be copied, until the user starts the copy.
    review: Option<Review>,
    /// Whether there was something to review.
    had_changes: bool,
    /// The user asked to stop, and must confirm.
    stop_asked: Option<Stop>,
    /// The user confirmed. The backup ends as soon as it can.
    stopping: Option<Stop>,
}

struct Review {
    disks: Vec<DiskSummary>,
    /// Identifiers of the disks unplugged since the search.
    lost: Vec<String>,
    /// No disk is left: the backup is about to end.
    is_over: bool,
}

/// Unusual changes on a disk, asked one folder after the other.
struct Question {
    disk: String,
    changes: Vec<MassiveChange>,
    current: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Stop {
    /// The window stays open.
    Backup,
    Application,
}

impl App {
    pub fn new(
        platform: Arc<dyn Platform>,
        paths: Paths,
        picker: FolderPicker,
    ) -> Result<Rc<Self>, PlatformError> {
        let config = Config::load(&paths.config);
        let data = Data {
            language: config.as_ref().map(|c| c.language).unwrap_or_default(),
            config,
            state: State::load(&paths.state),
            volumes: Vec::new(),
            draft: None,
            running: None,
            end: None,
            list_shown: false,
            volumes_known: false,
            updater: None,
            updating: None,
            updated: None,
        };
        let app = Rc::new(Self {
            main: MainWindow::new()?,
            volumes: poll_disks(platform.clone()),
            platform,
            paths,
            picker,
            data: RefCell::new(data),
            on_shown: RefCell::new(None),
        });
        app.connect();
        app.main.set_version(env!("CARGO_PKG_VERSION").into());
        app.follow_motion_setting();
        app.apply_language();
        app.refresh();
        Ok(app)
    }

    /// Looks for a newer version, and offers it if there is one.
    pub fn enable_updates(&self, updates: Updates) {
        self.data.borrow_mut().updater = Some(Updater::new(updates));
    }

    /// Tells that this version has just been installed. `on_shown` is called once the window is
    /// shown.
    pub fn show_updated(&self, on_shown: impl FnOnce() + 'static) {
        self.data.borrow_mut().updated = Some(screen::Updated::Done);
        *self.on_shown.borrow_mut() = Some(Box::new(on_shown));
        self.refresh();
    }

    /// Shows the main window until it is closed.
    pub fn run(self: &Rc<Self>) -> Result<(), PlatformError> {
        let timer = Timer::default();
        let app = Rc::downgrade(self);
        timer.start(TimerMode::Repeated, REFRESH, move || {
            if let Some(app) = app.upgrade() {
                app.tick();
            }
        });
        self.main.run()
    }

    fn connect(self: &Rc<Self>) {
        // Weak references, because the windows belong to the application.
        macro_rules! on {
            ($window:ident.$setter:ident, |$app:ident $(, $arg:ident)*| $body:expr) => {
                let weak = Rc::downgrade(self);
                self.$window.$setter(move |$($arg),*| {
                    if let Some($app) = weak.upgrade() {
                        $body;
                        $app.refresh();
                    }
                });
            };
        }
        on!(main.on_run, |app, command| app.run_command(command));
        on!(main.on_stop, |app| {
            if !app.cancel_update() {
                app.ask_to_stop(Stop::Backup);
            }
        });
        on!(main.on_answer, |app, accepted| app.answer(accepted));
        on!(main.on_start_copy, |app| app.start_copy());
        on!(main.on_cancel_review, |app| app.abandon_review());
        on!(main.on_answer_stop, |app, accepted| app.answer_stop(accepted));
        on!(main.on_leave_list, |app| app.data.borrow_mut().list_shown = false);
        on!(main.on_add_folder, |app| app.pick_folder());
        on!(main.on_remove_folder, |app, index| app.remove_folder(index as usize));
        on!(main.on_add_disk, |app, index| app.add_disk(index as usize));
        on!(main.on_remove_disk, |app, index| app.remove_disk(index as usize));
        on!(main.on_select_language, |app, index| app.select_language(index));
        on!(main.on_save, |app| app.save_settings());
        on!(main.on_cancel, |app| app.data.borrow_mut().draft = None);
        on!(main.on_request_close, |app| app.close());

        let weak = Rc::downgrade(self);
        self.main.window().on_close_requested(move || {
            let Some(app) = weak.upgrade() else { return CloseRequestResponse::HideWindow };
            if app.is_replacing_program() {
                return CloseRequestResponse::KeepWindowShown;
            }
            // Nothing has been copied yet: there is nothing to ask.
            if app.cancel_update() || app.abandon_review() || app.data.borrow().running.is_none() {
                return CloseRequestResponse::HideWindow;
            }
            app.close();
            app.refresh();
            CloseRequestResponse::KeepWindowShown
        });
    }

    /// Takes into account what happened in the other threads.
    pub fn tick(&self) {
        // The timer only runs once the window is shown.
        if let Some(on_shown) = self.on_shown.take() {
            on_shown();
        }
        let mut changed = false;
        if let Some(volumes) = self.volumes.try_iter().last() {
            // It may be changed while the application runs, and there is no notification.
            self.follow_motion_setting();
            let mut data = self.data.borrow_mut();
            if data.volumes != volumes {
                changed = true;
                data.update_volumes(volumes);
            }
            data.volumes_known = true;
        }
        changed |= self.receive_picked_folder();
        changed |= self.receive_backup_messages();
        changed |= self.receive_update_messages();
        if changed {
            self.refresh();
        }
    }

    fn follow_motion_setting(&self) {
        self.main.global::<Theme>().set_reduced_motion(self.platform.reduced_motion());
    }

    fn run_command(&self, command: Command) {
        match command {
            Command::BackUp => self.start_backup(),
            Command::SeeList => self.data.borrow_mut().list_shown = true,
            Command::OpenSettings => self.open_settings(),
            Command::Update => self.start_update(),
            Command::Close => self.close(),
        }
    }

    // --- Backup ---

    fn start_backup(&self) {
        let mut data = self.data.borrow_mut();
        let data = &mut *data;
        let Ok(config) = &data.config else { return };
        let disks = connected_disks(config, &data.volumes);
        if data.running.is_some() || data.updating.is_some() || disks.is_empty() {
            return;
        }
        data.running = Some(Running {
            disks: disks.iter().map(|d| d.name.clone()).collect(),
            backup: Backup::start(self.platform.clone(), config, disks),
            started: Vec::new(),
            copying: Copying::default(),
            estimate: Estimate::default(),
            question: None,
            review: None,
            had_changes: false,
            stop_asked: None,
            stopping: None,
        });
        data.forget_end();
    }

    fn receive_backup_messages(&self) -> bool {
        let mut changed = false;
        loop {
            let mut data = self.data.borrow_mut();
            let data = &mut *data;
            let Some(running) = &mut data.running else { return changed };
            let finished = match running.backup.messages.try_recv() {
                Err(TryRecvError::Empty) => return changed,
                Err(TryRecvError::Disconnected) => None,
                Ok(Message::Finished(reports)) => Some(reports),
                Ok(Message::Confirm { disk, changes }) => {
                    running.question = Some(Question { disk, changes, current: 0 });
                    changed = true;
                    continue;
                }
                Ok(Message::Review(disks)) => {
                    running.had_changes = true;
                    let mut review = Review { disks, lost: Vec::new(), is_over: false };
                    review.remove_lost_disks(&data.volumes, &running.backup);
                    running.review = Some(review);
                    changed = true;
                    continue;
                }
                Ok(Message::File(path)) => {
                    running.copying.position += 1;
                    running.copying.file = texts::folder_name(&path).into();
                    changed = true;
                    continue;
                }
                Ok(Message::Event(event)) => {
                    match event {
                        Event::Analyzing => {}
                        Event::DiskStarted { name, files } => {
                            running.started.push(name.clone());
                            running.copying = Copying {
                                disk: name,
                                files,
                                position: 0,
                                file: String::new(),
                                ..std::mem::take(&mut running.copying)
                            };
                        }
                        Event::Progress { done, total } => {
                            let copying = &mut running.copying;
                            copying.progress =
                                if total == 0 { 1.0 } else { (done as f64 / total as f64) as f32 };
                            running.estimate.update(Instant::now(), copying.progress);
                            copying.left = running.estimate.left();
                        }
                        Event::DiskCompleted { volume_id, at } => {
                            data.state.set_last_backup(&volume_id, at);
                            // The date is only informative: the backup itself is fine.
                            let _ = data.state.save(&self.paths.state);
                        }
                    }
                    changed = true;
                    continue;
                }
            };
            let quitting = running.stopping == Some(Stop::Application);
            let started = std::mem::take(&mut running.started);
            let had_changes = running.had_changes;
            data.running = None;
            data.end = Some(match finished {
                Some(reports) => End::Reports { reports, started, had_changes },
                None => End::Crashed,
            });
            if quitting {
                let _ = self.main.hide();
            }
            return true;
        }
    }

    /// Closes the window, after a question if a backup is running.
    fn close(&self) {
        if self.is_replacing_program() {
            return;
        }
        if !self.cancel_update() && !self.abandon_review() && self.data.borrow().running.is_some() {
            self.ask_to_stop(Stop::Application);
        } else {
            let _ = self.main.hide();
        }
    }

    /// Starts the copy that has just been reviewed.
    fn start_copy(&self) {
        let mut data = self.data.borrow_mut();
        let Some(running) = &mut data.running else { return };
        let Some(review) = running.review.take_if(|r| !r.is_over) else { return };
        // The first disk may take a few seconds to answer.
        if let Some(disk) = review.disks.first() {
            running.copying.disk = disk.name.clone();
            running.copying.files = disk.files_to_copy();
        }
        running.backup.start_copy(review.lost);
    }

    /// Goes back to the start if the user was reviewing what will be copied. Returns whether this
    /// was the case.
    fn abandon_review(&self) -> bool {
        let mut data = self.data.borrow_mut();
        let running = data.running.take_if(|r| r.review.is_some());
        if let Some(running) = &running {
            // It ends by itself, without writing anything.
            running.backup.cancel();
        }
        running.is_some()
    }

    fn ask_to_stop(&self, stop: Stop) {
        if let Some(running) = &mut self.data.borrow_mut().running {
            match &mut running.stopping {
                // Already confirmed: closing now only adds the end of the application.
                Some(stopping) if stop == Stop::Application => *stopping = stop,
                Some(_) => {}
                None => running.stop_asked = Some(stop),
            }
        }
    }

    fn answer_stop(&self, accepted: bool) {
        let stop = self.data.borrow().running.as_ref().and_then(|r| r.stop_asked);
        // The search may have ended while the question was shown.
        if accepted && stop.is_some() && self.abandon_review() {
            if stop == Some(Stop::Application) {
                let _ = self.main.hide();
            }
            return;
        }
        if let Some(running) = &mut self.data.borrow_mut().running
            && let Some(stop) = running.stop_asked.take()
            && accepted
        {
            running.stopping = Some(stop);
            running.question = None;
            running.backup.cancel();
        }
    }

    /// The engine expects one answer per disk: yes only if every folder is accepted.
    fn answer(&self, accepted: bool) {
        if let Some(running) = &mut self.data.borrow_mut().running
            && let Some(question) = &mut running.question
        {
            question.current += 1;
            if !accepted || question.current == question.changes.len() {
                running.question = None;
                running.backup.answer(accepted);
            }
        }
    }

    // --- Update ---

    fn start_update(&self) {
        let mut data = self.data.borrow_mut();
        if data.running.is_some() || data.draft.is_some() || data.updating.is_some() {
            return;
        }
        let update = data.updater.as_ref().and_then(Updater::start);
        data.updating = update.map(|update| Updating { update, progress: 0.0, installing: false });
    }

    /// Goes back to the previous state. Returns whether an update was being downloaded.
    fn cancel_update(&self) -> bool {
        self.data.borrow_mut().updating.take_if(|u| u.update.cancel()).is_some()
    }

    /// The previous version must stay until the new one works. This takes a few seconds, and the
    /// window then closes by itself.
    fn is_replacing_program(&self) -> bool {
        self.data.borrow().updating.as_ref().is_some_and(|u| u.installing)
    }

    fn receive_update_messages(&self) -> bool {
        let mut data = self.data.borrow_mut();
        let data = &mut *data;
        let Some(updater) = &mut data.updater else { return false };
        let mut changed = updater.receive();
        while let Some(updating) = &mut data.updating
            && let Some(message) = updating.update.try_recv()
        {
            changed = true;
            match message {
                updater::Message::Downloaded(progress) => updating.progress = progress,
                updater::Message::Installing => updating.installing = true,
                updater::Message::Finished(outcome) => {
                    data.updating = None;
                    match outcome {
                        Outcome::Updated => {
                            let _ = self.main.hide();
                        }
                        Outcome::FolderNotWritable => updater.open_page(),
                        Outcome::Failed => {
                            data.end = None;
                            data.list_shown = false;
                            data.updated = Some(screen::Updated::Failed);
                        }
                    }
                }
            }
        }
        changed
    }

    // --- Settings ---

    fn open_settings(&self) {
        let mut data = self.data.borrow_mut();
        if data.running.is_some() || data.draft.is_some() || data.updating.is_some() {
            return;
        }
        let config = match &data.config {
            Ok(config) => config.clone(),
            Err(Unreadable) => Config { language: data.language, ..Config::default() },
        };
        data.draft = Some(Draft { config, notice: None, picked: None });
        data.list_shown = false;
    }

    fn save_settings(&self) {
        let mut data = self.data.borrow_mut();
        let Some(draft) = &data.draft else { return };
        let config = draft.config.clone();
        if data.config.is_err() {
            // Kept aside, in case someone can repair it.
            let _ = fs::rename(&self.paths.config, self.paths.config.with_extension("damaged"));
        }
        if config.save(&self.paths.config).is_err() {
            data.set_notice(Notice::SaveFailed);
            return;
        }
        data.config = Ok(config);
        data.draft = None;
        data.forget_end();
    }

    fn pick_folder(&self) {
        if let Some(draft) = &mut self.data.borrow_mut().draft
            && draft.picked.is_none()
        {
            let (sender, receiver) = channel();
            draft.picked = Some(receiver);
            draft.notice = None;
            (self.picker)(self.main.window(), sender);
        }
    }

    fn receive_picked_folder(&self) -> bool {
        let mut data = self.data.borrow_mut();
        let Some(receiver) = data.draft.as_ref().and_then(|d| d.picked.as_ref()) else {
            return false;
        };
        let picked = match receiver.try_recv() {
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => None,
            Ok(picked) => picked,
        };
        let volumes = data.volumes.clone();
        if let Some(draft) = &mut data.draft {
            draft.picked = None;
            if let Some(folder) = picked {
                let is_authorized =
                    |v: &&Volume| draft.config.disks.iter().any(|d| d.volume_id == v.id);
                let authorized: Vec<&Volume> = volumes.iter().filter(is_authorized).collect();
                let roots: Vec<PathBuf> = authorized.iter().map(|v| v.root.clone()).collect();
                let inside = |v: &&&Volume| v.root != folder && is_within(&v.root, &folder);
                if let Some(disk) = authorized.iter().find(inside) {
                    let disk = (*disk).clone();
                    draft.notice = Some(Notice::DiskInFolder { disk, folder, adding_disk: false });
                } else if let Err(rejection) = draft.config.add_folder(&folder, &roots) {
                    draft.notice = Some(Notice::Folder(folder, rejection));
                }
            }
        }
        true
    }

    fn remove_folder(&self, index: usize) {
        if let Some(draft) = &mut self.data.borrow_mut().draft {
            draft.notice = None;
            draft.config.remove_folder(index);
        }
    }

    fn remove_disk(&self, index: usize) {
        if let Some(draft) = &mut self.data.borrow_mut().draft {
            draft.notice = None;
            if index < draft.config.disks.len() {
                draft.config.disks.remove(index);
            }
        }
    }

    /// `index` is the position among the connected disks that are not authorized.
    fn add_disk(&self, index: usize) {
        let mut data = self.data.borrow_mut();
        let data = &mut *data;
        let Some(draft) = &mut data.draft else { return };
        draft.notice = None;
        let others = unauthorized(&draft.config.disks, &data.volumes);
        let Some(volume) = others.get(index) else { return };
        let mut folders = draft.config.folders.iter();
        if let Some(folder) = folders.clone().find(|f| is_within(&volume.root, &f.source)) {
            draft.notice = Some(Notice::DiskInFolder {
                disk: (*volume).clone(),
                folder: folder.source.clone(),
                adding_disk: true,
            });
            return;
        }
        match folders.find(|f| is_within(&f.source, &volume.root)) {
            Some(folder) => {
                draft.notice = Some(Notice::DiskHasFolder {
                    disk: (*volume).clone(),
                    folder: folder.source.clone(),
                });
            }
            None => draft
                .config
                .disks
                .push(Disk { volume_id: volume.id.clone(), name: volume.name.clone() }),
        }
    }

    /// Applied and saved at once, without the other changes in progress.
    fn select_language(&self, index: i32) {
        let mut data = self.data.borrow_mut();
        let data = &mut *data;
        data.language = match index {
            1 => LanguageChoice::En,
            2 => LanguageChoice::Fr,
            _ => LanguageChoice::Auto,
        };
        if let Some(draft) = &mut data.draft {
            draft.config.language = data.language;
        }
        // An unreadable file is left as is: the choice then only lasts for this session.
        if let Ok(config) = &mut data.config {
            config.language = data.language;
            if config.save(&self.paths.config).is_err() {
                data.set_notice(Notice::SaveFailed);
            }
        }
        let choice = data.language;
        self.select_translation(choice);
    }

    fn apply_language(&self) {
        let choice = self.data.borrow().language;
        self.select_translation(choice);
    }

    fn select_translation(&self, choice: LanguageChoice) {
        let language = Language::resolve(choice, self.platform.display_language().as_deref());
        let result = slint::select_bundled_translation(language.code());
        debug_assert!(result.is_ok(), "{result:?}");
    }

    // --- Display ---

    fn refresh(&self) {
        let data = self.data.borrow();
        let main = &self.main;
        let texts = main.global::<Texts>();
        self.refresh_state(&data, &texts);
        self.refresh_question(&data, &texts);
        self.refresh_list(&data, &texts);
        self.refresh_settings(&data, &texts);
        let is_free = data.running.is_none() && data.draft.is_none() && data.updating.is_none();
        main.set_can_open_settings(is_free);
        let is_offered = data.updater.as_ref().is_some_and(|u| u.available.is_some());
        main.set_can_update(is_free && is_offered);
        main.set_page(data.page());
    }

    fn refresh_state(&self, data: &Data, texts: &Texts) {
        let main = &self.main;
        let now = Local::now();
        let shown = screen::screen(&Situation {
            config: data.config.as_ref().ok(),
            volumes: &data.volumes,
            state: &data.state,
            running: data.running.as_ref().map(Running::phase),
            end: data.end.as_ref(),
            updating: data.updating.as_ref().map(|u| (!u.installing).then_some(u.progress)),
            updated: data.updated,
            now,
        });
        let view = texts::state_view(texts, &shown, now);
        main.set_state_title(view.title);
        main.set_state_sentence(view.sentence);
        main.set_files(view.files);
        main.set_current_file(view.current_file);
        main.set_time_left(view.time_left);
        update_model(&main.get_review_rows(), view.rows, |model| main.set_review_rows(model));
        main.set_review_note(view.note);
        main.set_picture(view.picture);
        update_model(&main.get_cards(), view.cards, |model| main.set_cards(model));
        main.set_two_columns(view.two_columns);
        update_model(&main.get_buttons(), view.buttons, |model| main.set_buttons(model));
        main.set_waiting(view.waiting);
        main.set_busy(view.busy);
        main.set_searching(view.searching);
        main.set_can_stop(view.can_stop);
        main.set_progress(view.progress);
        main.set_progress_text(view.progress_text);
    }

    fn refresh_question(&self, data: &Data, texts: &Texts) {
        let main = &self.main;
        let stop = data.running.as_ref().and_then(|r| r.stop_asked.map(|stop| (r, stop)));
        if let Some((running, stop)) = stop {
            let progress = || texts::percentage(texts, running.copying.progress);
            main.set_stop_sentence(match stop {
                _ if running.started.is_empty() => texts.invoke_stop_early(),
                Stop::Backup => texts.invoke_stop_at(progress()),
                Stop::Application => texts.invoke_close_at(progress()),
            });
            main.set_stop_closes(stop == Stop::Application);
        }
        main.set_stop_asked(stop.is_some());

        if let Some(question) = data.running.as_ref().and_then(|r| r.question.as_ref())
            && let Some(change) = question.changes.get(question.current)
        {
            let view = texts::question_view(texts, &question.disk, change);
            main.set_question_title(view.title);
            main.set_question_sentence(view.sentence);
            main.set_question_normal(view.normal);
            main.set_question_share(view.share);
        }
    }

    fn refresh_list(&self, data: &Data, texts: &Texts) {
        let main = &self.main;
        if !data.list_shown {
            return;
        }
        let Some(End::Reports { reports, .. }) = &data.end else { return };
        let view = texts::list_view(texts, reports);
        main.set_list_title(view.title);
        main.set_list_sentence(view.sentence);
        update_model(&main.get_list_rows(), view.rows, |model| main.set_list_rows(model));
        let can_back_up =
            data.config.as_ref().is_ok_and(|c| !connected_disks(c, &data.volumes).is_empty());
        main.set_list_can_back_up(can_back_up);
    }

    fn refresh_settings(&self, data: &Data, texts: &Texts) {
        let Some(draft) = &data.draft else { return };
        let main = &self.main;
        let folders = draft.config.folders.iter().map(|folder| SettingsRow {
            name: texts::folder_name(&folder.source),
            detail: folder.source.to_string_lossy().as_ref().into(),
        });
        update_model(&main.get_folders(), folders.collect(), |m| main.set_folders(m));

        let without_volume =
            |disk: &Disk, detail| SettingsRow { name: texts::disk_name(texts, &disk.name), detail };
        let free = |volume: &Volume| texts::size(texts, volume.free_bytes);
        let disks = draft.config.disks.iter().map(|disk| match disk_status(disk, &data.volumes) {
            DiskStatus::Connected(volume) => SettingsRow {
                name: texts::volume_label(texts, &volume),
                detail: texts.invoke_connected(free(&volume)),
            },
            DiskStatus::NotConnected => without_volume(disk, texts.invoke_not_connected()),
            DiskStatus::Duplicate => without_volume(disk, texts.invoke_duplicate()),
        });
        update_model(&main.get_disks(), disks.collect(), |model| main.set_disks(model));
        let others = unauthorized(&draft.config.disks, &data.volumes);
        let others = others.into_iter().map(|volume| SettingsRow {
            name: texts::volume_label(texts, volume),
            detail: texts.invoke_free_space(free(volume)),
        });
        update_model(&main.get_other_disks(), others.collect(), |m| main.set_other_disks(m));

        main.set_picking(draft.picked.is_some());
        main.set_language(match data.language {
            LanguageChoice::Auto => 0,
            LanguageChoice::En => 1,
            LanguageChoice::Fr => 2,
        });
        let (mut folder_notice, mut disk_notice, mut notice) = Default::default();
        match &draft.notice {
            Some(Notice::Folder(folder, rejection)) => {
                folder_notice = texts::rejection(texts, folder, rejection);
            }
            Some(Notice::DiskHasFolder { disk, folder }) => {
                disk_notice = texts.invoke_disk_has_folder(
                    texts::volume_label(texts, disk),
                    texts::folder_name(folder),
                );
            }
            Some(Notice::DiskInFolder { disk, folder, adding_disk }) => {
                let text = texts
                    .invoke_disk_in_folder(disk.name.as_str().into(), texts::folder_name(folder));
                *(if *adding_disk { &mut disk_notice } else { &mut folder_notice }) = text;
            }
            Some(Notice::SaveFailed) => notice = texts.invoke_save_failed(),
            None if data.config.is_err() => notice = texts.invoke_replacing_damaged(),
            None => notice = SharedString::new(),
        }
        main.set_folder_notice(folder_notice);
        main.set_disk_notice(disk_notice);
        main.set_notice(notice);
    }
}

impl Running {
    fn phase(&self) -> screen::Running<'_> {
        match &self.review {
            _ if self.stopping.is_some() => screen::Running::Stopping,
            Some(review) => screen::Running::Review(&review.disks),
            None if self.had_changes => screen::Running::Copying(&self.copying),
            // Without any change, what remains to be done is too short to be shown.
            None => screen::Running::Searching(&self.disks),
        }
    }
}

impl Review {
    /// A disk unplugged for a moment may have been changed elsewhere: it does not come back.
    fn remove_lost_disks(&mut self, volumes: &[Volume], backup: &Backup) {
        let is_connected = |disk: &DiskSummary| volumes.iter().any(|v| v.id == disk.volume_id);
        let lost = self.disks.iter().filter(|d| !is_connected(d)).map(|d| d.volume_id.clone());
        self.lost.extend(lost);
        if self.disks.iter().any(is_connected) {
            self.disks.retain(is_connected);
        } else if !self.is_over {
            // The result tells it.
            self.is_over = true;
            backup.start_copy(std::mem::take(&mut self.lost));
        }
    }
}

impl Data {
    fn page(&self) -> Page {
        match &self.running {
            Some(running) if running.question.is_some() => Page::Question,
            Some(running) if running.review.is_some() => Page::Review,
            Some(_) => Page::State,
            None if self.updating.is_some() => Page::State,
            None if self.draft.is_some() => Page::Settings,
            None if self.list_shown => Page::List,
            None => Page::State,
        }
    }

    /// A disk that has just been connected matters more than the previous result.
    fn update_volumes(&mut self, volumes: Vec<Volume>) {
        if let Ok(config) = &self.config {
            let is_new = |disk: &Disk| {
                disk_status(disk, &self.volumes) == DiskStatus::NotConnected
                    && disk_status(disk, &volumes) != DiskStatus::NotConnected
            };
            let is_idle = self.running.is_none() && self.updating.is_none();
            if is_idle && self.volumes_known && config.disks.iter().any(is_new) {
                self.forget_end();
            }
        }
        self.volumes = volumes;
        if let Some(running) = &mut self.running
            && let Some(review) = &mut running.review
        {
            review.remove_lost_disks(&self.volumes, &running.backup);
        }
    }

    fn forget_end(&mut self) {
        self.end = None;
        self.updated = None;
        self.list_shown = false;
    }

    fn set_notice(&mut self, notice: Notice) {
        if let Some(draft) = &mut self.draft {
            draft.notice = Some(notice);
        }
    }
}

/// Lists the disks regularly in a thread, since a sleeping disk may take seconds to answer.
fn poll_disks(platform: Arc<dyn Platform>) -> Receiver<Vec<Volume>> {
    let (sender, receiver) = channel();
    thread::spawn(move || {
        while sender.send(platform.external_volumes()).is_ok() {
            thread::sleep(DISK_POLLING);
        }
    });
    receiver
}

fn connected_disks(config: &Config, volumes: &[Volume]) -> Vec<Disk> {
    let is_connected = |d: &&Disk| matches!(disk_status(d, volumes), DiskStatus::Connected(_));
    config.disks.iter().filter(is_connected).cloned().collect()
}

fn unauthorized<'a>(disks: &[Disk], volumes: &'a [Volume]) -> Vec<&'a Volume> {
    volumes.iter().filter(|v| disks.iter().all(|d| d.volume_id != v.id)).collect()
}

/// Changes only the rows that differ, to keep the scroll position and the focus.
fn update_model<T: Clone + PartialEq + 'static>(
    current: &ModelRc<T>,
    rows: Vec<T>,
    set: impl FnOnce(ModelRc<T>),
) {
    let Some(model) = current.as_any().downcast_ref::<VecModel<T>>() else {
        return set(ModelRc::new(VecModel::from(rows)));
    };
    while model.row_count() > rows.len() {
        model.remove(model.row_count() - 1);
    }
    for (index, row) in rows.into_iter().enumerate() {
        match model.row_data(index) {
            None => model.push(row),
            Some(current) if current != row => model.set_row_data(index, row),
            Some(_) => {}
        }
    }
}
