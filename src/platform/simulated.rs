//! Folders that stand for external disks, to try the application without any disk.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::{Platform, Volume};

const DISK: &str = "--simulate-disk";
const DURATION: &str = "--simulate-duration";
const UPDATE_FROM: &str = "--update-from";
/// Given by the previous version to the one it has just installed.
pub const UPDATED: &str = "--updated";
const OPTIONS: [&str; 4] = [DISK, DURATION, UPDATE_FROM, UPDATED];
/// Long enough to follow each phase, even with a few small files.
const DEFAULT_DURATION: Duration = Duration::from_secs(20);

/// Real external disks are ignored, so that a trial never writes to them.
pub struct SimulatedPlatform {
    /// Each one is a disk, connected as long as the folder exists. The identifier is the path of
    /// the folder, or the content of its `.volume-id` file if there is one.
    pub disks: Vec<PathBuf>,
    /// Everything but the disks is real.
    pub system: Box<dyn Platform>,
    pub duration: Option<Duration>,
}

impl Platform for SimulatedPlatform {
    fn external_volumes(&self) -> Vec<Volume> {
        // The letter does not depend on the other disks being connected.
        let disks = self.disks.iter().zip('E'..='Z');
        disks
            .filter(|(root, _)| root.is_dir())
            .map(|(root, letter)| volume(root, letter, &root.to_string_lossy(), free_bytes(root)))
            .collect()
    }

    fn display_language(&self) -> Option<String> {
        self.system.display_language()
    }

    fn reduced_motion(&self) -> bool {
        self.system.reduced_motion()
    }

    fn keep_awake(&self, awake: bool) {
        self.system.keep_awake(awake);
    }

    fn simulated_duration(&self) -> Option<Duration> {
        self.duration
    }
}

/// Describes a folder as if it were a disk.
pub(super) fn volume(root: &Path, letter: char, default_id: &str, free_bytes: u64) -> Volume {
    let id = fs::read_to_string(root.join(".volume-id"))
        .map_or_else(|_| default_id.to_owned(), |id| id.trim().to_owned());
    let name = root.file_name().unwrap_or_default().to_string_lossy().into_owned();
    Volume { id, name, letter: format!("{letter}:"), root: root.to_owned(), free_bytes }
}

#[cfg(windows)]
fn free_bytes(root: &Path) -> u64 {
    super::windows::free_bytes(root).unwrap_or_default()
}

#[cfg(not(windows))]
fn free_bytes(_root: &Path) -> u64 {
    410 << 30
}

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
pub struct Arguments {
    /// Folders that stand for disks. Without any, this is not a simulation.
    pub disks: Vec<PathBuf>,
    /// `None` for the real speed.
    pub duration: Option<Duration>,
    /// Whether the duration was asked for.
    pub has_duration: bool,
    /// Folder that holds the files of a release, instead of GitHub.
    pub update_from: Option<PathBuf>,
    pub updated: bool,
}

/// Reads the folder given after each `--simulate-disk`, and the other options. Anything else is
/// an error: a mistyped option must not start the application on the real disks.
pub fn parse_arguments(arguments: impl IntoIterator<Item = OsString>) -> Result<Arguments, String> {
    let mut arguments = arguments.into_iter();
    let mut parsed = Arguments {
        disks: Vec::new(),
        duration: Some(DEFAULT_DURATION),
        has_duration: false,
        update_from: None,
        updated: false,
    };
    while let Some(argument) = arguments.next() {
        let mut value = |expected: &str| {
            let value =
                arguments.next().filter(|v| !v.is_empty() && !OPTIONS.iter().any(|o| v == o));
            value.ok_or_else(|| format!("{} must be followed by {expected}", argument.display()))
        };
        if argument == DISK {
            let folder = std::path::absolute(value("a folder")?).map_err(|e| e.to_string())?;
            parsed.disks.push(folder);
        } else if argument == DURATION {
            let expected = "a number of seconds";
            let seconds = value(expected)?.to_str().and_then(|v| v.parse::<u32>().ok());
            let seconds =
                seconds.ok_or_else(|| format!("{DURATION} must be followed by {expected}"))?;
            parsed.has_duration = true;
            parsed.duration = (seconds > 0).then(|| Duration::from_secs(seconds.into()));
        } else if argument == UPDATE_FROM {
            let folder = std::path::absolute(value("a folder")?).map_err(|e| e.to_string())?;
            parsed.update_from = Some(folder);
        } else if argument == UPDATED {
            parsed.updated = true;
        } else {
            return Err(format!("Unknown argument: {}", argument.display()));
        }
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::fake::FakePlatform;

    fn parse(arguments: &[&str]) -> Result<Arguments, String> {
        parse_arguments(arguments.iter().map(OsString::from))
    }

    #[test]
    fn arguments() {
        let here = std::env::current_dir().unwrap();
        let none = parse(&[]).unwrap();
        assert!(none.disks.is_empty() && none.duration == Some(DEFAULT_DURATION));
        assert!(!none.has_duration && none.update_from.is_none() && !none.updated);
        let update = parse(&[UPDATE_FROM, "draft", UPDATED]).unwrap();
        assert!(update.update_from == Some(here.join("draft")) && update.updated);
        let two = parse(&[DISK, "one", DURATION, "60", DISK, "two words"]).unwrap();
        assert_eq!(two.disks, [here.join("one"), here.join("two words")]);
        assert_eq!(two.duration, Some(Duration::from_secs(60)));
        assert_eq!(parse(&[DURATION, "0"]).unwrap().duration, None);
        for wrong in [
            &[DISK][..],
            &[DISK, ""],
            &[DISK, DISK, "one"],
            &[DISK, DURATION, "5"],
            &[UPDATE_FROM],
            &[UPDATE_FROM, UPDATED],
            &[DURATION],
            &[DURATION, "fast"],
            &[DURATION, "-1"],
            &["one"],
            &["-x"],
        ] {
            assert!(parse(wrong).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn a_folder_is_a_disk_while_it_exists() {
        let dir = tempfile::tempdir().unwrap();
        let disks = ["ONE", "TWO"].map(|name| dir.path().join(name));
        let system = FakePlatform { disks_dir: dir.path().into(), language: None, duration: None };
        let platform =
            SimulatedPlatform { disks: disks.to_vec(), system: Box::new(system), duration: None };
        assert!(platform.external_volumes().is_empty());

        fs::create_dir(&disks[1]).unwrap();
        let volumes = platform.external_volumes();
        assert_eq!(volumes.len(), 1);
        assert_eq!((volumes[0].name.as_str(), volumes[0].letter.as_str()), ("TWO", "F:"));
        assert_eq!(
            (&volumes[0].root, volumes[0].id.as_str()),
            (&disks[1], disks[1].to_str().unwrap())
        );
        assert!(volumes[0].free_bytes > 0);

        fs::create_dir(&disks[0]).unwrap();
        assert_eq!(platform.external_volumes()[1], volumes[0]);
        fs::remove_dir(&disks[1]).unwrap();
        assert_eq!(platform.external_volumes().len(), 1);
    }
}
