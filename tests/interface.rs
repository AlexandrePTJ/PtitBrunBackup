//! Tests of the windows with simulated disks, by clicking on their buttons. Nothing is displayed.

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use i_slint_backend_testing::ElementHandle;
use ptitbrun_backup::engine::config::{Config, Disk, LanguageChoice};
use ptitbrun_backup::engine::state::State;
use ptitbrun_backup::platform::fake::FakePlatform;
use ptitbrun_backup::ui::{App, Dialog, Outcome, Paths};
use slint::platform::WindowEvent;
use slint::{ComponentHandle, Model, ModelRc};
use tempfile::TempDir;

struct Fixture {
    app: Rc<App>,
    dir: TempDir,
    /// What the folder picker will return.
    pick: Rc<Cell<Option<PathBuf>>>,
}

impl Fixture {
    /// `prepare` fills the folder (`pc`, `disks`, `settings`) before the application starts.
    fn new(language: &str, prepare: impl FnOnce(&Path)) -> Self {
        let dir = tempfile::tempdir().unwrap();
        for sub in ["pc/Documents", "pc/Photos", "disks", "settings"] {
            fs::create_dir_all(dir.path().join(sub)).unwrap();
        }
        fs::write(dir.path().join("pc/Documents/a.txt"), "hello").unwrap();
        prepare(dir.path());
        i_slint_backend_testing::init_no_event_loop();
        let (app, pick) = start(dir.path(), language);
        Self { app, dir, pick }
    }

    /// Two authorized disks, `ONE` and `TWO`, and the folder `Documents`.
    fn configured(connected: &[&str]) -> Self {
        Self::new("en-US", |dir| {
            configure(dir);
            for disk in connected {
                fs::create_dir(dir.join("disks").join(disk)).unwrap();
            }
        })
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.dir.path().join(relative)
    }

    fn config(&self) -> Config {
        Config::load(&self.path("settings/config.toml")).ok().unwrap()
    }

    fn wait(&self, what: &str, condition: impl Fn(&App) -> bool) {
        let start = Instant::now();
        while !condition(&self.app) {
            assert!(start.elapsed() < Duration::from_secs(5), "timeout: {what}");
            std::thread::sleep(Duration::from_millis(5));
            self.app.tick();
        }
    }

    fn wait_connected(&self, count: usize) {
        self.wait("disks", |app| {
            app.main.get_disks().iter().filter(|d| d.connected).count() == count
        });
    }

    fn click(&self, label: &str) {
        click(&self.app.main, label);
    }

    fn click_settings(&self, label: &str) {
        click(&self.app.settings, label);
    }

    fn back_up(&self) {
        self.click("Back up");
        self.wait("end of the backup", |app| !app.main.get_running());
    }

    fn pick_folder(&self, relative: &str) {
        self.pick.set(Some(self.path(relative)));
        self.click_settings("Add a folder…");
        self.app.tick();
        assert!(!self.app.settings.get_picking());
    }
}

fn start(dir: &Path, language: &str) -> (Rc<App>, Rc<Cell<Option<PathBuf>>>) {
    let platform =
        FakePlatform { disks_dir: dir.join("disks"), language: Some(language.to_owned()) };
    let paths =
        Paths { config: dir.join("settings/config.toml"), state: dir.join("settings/state.toml") };
    let pick = Rc::new(Cell::new(None));
    let next = pick.clone();
    let picker = Box::new(move |_: &slint::Window, result: std::sync::mpsc::Sender<_>| {
        result.send(next.take()).unwrap();
    });
    (App::new(Arc::new(platform), paths, picker).unwrap(), pick)
}

fn configure(dir: &Path) {
    let disks = ["ONE", "TWO"].map(|name| Disk { volume_id: name.into(), name: name.into() });
    let mut config = Config { disks: disks.into(), ..Config::default() };
    config.add_folder(&dir.join("pc/Documents"), &[]).unwrap();
    config.save(&dir.join("settings/config.toml")).unwrap();
}

fn click(window: &impl ComponentHandle, label: &str) {
    let found: Vec<_> = ElementHandle::find_by_accessible_label(window, label).collect();
    let button = found.first().unwrap_or_else(|| panic!("no button {label}"));
    button.invoke_accessible_default_action();
}

fn shows(window: &impl ComponentHandle, text: &str) -> bool {
    ElementHandle::find_by_accessible_label(window, text).next().is_some()
}

fn list<T: Clone + 'static>(model: ModelRc<T>) -> Vec<T> {
    model.iter().collect()
}

#[test]
fn not_configured() {
    let f = Fixture::new("en-US", |_| {});
    f.app.tick();
    assert!(!f.app.main.get_can_back_up());
    assert!(f.app.main.get_can_configure());
    assert_eq!(f.app.main.get_message(), "Open the settings to choose the folders and the disks.");
}

#[test]
fn no_disk_connected() {
    let f = Fixture::configured(&[]);
    f.app.tick();
    assert!(!f.app.main.get_can_back_up());
    assert_eq!(f.app.main.get_message(), "Connect a backup disk to start: ONE, TWO");
    let disks = list(f.app.main.get_disks());
    assert_eq!(disks.len(), 2);
    assert!(disks.iter().all(|d| !d.connected && d.detail == "not connected"));
    assert_eq!(disks[0].age, "Last backup: never");
}

#[test]
fn connection_and_disconnection_are_detected_in_time() {
    let f = Fixture::configured(&[]);
    f.app.tick();
    // `wait` fails after 5 seconds, the limit of the specification.
    fs::create_dir(f.path("disks/ONE")).unwrap();
    f.wait_connected(1);
    assert!(f.app.main.get_can_back_up());
    let disk = &list(f.app.main.get_disks())[0];
    assert_eq!((disk.name.as_str(), disk.detail.as_str()), ("ONE (E:)", "410 GB free"));
    fs::remove_dir(f.path("disks/ONE")).unwrap();
    f.wait_connected(0);
    assert!(!f.app.main.get_can_back_up());
}

#[test]
fn unauthorized_and_duplicate_disks_are_not_used() {
    let f = Fixture::new("en-US", |dir| {
        configure(dir);
        for disk in ["OTHER", "ONE", "CLONE"] {
            fs::create_dir(dir.join("disks").join(disk)).unwrap();
        }
        fs::write(dir.join("disks/CLONE/.volume-id"), "ONE").unwrap();
    });
    f.wait("the duplicate", |app| {
        list(app.main.get_disks())[0].detail.starts_with("Two connected disks")
    });
    assert!(!f.app.main.get_can_back_up());
}

#[test]
fn backup_of_one_disk_out_of_two() {
    let f = Fixture::configured(&["ONE"]);
    f.wait_connected(1);
    f.back_up();
    let results = list(f.app.main.get_results());
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].outcome, Outcome::Success);
    assert!(!results[0].has_details);
    assert_eq!(
        list(f.app.main.get_reminders()),
        ["Remember TWO too, it was not connected. Last backup: never."]
    );
    assert_eq!(list(f.app.main.get_disks())[0].age, "Last backup: today");
    assert!(f.path("disks/ONE/PtitBrunBackup/Documents/a.txt").exists());
    // Remembered at the next launch.
    let state = State::load(&f.path("settings/state.toml"));
    assert!(state.last_backup("ONE").is_some() && state.last_backup("TWO").is_none());
}

#[test]
fn backup_of_two_disks() {
    let f = Fixture::configured(&["ONE", "TWO"]);
    f.wait_connected(2);
    f.back_up();
    let results = list(f.app.main.get_results());
    assert!(results.iter().all(|r| r.outcome == Outcome::Success));
    assert_eq!(results.len(), 2);
    assert!(list(f.app.main.get_reminders()).is_empty());
    assert!(f.path("disks/TWO/PtitBrunBackup/Documents/a.txt").exists());
}

/// Fifty backed-up files, all modified.
fn with_massive_change() -> Fixture {
    let f = Fixture::configured(&["ONE", "TWO"]);
    f.wait_connected(2);
    let write_all = |text: &str| {
        for n in 0..50 {
            fs::write(f.path(&format!("pc/Documents/{n}.txt")), text).unwrap();
        }
    };
    write_all("1");
    f.back_up();
    write_all("22");
    f.click("Back up");
    f.wait("the question", |app| app.main.get_dialog() == Dialog::Massive);
    f
}

#[test]
fn massive_change_is_asked_for_each_disk() {
    let f = with_massive_change();
    assert_eq!(f.app.main.get_dialog_title(), "Many changes for ONE");
    let line = &list(f.app.main.get_dialog_lines())[0];
    assert!(line.contains("50 of the 51 files"), "{line}");
    f.click("Do not back up");
    f.wait("the second question", |app| app.main.get_dialog_title() == "Many changes for TWO");
    f.wait("the second question", |app| app.main.get_dialog() == Dialog::Massive);
    f.click("Continue anyway");
    f.wait("the end", |app| !app.main.get_running());
    let results = list(f.app.main.get_results());
    assert_eq!(results[0].outcome, Outcome::Failure);
    assert!(results[0].text.contains("as you asked"));
    assert_eq!(results[1].outcome, Outcome::Success);
}

#[test]
fn closing_during_a_backup_needs_confirmation() {
    let f = with_massive_change();
    let request_close = || f.app.main.window().dispatch_event(WindowEvent::CloseRequested);

    // Changing one's mind brings back the question that was displayed.
    request_close();
    assert_eq!(f.app.main.get_dialog(), Dialog::Closing);
    f.click("Keep backing up");
    assert_eq!(f.app.main.get_dialog(), Dialog::Massive);
    assert!(f.app.main.get_running());

    request_close();
    f.click("Stop and close");
    assert_eq!(f.app.main.get_message(), "Stopping…");
    f.wait("the end", |app| !app.main.get_running());
    let results = list(f.app.main.get_results());
    assert!(results.iter().all(|r| r.text == "Backup interrupted."));
    let copy = f.path("disks/ONE/PtitBrunBackup/Documents/0.txt");
    assert_eq!(fs::read_to_string(copy).unwrap(), "1");
}

/// The window must keep answering while a large file is copied.
#[test]
fn window_stays_responsive_during_a_large_copy() {
    let f = Fixture::configured(&["ONE"]);
    fs::write(f.path("pc/Documents/large.bin"), vec![7u8; 300 << 20]).unwrap();
    f.wait_connected(1);
    f.click("Back up");
    let mut slowest = Duration::ZERO;
    let mut values = Vec::new();
    while f.app.main.get_running() {
        let start = Instant::now();
        f.app.tick();
        slowest = slowest.max(start.elapsed());
        values.push(f.app.main.get_progress());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(slowest < Duration::from_millis(100), "blocked for {slowest:?}");
    assert!(values.is_sorted());
    assert!(values.iter().any(|v| *v > 0.1 && *v < 0.9), "no intermediate progress");
    assert_eq!(list(f.app.main.get_results())[0].outcome, Outcome::Success);
}

#[test]
fn problems_are_listed_in_the_details() {
    let f = Fixture::new("en-US", |dir| {
        configure(dir);
        let path = dir.join("settings/config.toml");
        let mut config = Config::load(&path).ok().unwrap();
        config.add_folder(&dir.join("pc/Photos"), &[]).unwrap();
        config.save(&path).unwrap();
        fs::remove_dir(dir.join("pc/Photos")).unwrap();
        fs::create_dir(dir.join("disks/ONE")).unwrap();
    });
    f.wait_connected(1);
    f.back_up();
    let result = &list(f.app.main.get_results())[0];
    assert_eq!(result.outcome, Outcome::Warning);
    assert_eq!(result.text, "Backup finished, but 1 item was not copied.");
    f.click("Details");
    assert_eq!(f.app.main.get_dialog(), Dialog::Details);
    let lines = list(f.app.main.get_dialog_lines());
    assert!(lines[0].ends_with("Photos: folder not found"), "{lines:?}");
    f.click("Close");
    assert_eq!(f.app.main.get_dialog(), Dialog::None);
}

#[test]
fn authorizing_two_disks_connected_in_turn() {
    let f = Fixture::new("en-US", |dir| fs::create_dir(dir.join("disks/ONE")).unwrap());
    f.click("Settings");
    assert!(!f.app.main.get_can_configure());
    f.wait("disk ONE", |app| app.settings.get_disks().row_count() == 1);
    f.click_settings("Use this disk ONE (E:)");
    assert!(list(f.app.settings.get_disks())[0].authorized);

    fs::remove_dir(f.path("disks/ONE")).unwrap();
    fs::create_dir(f.path("disks/TWO")).unwrap();
    f.wait("disk TWO", |app| app.settings.get_disks().row_count() == 2);
    f.click_settings("Use this disk TWO (E:)");
    f.pick_folder("pc/Documents");
    f.click_settings("Save");

    let config = f.config();
    let ids: Vec<_> = config.disks.iter().map(|d| d.volume_id.as_str()).collect();
    assert_eq!(ids, ["ONE", "TWO"]);
    assert_eq!(config.folders[0].destination, "Documents");
    assert!(f.app.main.get_can_back_up() && f.app.main.get_can_configure());
}

#[test]
fn cancelling_settings_changes_nothing() {
    let f = Fixture::configured(&[]);
    let before = f.config();
    f.click("Settings");
    f.pick_folder("pc/Photos");
    f.click_settings("Remove ONE");
    assert_eq!(f.app.settings.get_folders().row_count(), 2);
    assert_eq!(f.app.settings.get_disks().row_count(), 1);
    f.click_settings("Cancel");
    assert_eq!(f.config(), before);
    // The next opening starts again from the saved settings.
    f.click("Settings");
    assert_eq!(f.app.settings.get_folders().row_count(), 1);
    f.app.settings.window().dispatch_event(WindowEvent::CloseRequested);
    assert!(f.app.main.get_can_configure());
    assert_eq!(f.config(), before);
}

#[test]
fn rejections_are_explained() {
    let f = Fixture::configured(&["ONE", "OTHER"]);
    f.wait_connected(1);
    fs::create_dir_all(f.path("pc/Documents/Quotes")).unwrap();
    fs::create_dir_all(f.path("disks/OTHER/Stuff")).unwrap();
    f.click("Settings");
    let expect = |text: &str| {
        let message = f.app.settings.get_message();
        assert!(message.contains(text), "{message:?} does not contain {text:?}");
    };
    f.pick_folder("pc/Documents/Quotes");
    expect("is already backed up with");
    f.pick_folder("pc");
    expect("which is already in the list");
    f.pick_folder("disks/ONE");
    expect("is on a backup disk");
    assert_eq!(f.app.settings.get_folders().row_count(), 1);

    f.pick_folder("disks/OTHER/Stuff");
    assert_eq!(f.app.settings.get_message(), "");
    f.click_settings("Use this disk OTHER (F:)");
    expect("Choose another disk");
    assert_eq!(list(f.app.settings.get_disks()).iter().filter(|d| d.authorized).count(), 2);
}

#[test]
fn language_follows_the_pc_by_default() {
    let f = Fixture::new("fr-CA", |_| {});
    assert!(shows(&f.app.main, "Sauvegarder"));
    assert!(f.app.main.get_message().starts_with("Ouvrez les réglages"));
}

#[test]
fn unsupported_language_falls_back_to_english() {
    let f = Fixture::new("de-DE", |_| {});
    assert!(shows(&f.app.main, "Back up"));
}

#[test]
fn choosing_a_language() {
    let f = Fixture::configured(&[]);
    f.click("Settings");
    f.pick_folder("pc/Photos");
    f.app.settings.set_language(2);
    f.app.settings.invoke_language_selected(2);

    // Both windows change at once, including the texts built from data.
    assert!(shows(&f.app.main, "Sauvegarder"));
    assert!(shows(&f.app.settings, "Enregistrer"));
    assert_eq!(list(f.app.main.get_disks())[0].detail, "non branché");
    assert_eq!(f.app.settings.get_language(), 2);

    // Cancelling keeps the language but not the added folder.
    f.click_settings("Annuler");
    assert_eq!(f.config().language, LanguageChoice::Fr);
    assert_eq!(f.config().folders.len(), 1);

    // Persists at the next launch, although the PC is in English.
    let (next, _) = start(f.dir.path(), "en-US");
    assert!(shows(&next.main, "Sauvegarder"));

    // Back to automatic.
    click(&next.main, "Réglages");
    assert_eq!(next.settings.get_language(), 2);
    next.settings.invoke_language_selected(0);
    assert!(shows(&next.main, "Back up"));
    assert_eq!(f.config().language, LanguageChoice::Auto);
}

#[test]
fn saving_settings_keeps_the_chosen_language() {
    let f = Fixture::configured(&[]);
    f.click("Settings");
    f.app.settings.invoke_language_selected(2);
    f.click_settings("Enregistrer");
    assert_eq!(f.config().language, LanguageChoice::Fr);
}

#[test]
fn unreadable_settings() {
    let f = Fixture::new("en-US", |dir| {
        fs::write(dir.join("settings/config.toml"), "damaged [").unwrap();
        fs::create_dir(dir.join("disks/ONE")).unwrap();
    });
    let file = f.path("settings/config.toml");
    let intact = || fs::read_to_string(&file).unwrap() == "damaged [";
    assert!(f.app.main.get_message().starts_with("The settings cannot be read."));
    assert!(!f.app.main.get_can_back_up());

    // The language only changes for this session.
    f.click("Settings");
    f.app.settings.invoke_language_selected(2);
    assert!(shows(&f.app.main, "Sauvegarder"));
    assert!(intact());
    f.click_settings("Annuler");
    assert!(intact());

    // Saving is the explicit action that replaces the file, which is kept aside.
    f.click("Réglages");
    assert!(f.app.settings.get_message().contains("L’enregistrement les remplacera"));
    f.click_settings("Enregistrer");
    assert_eq!(f.config().language, LanguageChoice::Fr);
    assert_eq!(fs::read_to_string(f.path("settings/config.damaged")).unwrap(), "damaged [");
}
