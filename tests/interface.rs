//! Tests of the window with simulated disks, by clicking on their buttons. Nothing is displayed.

use std::cell::Cell;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ed25519_dalek::{Signer, SigningKey};
use i_slint_backend_testing::{AccessibleLiveness, AccessibleRole, ElementHandle, ElementRoot};
use ptitbrun_backup::engine::config::{Config, Disk, LanguageChoice};
use ptitbrun_backup::engine::state::State;
use ptitbrun_backup::platform::fake::FakePlatform;
use ptitbrun_backup::platform::{InstanceLock, Platform, Volume};
use ptitbrun_backup::ui::{App, CardIcon, Command, Page, Paths, SettingsRow, Theme, Updates};
use ptitbrun_backup::update::{Asset, Description, Installer, Source, Version};
use slint::platform::{Key, WindowEvent};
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
        // Tall enough to show all the settings: hidden elements cannot be clicked.
        app.main.window().set_size(slint::PhysicalSize::new(560, 1400));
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

    /// Patient: several tests write large files at once, and some test machines have slow disks.
    fn wait(&self, what: &str, condition: impl Fn(&App) -> bool) {
        self.wait_within(Duration::from_secs(30), what, condition);
    }

    fn wait_within(&self, limit: Duration, what: &str, condition: impl Fn(&App) -> bool) {
        let start = Instant::now();
        while !condition(&self.app) {
            let title = self.app.main.get_state_title();
            assert!(start.elapsed() < limit, "timeout: {what}, still showing: {title}");
            std::thread::sleep(Duration::from_millis(5));
            self.app.tick();
        }
    }

    fn wait_title(&self, title: &str) {
        self.wait(title, |app| app.main.get_state_title() == title);
    }

    fn click(&self, label: &str) {
        click(&self.app.main, label);
    }

    fn back_up(&self) {
        self.click("Back up");
        self.wait("the search", |app| app.main.get_page() == Page::Review || !app.main.get_busy());
        if self.app.main.get_page() == Page::Review {
            self.click(START);
        }
        self.wait_end();
    }

    /// Starts the copy once the review is shown.
    fn start_copy(&self) {
        self.wait_review();
        self.click(START);
    }

    fn wait_review(&self) {
        self.wait("the review", |app| app.main.get_page() == Page::Review);
    }

    fn review_rows(&self) -> Vec<[String; 3]> {
        let row = |r: ptitbrun_backup::ui::ReviewRow| [r.name, r.detail, r.size].map(Into::into);
        self.app.main.get_review_rows().iter().map(row).collect()
    }

    fn wait_end(&self) {
        self.wait("end of the backup", |app| {
            app.main.get_page() == Page::State && !app.main.get_busy()
        });
    }

    fn wait_question(&self, title: &str) {
        self.wait(title, |app| {
            app.main.get_page() == Page::Question && app.main.get_question_title() == title
        });
    }

    fn pick_folder(&self, relative: &str) {
        self.pick.set(Some(self.path(relative)));
        self.click("Add a folder…");
        self.app.tick();
        assert!(!self.app.main.get_picking());
    }

    fn close_window(&self) {
        self.app.main.window().dispatch_event(WindowEvent::CloseRequested);
    }

    /// Presses keys one after the other, as a person who does not use the mouse.
    fn press(&self, keys: &[Key]) {
        for key in keys {
            self.settle();
            let text = slint::SharedString::from(*key);
            let window = self.app.main.window();
            window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            window.dispatch_event(WindowEvent::KeyReleased { text });
        }
        self.settle();
    }

    /// Lets the elements that have just appeared take the focus.
    fn settle(&self) {
        for _ in 0..3 {
            self.app
                .main
                .root_element()
                .visit_descendants(|_| std::ops::ControlFlow::<()>::Continue(()));
            slint::platform::update_timers_and_animations();
        }
    }

    fn buttons(&self) -> Vec<String> {
        self.app.main.get_buttons().iter().map(|b| b.text.into()).collect()
    }

    fn sentence(&self) -> String {
        self.app.main.get_state_sentence().into()
    }
}

fn start(dir: &Path, language: &str) -> (Rc<App>, Rc<Cell<Option<PathBuf>>>) {
    let platform = FakePlatform {
        disks_dir: dir.join("disks"),
        language: Some(language.to_owned()),
        duration: None,
    };
    start_on(dir, Arc::new(platform))
}

fn start_on(dir: &Path, platform: Arc<dyn Platform>) -> (Rc<App>, Rc<Cell<Option<PathBuf>>>) {
    let paths =
        Paths { config: dir.join("settings/config.toml"), state: dir.join("settings/state.toml") };
    let pick = Rc::new(Cell::new(None));
    let next = pick.clone();
    let picker = Box::new(move |_: &slint::Window, result: std::sync::mpsc::Sender<_>| {
        result.send(next.take()).unwrap();
    });
    let app = App::new(platform, paths, picker).unwrap();
    app.main.window().dispatch_event(WindowEvent::WindowActiveChanged(true));
    (app, pick)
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

fn names(rows: ModelRc<SettingsRow>) -> Vec<String> {
    rows.iter().map(|row| row.name.into()).collect()
}

const ONE: &str = "ONE\u{a0}(E:) is connected";
const BOTH: &str = "ONE\u{a0}(E:) and TWO\u{a0}(F:) are connected";
const NONE: &str = "Connect a disk";
const SAFE: &str = "Your files are safe";
const START: &str = "Start the backup";

#[test]
fn not_configured() {
    let f = Fixture::new("en-US", |_| {});
    f.app.tick();
    let title = "Your folders and disks still need to be chosen";
    assert_eq!(f.app.main.get_state_title(), title);
    assert_eq!(f.buttons(), ["Open settings"]);
    f.click("Open settings");
    assert_eq!(f.app.main.get_page(), Page::Settings);
}

#[test]
fn no_disk_connected() {
    let f = Fixture::configured(&[]);
    f.app.tick();
    assert_eq!(f.app.main.get_state_title(), NONE);
    assert!(f.buttons().is_empty());
    assert_eq!(f.app.main.get_waiting(), "No backup yet");
}

#[test]
fn time_to_back_up() {
    let f = Fixture::new("en-US", |dir| {
        configure(dir);
        let mut state = State::default();
        let days = |n| chrono::Local::now() - chrono::Duration::days(n);
        state.set_last_backup("ONE", days(21));
        state.set_last_backup("TWO", days(65));
        state.save(&dir.join("settings/state.toml")).unwrap();
    });
    assert_eq!(f.app.main.get_state_title(), "It is time to back up");
    assert_eq!(f.app.main.get_waiting(), "Latest backups:\nONE 3 weeks ago, TWO 2 months ago");
}

#[test]
fn connection_and_disconnection_are_detected_in_time() {
    let f = Fixture::configured(&[]);
    f.app.tick();
    let limit = Duration::from_secs(5); // From the specification.
    fs::create_dir(f.path("disks/ONE")).unwrap();
    f.wait_within(limit, ONE, |app| app.main.get_state_title() == ONE);
    assert_eq!(f.sentence(), "Never backed up, 410 GB free");
    assert_eq!(f.buttons(), ["Back up"]);
    fs::remove_dir(f.path("disks/ONE")).unwrap();
    f.wait_within(limit, NONE, |app| app.main.get_state_title() == NONE);
    assert!(f.buttons().is_empty());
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
    f.wait_title("Two disks cannot be told apart");
    assert!(f.sentence().starts_with("CLONE\u{a0}(E:) and ONE\u{a0}(F:) have"));
    assert!(f.buttons().is_empty());
}

#[test]
fn backup_of_one_disk_out_of_two() {
    let f = Fixture::configured(&["ONE"]);
    f.wait_title(ONE);
    f.back_up();
    assert_eq!(f.app.main.get_state_title(), SAFE);
    let sentence = "Backup to ONE successful. Eject the disk before unplugging it.";
    assert_eq!(f.sentence(), sentence);
    assert_eq!(f.buttons(), ["Close"]);
    assert!(f.path("disks/ONE/PtitBrunBackup/Documents/a.txt").exists());
    // Remembered at the next launch.
    let state = State::load(&f.path("settings/state.toml"));
    assert!(state.last_backup("ONE").is_some() && state.last_backup("TWO").is_none());
}

#[test]
fn result_stays_until_a_disk_is_connected() {
    let f = Fixture::configured(&["ONE"]);
    f.wait_title(ONE);
    f.back_up();
    fs::rename(f.path("disks/ONE"), f.path("pc/unplugged")).unwrap();
    // Longer than the interval between two lists of disks.
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(2500) {
        f.app.tick();
        assert_eq!(f.app.main.get_state_title(), SAFE);
        std::thread::sleep(Duration::from_millis(20));
    }
    fs::create_dir(f.path("disks/TWO")).unwrap();
    f.wait_title("TWO\u{a0}(E:) is connected");
    assert_eq!(f.buttons(), ["Back up"]);
}

#[test]
fn backup_of_two_disks() {
    let f = Fixture::configured(&["ONE", "TWO"]);
    f.wait_title(BOTH);
    f.back_up();
    let sentence = "Backup to ONE and TWO successful. Eject the disks before unplugging them.";
    assert_eq!(f.sentence(), sentence);
    assert!(f.path("disks/TWO/PtitBrunBackup/Documents/a.txt").exists());
}

fn write_all(f: &Fixture, folder: &str, text: &str) {
    for n in 0..50 {
        fs::write(f.path(&format!("pc/{folder}/{n}.txt")), text).unwrap();
    }
}

/// Fifty backed-up files, all modified.
fn with_massive_change() -> Fixture {
    let f = Fixture::configured(&["ONE", "TWO"]);
    f.wait_title(BOTH);
    write_all(&f, "Documents", "1");
    f.back_up();
    // Starts again without waiting for a disk to be connected.
    write_all(&f, "Documents", "22");
    f.app.main.invoke_run(ptitbrun_backup::ui::Command::BackUp);
    f.wait_question("Many files have changed in Documents");
    f
}

#[test]
fn massive_change_is_asked_for_each_disk() {
    let f = with_massive_change();
    let about = |disk: &str| f.app.main.get_question_sentence().starts_with(disk);
    assert!(f.app.main.get_question_sentence().contains("50 of the 51 files"));
    assert!(about("On ONE,") && !f.app.main.get_can_open_settings());
    f.click("Do not back up");
    f.wait("the second question", |app| {
        app.main.get_page() == Page::Question
            && app.main.get_question_sentence().starts_with("On TWO,")
    });
    f.click("Continue anyway");
    f.start_copy();
    f.wait_end();
    assert_eq!(f.app.main.get_state_title(), "Your files are safe on TWO, not on ONE");
    let cards: Vec<_> = f.app.main.get_cards().iter().collect();
    assert_eq!(cards[0].icon, CardIcon::Warning);
    assert_eq!(cards[0].detail, "Nothing was backed up, as you asked");
    assert_eq!((cards[1].icon, cards[1].name.as_str()), (CardIcon::Success, "TWO"));
    let copy = |disk| f.path(&format!("disks/{disk}/PtitBrunBackup/Documents/0.txt"));
    assert_eq!(fs::read_to_string(copy("ONE")).unwrap(), "1");
    assert_eq!(fs::read_to_string(copy("TWO")).unwrap(), "22");
}

/// Two folders with unusual changes on the same disk.
fn with_two_questions() -> Fixture {
    let f = Fixture::new("en-US", |dir| {
        configure(dir);
        let path = dir.join("settings/config.toml");
        let mut config = Config::load(&path).ok().unwrap();
        config.add_folder(&dir.join("pc/Photos"), &[]).unwrap();
        config.save(&path).unwrap();
        fs::create_dir(dir.join("disks/ONE")).unwrap();
    });
    f.wait_title(ONE);
    write_all(&f, "Documents", "1");
    write_all(&f, "Photos", "1");
    f.back_up();
    write_all(&f, "Documents", "22");
    for n in 0..50 {
        fs::remove_file(f.path(&format!("pc/Photos/{n}.txt"))).unwrap();
    }
    f.app.main.invoke_run(ptitbrun_backup::ui::Command::BackUp);
    f.wait_question("Many files have changed in Documents");
    f
}

#[test]
fn one_refused_folder_leaves_the_disk_untouched() {
    let f = with_two_questions();
    f.click("Continue anyway");
    assert_eq!(f.app.main.get_question_title(), "The Photos folder is now empty");
    assert_eq!(f.app.main.get_page(), Page::Question);
    f.click("Do not back up");
    f.wait_title("Nothing was backed up, as you asked");
    assert_eq!(f.sentence(), "Your previous backup is untouched.");
    let copy = |file| f.path(&format!("disks/ONE/PtitBrunBackup/{file}"));
    assert_eq!(fs::read_to_string(copy("Documents/0.txt")).unwrap(), "1");
    assert!(copy("Photos/0.txt").exists());
}

#[test]
fn refusing_the_first_folder_asks_nothing_more() {
    let f = with_two_questions();
    f.click("Do not back up");
    assert_eq!(f.app.main.get_page(), Page::State);
    f.wait_title("Nothing was backed up, as you asked");
}

#[test]
fn accepting_every_folder_backs_up() {
    let f = with_two_questions();
    f.click("Continue anyway");
    f.click("Continue anyway");
    f.start_copy();
    f.wait_title(SAFE);
    assert!(!f.path("disks/ONE/PtitBrunBackup/Photos/0.txt").exists());
}

#[test]
fn closing_during_a_backup_needs_confirmation() {
    let f = with_massive_change();
    // Changing one's mind brings back the question that was displayed.
    f.close_window();
    assert!(f.app.main.get_stop_asked());
    assert_eq!(f.app.main.get_stop_sentence(), "Nothing has been copied yet.");
    f.click("Keep backing up");
    assert!(!f.app.main.get_stop_asked());
    assert_eq!(f.app.main.get_page(), Page::Question);

    f.app.main.show().unwrap();
    f.close_window();
    f.click("Stop and close");
    assert_eq!(f.app.main.get_state_title(), "Stopping…");
    assert!(f.app.main.window().is_visible());
    f.wait_title("Backup stopped at your request");
    assert_eq!(f.sentence(), "Your previous backup is untouched.");
    assert!(!f.app.main.window().is_visible());
    let copy = f.path("disks/ONE/PtitBrunBackup/Documents/0.txt");
    assert_eq!(fs::read_to_string(copy).unwrap(), "1");
}

/// Large enough to act before the end of the copy.
fn with_large_copy() -> Fixture {
    let f = Fixture::configured(&["ONE"]);
    fs::write(f.path("pc/Documents/large.bin"), vec![7u8; 300 << 20]).unwrap();
    f.wait_title(ONE);
    f
}

#[test]
fn stopping_the_copy_keeps_the_window_open() {
    let f = with_large_copy();
    f.app.main.show().unwrap();
    f.click("Back up");
    f.start_copy();
    f.wait("the copy", |app| app.main.get_progress() > 0.0);
    assert_eq!(f.app.main.get_state_title(), "Backing up to ONE…");
    f.click("Stop");
    assert!(f.app.main.get_stop_sentence().contains("If you stop now"));
    f.click("Stop the backup");
    f.wait_title("Backup stopped at your request");
    assert_eq!(f.sentence(), "It is incomplete. Start again when you can.");
    assert_eq!(f.buttons(), ["Back up again"]);
    assert!(f.app.main.window().is_visible());
    assert!(!f.path("disks/ONE/PtitBrunBackup/Documents/large.bin").exists());
}

#[test]
fn a_backup_that_ends_removes_the_question() {
    let f = Fixture::configured(&["ONE"]);
    f.wait_title(ONE);
    f.click("Back up");
    f.start_copy();
    f.click("Stop");
    assert!(f.app.main.get_stop_asked());
    f.wait_title(SAFE);
    assert!(!f.app.main.get_stop_asked());
}

#[test]
fn buttons_behind_the_question_do_nothing() {
    let f = with_massive_change();
    f.close_window();
    f.click("Do not back up");
    assert_eq!(f.app.main.get_page(), Page::Question);
    f.click("Stop and close");
    f.wait_end();
}

/// The window must keep answering while a large file is copied.
#[test]
fn window_stays_responsive_during_a_large_copy() {
    let f = with_large_copy();
    f.click("Back up");
    f.start_copy();
    let mut slowest = Duration::ZERO;
    let mut values = Vec::new();
    while f.app.main.get_busy() {
        let start = Instant::now();
        f.app.tick();
        slowest = slowest.max(start.elapsed());
        if f.app.main.get_busy() {
            values.push(f.app.main.get_progress());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(slowest < Duration::from_millis(100), "blocked for {slowest:?}");
    assert!(values.is_sorted());
    assert!(values.iter().any(|v| *v > 0.1 && *v < 0.9), "no intermediate progress");
    assert_eq!(f.app.main.get_state_title(), SAFE);
}

#[test]
fn button_returns_when_a_lost_disk_is_connected_again() {
    let f = with_large_copy();
    f.click("Back up");
    f.start_copy();
    // A real disk vanishes at once, but this folder is deleted piece by piece. Doing it while the
    // large file is being written leaves the time to finish before the application looks at it.
    f.wait("the large file", |app| app.main.get_progress() > 0.05);
    fs::remove_dir_all(f.path("disks/ONE")).unwrap();
    f.wait_title("The backup stopped");
    assert!(f.sentence().starts_with("ONE is no longer connected."));
    f.wait("the disconnection", |app| app.main.get_waiting().starts_with("Waiting for ONE…"));
    assert!(f.buttons().is_empty());
    fs::create_dir(f.path("disks/ONE")).unwrap();
    f.wait_title(ONE);
    assert_eq!(f.buttons(), ["Back up"]);
}

#[test]
fn items_not_copied_are_listed() {
    let f = Fixture::new("en-US", |dir| {
        configure(dir);
        let path = dir.join("settings/config.toml");
        let mut config = Config::load(&path).ok().unwrap();
        config.add_folder(&dir.join("pc/Photos"), &[]).unwrap();
        config.save(&path).unwrap();
        fs::remove_dir(dir.join("pc/Photos")).unwrap();
        fs::create_dir(dir.join("disks/ONE")).unwrap();
    });
    f.wait_title(ONE);
    f.back_up();
    assert_eq!(f.app.main.get_state_title(), "Almost everything is safe");
    assert_eq!(f.sentence(), "On ONE, 1 item was not copied. Everything else was.");
    assert_eq!(f.buttons(), ["See the list", "Back up again"]);
    f.click("See the list");
    assert_eq!(f.app.main.get_page(), Page::List);
    assert_eq!(f.app.main.get_list_title(), "1 item was not copied");
    let rows: Vec<_> = f.app.main.get_list_rows().iter().collect();
    assert_eq!((rows[0].name.as_str(), rows[1].name.as_str()), ("Folder not found", "Photos"));
    assert_eq!(rows[1].detail, f.path("pc").to_str().unwrap());
    f.click("Back");
    assert_eq!(f.app.main.get_page(), Page::State);
    // The list can start a backup too.
    f.click("See the list");
    f.click("Back up again");
    f.wait_end();
    assert_eq!(f.app.main.get_page(), Page::State);
}

#[test]
#[cfg(unix)]
fn ignored_links_do_not_spoil_a_success() {
    let f = Fixture::configured(&["ONE"]);
    std::os::unix::fs::symlink("/", f.path("pc/Documents/link")).unwrap();
    f.wait_title(ONE);
    f.back_up();
    assert_eq!(f.app.main.get_state_title(), SAFE);
    assert!(f.sentence().ends_with("1 shortcut to another folder was not followed."));
    assert_eq!(f.buttons(), ["See the list", "Close"]);
    f.click("See the list");
    assert_eq!(f.app.main.get_list_title(), "1 shortcut was not followed");
}

#[test]
fn authorizing_two_disks_connected_in_turn() {
    let f = Fixture::new("en-US", |dir| fs::create_dir(dir.join("disks/ONE")).unwrap());
    f.click("Settings");
    assert!(!f.app.main.get_can_open_settings());
    f.wait("disk ONE", |app| app.main.get_other_disks().row_count() == 1);
    f.click("Add ONE\u{a0}(E:)");
    assert_eq!(names(f.app.main.get_disks()), ["ONE\u{a0}(E:)"]);

    fs::remove_dir(f.path("disks/ONE")).unwrap();
    fs::create_dir(f.path("disks/TWO")).unwrap();
    f.wait("disk TWO", |app| app.main.get_other_disks().row_count() == 1);
    assert_eq!(f.app.main.get_disks().row_data(0).unwrap().detail, "Not connected");
    f.click("Add TWO\u{a0}(E:)");
    f.pick_folder("pc/Documents");
    f.click("Save");

    let config = f.config();
    let ids: Vec<_> = config.disks.iter().map(|d| d.volume_id.as_str()).collect();
    assert_eq!(ids, ["ONE", "TWO"]);
    assert_eq!(config.folders[0].destination, "Documents");
    assert_eq!(f.app.main.get_state_title(), "TWO\u{a0}(E:) is connected");
    assert!(f.app.main.get_can_open_settings());
}

#[test]
fn cancelling_settings_changes_nothing() {
    let f = Fixture::configured(&[]);
    let before = f.config();
    f.click("Settings");
    f.pick_folder("pc/Photos");
    f.click("Remove ONE");
    assert_eq!(names(f.app.main.get_folders()), ["Documents", "Photos"]);
    assert_eq!(names(f.app.main.get_disks()), ["TWO"]);
    f.click("Cancel");
    assert_eq!(f.config(), before);
    assert_eq!(f.app.main.get_page(), Page::State);
    // The next opening starts again from the saved settings.
    f.click("Settings");
    assert_eq!(f.app.main.get_folders().row_count(), 1);
    assert_eq!(f.app.main.get_disks().row_count(), 2);
}

#[test]
fn removing_a_folder() {
    let f = Fixture::configured(&[]);
    f.click("Settings");
    f.click("Remove Documents");
    f.click("Save");
    assert!(f.config().folders.is_empty());
    assert_eq!(f.buttons(), ["Open settings"]);
}

#[test]
fn rejections_are_explained() {
    let f = Fixture::configured(&["ONE", "OTHER"]);
    f.wait_title(ONE);
    fs::create_dir_all(f.path("pc/Documents/Quotes")).unwrap();
    fs::create_dir_all(f.path("disks/OTHER/Stuff")).unwrap();
    f.click("Settings");
    let expect = |text: &str| {
        let message = f.app.main.get_folder_notice();
        assert!(message.contains(text), "{message:?} does not contain {text:?}");
    };
    f.pick_folder("pc/Documents/Quotes");
    expect("The Quotes folder was not added: it is already included in Documents.");
    f.pick_folder("pc/Documents");
    expect("Documents is already in the list.");
    f.pick_folder("pc");
    expect("it contains Documents, which is already in the list");
    f.pick_folder("disks/ONE");
    expect("it is on a backup disk");
    assert_eq!(f.app.main.get_folders().row_count(), 1);

    f.pick_folder("disks/OTHER/Stuff");
    assert_eq!(f.app.main.get_folder_notice(), "");
    f.click("Add OTHER\u{a0}(F:)");
    assert!(f.app.main.get_disk_notice().contains("Choose another disk"));
    assert_eq!(f.app.main.get_disks().row_count(), 2);
}

/// Only possible with simulated disks: the backup would copy itself.
#[test]
fn a_disk_inside_a_folder_to_back_up_is_refused() {
    let f = Fixture::configured(&["ONE", "OTHER"]);
    f.wait_title(ONE);
    f.click("Settings");
    f.pick_folder("disks");
    let notice = f.app.main.get_folder_notice();
    assert_eq!(notice, "Simulation: disks cannot be backed up to ONE, which is inside it.");
    assert_eq!(f.app.main.get_folders().row_count(), 1);

    f.click("Remove ONE\u{a0}(E:)");
    f.pick_folder("disks");
    assert_eq!(f.app.main.get_folders().row_count(), 2);
    f.click("Add OTHER\u{a0}(F:)");
    let notice = f.app.main.get_disk_notice();
    assert_eq!(notice, "Simulation: disks cannot be backed up to OTHER, which is inside it.");
    assert_eq!(f.app.main.get_disks().row_count(), 1);
}

#[test]
fn simulation_is_shown_in_the_title() {
    let f = Fixture::configured(&[]);
    assert!(shows(&f.app.main, "PtitBrunBackup"));
    f.app.main.set_simulation(true);
    assert!(shows(&f.app.main, "PtitBrunBackup (simulation)"));
}

#[test]
fn language_follows_the_pc_by_default() {
    let f = Fixture::new("fr-CA", |_| {});
    assert!(shows(&f.app.main, "Réglages"));
    assert!(f.app.main.get_state_title().starts_with("Il reste à choisir"));
}

#[test]
fn unsupported_language_falls_back_to_english() {
    let f = Fixture::new("de-DE", |_| {});
    assert!(shows(&f.app.main, "Settings"));
}

#[test]
fn choosing_a_language() {
    let f = Fixture::configured(&[]);
    f.click("Settings");
    f.pick_folder("pc/Photos");
    f.click("Français");

    // Everything changes at once, including the texts built from data.
    assert!(shows(&f.app.main, "Enregistrer"));
    assert_eq!(f.app.main.get_disks().row_data(0).unwrap().detail, "Pas branché");
    assert_eq!(f.app.main.get_language(), 2);

    // Cancelling keeps the language but not the added folder.
    f.click("Annuler");
    assert_eq!(f.app.main.get_state_title(), "Branchez un disque");
    assert_eq!(f.config().language, LanguageChoice::Fr);
    assert_eq!(f.config().folders.len(), 1);

    // Persists at the next launch, although the PC is in English.
    let (next, _) = start(f.dir.path(), "en-US");
    next.main.window().set_size(slint::PhysicalSize::new(560, 1400));
    click(&next.main, "Réglages");
    assert_eq!(next.main.get_language(), 2);
    click(&next.main, "Automatique");
    assert!(shows(&next.main, "Save"));
    assert_eq!(f.config().language, LanguageChoice::Auto);
}

#[test]
fn saving_settings_keeps_the_chosen_language() {
    let f = Fixture::configured(&[]);
    f.click("Settings");
    f.click("Français");
    f.click("Enregistrer");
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
    assert_eq!(f.app.main.get_state_title(), "The settings cannot be read");
    assert_eq!(f.buttons(), ["Open settings"]);

    // The language only changes for this session.
    f.click("Settings");
    f.click("Français");
    assert!(intact());
    f.click("Annuler");
    assert_eq!(f.app.main.get_state_title(), "Les réglages sont illisibles");
    assert!(intact());

    // Saving is the explicit action that replaces the file, which is kept aside.
    f.click("Réglages");
    assert!(f.app.main.get_notice().contains("L’enregistrement les remplacera"));
    f.click("Enregistrer");
    assert_eq!(f.config().language, LanguageChoice::Fr);
    assert_eq!(fs::read_to_string(f.path("settings/config.damaged")).unwrap(), "damaged [");
}

#[test]
fn backing_up_and_closing_with_the_keyboard() {
    let f = Fixture::configured(&["ONE"]);
    f.app.main.show().unwrap();
    f.wait_title(ONE);
    // The main action has the focus, without showing it to those who use the mouse.
    f.settle();
    assert!(!f.app.main.global::<Theme>().get_keyboard());
    f.press(&[Key::Return]);
    f.wait_review();
    f.press(&[Key::Return]);
    f.wait_title(SAFE);
    assert!(f.app.main.global::<Theme>().get_keyboard());
    assert_eq!(f.buttons(), ["Close"]);
    f.press(&[Key::Space]);
    assert!(!f.app.main.window().is_visible());
}

#[test]
fn answering_questions_with_the_keyboard() {
    let f = with_two_questions();
    // The safe answer has the focus, the other one comes next.
    f.press(&[Key::Tab, Key::Return]);
    assert_eq!(f.app.main.get_question_title(), "The Photos folder is now empty");
    f.press(&[Key::Backtab, Key::Return]);
    f.wait_title("Nothing was backed up, as you asked");

    f.press(&[Key::Return]);
    f.wait_question("Many files have changed in Documents");
    f.press(&[Key::Return]);
    f.wait_title("Nothing was backed up, as you asked");
}

#[test]
fn a_key_held_down_does_not_answer_a_question() {
    let f = with_massive_change();
    f.settle();
    let text = slint::SharedString::from(Key::Return);
    f.app.main.window().dispatch_event(WindowEvent::KeyPressRepeated { text });
    assert_eq!(f.app.main.get_page(), Page::Question);
    f.click("Do not back up");
}

#[test]
fn stopping_with_the_keyboard() {
    let f = with_large_copy();
    f.press(&[Key::Return]);
    f.wait_review();
    f.press(&[Key::Return]);
    f.wait("the copy", |app| app.main.get_progress() > 0.0);
    f.press(&[Key::Return]);
    assert!(f.app.main.get_stop_asked());
    f.press(&[Key::Tab, Key::Return]);
    f.wait_title("Backup stopped at your request");
}

#[test]
fn escape_keeps_backing_up() {
    let f = with_massive_change();
    f.settle();
    f.close_window();
    f.press(&[Key::Escape]);
    assert!(!f.app.main.get_stop_asked() && f.app.main.get_busy());
    // The safe answer of the question behind has the focus again.
    f.press(&[Key::Return]);
    assert!(f.app.main.get_question_sentence().starts_with("On ONE,"));
    f.wait("the second question", |app| app.main.get_question_sentence().starts_with("On TWO,"));
    f.press(&[Key::Return]);
    f.wait_title("Nothing was backed up, as you asked");
}

#[test]
fn changing_settings_with_the_keyboard() {
    let f = Fixture::configured(&["ONE"]);
    f.wait_title(ONE);
    // After the last button, the focus returns to the title bar, which starts with "Settings".
    f.press(&[Key::Tab, Key::Return]);
    assert_eq!(f.app.main.get_page(), Page::Settings);
    // Minimize, maximize, close, then the first folder. Removing it leaves "Add a folder".
    f.press(&[Key::Tab, Key::Tab, Key::Tab, Key::Tab, Key::Return]);
    assert_eq!(f.app.main.get_folders().row_count(), 0);
    f.pick.set(Some(f.path("pc/Photos")));
    f.press(&[Key::Return]);
    f.app.tick();
    assert_eq!(names(f.app.main.get_folders()), ["Photos"]);
    // Two disks: removing the first one keeps the focus on the next one.
    f.press(&[Key::Tab, Key::Return]);
    assert_eq!(names(f.app.main.get_disks()), ["TWO"]);
    f.press(&[Key::Return]);
    assert_eq!(f.app.main.get_disks().row_count(), 0);
    assert_eq!(f.app.main.get_page(), Page::Settings);
}

#[test]
fn the_list_scrolls_and_closes_with_the_keyboard() {
    let f = Fixture::configured(&["ONE"]);
    for n in 0..40 {
        std::fs::create_dir_all(f.path("pc/Documents")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/", f.path(&format!("pc/Documents/{n}"))).unwrap();
        #[cfg(windows)]
        let _ = n;
    }
    if cfg!(windows) {
        return; // Creating links needs special rights there.
    }
    f.app.main.window().set_size(slint::PhysicalSize::new(560, 520));
    f.wait_title(ONE);
    f.press(&[Key::Return]);
    f.wait_review();
    f.press(&[Key::Return]);
    f.wait_title(SAFE);
    f.press(&[Key::Return]);
    assert_eq!(f.app.main.get_page(), Page::List);
    f.settle();
    let top = |label| {
        let mut found = ElementHandle::find_by_accessible_label(&f.app.main, label);
        found.next().map(|e| e.absolute_position().y)
    };
    let reason = top("39").or_else(|| top("0"));
    let before = reason.unwrap();
    f.press(&[Key::DownArrow, Key::DownArrow]);
    let after = top("39").or_else(|| top("0")).unwrap();
    assert!(after < before, "{after} {before}");
    f.press(&[Key::Home, Key::Escape]);
    assert_eq!(f.app.main.get_page(), Page::State);
}

/// Behaves like a PC where animations are off, and records the requests to stay awake.
struct QuietPlatform {
    disks: FakePlatform,
    awake: Arc<Mutex<Vec<bool>>>,
}

impl Platform for QuietPlatform {
    fn external_volumes(&self) -> Vec<Volume> {
        self.disks.external_volumes()
    }

    fn display_language(&self) -> Option<String> {
        self.disks.display_language()
    }

    fn reduced_motion(&self) -> bool {
        true
    }

    fn keep_awake(&self, awake: bool) {
        self.awake.lock().unwrap().push(awake);
    }
}

#[test]
fn the_pc_stays_awake_only_during_a_backup() {
    let mut f = Fixture::configured(&["ONE"]);
    assert!(!f.app.main.global::<Theme>().get_reduced_motion());
    let awake = Arc::new(Mutex::new(Vec::new()));
    let disks = FakePlatform { disks_dir: f.path("disks"), language: None, duration: None };
    let platform = QuietPlatform { disks, awake: awake.clone() };
    (f.app, f.pick) = start_on(f.dir.path(), Arc::new(platform));
    assert!(f.app.main.global::<Theme>().get_reduced_motion());
    fs::write(f.path("pc/Documents/large.bin"), vec![7u8; 100 << 20]).unwrap();
    f.wait_title(ONE);
    assert!(awake.lock().unwrap().is_empty());
    f.click("Back up");
    f.start_copy();
    f.wait("the copy", |app| app.main.get_progress() > 0.0);
    // Not while the user is reading what will be copied.
    assert_eq!(*awake.lock().unwrap(), [true, false, true]);
    f.wait_title(SAFE);
    f.wait("sleep allowed again", |_| *awake.lock().unwrap() == [true, false, true, false]);
}

#[test]
fn screen_readers_get_the_state_but_not_the_pictures() {
    let f = Fixture::configured(&["ONE"]);
    f.wait_title(ONE);
    f.back_up();
    f.settle();
    let title = ElementHandle::find_by_accessible_label(&f.app.main, SAFE).next().unwrap();
    assert_eq!(title.accessible_live_region(), Some(AccessibleLiveness::Polite));
    let images = f.app.main.root_element().query_descendants();
    assert!(images.match_accessible_role(AccessibleRole::Image).find_first().is_none());
}

#[test]
fn settings_show_the_version() {
    let f = Fixture::configured(&[]);
    f.click("Settings");
    assert!(shows(&f.app.main, concat!("Version ", env!("CARGO_PKG_VERSION"))));
}

/// One tiny file, and a backup that takes a known time.
fn with_simulated_duration(seconds: u64) -> Fixture {
    let mut f = Fixture::configured(&["ONE"]);
    let platform = FakePlatform {
        disks_dir: f.path("disks"),
        language: None,
        duration: Some(Duration::from_secs(seconds)),
    };
    (f.app, f.pick) = start_on(f.dir.path(), Arc::new(platform));
    f.wait_title(ONE);
    f
}

#[test]
fn a_simulated_backup_can_be_followed_with_one_tiny_file() {
    let f = with_simulated_duration(2);
    let start = Instant::now();
    f.click("Back up");
    f.wait("the search", |app| app.main.get_searching());
    f.start_copy();
    let values = std::cell::RefCell::new(Vec::new());
    f.wait("the end", |app| {
        let mut values = values.borrow_mut();
        let progress = app.main.get_progress();
        if !app.main.get_searching() && values.last() != Some(&progress) {
            values.push(progress);
        }
        !app.main.get_busy()
    });
    let mut values = values.into_inner();
    values.pop(); // Reset once finished.
    assert!(start.elapsed() > Duration::from_millis(1900), "{:?}", start.elapsed());
    assert!(values.is_sorted() && values.len() > 15, "{values:?}");
    assert_eq!(f.app.main.get_state_title(), SAFE);
}

#[test]
fn a_simulated_backup_stops_at_once() {
    let f = with_simulated_duration(60);
    f.click("Back up");
    f.click("Stop");
    f.click("Stop the backup");
    f.wait_title("Backup stopped at your request");
}

#[test]
fn a_simulated_disconnection_is_seen_at_once() {
    let f = with_simulated_duration(10);
    f.click("Back up");
    f.start_copy();
    f.wait("the copy", |app| app.main.get_progress() > 0.0);
    fs::rename(f.path("disks/ONE"), f.path("pc/unplugged")).unwrap();
    let start = Instant::now();
    f.wait_title("The backup stopped");
    assert!(start.elapsed() < Duration::from_secs(1));
}

#[test]
fn the_copy_shows_the_files_and_the_time_left() {
    let mut f = Fixture::configured(&["ONE"]);
    for name in ["b.txt", "c.txt"] {
        fs::write(f.path("pc/Documents").join(name), "hello").unwrap();
    }
    let duration = Some(Duration::from_secs(9));
    let disks = FakePlatform { disks_dir: f.path("disks"), language: None, duration };
    (f.app, f.pick) = start_on(f.dir.path(), Arc::new(disks));
    f.wait_title(ONE);
    f.click("Back up");
    f.start_copy();
    let mut seen = Vec::new();
    let mut time_left = false;
    let start = Instant::now();
    while f.app.main.get_state_title() != SAFE {
        assert!(start.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(5));
        f.app.tick();
        let shown = (f.app.main.get_files(), f.app.main.get_current_file());
        if !shown.1.is_empty() && seen.last() != Some(&shown) {
            seen.push(shown);
        }
        time_left |= f.app.main.get_time_left() == "Less than a minute left";
    }
    let positions: Vec<_> = seen.iter().map(|(files, _)| files.as_str()).collect();
    assert_eq!(positions, ["File 1 of 3", "File 2 of 3", "File 3 of 3"]);
    let mut names: Vec<_> = seen.iter().map(|(_, name)| name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["a.txt", "b.txt", "c.txt"]);
    assert!(time_left);
    // Nothing of it remains on the result.
    assert_eq!(f.app.main.get_files(), "");
    assert_eq!(f.app.main.get_time_left(), "");
}

/// `ONE` holds an earlier backup, `TWO` is empty if it is connected.
fn with_changes(connected: &[&str]) -> Fixture {
    let f = Fixture::configured(&["ONE"]);
    for name in ["b.txt", "c.txt", "d.txt"] {
        fs::write(f.path("pc/Documents").join(name), "hello").unwrap();
    }
    f.wait_title(ONE);
    f.back_up();
    for disk in connected.iter().filter(|d| **d != "ONE") {
        fs::create_dir(f.path("disks").join(disk)).unwrap();
        f.wait_title(BOTH);
    }
    fs::write(f.path("pc/Documents/a.txt"), vec![1u8; 2048]).unwrap();
    fs::write(f.path("pc/Documents/new.txt"), vec![1u8; 1024]).unwrap();
    fs::remove_file(f.path("pc/Documents/b.txt")).unwrap();
    f.app.main.invoke_run(ptitbrun_backup::ui::Command::BackUp);
    f.wait_review();
    f
}

fn row(name: &str, detail: &str, size: &str) -> [String; 3] {
    [name, detail, size].map(Into::into)
}

#[test]
fn review_of_one_disk() {
    let f = with_changes(&["ONE"]);
    assert_eq!(f.app.main.get_state_title(), "2 files to copy to ONE");
    assert_eq!(f.sentence(), "3 KB to copy, 410 GB free");
    assert_eq!(f.review_rows(), [row("Documents", "1 new, 1 changed, 1 deleted", "3 KB")]);
    let note = "Replaced or deleted files stay on the disk for 180 days.";
    assert_eq!(f.app.main.get_review_note(), note);
    assert!(!f.app.main.get_can_open_settings());
    let copy = |name| f.path("disks/ONE/PtitBrunBackup/Documents").join(name);
    assert!(copy("b.txt").exists() && !copy("new.txt").exists());
    f.click(START);
    f.wait_title(SAFE);
    assert!(!copy("b.txt").exists() && copy("new.txt").exists());
}

#[test]
fn review_of_two_disks() {
    let f = with_changes(&["ONE", "TWO"]);
    assert_eq!(f.app.main.get_state_title(), "Here is what will be copied");
    assert_eq!(f.sentence(), "Each disk gets what it is missing.");
    let first = row("ONE\u{a0}(E:)", "2 to copy, 1 deleted", "3 KB");
    assert_eq!(f.review_rows(), [first, row("TWO\u{a0}(F:)", "4 to copy", "3 KB")]);
    f.click(START);
    f.wait_title(SAFE);
    // One of them is already up to date.
    fs::rename(f.path("disks/TWO/PtitBrunBackup"), f.path("pc/Moved")).unwrap();
    f.app.main.invoke_run(ptitbrun_backup::ui::Command::BackUp);
    f.wait_review();
    assert_eq!(f.review_rows()[0], row("ONE\u{a0}(E:)", "Already up to date", ""));
}

#[test]
fn cancelling_the_review_goes_back_to_the_start() {
    let f = with_changes(&["ONE"]);
    f.click("Cancel");
    assert_eq!(f.app.main.get_page(), Page::State);
    assert_eq!(f.app.main.get_state_title(), ONE);
    assert_eq!(f.buttons(), ["Back up"]);
    std::thread::sleep(Duration::from_millis(100));
    f.app.tick();
    assert_eq!(f.app.main.get_state_title(), ONE);
    assert!(f.path("disks/ONE/PtitBrunBackup/Documents/b.txt").exists());
    // The backup can be started again.
    f.back_up();
    assert_eq!(f.app.main.get_state_title(), SAFE);
}

#[test]
fn closing_during_the_review_asks_nothing() {
    let f = with_changes(&["ONE"]);
    f.app.main.show().unwrap();
    f.close_window();
    assert!(!f.app.main.get_stop_asked());
    assert!(!f.app.main.window().is_visible());
    std::thread::sleep(Duration::from_millis(100));
    assert!(f.path("disks/ONE/PtitBrunBackup/Documents/b.txt").exists());
}

#[test]
fn closing_the_review_from_the_title_bar_asks_nothing() {
    let f = with_changes(&["ONE"]);
    f.app.main.show().unwrap();
    f.app.main.invoke_request_close();
    assert!(!f.app.main.get_stop_asked());
    assert!(!f.app.main.window().is_visible());
}

#[test]
fn nothing_to_copy() {
    let f = Fixture::configured(&["ONE"]);
    f.wait_title(ONE);
    f.back_up();
    let path = f.path("settings/state.toml");
    let first = State::load(&path).last_backup("ONE").unwrap();
    std::thread::sleep(Duration::from_millis(1100));
    f.app.main.invoke_run(ptitbrun_backup::ui::Command::BackUp);
    f.wait_title("ONE is already up to date");
    let help = "No files have changed since the last backup. Eject the disk before unplugging it.";
    assert_eq!(f.sentence(), help);
    assert_eq!(f.buttons(), ["Close"]);
    assert!(State::load(&path).last_backup("ONE").unwrap() > first);

    fs::create_dir(f.path("disks/TWO")).unwrap();
    f.wait_title(BOTH);
    f.back_up();
    assert_eq!(f.app.main.get_state_title(), SAFE);
    f.app.main.invoke_run(ptitbrun_backup::ui::Command::BackUp);
    f.wait_title("Your disks are already up to date");
}

#[test]
fn only_deleted_files() {
    let f = with_changes(&["ONE"]);
    f.click(START);
    f.wait_title(SAFE);
    fs::remove_file(f.path("pc/Documents/c.txt")).unwrap();
    f.app.main.invoke_run(ptitbrun_backup::ui::Command::BackUp);
    f.wait_review();
    assert_eq!(f.app.main.get_state_title(), "No files to copy to ONE");
    assert_eq!(f.sentence(), "410 GB free");
    assert_eq!(f.review_rows(), [row("Documents", "1 deleted", "")]);
}

#[test]
fn unplugging_the_only_disk_ends_the_review() {
    let f = with_changes(&["ONE"]);
    fs::rename(f.path("disks/ONE"), f.path("pc/unplugged")).unwrap();
    f.wait_title("The backup stopped");
    assert!(f.sentence().starts_with("ONE is no longer connected."));
    assert_eq!(f.app.main.get_page(), Page::State);
    assert!(!f.path("disks/ONE").exists());
}

#[test]
fn unplugging_one_disk_during_the_review_keeps_the_other() {
    let f = with_changes(&["ONE", "TWO"]);
    fs::rename(f.path("disks/ONE"), f.path("pc/unplugged")).unwrap();
    f.wait_title("4 files to copy to TWO");
    f.click(START);
    f.wait_title("Your files are safe on TWO, not on ONE");
}

/// The drive letter is the same, but it is not the disk that was analyzed.
#[test]
fn a_disk_replaced_during_the_review_is_not_written() {
    let f = with_changes(&["ONE"]);
    fs::write(f.path("disks/ONE/.volume-id"), "OTHER").unwrap();
    // Before the application notices.
    f.click(START);
    f.wait_title("The backup stopped");
    assert!(f.path("disks/ONE/PtitBrunBackup/Documents/b.txt").exists());
    assert!(!f.path("disks/ONE/PtitBrunBackup/Documents/new.txt").exists());
}

#[test]
fn stopping_when_the_search_has_just_ended() {
    let f = with_simulated_duration(2);
    f.click("Back up");
    f.click("Stop");
    f.wait_review();
    assert!(f.app.main.get_stop_asked());
    // The buttons behind the question do nothing.
    f.click(START);
    assert_eq!(f.app.main.get_page(), Page::Review);
    f.click("Stop the backup");
    assert!(!f.app.main.get_stop_asked());
    assert_eq!(f.app.main.get_state_title(), ONE);
    assert!(!f.path("disks/ONE/PtitBrunBackup").exists());
}

// --- Update ---

const UP_TO_DATE: &str = "PtitBrunBackup is up to date";
const UPDATE_FAILED: &str = "The update could not be done";

/// Files of a release, whose program can be held in the middle.
struct Release {
    description: String,
    program: Vec<u8>,
    /// The end of the program waits for it.
    gate: Arc<Mutex<()>>,
}

impl Source for Release {
    fn open(&self, asset: Asset) -> io::Result<Box<dyn Read>> {
        let content = match asset {
            Asset::Description => self.description.clone().into_bytes(),
            Asset::Signature => test_key().sign(self.description.as_bytes()).to_bytes().into(),
            Asset::Program(_) => {
                let (start, end) = self.program.split_at(self.program.len() / 2);
                let end = Gated { gate: self.gate.clone(), end: io::Cursor::new(end.to_vec()) };
                return Ok(Box::new(io::Cursor::new(start.to_vec()).chain(end)));
            }
        };
        Ok(Box::new(io::Cursor::new(content)))
    }
}

struct Gated {
    gate: Arc<Mutex<()>>,
    end: io::Cursor<Vec<u8>>,
}

impl Read for Gated {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let _open = self.gate.lock().unwrap();
        self.end.read(buffer)
    }
}

fn test_key() -> SigningKey {
    SigningKey::from_bytes(&[1; 32])
}

thread_local! {
    static PAGE_OPENED: Cell<bool> = const { Cell::new(false) };
}

impl Fixture {
    /// Offers a newer version. Returns what holds its download when it is locked.
    fn offer(&self, program: &[u8], folder: &str) -> Arc<Mutex<()>> {
        let gate = Arc::new(Mutex::new(()));
        let description = Description::new(Version(9, 0, 0), program).to_string();
        let release = Release { description, program: program.to_vec(), gate: gate.clone() };
        self.enable_updates(Box::new(release), folder);
        gate
    }

    fn enable_updates(&self, source: Box<dyn Source>, folder: &str) {
        let program = self.path(folder).join("app.exe");
        if self.path(folder).is_dir() {
            fs::write(&program, "installed").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        let lock_path = self.path("settings/instance.lock");
        self.app.enable_updates(Updates {
            source,
            keys: vec![test_key().verifying_key().to_bytes()],
            current: Version(1, 0, 0),
            installer: Installer {
                program,
                data_dir: self.path("settings"),
                arguments: Vec::new(),
                lock: Mutex::new(InstanceLock::acquire(&lock_path).unwrap()),
                lock_path,
                patience: Duration::from_secs(3),
            },
            open_page: || PAGE_OPENED.set(true),
        });
    }

    fn wait_offer(&self) {
        self.wait("the update link", |app| app.main.get_can_update());
    }

    fn installed(&self) -> String {
        fs::read_to_string(self.path("pc/app.exe")).unwrap()
    }
}

#[test]
fn an_update_is_offered_without_getting_in_the_way() {
    let f = Fixture::configured(&["ONE"]);
    f.wait_title(ONE);
    assert!(!shows(&f.app.main, "Update"));
    f.offer(b"program", "pc");
    f.wait_offer();
    assert!(shows(&f.app.main, "Update"));
    assert_eq!(f.app.main.get_state_title(), ONE);
    assert_eq!(f.buttons(), ["Back up"]);
    // The main action still has the focus.
    f.press(&[Key::Return]);
    assert!(f.app.main.get_busy() || f.app.main.get_page() == Page::Review);
    assert!(!shows(&f.app.main, "Update"));
    f.wait_review();
    assert!(!shows(&f.app.main, "Update"));
    f.click(START);
    f.wait_end();
    assert!(shows(&f.app.main, "Update"));
    f.click("Settings");
    assert!(!shows(&f.app.main, "Update"));
    assert_eq!(f.installed(), "installed");
}

#[test]
fn a_source_that_fails_or_is_slow_changes_nothing() {
    struct Silent(Arc<Mutex<()>>);
    impl Source for Silent {
        fn open(&self, _: Asset) -> io::Result<Box<dyn Read>> {
            let _open = self.0.lock().unwrap();
            Err(io::ErrorKind::NotConnected.into())
        }
    }
    let f = Fixture::configured(&["ONE"]);
    let gate = Arc::new(Mutex::new(()));
    let held = gate.lock().unwrap();
    f.enable_updates(Box::new(Silent(gate.clone())), "pc");
    f.wait_title(ONE);
    f.back_up();
    drop(held);
    std::thread::sleep(Duration::from_millis(50));
    f.app.tick();
    assert_eq!(f.app.main.get_state_title(), SAFE);
    assert!(!f.app.main.get_can_update());
}

#[test]
fn an_update_can_be_stopped() {
    let f = Fixture::configured(&["ONE"]);
    f.wait_title(ONE);
    f.back_up();
    assert_eq!(f.app.main.get_state_title(), SAFE);
    let gate = f.offer(&[7; 200_000], "pc");
    f.wait_offer();
    let held = gate.lock().unwrap();
    f.click("Update");
    f.wait_title("Updating PtitBrunBackup…");
    f.wait("half of the program", |app| app.main.get_progress_text() == "50%");
    // Nothing else can be started in the meantime.
    for command in [Command::BackUp, Command::OpenSettings, Command::Update] {
        f.app.main.invoke_run(command);
        assert_eq!(f.app.main.get_state_title(), "Updating PtitBrunBackup…");
    }
    assert!(!shows(&f.app.main, "Settings") && !shows(&f.app.main, "Update"));
    // The button has the focus.
    f.press(&[Key::Return]);
    assert_eq!(f.app.main.get_state_title(), SAFE);
    assert!(shows(&f.app.main, "Update"));
    drop(held);
    std::thread::sleep(Duration::from_millis(100));
    f.app.tick();
    assert_eq!(f.installed(), "installed");
    assert!(!f.path("pc/app.new.exe").exists());
    assert_eq!(f.app.main.get_state_title(), SAFE);
}

#[test]
fn closing_during_the_download_needs_no_confirmation() {
    let f = Fixture::configured(&["ONE"]);
    let gate = f.offer(&[7; 200_000], "pc");
    f.wait_offer();
    f.app.main.show().unwrap();
    let held = gate.lock().unwrap();
    f.click("Update");
    f.click("Close");
    assert!(!f.app.main.window().is_visible());
    assert!(!f.app.main.get_stop_asked());
    drop(held);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(f.installed(), "installed");
}

#[test]
fn a_failed_update_does_not_prevent_backups() {
    let f = Fixture::configured(&["ONE"]);
    f.wait_title(ONE);
    f.offer(b"\0\0\0\0", "pc");
    f.wait_offer();
    f.click("Update");
    f.wait_title(UPDATE_FAILED);
    assert_eq!(f.sentence(), "Nothing has changed: backups work as usual.");
    assert_eq!(f.installed(), "installed");
    assert!(shows(&f.app.main, "Update"));
    assert_eq!(f.buttons(), ["Back up"]);
    f.back_up();
    assert_eq!(f.app.main.get_state_title(), SAFE);
}

#[test]
fn a_failed_update_without_a_disk() {
    let f = Fixture::configured(&[]);
    f.offer(b"\0\0\0\0", "pc");
    f.wait_offer();
    f.click("Update");
    f.wait_title(UPDATE_FAILED);
    assert!(f.buttons().is_empty());
    assert_eq!(f.app.main.get_waiting(), "No backup yet");
    // Connecting a disk matters more.
    fs::create_dir(f.path("disks/ONE")).unwrap();
    f.wait_title(ONE);
}

#[test]
fn the_page_is_opened_if_the_folder_cannot_be_modified() {
    let f = Fixture::configured(&["ONE"]);
    f.wait_title(ONE);
    f.offer(b"program", "missing");
    f.wait_offer();
    f.click("Update");
    f.wait("the page", |_| PAGE_OPENED.get());
    assert_eq!(f.app.main.get_state_title(), ONE);
}

#[cfg(unix)]
#[test]
fn the_window_closes_once_the_new_version_works() {
    let f = Fixture::configured(&["ONE"]);
    let confirmation = f.path("settings/updated");
    let script = format!("#!/bin/sh\nsleep 0.3\nprintf 9.0.0 > '{}'\n", confirmation.display());
    f.offer(script.as_bytes(), "pc");
    f.wait_offer();
    f.app.main.show().unwrap();
    f.click("Update");
    f.wait("the replacement", |app| app.main.get_progress_text() == "Restarting…");
    // Too late to stop or to close: the previous version must be able to come back.
    assert!(!f.app.main.get_can_stop());
    f.close_window();
    f.click("Close");
    assert!(f.app.main.window().is_visible());
    f.wait("the end", |app| !app.main.window().is_visible());
    assert_eq!(f.installed(), script);
}

#[test]
fn a_new_version_says_that_it_is_installed() {
    let f = Fixture::configured(&["ONE"]);
    check_updated(&f, 1);
    f.back_up();
    assert_eq!(f.app.main.get_state_title(), SAFE);
}

#[test]
fn a_new_version_without_a_disk() {
    let f = Fixture::configured(&[]);
    check_updated(&f, 0);
    assert_eq!(f.app.main.get_waiting(), "No backup yet");
    fs::create_dir(f.path("disks/ONE")).unwrap();
    f.wait_title(ONE);
}

fn check_updated(f: &Fixture, buttons: usize) {
    let shown = Rc::new(Cell::new(false));
    let is_shown = shown.clone();
    f.app.show_updated(move || is_shown.set(true));
    assert!(!shown.get());
    f.app.tick();
    assert!(shown.get());
    // The first list of disks is not a disk that has just been connected.
    f.wait("the disks", |app| app.main.get_buttons().row_count() == buttons);
    std::thread::sleep(Duration::from_millis(50));
    f.app.tick();
    assert_eq!(f.app.main.get_state_title(), UP_TO_DATE);
    let sentence = format!("Version {} has just been installed.", env!("CARGO_PKG_VERSION"));
    assert_eq!(f.sentence(), sentence);
}
