//! A real program that replaces itself. This file is a program without the usual test harness: it
//! is copied to a folder, then plays both the previous and the new version.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use ptitbrun_backup::platform::InstanceLock;
use ptitbrun_backup::update::{Installer, clean_up, confirm, current_version};

const NAME: &str = "My backup.exe";

fn main() {
    let program = std::env::current_exe().unwrap();
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["replace", behavior] => replace(program, behavior),
        ["new", behavior] => new_version(&program, behavior),
        // Arguments of `cargo test` are ignored.
        _ => {
            for (behavior, installed) in
                [("confirms", true), ("exits", false), ("silent", false), ("not-a-program", false)]
            {
                check(&program, behavior, installed);
                println!("{behavior}: ok");
            }
            leftovers();
            protected_folder();
        }
    }
}

/// What the installed version does when the user asks for the update.
fn replace(program: PathBuf, behavior: &str) {
    let data_dir = program.parent().unwrap().join("data");
    let lock_path = data_dir.join("instance.lock");
    let mut content = fs::read(&program).unwrap();
    content.extend(b"new");
    if behavior == "not-a-program" {
        content = b"\0\0\0\0".to_vec();
    }
    let installer = Installer {
        arguments: ["new", behavior].map(OsString::from).into(),
        lock: Mutex::new(InstanceLock::acquire(&lock_path).unwrap()),
        patience: Duration::from_secs(if behavior == "silent" { 2 } else { 20 }),
        program,
        data_dir,
        lock_path: lock_path.clone(),
    };
    assert!(installer.lock.lock().unwrap().is_some());
    assert!(installer.is_folder_writable());
    let result = installer.install(&content, current_version());
    // After a failure, this version runs as before.
    assert_eq!(installer.lock.lock().unwrap().is_some(), result.is_err());
    std::process::exit(if result.is_ok() { 10 } else { 20 });
}

fn new_version(program: &Path, behavior: &str) {
    let data_dir = program.parent().unwrap().join("data");
    // The previous version must have released it.
    let _lock = InstanceLock::acquire(&data_dir.join("instance.lock")).unwrap().expect("lock");
    match behavior {
        "confirms" => {
            confirm(&data_dir).unwrap();
            clean_up(program.to_owned());
            std::thread::sleep(Duration::from_secs(2));
        }
        "silent" => std::thread::sleep(Duration::from_secs(60)),
        _ => {}
    }
}

fn check(program: &Path, behavior: &str, installed: bool) {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join(NAME);
    fs::create_dir(dir.path().join("data")).unwrap();
    fs::write(dir.path().join("data/config.toml"), "settings").unwrap();
    // Left by another update.
    fs::write(dir.path().join("data/updated"), "0.0.1").unwrap();
    fs::write(dir.path().join("My backup.old.exe"), "older").unwrap();
    fs::copy(program, &app).unwrap();
    let before = fs::read(&app).unwrap();

    let status = Command::new(&app).args(["replace", behavior]).status().unwrap();
    assert_eq!(status.code(), Some(if installed { 10 } else { 20 }), "{behavior}");
    let after = fs::read(&app).unwrap();
    assert_eq!(after.ends_with(b"new"), installed, "{behavior}");
    assert_eq!(after == before, !installed, "{behavior}");
    // The previous program is deleted by the new one.
    wait_only(dir.path(), &["My backup.exe", "data"]);
    wait_only(&dir.path().join("data"), &["config.toml", "instance.lock"]);
    assert_eq!(fs::read_to_string(dir.path().join("data/config.toml")).unwrap(), "settings");
}

fn wait_only(dir: &Path, expected: &[&str]) {
    let start = Instant::now();
    loop {
        let list = fs::read_dir(dir).unwrap();
        let mut names: Vec<_> =
            list.map(|item| item.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        if names == expected {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "{names:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn leftovers() {
    let dir = tempfile::tempdir().unwrap();
    for name in [NAME, "My backup.new.exe", "My backup.old.exe", "Other.old.exe"] {
        fs::write(dir.path().join(name), "").unwrap();
    }
    clean_up(dir.path().join(NAME));
    wait_only(dir.path(), &[NAME, "Other.old.exe"]);
}

fn protected_folder() {
    // A folder that does not exist cannot be written either, on any system.
    let dir = tempfile::tempdir().unwrap();
    let installer = Installer {
        program: dir.path().join("missing").join(NAME),
        data_dir: dir.path().to_owned(),
        arguments: Vec::new(),
        lock: Mutex::new(None),
        lock_path: dir.path().join("instance.lock"),
        patience: Duration::ZERO,
    };
    assert!(!installer.is_folder_writable());
    assert!(installer.install(b"program", current_version()).is_err());
}
