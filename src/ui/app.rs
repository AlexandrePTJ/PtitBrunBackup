//! State of the application. Every change ends with [`App::refresh`], which recomputes all that
//! is displayed; this is also what makes a change of language immediate.

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread;
use std::time::Duration;

use chrono::Local;
use slint::{
    CloseRequestResponse, ComponentHandle, Model, ModelRc, PlatformError, SharedString, Timer,
    TimerMode, VecModel, Window,
};

use super::worker::{Backup, Message};
use super::{ConfigDisk, ConfigWindow, Dialog, DiskRow, MainWindow, ResultRow, Texts, texts};
use crate::engine::config::{Config, Disk, FolderRejection, LanguageChoice, Unreadable};
use crate::engine::fsutil::is_within;
use crate::engine::report::DiskReport;
use crate::engine::run::{Event, MassiveChange};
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
    pub settings: ConfigWindow,
    platform: Arc<dyn Platform>,
    paths: Paths,
    picker: FolderPicker,
    volumes: Receiver<Vec<Volume>>,
    data: RefCell<Data>,
}

struct Data {
    /// As saved on the PC.
    config: Result<Config, Unreadable>,
    language: LanguageChoice,
    state: State,
    volumes: Vec<Volume>,
    draft: Option<Draft>,
    running: Option<Running>,
    results: Vec<DiskReport>,
    crashed: bool,
    /// Index of the result whose details are shown.
    details: Option<usize>,
}

/// Settings being edited.
struct Draft {
    config: Config,
    notice: Option<Notice>,
    picked: Option<Receiver<Option<PathBuf>>>,
}

enum Notice {
    Folder(PathBuf, FolderRejection),
    DiskHasFolder { disk: String, folder: PathBuf },
    SaveFailed,
}

struct Running {
    backup: Backup,
    phase: Phase,
    progress: f32,
    question: Option<(String, Vec<MassiveChange>)>,
    /// The user tried to close the window and must confirm.
    closing: bool,
    /// The user confirmed: the application ends as soon as the backup has stopped.
    quitting: bool,
}

enum Phase {
    Analyzing,
    Copying(String),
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
            results: Vec::new(),
            crashed: false,
            details: None,
        };
        let app = Rc::new(Self {
            main: MainWindow::new()?,
            settings: ConfigWindow::new()?,
            volumes: poll_disks(platform.clone()),
            platform,
            paths,
            picker,
            data: RefCell::new(data),
        });
        app.settings.set_version(env!("CARGO_PKG_VERSION").into());
        app.connect();
        app.apply_language();
        app.refresh();
        Ok(app)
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
        on!(main.on_back_up, |app| app.start_backup());
        on!(main.on_configure, |app| app.open_settings());
        on!(main.on_answer, |app, accepted| app.answer(accepted));
        on!(main.on_show_details, |app, index| {
            app.data.borrow_mut().details = usize::try_from(index).ok()
        });
        on!(settings.on_add_folder, |app| app.pick_folder());
        on!(settings.on_remove_folder, |app, index| app.remove_folder(index as usize));
        on!(settings.on_toggle_disk, |app, index| app.toggle_disk(index as usize));
        on!(settings.on_language_selected, |app, index| app.select_language(index));
        on!(settings.on_save, |app| app.save_settings());
        on!(settings.on_cancel, |app| app.close_settings());

        let weak = Rc::downgrade(self);
        self.main.window().on_close_requested(move || {
            weak.upgrade().map_or(CloseRequestResponse::HideWindow, |app| app.request_close())
        });
        let weak = Rc::downgrade(self);
        self.settings.window().on_close_requested(move || {
            if let Some(app) = weak.upgrade() {
                app.close_settings();
                app.refresh();
            }
            CloseRequestResponse::HideWindow
        });
    }

    /// Takes into account what happened in the other threads.
    pub fn tick(&self) {
        let mut changed = false;
        if let Some(volumes) = self.volumes.try_iter().last() {
            let mut data = self.data.borrow_mut();
            changed |= data.volumes != volumes;
            data.volumes = volumes;
        }
        changed |= self.receive_picked_folder();
        changed |= self.receive_backup_messages();
        if changed {
            self.refresh();
        }
    }

    // --- Backup ---

    fn start_backup(&self) {
        let mut data = self.data.borrow_mut();
        let data = &mut *data;
        let Ok(config) = &data.config else { return };
        let disks = connected_disks(config, &data.volumes);
        if data.running.is_some() || disks.is_empty() {
            return;
        }
        data.results.clear();
        data.crashed = false;
        data.running = Some(Running {
            backup: Backup::start(self.platform.clone(), config, disks),
            phase: Phase::Analyzing,
            progress: 0.0,
            question: None,
            closing: false,
            quitting: false,
        });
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
                    running.question = Some((disk, changes));
                    changed = true;
                    continue;
                }
                Ok(Message::Event(event)) => {
                    match event {
                        Event::Analyzing => running.phase = Phase::Analyzing,
                        Event::DiskStarted { name } => running.phase = Phase::Copying(name),
                        Event::Progress { done, total } => {
                            running.progress =
                                if total == 0 { 1.0 } else { (done as f64 / total as f64) as f32 };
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
            let quitting = running.quitting;
            data.running = None;
            data.crashed = finished.is_none();
            data.results = finished.unwrap_or_default();
            if quitting {
                let _ = self.settings.hide();
                let _ = self.main.hide();
            }
            return true;
        }
    }

    fn request_close(&self) -> CloseRequestResponse {
        let is_running = match &mut self.data.borrow_mut().running {
            Some(running) => {
                running.closing = !running.quitting;
                true
            }
            None => false,
        };
        if is_running {
            self.refresh();
            return CloseRequestResponse::KeepWindowShown;
        }
        let _ = self.settings.hide();
        CloseRequestResponse::HideWindow
    }

    /// Answer to the dialog currently shown, see [`Data::dialog`].
    fn answer(&self, accepted: bool) {
        let mut data = self.data.borrow_mut();
        match data.dialog() {
            Dialog::None => {}
            Dialog::Details => data.details = None,
            Dialog::Closing => {
                if let Some(running) = &mut data.running {
                    running.closing = false;
                    if accepted {
                        running.quitting = true;
                        running.question = None;
                        running.backup.cancel();
                    }
                }
            }
            Dialog::Massive => {
                if let Some(running) = &mut data.running {
                    running.question = None;
                    running.backup.answer(accepted);
                }
            }
        }
    }

    // --- Settings ---

    fn open_settings(&self) {
        let mut data = self.data.borrow_mut();
        if data.running.is_some() || data.draft.is_some() {
            return;
        }
        let config = match &data.config {
            Ok(config) => config.clone(),
            Err(Unreadable) => Config { language: data.language, ..Config::default() },
        };
        data.draft = Some(Draft { config, notice: None, picked: None });
        let language = data.language;
        drop(data);
        self.settings.set_language(match language {
            LanguageChoice::Auto => 0,
            LanguageChoice::En => 1,
            LanguageChoice::Fr => 2,
        });
        let _ = self.settings.show();
    }

    fn close_settings(&self) {
        self.data.borrow_mut().draft = None;
        let _ = self.settings.hide();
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
        data.results.clear();
        drop(data);
        self.close_settings();
    }

    fn pick_folder(&self) {
        if let Some(draft) = &mut self.data.borrow_mut().draft
            && draft.picked.is_none()
        {
            let (sender, receiver) = channel();
            draft.picked = Some(receiver);
            draft.notice = None;
            (self.picker)(self.settings.window(), sender);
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
                let roots: Vec<PathBuf> =
                    volumes.iter().filter(is_authorized).map(|v| v.root.clone()).collect();
                if let Err(rejection) = draft.config.add_folder(&folder, &roots) {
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

    /// The list shows the authorized disks, then the other connected ones.
    fn toggle_disk(&self, index: usize) {
        let mut data = self.data.borrow_mut();
        let data = &mut *data;
        let Some(draft) = &mut data.draft else { return };
        draft.notice = None;
        let disks = &mut draft.config.disks;
        if index < disks.len() {
            disks.remove(index);
            return;
        }
        let others = unauthorized(disks, &data.volumes);
        let Some(volume) = others.get(index - disks.len()) else { return };
        match draft.config.folders.iter().find(|f| is_within(&f.source, &volume.root)) {
            Some(folder) => {
                draft.notice = Some(Notice::DiskHasFolder {
                    disk: volume.letter.clone(),
                    folder: folder.source.clone(),
                });
            }
            None => {
                disks.push(Disk { volume_id: volume.id.clone(), name: volume.name.clone() });
            }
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
        self.refresh_main(&data);
        if data.draft.is_some() {
            self.refresh_settings(&data);
        }
    }

    fn refresh_main(&self, data: &Data) {
        let main = &self.main;
        let texts = main.global::<Texts>();
        let now = Local::now();
        let no_disks = Vec::new();
        let disks = data.config.as_ref().map_or(&no_disks, |c| &c.disks);
        let age = |disk: &Disk| texts::age(&texts, data.state.last_backup(&disk.volume_id), now);

        let rows = disks.iter().map(|disk| {
            let status = disk_status(disk, &data.volumes);
            let (name, detail) = match &status {
                DiskStatus::Connected(volume) => (
                    volume_label(&texts, volume),
                    texts.invoke_free_space(texts::size(&texts, volume.free_bytes)),
                ),
                DiskStatus::NotConnected => {
                    (disk_name(&texts, &disk.name), texts.invoke_not_connected())
                }
                DiskStatus::Duplicate => {
                    (disk_name(&texts, &disk.name), texts.invoke_duplicate_disk())
                }
            };
            DiskRow {
                name,
                detail,
                age: texts.invoke_last_backup(age(disk)),
                connected: matches!(status, DiskStatus::Connected(_)),
            }
        });
        update_model(&main.get_disks(), rows.collect(), |model| main.set_disks(model));

        let connected = match &data.config {
            Ok(config) => connected_disks(config, &data.volumes),
            Err(Unreadable) => Vec::new(),
        };
        let has_folders = data.config.as_ref().is_ok_and(|c| !c.folders.is_empty());
        let is_running = data.running.is_some();
        main.set_running(is_running);
        main.set_can_configure(!is_running && data.draft.is_none());
        main.set_can_back_up(
            !is_running && data.draft.is_none() && has_folders && !connected.is_empty(),
        );
        main.set_message(match &data.running {
            Some(running) if running.quitting => texts.invoke_stopping(),
            Some(Running { phase: Phase::Copying(disk), .. }) => {
                texts.invoke_copying(disk_name(&texts, disk))
            }
            Some(Running { phase: Phase::Analyzing, .. }) => texts.invoke_analyzing(),
            None if data.config.is_err() => texts.invoke_settings_unreadable(),
            None if !has_folders || disks.is_empty() => texts.invoke_not_configured(),
            None if data.crashed => texts.invoke_crashed(),
            None if connected.is_empty() => {
                let names: Vec<SharedString> =
                    disks.iter().map(|d| disk_name(&texts, &d.name)).collect();
                texts.invoke_connect_disk(names.join(", ").into())
            }
            None if !data.results.is_empty() => SharedString::new(),
            None => texts.invoke_ready(),
        });
        if let Some(running) = &data.running {
            main.set_progress(running.progress);
            main.set_progress_known(matches!(running.phase, Phase::Copying(_)));
        }

        let results = data.results.iter().map(|report| {
            let (outcome, text) = texts::summary(&texts, report);
            ResultRow {
                disk: disk_name(&texts, &report.name),
                text,
                outcome,
                has_details: !texts::details(&texts, report).is_empty(),
            }
        });
        update_model(&main.get_results(), results.collect(), |model| main.set_results(model));

        let reminders = disks.iter().filter(|disk| {
            !data.results.is_empty()
                && data.results.iter().all(|r| r.volume_id != disk.volume_id)
                && disk_status(disk, &data.volumes) == DiskStatus::NotConnected
        });
        let reminders =
            reminders.map(|d| texts.invoke_other_disk(disk_name(&texts, &d.name), age(d)));
        update_model(&main.get_reminders(), reminders.collect(), |m| main.set_reminders(m));

        self.refresh_dialog(data, &texts);
    }

    fn refresh_dialog(&self, data: &Data, texts: &Texts) {
        let main = &self.main;
        let dialog = data.dialog();
        let mut lines = Vec::new();
        if dialog == Dialog::Massive
            && let Some((disk, changes)) = data.running.as_ref().and_then(|r| r.question.as_ref())
        {
            main.set_dialog_title(texts.invoke_massive_title(disk_name(texts, disk)));
            main.set_dialog_question(texts.invoke_massive_question());
            lines = changes.iter().map(|change| texts::massive_change(texts, change)).collect();
        }
        if dialog == Dialog::Details
            && let Some(report) = data.details.and_then(|index| data.results.get(index))
        {
            main.set_dialog_title(disk_name(texts, &report.name));
            lines = texts::details(texts, report);
        }
        update_model(&main.get_dialog_lines(), lines, |model| main.set_dialog_lines(model));
        main.set_dialog(dialog);
    }

    fn refresh_settings(&self, data: &Data) {
        let Some(draft) = &data.draft else { return };
        let window = &self.settings;
        let texts = window.global::<Texts>();
        let folders =
            draft.config.folders.iter().map(|f| f.source.to_string_lossy().as_ref().into());
        update_model(&window.get_folders(), folders.collect(), |m| window.set_folders(m));

        let connected = |volume: &Volume, authorized| ConfigDisk {
            name: volume_label(&texts, volume),
            detail: texts.invoke_free_space(texts::size(&texts, volume.free_bytes)),
            authorized,
        };
        let without_volume = |disk: &Disk, detail| ConfigDisk {
            name: disk_name(&texts, &disk.name),
            detail,
            authorized: true,
        };
        let authorized =
            draft.config.disks.iter().map(|disk| match disk_status(disk, &data.volumes) {
                DiskStatus::Connected(volume) => connected(&volume, true),
                DiskStatus::NotConnected => without_volume(disk, texts.invoke_not_connected()),
                DiskStatus::Duplicate => without_volume(disk, texts.invoke_duplicate_disk()),
            });
        let others = unauthorized(&draft.config.disks, &data.volumes);
        let rows = authorized.chain(others.into_iter().map(|volume| connected(volume, false)));
        update_model(&window.get_disks(), rows.collect(), |model| window.set_disks(model));

        window.set_picking(draft.picked.is_some());
        window.set_message(match &draft.notice {
            Some(Notice::Folder(folder, rejection)) => texts::rejection(&texts, folder, rejection),
            Some(Notice::DiskHasFolder { disk, folder }) => {
                texts.invoke_disk_has_folder(disk.into(), folder.to_string_lossy().as_ref().into())
            }
            Some(Notice::SaveFailed) => texts.invoke_save_failed(),
            None if data.config.is_err() => texts.invoke_replacing_damaged(),
            None => SharedString::new(),
        });
    }
}

impl Data {
    /// The dialog to show. Closing comes first, because it makes the others pointless.
    fn dialog(&self) -> Dialog {
        match &self.running {
            Some(running) if running.closing => Dialog::Closing,
            Some(running) if running.question.is_some() => Dialog::Massive,
            None if self.details.is_some_and(|index| index < self.results.len()) => Dialog::Details,
            _ => Dialog::None,
        }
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

fn disk_name(texts: &Texts, name: &str) -> SharedString {
    if name.is_empty() { texts.invoke_unnamed_disk() } else { name.into() }
}

fn volume_label(texts: &Texts, volume: &Volume) -> SharedString {
    slint::format!("{} ({})", disk_name(texts, &volume.name), volume.letter)
}

/// Replaces a list only if it changed, to keep the scroll position and the focus.
fn update_model<T: Clone + PartialEq + 'static>(
    current: &ModelRc<T>,
    rows: Vec<T>,
    set: impl FnOnce(ModelRc<T>),
) {
    if !current.iter().eq(rows.iter().cloned()) {
        set(ModelRc::new(VecModel::from(rows)));
    }
}
