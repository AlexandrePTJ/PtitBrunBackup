//! Folders that stand for external disks, to try the application without any disk.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use super::{Platform, Volume};

const OPTION: &str = "--simulate-disk";

/// Real external disks are ignored, so that a trial never writes to them.
pub struct SimulatedPlatform {
    /// Each one is a disk, connected as long as the folder exists. The identifier is the path of
    /// the folder, or the content of its `.volume-id` file if there is one.
    pub disks: Vec<PathBuf>,
    pub language: Option<String>,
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
        self.language.clone()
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

/// Reads the folders given after each `--simulate-disk`. Anything else is an error: a mistyped
/// option must not start the application on the real disks.
pub fn disks_from_arguments(
    arguments: impl IntoIterator<Item = OsString>,
) -> Result<Vec<PathBuf>, String> {
    let mut arguments = arguments.into_iter();
    let mut disks = Vec::new();
    while let Some(argument) = arguments.next() {
        if argument != OPTION {
            return Err(format!("Unknown argument: {}", argument.to_string_lossy()));
        }
        let folder = arguments.next().filter(|f| !f.is_empty() && f != OPTION);
        let folder = folder.ok_or_else(|| format!("{OPTION} must be followed by a folder"))?;
        disks.push(std::path::absolute(folder).map_err(|e| e.to_string())?);
    }
    Ok(disks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(arguments: &[&str]) -> Result<Vec<PathBuf>, String> {
        disks_from_arguments(arguments.iter().map(OsString::from))
    }

    #[test]
    fn arguments() {
        let here = std::env::current_dir().unwrap();
        assert_eq!(parse(&[]), Ok(vec![]));
        let two = parse(&[OPTION, "one", OPTION, "two words"]);
        assert_eq!(two, Ok(vec![here.join("one"), here.join("two words")]));
        for wrong in [&[OPTION][..], &[OPTION, ""], &[OPTION, OPTION, "one"], &["one"], &["-x"]] {
            assert!(parse(wrong).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn a_folder_is_a_disk_while_it_exists() {
        let dir = tempfile::tempdir().unwrap();
        let disks = ["ONE", "TWO"].map(|name| dir.path().join(name));
        let platform = SimulatedPlatform { disks: disks.to_vec(), language: None };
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
