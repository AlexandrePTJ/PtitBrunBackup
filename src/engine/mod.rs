//! Backup logic. Knows nothing about the interface nor about how disks are detected, and never
//! produces display text: results are typed values that the interface translates.

pub mod archive;
pub mod config;
mod copy;
pub mod fsutil;
pub mod plan;
pub mod report;
pub mod run;
pub mod scan;
pub mod state;

/// Folder created at the root of each backup disk.
pub const BACKUP_DIR: &str = "PtitBrunBackup";
/// Folder holding replaced and deleted files. Never translated, see design.md.
pub const ARCHIVE_DIR: &str = "_Archive";
/// Name of the configuration file, both on the PC and on the disks.
pub const CONFIG_FILE: &str = "config.toml";
/// Suffix of files being written.
pub const TEMP_SUFFIX: &str = ".ptitbrun-tmp";
