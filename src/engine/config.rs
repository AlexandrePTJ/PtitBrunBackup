//! Settings chosen by the user: folders, authorized disks, language and retention.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::{fs, io};

use serde::{Deserialize, Serialize};

use super::fsutil::{fold, is_within, write_atomic};
use super::{ARCHIVE_DIR, CONFIG_FILE, TEMP_SUFFIX};

const VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LanguageChoice {
    #[default]
    Auto,
    En,
    Fr,
}

/// A disk on which backups are allowed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Disk {
    pub volume_id: String,
    /// Only used for display while the disk is not connected.
    pub name: String,
}

/// A folder of the PC and the name of its copy on every disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub source: PathBuf,
    pub destination: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    pub version: u32,
    #[serde(default)]
    pub language: LanguageChoice,
    #[serde(default = "default_retention")]
    pub retention_days: u32,
    #[serde(default)]
    pub disks: Vec<Disk>,
    #[serde(default)]
    pub folders: Vec<Folder>,
    /// Folders no longer backed up. Their destination names stay reserved, because a disk that
    /// is not connected may still hold their copy.
    #[serde(default)]
    pub removed_folders: Vec<Folder>,
}

fn default_retention() -> u32 {
    180
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: VERSION,
            language: LanguageChoice::default(),
            retention_days: default_retention(),
            disks: Vec::new(),
            folders: Vec::new(),
            removed_folders: Vec::new(),
        }
    }
}

/// The configuration file exists but cannot be used. It must not be overwritten silently.
#[derive(Debug)]
pub struct Unreadable;

/// Why a folder cannot be added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderRejection {
    /// The folder, or one of its parents, is already in the list.
    AlreadyCovered { by: PathBuf },
    /// The folder contains a folder of the list.
    Contains { folder: PathBuf },
    /// The folder is on a backup disk.
    OnBackupDisk,
    /// The path cannot be stored, or is not absolute.
    InvalidPath,
}

impl Config {
    /// Loads the configuration; a missing file is an empty configuration.
    pub fn load(path: &Path) -> Result<Self, Unreadable> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(_) => return Err(Unreadable),
        };
        let config: Self = toml::from_str(&text).map_err(|_| Unreadable)?;
        if config.is_valid() { Ok(config) } else { Err(Unreadable) }
    }

    /// Saves the configuration atomically.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        write_atomic(path, &self.to_toml()?)
    }

    pub fn to_toml(&self) -> io::Result<String> {
        toml::to_string(self).map_err(io::Error::other)
    }

    /// Checks what a manual edit could break: destinations must be plain, distinct names,
    /// otherwise a backup could write outside its folder or mix two sources.
    fn is_valid(&self) -> bool {
        let mut names = HashSet::new();
        self.version == VERSION
            && self.folders.iter().all(|f| f.source.is_absolute())
            && self.folders.iter().chain(&self.removed_folders).all(|f| {
                let mut parts = Path::new(&f.destination).components();
                matches!(parts.next(), Some(Component::Normal(_)))
                    && parts.next().is_none()
                    && !f.destination.contains(['/', '\\', ':'])
                    && !is_reserved(&f.destination)
                    && names.insert(f.destination.to_lowercase())
            })
    }

    /// Adds a folder. `backup_roots` are the roots of the connected authorized disks.
    pub fn add_folder(
        &mut self,
        source: &Path,
        backup_roots: &[PathBuf],
    ) -> Result<(), FolderRejection> {
        if !source.is_absolute() || source.to_str().is_none() {
            return Err(FolderRejection::InvalidPath);
        }
        if backup_roots.iter().any(|root| is_within(source, root)) {
            return Err(FolderRejection::OnBackupDisk);
        }
        for folder in &self.folders {
            if is_within(source, &folder.source) {
                return Err(FolderRejection::AlreadyCovered { by: folder.source.clone() });
            }
            if is_within(&folder.source, source) {
                return Err(FolderRejection::Contains { folder: folder.source.clone() });
            }
        }

        let same = |f: &Folder| is_within(&f.source, source) && is_within(source, &f.source);
        let destination = match self.removed_folders.iter().position(same) {
            Some(index) => self.removed_folders.remove(index).destination,
            None => self.new_destination(source),
        };
        self.folders.push(Folder { source: source.to_owned(), destination });
        Ok(())
    }

    /// Stops backing up a folder, keeping its destination name reserved.
    pub fn remove_folder(&mut self, index: usize) {
        if index < self.folders.len() {
            let folder = self.folders.remove(index);
            self.removed_folders.push(folder);
        }
    }

    fn new_destination(&self, source: &Path) -> String {
        let base = match source.file_name() {
            Some(name) => name.to_string_lossy().into_owned(),
            // Root of a drive: `D:\` becomes `Drive D`.
            None => {
                let letters: String =
                    source.to_string_lossy().chars().filter(|c| c.is_alphanumeric()).collect();
                format!("Drive {letters}").trim_end().to_owned()
            }
        };
        let taken: HashSet<String> = self
            .folders
            .iter()
            .chain(&self.removed_folders)
            .map(|f| f.destination.to_lowercase())
            .collect();
        let is_free = |name: &str| !is_reserved(name) && !taken.contains(&name.to_lowercase());
        if is_free(&base) {
            return base;
        }
        (2u32..)
            .map(|n| format!("{base} ({n})"))
            .find(|name| is_free(name))
            .expect("there is always a free number")
    }
}

/// Names used by the application itself next to the copies.
fn is_reserved(name: &str) -> bool {
    let name = fold(Path::new(name));
    name == ARCHIVE_DIR.to_lowercase()
        || name == CONFIG_FILE
        || name == format!("{CONFIG_FILE}{TEMP_SUFFIX}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    const ROOT: &str = r"C:\";
    #[cfg(not(windows))]
    const ROOT: &str = "/";

    fn path(parts: &str) -> PathBuf {
        parts.split('/').fold(PathBuf::from(ROOT), |p, part| p.join(part))
    }

    fn destinations(config: &Config) -> Vec<&str> {
        config.folders.iter().map(|f| f.destination.as_str()).collect()
    }

    #[test]
    fn round_trip_with_two_disks() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sub").join(CONFIG_FILE);
        let mut config = Config { language: LanguageChoice::Fr, ..Config::default() };
        config.disks = vec![
            Disk { volume_id: "7A3F-19C2".into(), name: "BACKUP 1".into() },
            Disk { volume_id: "B214-88E0".into(), name: "BACKUP 2".into() },
        ];
        config.add_folder(&path("a/Documents"), &[]).unwrap();
        config.add_folder(&path("a/Photos"), &[]).unwrap();
        config.remove_folder(1);
        config.save(&file).unwrap();
        assert_eq!(Config::load(&file).unwrap(), config);

        // Saving again replaces the previous version and leaves no temporary file.
        config.language = LanguageChoice::En;
        config.save(&file).unwrap();
        assert_eq!(Config::load(&file).unwrap(), config);
        assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn missing_file_is_an_empty_configuration() {
        let dir = tempfile::tempdir().unwrap();
        let config = Config::load(&dir.path().join(CONFIG_FILE)).unwrap();
        assert_eq!(config, Config::default());
        assert_eq!(config.retention_days, 180);
    }

    #[test]
    fn invalid_file_is_reported_and_left_intact() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(CONFIG_FILE);
        let source = toml::Value::String(path("a").to_str().unwrap().into());
        let folder =
            |dest: &str| format!("[[folders]]\nsource = {source}\ndestination = '{dest}'\n");
        for text in [
            "not toml [".to_owned(),
            "version = 99".to_owned(),
            format!("version = 1\n{}", folder("../outside")),
            format!("version = 1\n{}", folder("..")),
            format!("version = 1\n{}", folder("")),
            format!("version = 1\n{}", folder("_archive")),
            format!("version = 1\n{}{}", folder("Same"), folder("same")),
        ] {
            fs::write(&file, &text).unwrap();
            assert!(Config::load(&file).is_err(), "accepted: {text}");
            assert_eq!(fs::read_to_string(&file).unwrap(), text);
        }
        fs::write(&file, format!("version = 1\n{}", folder("Fine"))).unwrap();
        assert!(Config::load(&file).is_ok());
    }

    #[test]
    fn duplicate_names_get_a_number_ignoring_case() {
        let mut config = Config::default();
        config.add_folder(&path("a/Documents"), &[]).unwrap();
        config.add_folder(&path("b/Documents"), &[]).unwrap();
        config.add_folder(&path("c/DOCUMENTS"), &[]).unwrap();
        assert_eq!(destinations(&config), ["Documents", "Documents (2)", "DOCUMENTS (3)"]);
    }

    #[test]
    fn reserved_names_are_not_used() {
        let mut config = Config::default();
        config.add_folder(&path("a/_Archive"), &[]).unwrap();
        config.add_folder(&path("a/Config.toml"), &[]).unwrap();
        assert_eq!(config.folders[0].destination, "_Archive (2)");
        assert_eq!(config.folders[1].destination, "Config.toml (2)");
        assert!(config.is_valid());
    }

    #[test]
    fn drive_root_gets_a_name() {
        let mut config = Config::default();
        config.add_folder(Path::new(ROOT), &[]).unwrap();
        assert!(config.folders[0].destination.starts_with("Drive"));
        assert!(config.is_valid());
    }

    #[test]
    fn name_of_a_removed_folder_stays_reserved() {
        let mut config = Config::default();
        config.add_folder(&path("a/Documents"), &[]).unwrap();
        config.remove_folder(0);
        config.add_folder(&path("b/Documents"), &[]).unwrap();
        assert_eq!(destinations(&config), ["Documents (2)"]);
    }

    #[test]
    fn folder_added_back_gets_its_name_back() {
        let mut config = Config::default();
        config.add_folder(&path("a/Documents"), &[]).unwrap();
        config.add_folder(&path("b/Documents"), &[]).unwrap();
        config.remove_folder(1);
        config.add_folder(&path("B/documents"), &[]).unwrap();
        assert_eq!(destinations(&config), ["Documents", "Documents (2)"]);
        assert!(config.removed_folders.is_empty());
    }

    #[test]
    fn identical_folder_is_rejected() {
        let mut config = Config::default();
        config.add_folder(&path("Work"), &[]).unwrap();
        let result = config.add_folder(&path("work"), &[]);
        assert_eq!(result, Err(FolderRejection::AlreadyCovered { by: path("Work") }));
    }

    #[test]
    fn nested_folders_are_rejected_both_ways() {
        let mut config = Config::default();
        config.add_folder(&path("a/Work"), &[]).unwrap();
        assert_eq!(
            config.add_folder(&path("a/Work/Quotes"), &[]),
            Err(FolderRejection::AlreadyCovered { by: path("a/Work") })
        );
        assert_eq!(
            config.add_folder(&path("a"), &[]),
            Err(FolderRejection::Contains { folder: path("a/Work") })
        );
        config.add_folder(&path("a/Workshop"), &[]).unwrap();
    }

    #[test]
    fn folder_on_a_backup_disk_is_rejected() {
        let mut config = Config::default();
        let result = config.add_folder(&path("disk/Photos"), &[path("disk")]);
        assert_eq!(result, Err(FolderRejection::OnBackupDisk));
        assert!(config.folders.is_empty());
    }
}
