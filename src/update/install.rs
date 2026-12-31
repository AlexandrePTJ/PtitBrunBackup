//! Replacement of the running program. Windows does not allow overwriting it, but allows renaming
//! it. The previous version stays until the new one has started, and comes back otherwise.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use super::Version;
use crate::engine::fsutil::write_atomic;
use crate::platform::InstanceLock;

/// Written by the new version in the data folder once its window is shown.
const CONFIRMATION: &str = "updated";
const POLLING: Duration = Duration::from_millis(50);

pub struct Installer {
    /// The running program, whatever its name.
    pub program: PathBuf,
    /// Folder of the settings, shared with the new version.
    pub data_dir: PathBuf,
    /// Arguments of the new version.
    pub arguments: Vec<OsString>,
    /// Given up while the new version starts, because it needs it.
    pub lock: Mutex<Option<InstanceLock>>,
    pub lock_path: PathBuf,
    /// Time given to the new version to show its window.
    pub patience: Duration,
}

impl Installer {
    /// Whether the user can modify the folder of the program.
    pub fn is_folder_writable(&self) -> bool {
        let path = beside(&self.program, "new");
        let is_writable = File::create(&path).is_ok();
        let _ = fs::remove_file(path);
        is_writable
    }

    /// Replaces the program, starts it and waits until it confirms that it works. In case of an
    /// error, the previous version is back in its place.
    pub fn install(&self, program: &[u8], version: Version) -> io::Result<()> {
        let new = beside(&self.program, "new");
        let old = beside(&self.program, "old");
        let result = write_program(&new, program, &self.program)
            .and_then(|()| remove_if_exists(&old))
            .and_then(|()| self.swap(&new, &old));
        if let Err(e) = result {
            let _ = fs::remove_file(new);
            return Err(e);
        }
        let started = self.start(version);
        if started.is_err() {
            // A running program can be renamed, but not deleted.
            retry(|| fs::rename(&self.program, &new))?;
            retry(|| fs::rename(&old, &self.program))?;
            // The next launch does it otherwise.
            let _ = retry(|| fs::remove_file(&new));
        }
        started
    }

    fn swap(&self, new: &Path, old: &Path) -> io::Result<()> {
        retry(|| fs::rename(&self.program, old))?;
        retry(|| fs::rename(new, &self.program)).inspect_err(|_| {
            let _ = retry(|| fs::rename(old, &self.program));
        })
    }

    fn start(&self, version: Version) -> io::Result<()> {
        let confirmation = self.data_dir.join(CONFIRMATION);
        remove_if_exists(&confirmation)?;
        drop(self.lock.lock().unwrap().take());
        let result = retry(|| Command::new(&self.program).args(&self.arguments).spawn())
            .and_then(|child| self.wait_confirmation(child, &confirmation, version));
        let _ = fs::remove_file(&confirmation);
        if result.is_err() {
            // This version keeps running. The lock can only be taken if someone started another
            // one in the meantime.
            *self.lock.lock().unwrap() = InstanceLock::acquire(&self.lock_path).ok().flatten();
        }
        result
    }

    fn wait_confirmation(&self, mut child: Child, path: &Path, version: Version) -> io::Result<()> {
        let start = Instant::now();
        let is_confirmed =
            || fs::read_to_string(path).is_ok_and(|content| content == version.to_string());
        loop {
            // In this order, since it may confirm just before it ends.
            let has_exited = child.try_wait()?.is_some();
            if is_confirmed() {
                return Ok(());
            }
            if has_exited {
                return Err(io::Error::other("the new version has ended"));
            }
            if start.elapsed() > self.patience {
                child.kill()?;
                child.wait()?;
                return Err(io::ErrorKind::TimedOut.into());
            }
            thread::sleep(POLLING);
        }
    }
}

/// Tells the previous version that this one works.
pub fn confirm(data_dir: &Path) -> io::Result<()> {
    write_atomic(&data_dir.join(CONFIRMATION), &super::current_version().to_string())
}

/// Deletes what an update left, without blocking: the previous version may still be closing.
pub fn clean_up(program: PathBuf) {
    thread::spawn(move || {
        for kind in ["new", "old"] {
            let path = beside(&program, kind);
            let _ = retry(|| remove_if_exists(&path));
        }
    });
}

/// `app.exe` gives `app.new.exe`.
fn beside(program: &Path, kind: &str) -> PathBuf {
    match program.extension() {
        Some(extension) => {
            let mut name = OsString::from(kind);
            name.push(".");
            name.push(extension);
            program.with_extension(name)
        }
        None => program.with_extension(kind),
    }
}

fn write_program(path: &Path, content: &[u8], current: &Path) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(content)?;
    // The execution right, outside Windows.
    file.set_permissions(fs::metadata(current)?.permissions())?;
    file.sync_all()
}

fn remove_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// An antivirus may hold a new file for a moment.
fn retry<T>(action: impl Fn() -> io::Result<T>) -> io::Result<T> {
    for _ in 0..20 {
        if let Ok(value) = action() {
            return Ok(value);
        }
        thread::sleep(Duration::from_millis(150));
    }
    action()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_beside_the_program() {
        let name = |program: &str, kind| beside(Path::new(program), kind).display().to_string();
        assert_eq!(name("app.exe", "new"), "app.new.exe");
        assert_eq!(name("Backup of mum v1.2.exe", "old"), "Backup of mum v1.2.old.exe");
        assert_eq!(name("app", "old"), "app.old");
    }
}
