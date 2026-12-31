# backup-execution Specification

## Purpose
Updates a faithful copy of the configured folders on each authorized external disk, without ever modifying the originals or silently losing data.

## Requirements

### Requirement: One-way backup
The backup SHALL reproduce the content of each configured folder under `PtitBrunBackup\<destination>` on each processed disk, and MUST NOT modify the source folders.

#### Scenario: First backup
- **WHEN** a backup completes on a blank disk
- **THEN** each configured folder is present with all its files and subfolders, including empty ones

#### Scenario: File modified on the disk
- **WHEN** a file has been modified on the external disk and a backup is started
- **THEN** the file on the PC remains unchanged

### Requirement: Disks processed one after the other
A backup SHALL process all authorized disks connected when it starts, one after the other and without user action once the first copy has started.

#### Scenario: Two disks connected
- **WHEN** two authorized disks are connected and the user starts a backup
- **THEN** both disks contain a complete copy at the end

#### Scenario: Only one disk connected
- **WHEN** only one of the two authorized disks is connected
- **THEN** the backup runs on that disk, without an error for the missing one

#### Scenario: Disk connected during a backup
- **WHEN** an authorized disk is connected while a backup is running
- **THEN** it is not included in that backup and can be backed up at the next start

### Requirement: Disk independence
Each disk SHALL be compared and updated based on its own content, and the failure of one disk MUST NOT prevent the others from being backed up.

#### Scenario: Disk lagging behind
- **WHEN** the second disk has not been backed up for three weeks
- **THEN** it receives all changes made since then, even those already copied to the first disk

#### Scenario: First disk fails
- **WHEN** the first disk is disconnected while it is being written
- **THEN** the backup continues on the second disk
- **AND** the report states the failure of the first and the result of the second

### Requirement: Copying changes only
The backup SHALL copy only files that are missing from the disk or whose size or modification date differs, with a 2-second tolerance on the date.

#### Scenario: No change
- **WHEN** a backup is run again without any change to the sources
- **THEN** no file is copied or moved

#### Scenario: Modified file
- **WHEN** a source file has changed since the last backup
- **THEN** only the copy of that file is replaced

### Requirement: No partial files
An interruption MUST NOT leave an incomplete file under its final name on the disk.

#### Scenario: Disk disconnected during a copy
- **WHEN** the disk is disconnected in the middle of copying a file
- **THEN** the backup of that disk stops with a clear message
- **AND** no incomplete file has a final name

#### Scenario: Resuming
- **WHEN** a backup is started after an interruption
- **THEN** it copies what is missing and removes temporary leftovers

### Requirement: Reporting files not copied
An unreadable or locked file SHALL be skipped without stopping the backup, then listed at the end; its previous copy MUST remain in place.

#### Scenario: Open document
- **WHEN** a file is locked by another application
- **THEN** the other files are backed up
- **AND** the report names this file and the reason

#### Scenario: Unreadable subfolder
- **WHEN** the content of a subfolder cannot be read
- **THEN** its copy on the disk remains intact and the subfolder is reported

### Requirement: Missing source folder
If a configured folder cannot be found, its copy on the disk MUST remain intact, the other folders SHALL be backed up and the missing folder SHALL be reported.

#### Scenario: Moved folder
- **WHEN** a configured folder no longer exists at its location
- **THEN** its copy is neither deleted nor moved to the archive
- **AND** the report mentions the missing folder

#### Scenario: Folder disappearing after the search
- **WHEN** a folder found by the search can no longer be found when it is copied
- **THEN** it is reported as missing, once, and the backup is not presented as successful

### Requirement: Confirming massive changes
Before modifying a disk, the application SHALL ask for confirmation if, for a folder on that disk, at least 50 files and more than 30% of the files already backed up would be replaced or removed, or if a source folder has become empty.

#### Scenario: Massive change refused
- **WHEN** 400 of the 1,000 backed-up files of a folder have changed and the user refuses to continue
- **THEN** nothing is modified on that disk and the other disks are processed

#### Scenario: Massive change accepted
- **WHEN** the user confirms
- **THEN** the backup continues and the previous versions are kept

#### Scenario: Emptied folder
- **WHEN** a source folder is empty while its copy contains files
- **THEN** confirmation is requested, whatever the number of files

#### Scenario: Grouped confirmations
- **WHEN** two connected disks require confirmation
- **THEN** all confirmations are requested before the first copy starts

### Requirement: Nothing written before the user agrees
Once all disks have been compared, the application SHALL give the number of new, changed and deleted files and the size to copy, per folder and per disk, and MUST NOT write to any disk until the user starts the copy. If there is nothing to copy or delete on any disk, the backup SHALL complete without asking.

#### Scenario: Waiting
- **WHEN** the search is over and the user has not answered yet
- **THEN** nothing has been written to any disk

#### Scenario: Files changed while waiting
- **WHEN** a file is modified, deleted or added between the search and the copy
- **THEN** the modified file is copied in its latest version, the copy of the deleted file is kept, and the added file is left for the next backup

#### Scenario: Disk replaced while waiting
- **WHEN** another disk has taken the drive letter of the compared disk
- **THEN** nothing is written to it and the compared disk is reported as disconnected

### Requirement: Checking available space
Before copying, the application SHALL check that each disk has enough free space, and MUST NOT modify a disk that does not.

#### Scenario: Disk too full
- **WHEN** the files to copy exceed the free space of a disk
- **THEN** that disk is not modified and the message states how much space is missing
- **AND** the other disks are backed up

### Requirement: Links not followed
The backup MUST NOT follow symbolic links or junctions, and SHALL mention them in the report.

#### Scenario: Looping junction
- **WHEN** a folder contains a junction to one of its parents
- **THEN** the backup completes without looping

### Requirement: Configuration copied to the disk
A completed backup SHALL place a copy of the configuration in `PtitBrunBackup\` on each disk concerned.

#### Scenario: Loss of the PC
- **WHEN** a backup disk is opened on another computer
- **THEN** the copied configuration shows the original location of each folder

### Requirement: PC kept awake
The PC SHALL NOT go to sleep by itself during the search and the copy, and SHALL be able to again as soon as the backup ends, whatever its result. The screen MAY turn off.

#### Scenario: Long copy
- **WHEN** a backup lasts longer than the sleep delay of Windows
- **THEN** the copy continues to its end

#### Scenario: Waiting for the user
- **WHEN** the review is shown and the user is away
- **THEN** the usual sleep delay applies

#### Scenario: After the backup
- **WHEN** the backup ended, was stopped or failed
- **THEN** the usual sleep delay applies again
