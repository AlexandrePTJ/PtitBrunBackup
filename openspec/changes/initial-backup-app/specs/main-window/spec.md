# Spec Delta

## Purpose

Gives a non-technical person a single window to see the state of their backups and start one with a single click.

## ADDED Requirements

### Requirement: Conditional backup button
The "Back up" button SHALL be enabled only if at least one authorized disk is connected, at least one folder is configured and no backup is running.

#### Scenario: No disk connected
- **WHEN** no authorized disk is connected
- **THEN** the button is disabled and a message asks to connect one of the disks, naming them

#### Scenario: Disk available
- **WHEN** only one of the two authorized disks is connected and a folder is configured
- **THEN** the button is enabled

#### Scenario: Application not configured
- **WHEN** no disk is authorized or no folder is configured
- **THEN** the button is disabled and a message points to the configuration

### Requirement: Disk list
The window SHALL show all authorized disks with their name and, for connected disks, their drive letter and free space.

#### Scenario: Connected disk
- **WHEN** the disk "BACKUP" is connected as `E:`
- **THEN** the window shows "BACKUP (E:)" and its free space

#### Scenario: Disconnected disk
- **WHEN** an authorized disk is not connected
- **THEN** it remains listed and is marked as not connected

### Requirement: Last backup date
The window SHALL show, for each authorized disk, how long ago its last completed backup took place, even when the disk is not connected.

#### Scenario: Old backup
- **WHEN** the last completed backup was 6 days ago on one disk and 3 weeks ago on the other
- **THEN** the window shows each age next to the corresponding disk

#### Scenario: Never backed up
- **WHEN** no backup has ever completed on a disk
- **THEN** the window clearly says so for that disk

### Requirement: Progress
During a backup, the window SHALL show an analysis phase, then the current disk and a percentage based on the total volume to copy across all disks, and remain responsive.

#### Scenario: Copy in progress
- **WHEN** half of the volume to copy has been copied
- **THEN** the progress shows about 50%

### Requirement: Final report
At the end, the window SHALL clearly distinguish, for each processed disk, a successful backup, a backup completed with files not copied, and a failure, in non-technical terms.

#### Scenario: Success
- **WHEN** all files have been processed
- **THEN** the window states that the backup succeeded

#### Scenario: Files not copied
- **WHEN** two files were locked
- **THEN** the window states that two files were not copied and lets the user view the list

#### Scenario: Reminder for the other disk
- **WHEN** the backup ends while another authorized disk was not connected
- **THEN** the window mentions that disk and the date of its last backup

### Requirement: Closing during a backup
Closing the window during a backup SHALL require confirmation before the backup is interrupted.

#### Scenario: Closing confirmed
- **WHEN** the user confirms closing
- **THEN** the backup stops without leaving a partial file under a final name

### Requirement: Single instance
Only one instance of the application SHALL run at a time per Windows session.

#### Scenario: Second launch
- **WHEN** the application is launched while already open
- **THEN** no second backup can be started in parallel
