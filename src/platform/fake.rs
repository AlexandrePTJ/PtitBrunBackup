//! Simulated PC, for development on Linux and for tests.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use super::simulated::volume;
use super::{Platform, Volume};

/// Each subfolder of a folder is a connected disk. Creating, renaming or deleting a subfolder
/// simulates connections. The identifier is the name of the subfolder, or the content of its
/// `.volume-id` file if there is one.
pub struct FakePlatform {
    pub disks_dir: PathBuf,
    pub language: Option<String>,
    /// Backups run at full speed without it.
    pub duration: Option<Duration>,
}

impl Platform for FakePlatform {
    fn external_volumes(&self) -> Vec<Volume> {
        let Ok(list) = fs::read_dir(&self.disks_dir) else {
            return Vec::new();
        };
        let mut roots: Vec<PathBuf> =
            list.flatten().map(|item| item.path()).filter(|path| path.is_dir()).collect();
        roots.sort();
        roots
            .into_iter()
            .zip('E'..='Z')
            .map(|(root, letter)| {
                let name = root.file_name().unwrap_or_default().to_string_lossy().into_owned();
                volume(&root, letter, &name, 410 << 30)
            })
            .collect()
    }

    fn display_language(&self) -> Option<String> {
        self.language.clone()
    }

    fn simulated_duration(&self) -> Option<Duration> {
        self.duration
    }
}
