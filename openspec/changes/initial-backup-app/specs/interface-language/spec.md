# Spec Delta

## Purpose

Lets each user work with the application in their own language, English or French, without any setup in the usual case.

## ADDED Requirements

### Requirement: Default language
By default, the interface SHALL use the display language of Windows if it is supported, and English otherwise.

#### Scenario: French PC
- **WHEN** the application is first launched on a PC whose display language is French, whatever the region
- **THEN** the interface is in French

#### Scenario: Unsupported language
- **WHEN** the display language of the PC is German
- **THEN** the interface is in English

### Requirement: Language selection
The configuration window SHALL offer the choices Automatic, English and Français. The choice SHALL apply immediately, independently of the Save and Cancel actions, and persist between launches.

#### Scenario: Changing the language
- **WHEN** the user selects Français
- **THEN** all open windows of the application switch to French without a restart
- **AND** the application is in French at the next launch

#### Scenario: Unsaved folder changes
- **WHEN** the user has unsaved folder changes, changes the language, then cancels
- **THEN** the language choice is kept and the folder changes are discarded

#### Scenario: Back to automatic
- **WHEN** the user selects Automatic
- **THEN** the interface follows the display language of the PC again

#### Scenario: Unreadable configuration
- **WHEN** the configuration file is unreadable and the user changes the language
- **THEN** the choice applies to the current session only and the file is left as is

### Requirement: Complete translations
Every text produced by the application, including error messages, reports, plurals, relative dates and sizes, SHALL be available in English and French.

#### Scenario: Error message in French
- **WHEN** the interface is in French and a file is locked
- **THEN** the report gives the reason in French

#### Scenario: Plurals
- **WHEN** the interface is in French and the report mentions one file, then several
- **THEN** each message uses the correct singular or plural form

### Requirement: Language does not affect backups
The interface language MUST NOT change the names or locations of the files written to the disks.

#### Scenario: Backup after a language change
- **WHEN** a backup is run again after changing the language, without any change to the sources
- **THEN** no file is copied or moved
