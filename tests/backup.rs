//! End-to-end tests of the engine on temporary folders. Each disk is a plain folder.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{DateTime, Local, TimeZone};
use ptitbrun_backup::engine::config::Folder;
use ptitbrun_backup::engine::report::{DiskReport, Failure, Reason};
use ptitbrun_backup::engine::run::{
    Decision, DiskSummary, Event, FolderSummary, Job, MassiveChange, Observer, Step, Target, run,
};
use ptitbrun_backup::engine::{ARCHIVE_DIR, BACKUP_DIR, CONFIG_FILE, TEMP_SUFFIX};
use tempfile::TempDir;

type StepHook<'a> = Box<dyn Fn(Step, &Path) + 'a>;

struct Probe<'a> {
    events: RefCell<Vec<Event>>,
    questions: RefCell<Vec<(String, Vec<MassiveChange>)>>,
    /// Whether to accept a massive change on a disk.
    answer: Box<dyn Fn(&str) -> bool + 'a>,
    summaries: RefCell<Vec<DiskSummary>>,
    decide: Box<dyn Fn(&DiskSummary) -> Decision + 'a>,
    on_step: StepHook<'a>,
}

impl Default for Probe<'_> {
    fn default() -> Self {
        Self {
            events: RefCell::default(),
            questions: RefCell::default(),
            answer: Box::new(|disk| panic!("unexpected question about {disk}")),
            summaries: RefCell::default(),
            decide: Box::new(|_| Decision::Start),
            on_step: Box::new(|_, _| {}),
        }
    }
}

impl Observer for Probe<'_> {
    fn event(&self, event: Event) {
        self.events.borrow_mut().push(event);
    }
    fn confirm(&self, disk: &str, changes: &[MassiveChange]) -> bool {
        let copying = |e: &Event| matches!(e, Event::DiskStarted { .. });
        assert!(!self.events.borrow().iter().any(copying), "asked after the first copy");
        self.questions.borrow_mut().push((disk.to_owned(), changes.to_vec()));
        (self.answer)(disk)
    }
    fn review(&self, disks: &[DiskSummary]) -> Vec<Decision> {
        assert_eq!(*self.events.borrow(), [Event::Analyzing], "asked after the first copy");
        self.summaries.borrow_mut().extend_from_slice(disks);
        disks.iter().map(|disk| (self.decide)(disk)).collect()
    }
    fn step(&self, step: Step, source: &Path) {
        (self.on_step)(step, source);
    }
}

/// A PC with one folder, `Documents`, and two disks.
struct Setup {
    dir: TempDir,
    job: Job,
    now: Cell<DateTime<Local>>,
    cancel: AtomicBool,
}

impl Setup {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let docs = dir.path().join("pc").join("Documents");
        fs::create_dir_all(&docs).unwrap();
        let targets = ["one", "two"].map(|name| {
            let root = dir.path().join(name);
            fs::create_dir(&root).unwrap();
            Target {
                volume_id: format!("id-{name}"),
                name: name.to_owned(),
                root,
                free_bytes: 1 << 40,
            }
        });
        let job = Job {
            folders: vec![Folder { source: docs, destination: "Documents".into() }],
            retention_days: 180,
            config_text: "settings".into(),
            targets: targets.into(),
        };
        let now = Cell::new(Local.with_ymd_and_hms(2026, 12, 31, 14, 30, 0).unwrap());
        Self { dir, job, now, cancel: AtomicBool::new(false) }
    }

    fn with_one_disk() -> Self {
        let mut setup = Self::new();
        setup.job.targets.truncate(1);
        setup
    }

    fn doc(&self, name: &str) -> PathBuf {
        self.job.folders[0].source.join(name)
    }

    fn write(&self, name: &str, content: &str) {
        let path = self.doc(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn backup_dir(&self, disk: &str) -> PathBuf {
        self.dir.path().join(disk).join(BACKUP_DIR)
    }

    fn copy(&self, disk: &str) -> BTreeMap<String, String> {
        content(&self.backup_dir(disk).join("Documents"))
    }

    fn archive(&self, disk: &str) -> BTreeMap<String, String> {
        content(&self.backup_dir(disk).join(ARCHIVE_DIR))
    }

    fn source(&self) -> BTreeMap<String, String> {
        content(&self.job.folders[0].source)
    }

    fn run_with(&self, probe: &Probe) -> Vec<DiskReport> {
        run(&self.job, &|| self.now.get(), &self.cancel, probe)
    }

    fn run(&self) -> Vec<DiskReport> {
        self.run_with(&Probe::default())
    }

    fn run_ok(&self) -> Vec<DiskReport> {
        let reports = self.run();
        assert!(reports.iter().all(DiskReport::is_success), "{reports:#?}");
        reports
    }

    fn next_day(&self) {
        self.now.set(self.now.get() + chrono::Duration::days(1));
    }
}

/// Every file with its content, and every folder with a trailing `/`.
fn content(root: &Path) -> BTreeMap<String, String> {
    fn visit(root: &Path, dir: &Path, result: &mut BTreeMap<String, String>) {
        let Ok(list) = fs::read_dir(dir) else { return };
        for item in list.map(Result::unwrap) {
            let path = item.path();
            let name = path.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/");
            if item.file_type().unwrap().is_dir() {
                result.insert(format!("{name}/"), String::new());
                visit(root, &path, result);
            } else {
                result.insert(name, fs::read_to_string(&path).unwrap_or_default());
            }
        }
    }
    let mut result = BTreeMap::new();
    visit(root, root, &mut result);
    result
}

#[test]
fn first_backup_copies_everything_to_both_disks() {
    let setup = Setup::new();
    setup.write("a.txt", "hello");
    setup.write("sub/deep/b.txt", "world");
    setup.write("zero.txt", "");
    fs::create_dir(setup.doc("empty")).unwrap();
    let before = setup.source();
    let probe = Probe::default();
    let reports = setup.run_with(&probe);

    assert!(reports.iter().all(DiskReport::is_success));
    assert_eq!(reports.len(), 2);
    for disk in ["one", "two"] {
        assert_eq!(setup.copy(disk), before);
        assert!(setup.archive(disk).is_empty());
        let config = setup.backup_dir(disk).join(CONFIG_FILE);
        assert_eq!(fs::read_to_string(config).unwrap(), "settings");
    }
    assert_eq!(setup.source(), before);

    let events = probe.events.borrow();
    assert_eq!(events[0], Event::Analyzing);
    assert_eq!(events.last(), Some(&Event::Progress { done: 20, total: 20 }));
    let mut last = 0;
    for event in events.iter() {
        if let Event::Progress { done, total } = event {
            assert!(*done >= last && done <= total, "progress went from {last} to {done}");
            last = *done;
        }
    }
}

#[test]
fn nothing_is_touched_when_nothing_changed() {
    let setup = Setup::new();
    setup.write("a.txt", "hello");
    setup.run_ok();
    setup.next_day();
    for report in setup.run_ok() {
        assert_eq!((report.copied_files, report.archived_files), (0, 0));
    }
    assert!(setup.archive("one").is_empty());
}

#[test]
fn modified_file_is_replaced_and_archived() {
    let setup = Setup::with_one_disk();
    setup.write("sub/quote.docx", "v1");
    setup.write("other.txt", "same");
    setup.run_ok();
    setup.write("sub/quote.docx", "version 2");
    let reports = setup.run_ok();
    assert_eq!((reports[0].copied_files, reports[0].archived_files), (1, 1));
    assert_eq!(setup.copy("one"), setup.source());
    assert_eq!(setup.archive("one")["2026-12-31_1430/Documents/sub/quote.docx"], "v1");
}

#[test]
fn deleted_file_and_folder_go_to_the_archive() {
    let setup = Setup::with_one_disk();
    setup.write("keep.txt", "k");
    setup.write("old/a.txt", "a");
    setup.run_ok();
    fs::remove_dir_all(setup.doc("old")).unwrap();
    setup.run_ok();
    assert_eq!(setup.copy("one"), setup.source());
    assert_eq!(setup.archive("one")["2026-12-31_1430/Documents/old/a.txt"], "a");
}

#[test]
fn two_backups_within_a_minute_keep_both_versions() {
    let setup = Setup::with_one_disk();
    for version in ["1", "22", "333"] {
        setup.write("a.txt", version);
        setup.run_ok();
    }
    let archive = setup.archive("one");
    assert_eq!(archive["2026-12-31_1430/Documents/a.txt"], "1");
    assert_eq!(archive["2026-12-31_1430_2/Documents/a.txt"], "22");
}

#[test]
fn file_replaced_by_a_folder_and_back() {
    let setup = Setup::with_one_disk();
    setup.write("x", "file");
    setup.write("keep.txt", "k");
    setup.run_ok();
    fs::remove_file(setup.doc("x")).unwrap();
    setup.write("x/inside.txt", "in");
    setup.run_ok();
    assert_eq!(setup.copy("one"), setup.source());
    fs::remove_dir_all(setup.doc("x")).unwrap();
    setup.write("x", "file again");
    setup.run_ok();
    assert_eq!(setup.copy("one"), setup.source());
    let archive = setup.archive("one");
    assert_eq!(archive["2026-12-31_1430/Documents/x"], "file");
    assert_eq!(archive["2026-12-31_1430_2/Documents/x/inside.txt"], "in");
}

#[test]
fn file_modified_on_the_disk_never_comes_back_to_the_pc() {
    let setup = Setup::with_one_disk();
    setup.write("a.txt", "pc");
    setup.run_ok();
    fs::write(setup.backup_dir("one").join("Documents/a.txt"), "changed on disk").unwrap();
    setup.run_ok();
    assert_eq!(setup.source()["a.txt"], "pc");
    assert_eq!(setup.copy("one"), setup.source());
}

#[test]
fn late_disk_catches_up() {
    let mut setup = Setup::new();
    setup.write("a.txt", "1");
    setup.run_ok();
    let second = setup.job.targets.pop().unwrap();
    setup.write("a.txt", "22");
    setup.write("b.txt", "b");
    setup.next_day();
    setup.run_ok();
    assert_ne!(setup.copy("two"), setup.source());
    setup.job.targets.push(second);
    let reports = setup.run_ok();
    assert_eq!(reports[0].copied_files, 0);
    assert_eq!(reports[1].copied_files, 2);
    assert_eq!(setup.copy("two"), setup.source());
}

/// Killing the application at any step must lose nothing, and the next backup must finish.
#[test]
fn interruption_at_each_step_then_resume() {
    for step in [Step::Write, Step::Archive, Step::Rename] {
        let setup = Setup::with_one_disk();
        setup.write("a.txt", "old");
        setup.run_ok();
        setup.write("a.txt", "new version");
        setup.next_day();
        let probe = Probe {
            on_step: Box::new(move |s, _| assert!(s != step, "simulated power cut")),
            ..Probe::default()
        };
        assert!(catch_unwind(AssertUnwindSafe(|| setup.run_with(&probe))).is_err());

        let copy = setup.copy("one");
        assert!(copy.contains_key(&format!("a.txt{TEMP_SUFFIX}")), "{step:?}");
        let archived = setup.archive("one");
        if step == Step::Rename {
            assert!(!copy.contains_key("a.txt"));
            assert_eq!(archived["2027-01-01_1430/Documents/a.txt"], "old");
        } else {
            assert_eq!(copy["a.txt"], "old", "{step:?}");
        }

        setup.run_ok();
        assert_eq!(setup.copy("one"), setup.source(), "{step:?}");
        assert!(setup.archive("one").values().any(|v| v == "old"), "{step:?}");
    }
}

#[test]
fn cancelling_during_a_copy_leaves_no_partial_file() {
    let setup = Setup::new();
    setup.write("a.bin", &"x".repeat(5 * 1024 * 1024));
    let blocks = Cell::new(0);
    let probe = Probe {
        on_step: Box::new(|step, _| {
            blocks.set(blocks.get() + 1);
            if step == Step::Write && blocks.get() == 3 {
                setup.cancel.store(true, Ordering::Relaxed);
            }
        }),
        ..Probe::default()
    };
    let reports = setup.run_with(&probe);
    assert!(reports.iter().all(|r| r.failure == Some(Failure::Cancelled)));
    assert!(setup.copy("one").is_empty());
    assert!(!setup.backup_dir("two").exists());
    let completed = |e: &Event| matches!(e, Event::DiskCompleted { .. });
    assert!(!probe.events.borrow().iter().any(completed));
}

#[test]
fn interrupted_backup_purges_nothing() {
    let setup = Setup::with_one_disk();
    let expired = setup.backup_dir("one").join(ARCHIVE_DIR).join("2020-01-01_0900");
    fs::create_dir_all(&expired).unwrap();
    setup.write("a.txt", "a");
    let probe = Probe {
        on_step: Box::new(|_, _| setup.cancel.store(true, Ordering::Relaxed)),
        ..Probe::default()
    };
    setup.run_with(&probe);
    assert!(expired.exists());
    setup.cancel.store(false, Ordering::Relaxed);
    setup.run_ok();
    assert!(!expired.exists());
}

#[cfg(unix)]
#[test]
fn unreadable_file_keeps_its_previous_copy() {
    use std::os::unix::fs::PermissionsExt;
    let setup = Setup::with_one_disk();
    setup.write("locked.txt", "old");
    setup.write("z.txt", "z");
    setup.run_ok();
    setup.write("locked.txt", "newer");
    setup.write("z.txt", "zz");
    fs::set_permissions(setup.doc("locked.txt"), fs::Permissions::from_mode(0o000)).unwrap();
    let report = setup.run().remove(0);
    assert_eq!(report.failure, None);
    assert_eq!(report.issues.len(), 1);
    assert_eq!(report.issues[0].path, setup.doc("locked.txt"));
    assert_eq!(report.issues[0].reason, Reason::AccessDenied);
    let copy = setup.copy("one");
    assert_eq!((copy["locked.txt"].as_str(), copy["z.txt"].as_str()), ("old", "zz"));
    assert_eq!(copy.len(), 2);
}

/// Opened without any sharing, as some applications do.
#[cfg(windows)]
#[test]
fn locked_file_keeps_its_previous_copy() {
    use std::os::windows::fs::OpenOptionsExt;
    let setup = Setup::with_one_disk();
    setup.write("locked.txt", "old");
    setup.write("z.txt", "z");
    setup.run_ok();
    setup.write("locked.txt", "newer");
    setup.write("z.txt", "zz");
    let lock = fs::OpenOptions::new().read(true).share_mode(0).open(setup.doc("locked.txt"));
    let report = setup.run().remove(0);
    drop(lock);
    assert_eq!(report.issues.len(), 1);
    assert_eq!(report.issues[0].path, setup.doc("locked.txt"));
    assert_eq!(report.issues[0].reason, Reason::Locked);
    let copy = setup.copy("one");
    assert_eq!((copy["locked.txt"].as_str(), copy["z.txt"].as_str()), ("old", "zz"));
}

#[cfg(unix)]
#[test]
fn unreadable_subfolder_keeps_its_copy() {
    use std::os::unix::fs::PermissionsExt;
    let setup = Setup::with_one_disk();
    setup.write("sub/a.txt", "a");
    setup.write("b.txt", "b");
    setup.run_ok();
    fs::set_permissions(setup.doc("sub"), fs::Permissions::from_mode(0o000)).unwrap();
    let report = setup.run().remove(0);
    fs::set_permissions(setup.doc("sub"), fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(report.issues.len(), 1);
    assert_eq!(setup.copy("one"), setup.source());
    assert!(setup.archive("one").is_empty());
}

#[test]
fn file_changing_during_its_copy_is_reported() {
    let setup = Setup::with_one_disk();
    setup.write("a.txt", "old");
    setup.run_ok();
    setup.write("a.txt", "newer");
    let probe = Probe {
        on_step: Box::new(|_, path| fs::write(path, "changed again").unwrap()),
        ..Probe::default()
    };
    let report = setup.run_with(&probe).remove(0);
    assert_eq!(report.issues[0].reason, Reason::ChangedDuringCopy);
    assert_eq!(setup.copy("one")["a.txt"], "old");
    assert_eq!(setup.copy("one").len(), 1);
}

#[test]
fn file_disappearing_after_the_analysis_is_ignored() {
    let setup = Setup::new();
    setup.write("a.txt", "a");
    setup.write("b.txt", "b");
    let doomed = setup.doc("b.txt");
    let probe = Probe {
        on_step: Box::new(|_, path| {
            if path.ends_with("a.txt") {
                let _ = fs::remove_file(&doomed);
            }
        }),
        ..Probe::default()
    };
    let reports = setup.run_with(&probe);
    assert!(reports.iter().all(DiskReport::is_success), "{reports:#?}");
    assert_eq!(setup.copy("one"), setup.source());
    assert_eq!(setup.copy("two"), setup.source());
}

#[test]
fn missing_folder_is_reported_and_its_copy_kept() {
    let mut setup = Setup::with_one_disk();
    let photos = setup.dir.path().join("pc/Photos");
    fs::create_dir(&photos).unwrap();
    fs::write(photos.join("p.jpg"), "p").unwrap();
    setup.job.folders.push(Folder { source: photos.clone(), destination: "Photos".into() });
    setup.write("a.txt", "a");
    setup.run_ok();
    fs::rename(&photos, setup.dir.path().join("pc/Moved")).unwrap();
    setup.write("a.txt", "aa");
    let report = setup.run().remove(0);
    assert_eq!(report.failure, None);
    assert_eq!(report.missing_folders, [photos]);
    assert!(!report.is_success());
    assert_eq!(setup.copy("one")["a.txt"], "aa");
    assert!(setup.backup_dir("one").join("Photos/p.jpg").exists());
}

#[test]
fn backup_without_any_existing_folder_does_not_count() {
    let setup = Setup::with_one_disk();
    fs::remove_dir(&setup.job.folders[0].source).unwrap();
    let report = setup.run().remove(0);
    assert_eq!(report.failure, Some(Failure::NoFolderFound));
    assert!(!setup.backup_dir("one").exists());
}

#[test]
fn refused_massive_change_only_skips_that_disk() {
    let setup = Setup::new();
    for n in 0..60 {
        setup.write(&format!("f{n}"), "1");
    }
    setup.run_ok();
    for n in 0..60 {
        setup.write(&format!("f{n}"), "encrypted");
    }
    let before = content(&setup.backup_dir("one"));
    let probe = Probe { answer: Box::new(|disk| disk == "two"), ..Probe::default() };
    let reports = setup.run_with(&probe);
    assert_eq!(probe.questions.borrow().len(), 2);
    let change = &probe.questions.borrow()[0].1[0];
    assert_eq!((change.affected_files, change.existing_files), (60, 60));

    assert_eq!(reports[0].failure, Some(Failure::Refused));
    assert_eq!(content(&setup.backup_dir("one")), before);
    assert!(reports[1].is_success());
    assert_eq!(setup.copy("two"), setup.source());
    assert_eq!(setup.archive("two").values().filter(|v| *v == "1").count(), 60);
}

#[test]
fn emptied_folder_requires_confirmation() {
    let setup = Setup::with_one_disk();
    setup.write("only.txt", "precious");
    setup.run_ok();
    fs::remove_file(setup.doc("only.txt")).unwrap();
    let probe = Probe { answer: Box::new(|_| false), ..Probe::default() };
    assert_eq!(setup.run_with(&probe)[0].failure, Some(Failure::Refused));
    assert!(probe.questions.borrow()[0].1[0].source_emptied);
    assert_eq!(setup.copy("one")["only.txt"], "precious");
}

#[test]
fn cancelling_at_the_first_question_asks_nothing_more() {
    let setup = Setup::new();
    setup.write("only.txt", "precious");
    setup.run_ok();
    fs::remove_file(setup.doc("only.txt")).unwrap();
    let answer = |_: &str| {
        setup.cancel.store(true, Ordering::Relaxed);
        false
    };
    let probe = Probe { answer: Box::new(answer), ..Probe::default() };
    let reports = setup.run_with(&probe);
    assert_eq!(probe.questions.borrow().len(), 1);
    assert!(reports.iter().all(|r| r.failure == Some(Failure::Cancelled)));
}

#[test]
fn full_disk_is_not_modified_and_the_other_is_backed_up() {
    let mut setup = Setup::new();
    setup.write("a.txt", "0123456789");
    setup.job.targets[0].free_bytes = 9;
    setup.job.targets[1].free_bytes = 10;
    let reports = setup.run();
    assert_eq!(reports[0].failure, Some(Failure::NotEnoughSpace { missing_bytes: 1 }));
    assert!(!setup.backup_dir("one").exists());
    assert!(reports[1].is_success());
}

#[test]
fn losing_the_first_disk_does_not_prevent_the_second() {
    let setup = Setup::new();
    setup.write("a.txt", "a");
    setup.write("b.txt", "b");
    let disk = setup.dir.path().join("one");
    let probe = Probe {
        on_step: Box::new(|step, _| {
            if step == Step::Archive && disk.exists() {
                fs::remove_dir_all(&disk).unwrap();
            }
        }),
        ..Probe::default()
    };
    let reports = setup.run_with(&probe);
    assert_eq!(reports[0].failure, Some(Failure::DiskLost));
    assert!(reports[1].is_success());
    assert_eq!(setup.copy("two"), setup.source());
    let completed: Vec<_> = probe
        .events
        .borrow()
        .iter()
        .filter_map(|e| match e {
            Event::DiskCompleted { volume_id, .. } => Some(volume_id.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(completed, ["id-two"]);
}

#[cfg(unix)]
#[test]
fn links_are_mentioned_without_being_an_error() {
    let setup = Setup::with_one_disk();
    setup.write("a.txt", "a");
    std::os::unix::fs::symlink(setup.dir.path(), setup.doc("loop")).unwrap();
    let report = setup.run_ok().remove(0);
    assert_eq!(report.links, [setup.doc("loop")]);
    assert_eq!(setup.copy("one").len(), 1);
}

#[test]
fn folder_located_on_the_target_is_never_copied_onto_it() {
    let mut setup = Setup::with_one_disk();
    let on_disk = setup.dir.path().join("one/Stuff");
    fs::create_dir(&on_disk).unwrap();
    setup.write("a.txt", "a");
    setup.job.folders.push(Folder { source: on_disk.clone(), destination: "Stuff".into() });
    assert_eq!(setup.run()[0].missing_folders, [on_disk]);
}

/// Paths longer than 260 characters, both for the copy and for the archive.
#[test]
fn very_long_paths() {
    use ptitbrun_backup::engine::fsutil::extended;
    let setup = Setup::with_one_disk();
    let relative = ["a-folder-with-a-rather-long-name-to-go-past-the-limit"; 6].join("/");
    let file = extended(&setup.doc("")).join(PathBuf::from_iter(relative.split('/'))).join("f.txt");
    assert!(file.as_os_str().len() > 300);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "old").unwrap();
    setup.run_ok();
    fs::write(&file, "newer").unwrap();
    setup.run_ok();
    let base = extended(&setup.backup_dir("one"));
    let inside = |dir: PathBuf| {
        fs::read_to_string(dir.join(PathBuf::from_iter(relative.split('/'))).join("f.txt")).unwrap()
    };
    assert_eq!(inside(base.join("Documents")), "newer");
    assert_eq!(inside(base.join(ARCHIVE_DIR).join("2026-12-31_1430").join("Documents")), "old");
}

#[test]
fn each_disk_announces_its_number_of_files() {
    let setup = Setup::new();
    let docs = setup.dir.path().join("pc/Documents");
    fs::write(docs.join("a.txt"), "a").unwrap();
    fs::write(docs.join("b.txt"), "b").unwrap();
    // The second disk already has one of them.
    let copy = setup.dir.path().join("two/PtitBrunBackup/Documents");
    fs::create_dir_all(&copy).unwrap();
    fs::copy(docs.join("a.txt"), copy.join("a.txt")).unwrap();
    let modified = fs::metadata(docs.join("a.txt")).unwrap().modified().unwrap();
    fs::File::options()
        .write(true)
        .open(copy.join("a.txt"))
        .unwrap()
        .set_modified(modified)
        .unwrap();

    let probe = Probe::default();
    run(&setup.job, &|| setup.now.get(), &setup.cancel, &probe);
    let events = probe.events.borrow();
    let started: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::DiskStarted { name, files } => Some((name.as_str(), *files)),
            _ => None,
        })
        .collect();
    assert_eq!(started, [("one", 2), ("two", 1)]);
}

#[test]
fn review_counts_files_for_each_folder_and_disk() {
    let mut setup = Setup::new();
    let photos = setup.dir.path().join("pc/Photos");
    fs::create_dir(&photos).unwrap();
    setup.job.folders.push(Folder { source: photos.clone(), destination: "Photos".into() });
    for name in ["same", "changed", "deleted 1", "deleted 2"] {
        setup.write(name, "1");
    }
    let second = setup.job.targets.pop().unwrap();
    setup.run_ok();
    setup.job.targets.push(second);
    setup.write("changed", "22");
    setup.write("sub/new", "333");
    fs::remove_file(setup.doc("deleted 1")).unwrap();
    fs::remove_file(setup.doc("deleted 2")).unwrap();
    let probe = Probe::default();
    setup.run_with(&probe);

    let summaries = probe.summaries.borrow();
    let docs = setup.job.folders[0].source.clone();
    let counts = |folder: &PathBuf, new_files, changed_files, deleted_files, bytes| FolderSummary {
        folder: folder.clone(),
        new_files,
        changed_files,
        deleted_files,
        bytes,
    };
    assert_eq!(summaries[0].folders, [counts(&docs, 1, 1, 2, 5), counts(&photos, 0, 0, 0, 0)]);
    assert_eq!(summaries[1].folders, [counts(&docs, 3, 0, 0, 6), counts(&photos, 0, 0, 0, 0)]);
    let first = &summaries[0];
    assert_eq!((first.name.as_str(), first.volume_id.as_str()), ("one", "id-one"));
    assert_eq!((first.files_to_copy(), first.deleted_files(), first.bytes()), (2, 2, 5));
    assert!(!first.is_up_to_date() && first.folders[1].is_up_to_date());
}

#[test]
fn nothing_is_written_before_or_without_the_decision() {
    let setup = Setup::new();
    setup.write("a.txt", "a");
    let decide = |disk: &DiskSummary| {
        assert!(!setup.backup_dir("one").exists() && !setup.backup_dir("two").exists());
        if disk.name == "one" { Decision::Cancel } else { Decision::DiskLost }
    };
    let probe = Probe { decide: Box::new(decide), ..Probe::default() };
    let reports = setup.run_with(&probe);
    assert_eq!(reports[0].failure, Some(Failure::Cancelled));
    assert_eq!(reports[1].failure, Some(Failure::DiskLost));
    assert!(!setup.backup_dir("one").exists() && !setup.backup_dir("two").exists());
}

#[test]
fn only_disks_that_can_be_backed_up_are_reviewed() {
    let mut setup = Setup::new();
    setup.write("a.txt", "0123456789");
    setup.job.targets[0].free_bytes = 9;
    let probe = Probe::default();
    let reports = setup.run_with(&probe);
    let names: Vec<_> = probe.summaries.borrow().iter().map(|d| d.name.clone()).collect();
    assert_eq!(names, ["two"]);
    assert_eq!(reports[0].failure, Some(Failure::NotEnoughSpace { missing_bytes: 1 }));
    assert!(reports[1].is_success());
}

/// The user may take a long time to decide.
#[test]
fn files_changed_during_the_review() {
    let setup = Setup::with_one_disk();
    setup.write("deleted.txt", "old");
    setup.run_ok();
    for name in ["changed.txt", "deleted.txt"] {
        setup.write(name, "version 2");
    }
    let decide = |_: &DiskSummary| {
        setup.write("changed.txt", "a longer version 3");
        setup.write("added.txt", "too late");
        fs::remove_file(setup.doc("deleted.txt")).unwrap();
        Decision::Start
    };
    let probe = Probe { decide: Box::new(decide), ..Probe::default() };
    let reports = setup.run_with(&probe);
    assert!(reports[0].is_success(), "{reports:#?}");
    let copy = setup.copy("one");
    assert_eq!(copy["changed.txt"], "a longer version 3");
    assert_eq!(copy["deleted.txt"], "old");
    assert!(!copy.contains_key("added.txt"));
    setup.run_ok();
    assert_eq!(setup.copy("one"), setup.source());
}

#[test]
fn disk_unplugged_during_the_review() {
    let setup = Setup::new();
    setup.write("a.txt", "a");
    // As on Windows, where nothing can be created under a missing drive.
    let root = setup.dir.path().join("one");
    let decide = |_: &DiskSummary| {
        if root.is_dir() {
            fs::remove_dir(&root).unwrap();
            fs::write(&root, "").unwrap();
        }
        Decision::Start
    };
    let probe = Probe { decide: Box::new(decide), ..Probe::default() };
    let reports = setup.run_with(&probe);
    assert_eq!(reports[0].failure, Some(Failure::DiskLost));
    assert!(reports[1].is_success());
}

#[test]
fn folder_disappearing_during_the_review_is_never_a_success() {
    let mut setup = Setup::with_one_disk();
    let photos = setup.dir.path().join("pc/Photos");
    fs::create_dir(&photos).unwrap();
    for name in ["old.jpg", "p.jpg"] {
        fs::write(photos.join(name), "p").unwrap();
    }
    setup.job.folders.push(Folder { source: photos.clone(), destination: "Photos".into() });
    setup.write("a.txt", "a");
    setup.run_ok();
    setup.write("a.txt", "aa");
    fs::write(photos.join("new.jpg"), "new").unwrap();
    fs::remove_file(photos.join("old.jpg")).unwrap();
    let moved = setup.dir.path().join("pc/Moved");
    let decide = |_: &DiskSummary| {
        fs::rename(&photos, &moved).unwrap();
        Decision::Start
    };
    let probe = Probe { decide: Box::new(decide), ..Probe::default() };
    let report = setup.run_with(&probe).remove(0);
    assert_eq!((report.failure, report.copied_files), (None, 1));
    assert_eq!(report.missing_folders, std::slice::from_ref(&photos));
    // Not even the deletions seen before are applied.
    assert!(setup.backup_dir("one").join("Photos/old.jpg").exists());
    assert_eq!(probe.events.borrow().last(), Some(&Event::Progress { done: 5, total: 5 }));
}

#[test]
fn folder_disappearing_during_its_copy_is_reported_once() {
    let setup = Setup::with_one_disk();
    for name in ["a.txt", "b.txt", "c.txt"] {
        setup.write(name, "text");
    }
    let docs = setup.job.folders[0].source.clone();
    let moved = setup.dir.path().join("pc/Moved");
    let on_step = |step, _: &Path| {
        if step == Step::Rename {
            let _ = fs::rename(&docs, &moved);
        }
    };
    let probe = Probe { on_step: Box::new(on_step), ..Probe::default() };
    let report = setup.run_with(&probe).remove(0);
    assert_eq!((report.failure, report.copied_files), (None, 1));
    assert_eq!(report.missing_folders, std::slice::from_ref(&docs));
    assert!(report.issues.is_empty());
}

#[test]
fn losing_the_only_folder_during_the_review_does_not_count() {
    let setup = Setup::with_one_disk();
    setup.write("a.txt", "a");
    let decide = |_: &DiskSummary| {
        fs::remove_dir_all(&setup.job.folders[0].source).unwrap();
        Decision::Start
    };
    let probe = Probe { decide: Box::new(decide), ..Probe::default() };
    assert_eq!(setup.run_with(&probe)[0].failure, Some(Failure::NoFolderFound));
    let completed = |e: &Event| matches!(e, Event::DiskCompleted { .. });
    assert!(!probe.events.borrow().iter().any(completed));
}
