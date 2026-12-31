# Proposal

## Why

A non-technical person needs to back up a Windows work PC to external hard drives, usually two drives used one after the other, without dealing with settings or computer jargon. General-purpose backup tools do far more than this single need, at the cost of an interface that is too complex.

## What Changes

- New Windows application with a single window that shows one state at a time: a title, a sentence, an illustration and at most one main action. The chosen design is in `design-ptitbrunbackup/`.
- One-way backup of any number of PC folders to the external disks of an authorized list. All connected authorized disks are processed one after the other in a single click.
- Complete and independent copy on each disk.
- Replaced or deleted files kept in a dated archive on each disk, purged after 180 days.
- Safeguards: a missing source folder is skipped and reported, and confirmation is required before a massive change.
- Settings, in the same window, to manage folders, authorized disks and the language.
- Interface in English with a complete French translation, following the PC language by default.
- Public-ready repository: English code and documentation, license, automated tests and Windows builds.

Out of scope: restoring from within the application (files are readable in File Explorer), automatic or scheduled backups, network or cloud destinations, encryption, copying files locked by another application, ejecting disks.

## Capabilities

### New Capabilities

- `configuration`: managing and storing the folders to back up and the authorized disks.
- `backup-disks`: detecting external disks and recognizing the authorized ones.
- `backup-execution`: comparing and copying folders to each connected authorized disk, safeguards and error reporting.
- `previous-versions`: dated retention of replaced or deleted files, and purging.
- `main-window`: showing the current state, starting, following and stopping a backup, asking questions and showing the result.
- `interface-language`: choosing the interface language and providing complete translations.

### Modified Capabilities

None.

## Impact

- New code: Rust project, nothing existing to modify.
- Dependencies: Slint (interface), the Nunito font (SIL Open Font License, embedded), `rfd` (folder picker), `windows` crate (disks), `serde` and `toml` (configuration).
- Target system: 64-bit Windows 10 and 11, without administrator rights.
- Data written: `%APPDATA%\PtitBrunBackup\` on the PC and `PtitBrunBackup\` at the root of each authorized disk. Source folders are never modified.
- Repository: hosted on GitHub, with GitHub Actions for tests and builds.
