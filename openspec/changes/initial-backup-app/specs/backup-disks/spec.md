# Spec Delta

## Purpose

Ensures that backups are only written to authorized external disks, whatever port is used or drive letter Windows assigns.

## ADDED Requirements

### Requirement: Recognizing authorized disks
Each authorized disk SHALL be recognized by its volume identifier, not by its drive letter or name.

#### Scenario: Different drive letter
- **WHEN** an authorized disk previously mounted as `E:` is connected as `F:`
- **THEN** it is recognized and usable

#### Scenario: Two disks with the same name
- **WHEN** two authorized disks have the same name
- **THEN** each is recognized separately, with its own last backup date

#### Scenario: Unauthorized disk
- **WHEN** only an unauthorized USB stick is connected
- **THEN** it is not accepted as a backup disk

#### Scenario: Reformatted disk
- **WHEN** an authorized disk has been reformatted
- **THEN** it is no longer recognized and must be authorized again in the settings

### Requirement: Duplicate identifiers rejected
If several connected disks share the identifier of an authorized disk, the application SHALL report it and MUST NOT write to any of them.

#### Scenario: Cloned disk
- **WHEN** an authorized disk and its clone with the same identifier are connected
- **THEN** neither is used and a message explains why

### Requirement: Automatic detection
The application SHALL detect the connection and disconnection of each authorized disk within 5 seconds, without user action.

#### Scenario: Connection
- **WHEN** an authorized disk is connected while the application is open
- **THEN** it is shown as available within 5 seconds

#### Scenario: Disconnection
- **WHEN** an authorized disk is disconnected while no backup is running
- **THEN** it is no longer offered for backup within 5 seconds, and the settings show it as not connected

### Requirement: Selectable disks
Only external disks SHALL be offered as backup disks; the internal disks of the PC MUST NOT be offered.

#### Scenario: USB hard drive
- **WHEN** a USB hard drive is connected and Windows presents it as a fixed disk
- **THEN** it is offered as a backup disk

#### Scenario: Internal disk
- **WHEN** the PC has a second internal disk
- **THEN** that disk is not offered
