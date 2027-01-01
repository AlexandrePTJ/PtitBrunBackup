# application-updates Specification

## Purpose

Lets a non-technical person install a newer version of the application with one click, without ever losing a working version, and lets the maintainer publish versions that the application can trust.

## Requirements

### Requirement: Checking for a newer version
The application SHALL check once per launch, in the background, whether a newer version has been published. The check MUST NOT delay the window or a backup, and MUST NOT show anything when it fails.

#### Scenario: Newer version
- **WHEN** the application is launched and a newer version has been published
- **THEN** the update is offered, and nothing has been downloaded yet

#### Scenario: Already the latest
- **WHEN** the published version is the installed one or an older one
- **THEN** no update is offered

#### Scenario: No network
- **WHEN** the PC is offline or GitHub does not answer
- **THEN** no message is shown and backups work as usual

#### Scenario: Draft
- **WHEN** a version has been prepared but not published
- **THEN** no update is offered

#### Scenario: Simulation
- **WHEN** the application runs with simulated disks
- **THEN** it does not check for updates, unless a local update folder is given

### Requirement: No personal information sent
The check and the download MUST NOT send any information about the user, their files, their disks or their settings.

#### Scenario: Content of the requests
- **WHEN** the application checks for or downloads an update
- **THEN** the requests only contain the address of the published files and a generic application name

### Requirement: Only trusted versions installed
The application SHALL install a program only if its version, size and content match a description signed with a key that the application knows.

#### Scenario: Altered program
- **WHEN** the downloaded program differs from the signed description
- **THEN** it is deleted, it is never started and the installed version stays in place

#### Scenario: Wrong signature
- **WHEN** the description is not signed, or is signed with an unknown key
- **THEN** no update is offered

#### Scenario: Older version offered again
- **WHEN** a correctly signed description of an older version is published
- **THEN** no update is offered

### Requirement: Backups come first
An update SHALL only start when the user asks for it and no backup is running, and no backup SHALL start during an update.

#### Scenario: Backup in progress
- **WHEN** a backup is running, or waiting for an answer from the user
- **THEN** the update cannot be started

#### Scenario: Update in progress
- **WHEN** an update is being downloaded
- **THEN** no backup can be started until it ends or is stopped

### Requirement: The working version is never lost
An update that fails or is interrupted at any moment before the replacement MUST leave the installed version unchanged. If the new version does not confirm that it has started, the previous one SHALL take its place again and say that the update could not be done.

#### Scenario: Connection lost
- **WHEN** the connection is lost during the download
- **THEN** the installed version is unchanged and backups can be started

#### Scenario: New version does not start
- **WHEN** the new version closes or gives no sign within 30 seconds
- **THEN** it is ended, the previous version is put back, stays open and says that the update could not be done

#### Scenario: Successful update
- **WHEN** the new version has shown its window
- **THEN** the application says that it is up to date, and the previous program is removed at the latest at the next launch

### Requirement: Same place and same settings
An update SHALL keep the location and the name of the program, so that shortcuts still work, and MUST NOT modify the settings, the dates of the last backups or the backups themselves.

#### Scenario: Desktop shortcut
- **WHEN** the application has been updated and is launched from an existing shortcut
- **THEN** the new version starts with the same folders, disks and language

### Requirement: Folder that cannot be modified
If the program is in a folder that the user cannot modify, the update SHALL open the download page in the browser instead of trying to replace the program.

#### Scenario: Protected folder
- **WHEN** the program is in `C:\Program Files` and the user asks for the update without administrator rights
- **THEN** the download page opens and the installed version is unchanged

### Requirement: Preparing a release
Pushing a version tag SHALL produce a draft release with the program and its signed description, only if all tests pass and the tag matches the version of the program.

#### Scenario: Valid tag
- **WHEN** the tag `v0.2.0` is pushed on a commit of `main` whose version is 0.2.0
- **THEN** a draft release holds the signed program, and no installed application sees it until it is published

#### Scenario: Wrong tag
- **WHEN** the tag does not match the version of the program, or its commit is not in `main`
- **THEN** no release is created

#### Scenario: Failing test
- **WHEN** a test fails on Linux or on Windows
- **THEN** no release is created

### Requirement: Signing key kept out of reach
The signing key MUST only be available to the step that signs a release, and MUST NOT be available to other branches, pull requests, tests or builds.

#### Scenario: Pull request
- **WHEN** a pull request changes the workflows
- **THEN** its runs cannot read the signing key

### Requirement: Trying an update before publishing it
The application SHALL be able to take an update from a local folder, with the same checks as a published one, so that a draft can be tried from beginning to end.

#### Scenario: Draft tried in a virtual machine
- **WHEN** the files of a draft are in a folder given to the application at launch
- **THEN** the update is offered and installed as if it had been published

#### Scenario: Unsigned files
- **WHEN** the folder holds a program that is not correctly signed
- **THEN** no update is offered
