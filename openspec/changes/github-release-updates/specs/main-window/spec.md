# Spec Delta

## ADDED Requirements

### Requirement: Update link
When a newer version is available, the window SHALL show an "Update" link next to "Settings", without changing the main action. The link SHALL be hidden whenever "Settings" is.

#### Scenario: Newer version available
- **WHEN** a newer version is found while a disk is connected
- **THEN** the link appears in the title bar and "Back up" stays the main action, with the focus

#### Scenario: Backup in progress
- **WHEN** a backup is running, or a question or the review is shown
- **THEN** the link is hidden

#### Scenario: Smallest window
- **WHEN** the window has its smallest size in French
- **THEN** both links and the window buttons are entirely visible, even if the name of the application is not

### Requirement: Progress of an update
During an update, the window SHALL show its progress and offer to stop it until the program is replaced. Stopping or closing the window at that time SHALL need no confirmation, since nothing has changed yet.

#### Scenario: Download
- **WHEN** half of the program has been downloaded
- **THEN** the window says that the application is being updated and shows about 50%

#### Scenario: Stopping
- **WHEN** the user stops the update
- **THEN** the window goes back to the previous state and the link is still there

#### Scenario: Closing
- **WHEN** the user closes the window during the download
- **THEN** the application closes at once and the installed version is unchanged

### Requirement: Result of an update
After an update, the window SHALL say in one sentence whether it succeeded. A failure SHALL be presented as harmless, since backups still work, and MUST NOT hide the backup button when a disk is connected.

#### Scenario: Success
- **WHEN** the new version starts after an update
- **THEN** the window says that the application is up to date and gives its version

#### Scenario: Failure
- **WHEN** the update could not be done and a disk is connected
- **THEN** the window says so, says that backups work normally, and offers "Back up"
