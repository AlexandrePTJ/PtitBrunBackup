# previous-versions Specification

## Purpose
Makes it possible to recover a file deleted or overwritten by mistake, even after a new backup, using only Windows File Explorer.

## Requirements

### Requirement: Keeping replaced or deleted files
Before replacing or removing a file on a disk, the backup SHALL move the existing version to `PtitBrunBackup\_Archive\<date_time>\` on that same disk, keeping its destination folder and path.

#### Scenario: Overwritten file
- **WHEN** `Documents\quote.docx` has changed and a backup is started on 2026-12-31 at 14:30
- **THEN** the old version is in `_Archive\2026-12-31_1430\Documents\quote.docx`
- **AND** the new one is in `Documents\quote.docx`

#### Scenario: File deleted from the PC
- **WHEN** a file already backed up is deleted from the PC and a backup is started
- **THEN** it is no longer in the up-to-date copy but is in `_Archive`

#### Scenario: Two backups within the same minute
- **WHEN** two backups move the same file within the same minute
- **THEN** both old versions are kept

### Requirement: Archive name independent of language
The archive folder SHALL be named `_Archive` whatever the interface language.

#### Scenario: Language changed between two backups
- **WHEN** the interface language is changed between two backups
- **THEN** both backups use the same archive folder

### Requirement: Readable without the application
Previous versions SHALL remain ordinary files with their original names.

#### Scenario: Manual recovery
- **WHEN** the user opens `_Archive` in File Explorer
- **THEN** they can open or copy an old file without the application

### Requirement: Purging previous versions
At the end of a completed backup of a disk, the application SHALL delete from that disk the dated `_Archive` folders older than the configured retention, 180 days by default.

#### Scenario: Expired version
- **WHEN** a backup completes and a dated folder is 181 days old
- **THEN** that folder is deleted

#### Scenario: Interrupted backup
- **WHEN** the backup of a disk is interrupted
- **THEN** no previous version is purged from that disk

#### Scenario: Foreign item
- **WHEN** `_Archive` contains an item whose name is not a date produced by the application
- **THEN** the purge leaves it untouched
