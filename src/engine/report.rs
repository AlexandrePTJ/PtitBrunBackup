//! Typed results of a backup.

use std::io;
use std::path::PathBuf;

/// Why a file or folder was not copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// Used by another application.
    Locked,
    AccessDenied,
    /// Modified while it was being copied.
    ChangedDuringCopy,
    /// Too large for the format of the disk (FAT32).
    TooLarge,
    /// Another item of the same folder only differs by case.
    CaseConflict,
    /// Neither a file nor a folder, or a name reserved by the application.
    Unsupported,
    /// Any other error, with the code of the operating system.
    Other(Option<i32>),
}

impl From<&io::Error> for Reason {
    fn from(error: &io::Error) -> Self {
        // ERROR_SHARING_VIOLATION and ERROR_LOCK_VIOLATION
        if cfg!(windows) && matches!(error.raw_os_error(), Some(32 | 33)) {
            return Self::Locked;
        }
        match error.kind() {
            io::ErrorKind::PermissionDenied => Self::AccessDenied,
            io::ErrorKind::FileTooLarge => Self::TooLarge,
            io::ErrorKind::ResourceBusy => Self::Locked,
            _ => Self::Other(error.raw_os_error()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub path: PathBuf,
    pub reason: Reason,
}

/// Why the backup of a disk did not complete.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The disk is no longer accessible.
    DiskLost,
    /// Not enough room; nothing was modified.
    NotEnoughSpace {
        missing_bytes: u64,
    },
    /// The disk became full during the copy.
    DiskFull,
    /// The user refused a massive change; nothing was modified.
    Refused,
    Cancelled,
    /// None of the configured folders exists; nothing was modified.
    NoFolderFound,
    /// The backup folder of the disk cannot be written.
    NotWritable(Reason),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskReport {
    pub volume_id: String,
    pub name: String,
    pub failure: Option<Failure>,
    /// Files and folders that were not copied; their previous copy is intact.
    pub issues: Vec<Issue>,
    pub missing_folders: Vec<PathBuf>,
    /// Links found in the sources, which are never followed.
    pub links: Vec<PathBuf>,
    pub copied_files: usize,
    pub archived_files: usize,
}

impl DiskReport {
    /// Everything that should be backed up has been.
    pub fn is_success(&self) -> bool {
        self.failure.is_none() && self.issues.is_empty() && self.missing_folders.is_empty()
    }
}
