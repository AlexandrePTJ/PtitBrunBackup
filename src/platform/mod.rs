//! What depends on the operating system: disks, display language and single instance.

use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::engine::config::{Disk, LanguageChoice};

pub mod fake;
pub mod simulated;
#[cfg(windows)]
pub mod windows;

/// A connected external volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
    /// Identifier that does not depend on the port nor on the drive letter.
    pub id: String,
    pub name: String,
    /// Drive letter with its colon, such as `E:`.
    pub letter: String,
    pub root: PathBuf,
    pub free_bytes: u64,
}

pub trait Platform: Send + Sync {
    /// External volumes currently connected. May take time if a disk is asleep.
    fn external_volumes(&self) -> Vec<Volume>;
    /// Language tag of the system interface, such as `fr-FR`.
    fn display_language(&self) -> Option<String>;
    /// Whether the user asked the system to turn animations off.
    fn reduced_motion(&self) -> bool {
        false
    }
    /// Prevents the PC from going to sleep by itself, until called with `false`. Both calls must
    /// come from the same thread.
    fn keep_awake(&self, _awake: bool) {}
    /// Time a backup must take at least, to see its progress in a simulation.
    fn simulated_duration(&self) -> Option<Duration> {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    English,
    French,
}

impl Language {
    /// Applies the choice of the user, given the language of the system.
    pub fn resolve(choice: LanguageChoice, display_language: Option<&str>) -> Self {
        match choice {
            LanguageChoice::En => Self::English,
            LanguageChoice::Fr => Self::French,
            LanguageChoice::Auto => {
                let tag = display_language.unwrap_or_default();
                let primary = tag.split(['-', '_', '.']).next().unwrap_or_default();
                if primary.eq_ignore_ascii_case("fr") { Self::French } else { Self::English }
            }
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::French => "fr",
        }
    }
}

/// Situation of an authorized disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiskStatus {
    NotConnected,
    Connected(Volume),
    /// Several connected volumes have this identifier: none can be trusted.
    Duplicate,
}

pub fn disk_status(disk: &Disk, volumes: &[Volume]) -> DiskStatus {
    let mut matching = volumes.iter().filter(|v| v.id == disk.volume_id);
    match (matching.next(), matching.next()) {
        (None, _) => DiskStatus::NotConnected,
        (Some(volume), None) => DiskStatus::Connected(volume.clone()),
        (Some(_), Some(_)) => DiskStatus::Duplicate,
    }
}

/// Held while the application runs, to prevent a second one from starting.
pub struct InstanceLock(#[allow(dead_code)] File);

impl InstanceLock {
    /// Returns `None` if another instance is running. The system releases the lock even if the
    /// application is killed.
    pub fn acquire(path: &Path) -> io::Result<Option<Self>> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let file = File::options().write(true).create(true).truncate(false).open(path)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Self(file))),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_language() {
        for (tag, expected) in [
            ("fr-FR", Language::French),
            ("fr-CA", Language::French),
            ("fr", Language::French),
            ("en-US", Language::English),
            ("de-DE", Language::English),
            ("fro-FR", Language::English),
            ("", Language::English),
        ] {
            assert_eq!(Language::resolve(LanguageChoice::Auto, Some(tag)), expected, "{tag}");
        }
        assert_eq!(Language::resolve(LanguageChoice::Auto, None), Language::English);
    }

    #[test]
    fn explicit_language_wins() {
        assert_eq!(Language::resolve(LanguageChoice::En, Some("fr-FR")), Language::English);
        assert_eq!(Language::resolve(LanguageChoice::Fr, Some("en-US")), Language::French);
    }

    #[test]
    fn disks_are_recognized_by_identifier() {
        let volume = |id: &str, letter: &str| Volume {
            id: id.into(),
            name: "BACKUP".into(),
            letter: letter.into(),
            root: letter.into(),
            free_bytes: 0,
        };
        let disk = Disk { volume_id: "A".into(), name: "Old name".into() };
        let status = |volumes: &[Volume]| disk_status(&disk, volumes);
        assert_eq!(status(&[volume("B", "E:")]), DiskStatus::NotConnected);
        for letter in ["E:", "F:"] {
            let found = volume("A", letter);
            assert_eq!(status(&[volume("B", "G:"), found.clone()]), DiskStatus::Connected(found));
        }
        assert_eq!(status(&[volume("A", "E:"), volume("A", "F:")]), DiskStatus::Duplicate);
    }

    #[test]
    fn second_instance_is_refused_until_the_first_ends() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub/instance.lock");
        let first = InstanceLock::acquire(&path).unwrap();
        assert!(first.is_some());
        assert!(InstanceLock::acquire(&path).unwrap().is_none());
        drop(first);
        assert!(InstanceLock::acquire(&path).unwrap().is_some());
    }
}
