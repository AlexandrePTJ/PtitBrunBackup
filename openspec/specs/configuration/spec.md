# configuration Specification

## Purpose
Lets the user choose the folders to back up and the destination disks once, then find these settings again at every launch.

## Requirements

### Requirement: Managing folders to back up
The settings SHALL allow adding a folder with the Windows folder picker, viewing the list of folders and removing folders from it.

#### Scenario: Adding a folder
- **WHEN** the user adds a folder and saves
- **THEN** the folder appears in the list and is included in the next backup

#### Scenario: Removing a folder
- **WHEN** the user removes a folder and saves
- **THEN** the folder is no longer backed up
- **AND** its existing copies on the disks remain intact

#### Scenario: Cancelling
- **WHEN** the user leaves the settings without saving
- **THEN** the folders and authorized disks remain unchanged

### Requirement: Rejecting inconsistent folders
The configuration SHALL reject, with an explicit message, a folder already covered by the list, a folder containing another folder of the list, or a folder located on an authorized disk.

#### Scenario: Nested folder
- **WHEN** `C:\Work` is in the list and the user adds `C:\Work\Quotes`
- **THEN** the folder is rejected and the message states that it is already backed up

#### Scenario: Folder on a backup disk
- **WHEN** the user adds a folder located on an authorized disk
- **THEN** the folder is rejected with an explanation

### Requirement: Settings outside backups
The settings SHALL be shown in the main window in place of the current state, and MUST NOT be reachable while a backup is running.

#### Scenario: Leaving the settings
- **WHEN** the user saves or cancels
- **THEN** the window shows the state that matches the connected disks and the saved settings

### Requirement: Unique and stable destination name
Each folder SHALL receive a destination name that is unique, ignoring case, and identical on all disks. This name MUST NOT later be assigned to another folder, even after removal.

#### Scenario: Two folders with the same name
- **WHEN** the user adds `C:\A\Documents` then `D:\B\Documents`
- **THEN** the destinations are `Documents` and `Documents (2)`

#### Scenario: Reserved name
- **WHEN** the user adds a folder named `_Archive`
- **THEN** it is assigned a different destination name

#### Scenario: Name of a removed folder
- **WHEN** `C:\A\Documents` has been removed and the user adds `D:\B\Documents` while no disk is connected
- **THEN** the destination of the latter is `Documents (2)`

#### Scenario: Folder added back
- **WHEN** the user adds a folder that was previously removed
- **THEN** the folder gets its previous destination name back

### Requirement: Authorized disk list
The settings SHALL allow authorizing one or more of the connected external disks, viewing authorized disks even when disconnected, and removing disks from the list.

#### Scenario: Adding a second disk
- **WHEN** one disk is already authorized and the user authorizes another one and saves
- **THEN** both disks are accepted for backups

#### Scenario: Disks connected one at a time
- **WHEN** the user authorizes a disk, disconnects it, then connects and authorizes the second one
- **THEN** both disks are in the list

#### Scenario: Removing a disk
- **WHEN** the user removes a disk from the list and saves
- **THEN** the disk is no longer used for backups
- **AND** its content remains intact

### Requirement: Reliable storage
The configuration SHALL persist between launches, and an interruption while saving MUST leave either the old version or the new one, complete.

#### Scenario: Restart
- **WHEN** the application is restarted after saving
- **THEN** the folders and authorized disks are restored

### Requirement: Unreadable configuration reported
The application SHALL report a configuration that is present but unreadable, and MUST NOT overwrite it without explicit user action.

#### Scenario: Damaged file
- **WHEN** the application starts with an invalid configuration file
- **THEN** a message reports it and backup is disabled
- **AND** the file is left as is
