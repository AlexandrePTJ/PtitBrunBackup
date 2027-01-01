# main-window Specification

## Purpose
Gives a non-technical person a single window that says in one sentence where their backups stand, and offers at most one main action at a time.

## Requirements

### Requirement: One state at a time
The window SHALL show a single state as a title and a short sentence. When an action is possible it SHALL be offered as a button; when the application is waiting for the user to connect or disconnect a disk, a frame SHALL say what is expected instead. The window MUST NOT show a disabled button.

#### Scenario: Disk available
- **WHEN** an authorized disk is connected, a folder is configured and no backup is running
- **THEN** the "Back up" button is shown

#### Scenario: Nothing to click
- **WHEN** no authorized disk is connected
- **THEN** no backup button is shown and the window asks to connect a disk

#### Scenario: Application not configured
- **WHEN** no disk is authorized or no folder is configured
- **THEN** the window says that folders and disks still need to be chosen and offers to open the settings

#### Scenario: Unreadable settings
- **WHEN** the configuration file is unreadable
- **THEN** the window says that backup is off, advises asking for help and offers to open the settings

### Requirement: Connected disks
The window SHALL show the connected authorized disks with their name and drive letter, without any order of preference between disks, and a single button SHALL back up to all of them.

#### Scenario: One disk
- **WHEN** only the disk "HOME" is connected, as `E:`
- **THEN** the title names "HOME (E:)" and the sentence gives the age of its last backup and its free space

#### Scenario: Two disks
- **WHEN** two authorized disks are connected
- **THEN** the title names both and the sentence says that files will be copied to both

#### Scenario: Three disks or more
- **WHEN** four authorized disks are connected
- **THEN** the title gives their number and each disk is listed with its name, letter and the age of its last backup

#### Scenario: Never backed up
- **WHEN** no backup has ever completed on a connected disk
- **THEN** the window says so for that disk

#### Scenario: Disks with the same identity
- **WHEN** two connected disks share the identifier of an authorized disk
- **THEN** the window names both and asks to disconnect one of them

### Requirement: Age of backups when no disk is connected
When no authorized disk is connected, the window SHALL show how long ago the last completed backup of each authorized disk took place. If the most recent of them is more than 14 days old, the title SHALL say that it is time to back up.

#### Scenario: Recent backup
- **WHEN** no disk is connected and the last backups were 6 days ago on one disk and 3 weeks ago on the other
- **THEN** the title asks to connect a disk and both ages are shown

#### Scenario: All backups are old
- **WHEN** no disk is connected and the most recent backup is 15 days old
- **THEN** the title says that it is time to back up

#### Scenario: Old backup but disk connected
- **WHEN** an authorized disk is connected and its last backup is 3 weeks old
- **THEN** the title names the connected disk

### Requirement: Progress
During a backup, the window SHALL show a search phase, then the current disk and a percentage based on the total volume to copy across all disks, and remain responsive. It SHALL also show the number of files to copy to that disk, the position and name of the current file, and an estimate of the time left for the whole backup. Access to the settings SHALL be hidden until the backup ends.

#### Scenario: Search
- **WHEN** the application is comparing files
- **THEN** the window says that it is looking for changes, without a percentage, and that it will then show what will be copied

#### Scenario: Copy in progress
- **WHEN** half of the volume to copy has been copied
- **THEN** the progress shows about 50% and the name of the disk being written

#### Scenario: Current file
- **WHEN** the 12th of 340 files is being copied
- **THEN** the window shows "File 12 of 340" and the name of the file, shortened if it does not fit on one line

#### Scenario: Time left
- **WHEN** the copy has lasted long enough to know its speed
- **THEN** an approximate time left is shown, rounded to the minute; before that, none is shown

### Requirement: Review before the copy
After the search and any question about unusual changes, the window SHALL show what is about to be copied and wait for the user to start the copy or cancel. It SHALL show new, changed and deleted files and the size to copy, without zeros, and how long replaced or deleted files are kept. Disks that were refused or cannot be backed up SHALL NOT appear.

#### Scenario: One disk
- **WHEN** one disk needs 132 files, among them 34 new and 12 changed files of Documents, where 3 were deleted
- **THEN** the title gives the 132 files and the disk, the sentence the size to copy and the free space, and each folder has its own line, such as "34 new, 12 changed, 3 deleted"

#### Scenario: Several disks
- **WHEN** several disks can be backed up
- **THEN** a single review has one line per disk, with its files to copy, its deleted files and the size, or "Already up to date"

#### Scenario: Only deleted files
- **WHEN** files were deleted but none has to be copied
- **THEN** the title says that there are no files to copy, and the deleted files are shown

#### Scenario: Cancelling
- **WHEN** the user cancels the review
- **THEN** nothing is written and the window goes back to the connected disks

#### Scenario: Closing during the review
- **WHEN** the user closes the window during the review
- **THEN** the application closes without a question and nothing is written

#### Scenario: Disk unplugged during the review
- **WHEN** a disk shown in the review is unplugged
- **THEN** its line disappears and the result will say that it was not backed up
- **AND** if no other disk is left, the window says at once that the disk is no longer connected

#### Scenario: Nothing to do
- **WHEN** every disk is already up to date and everything could be read
- **THEN** there is no review, the window says that the disks are up to date and advises ejecting them, and the date of the last backup is updated

#### Scenario: Not enough height
- **WHEN** the lines do not fit
- **THEN** the illustration disappears, then the lines scroll, and both buttons stay visible

### Requirement: Interrupting a backup
The window SHALL offer to stop the backup during the search and the copy. During these phases, stopping and closing the window SHALL both require confirmation, and the backup SHALL continue while the question is shown.

#### Scenario: Stopping confirmed
- **WHEN** the user asks to stop and confirms
- **THEN** the backup stops without leaving a partial file under a final name and the window stays open

#### Scenario: Closing confirmed
- **WHEN** the user closes the window during a backup and confirms
- **THEN** the backup stops without leaving a partial file under a final name and the application closes

#### Scenario: Continuing
- **WHEN** the user chooses to keep backing up
- **THEN** the backup goes on as if nothing had been asked

#### Scenario: Backup ends while the question is shown
- **WHEN** the backup ends before the user answers
- **THEN** the question disappears and the result is shown

### Requirement: Result
At the end, the window SHALL distinguish, in non-technical terms, a successful backup, a backup with items not copied, and a failure with its cause and what to do. If results differ between disks, it SHALL give the result of each.

#### Scenario: Success
- **WHEN** all files have been processed
- **THEN** the window says that the files are safe and names the disks

#### Scenario: Items not copied
- **WHEN** two files were locked
- **THEN** the window says that two items were not copied and offers to see the list or back up again

#### Scenario: Disk disconnected during the copy
- **WHEN** the disk is disconnected during the copy
- **THEN** the window says that the backup stopped and that files are still on the PC, and asks to reconnect the disk
- **AND** the backup button returns by itself once the disk is connected again

#### Scenario: Different results
- **WHEN** one disk was backed up and the other lacks space
- **THEN** the title says which disk is up to date and which is not, and each disk is listed with its own result

#### Scenario: Links ignored
- **WHEN** everything was copied except symbolic links or junctions
- **THEN** the window presents a success, mentions the ignored links and offers to see the list

#### Scenario: Unexpected end
- **WHEN** the backup ends because of an internal error
- **THEN** the window says that the backup stopped and never presents it as successful

### Requirement: Truthful statements
The result SHALL only state what is guaranteed. It MUST advise ejecting the disk before unplugging it after a success, and SHALL say that the previous backup is untouched only if nothing was modified on the disk.

#### Scenario: Unplugging after a success
- **WHEN** the backup succeeded
- **THEN** the window advises ejecting the disk before unplugging it

#### Scenario: Stopped during the search
- **WHEN** the user stops the backup before anything was written to the disk
- **THEN** the window says that the previous backup is untouched, not that it is incomplete

#### Scenario: Stopped during the copy
- **WHEN** the user stops the backup while a disk is being written
- **THEN** the window says that the backup of that disk is incomplete

### Requirement: Duration of the result
The result SHALL stay displayed until the user acts or an authorized disk is connected.

#### Scenario: Disk unplugged after a success
- **WHEN** the backup succeeded and the disk is then disconnected
- **THEN** the result stays displayed

#### Scenario: Next disk connected
- **WHEN** the result is displayed and another authorized disk is connected
- **THEN** the window shows the connected disks and the backup button

### Requirement: List of items not copied
The window SHALL list the items that were not copied, grouped by reason, each group with advice and each item with its name and complete location.

#### Scenario: Several reasons
- **WHEN** two files were open in another application and one was denied access
- **THEN** the list shows two groups, each with its own advice

#### Scenario: Long location
- **WHEN** the location of a file does not fit on one line
- **THEN** it continues on the next line and is never truncated

### Requirement: Questions about unusual changes
When a confirmation is required before modifying a disk, the window SHALL ask one question per folder concerned, naming the folder and the disk, giving the number of files, and presenting not backing up as the main choice.

#### Scenario: Many changes
- **WHEN** 412 of the 1,038 files of a folder were changed or deleted
- **THEN** the question gives both numbers, says when this is normal and advises asking for help otherwise

#### Scenario: Several folders on the same disk
- **WHEN** two folders of a disk require confirmation and the user accepts the first and refuses the second
- **THEN** nothing is modified on that disk

#### Scenario: Refusal
- **WHEN** the user refuses a question
- **THEN** no other question is asked for that disk

### Requirement: Adapting to the window size
The window SHALL be resizable down to 440 × 440 pixels at 100% scaling. The title and the action SHALL stay visible at every size, and no text SHALL be cut off.

#### Scenario: Smallest size
- **WHEN** the window has its smallest size and a disk has a 32-character name
- **THEN** the whole title and the action are visible

#### Scenario: Not enough height
- **WHEN** the text does not fit even without the illustration
- **THEN** the middle part scrolls and the action stays visible

### Requirement: Accessibility
Every action SHALL be usable with the keyboard, with a visible focus. State changes SHALL be announced to screen readers, and illustrations MUST NOT be the only way to convey information. The window SHALL follow the light or dark setting of Windows and its setting to reduce animations.

#### Scenario: Keyboard only
- **WHEN** the user only uses the keyboard
- **THEN** they can back up, answer questions, change the settings and close the application

#### Scenario: Focus when the window changes
- **WHEN** a question appears while the user is using the keyboard
- **THEN** the focus goes to the answer that changes nothing, and a key held down does not answer it

#### Scenario: Screen reader
- **WHEN** the copy ends while a screen reader is active
- **THEN** the new title is announced and the illustration is ignored

#### Scenario: Animations turned off
- **WHEN** Windows is set to turn animations off
- **THEN** nothing moves except the progress bar, which advances in steps

### Requirement: Version
The settings SHALL show the version of the application.

#### Scenario: Asking for help
- **WHEN** the user opens the settings
- **THEN** the version number is shown at the bottom

### Requirement: Single instance
Only one instance of the application SHALL run at a time per Windows session.

#### Scenario: Second launch
- **WHEN** the application is launched while already open
- **THEN** no second backup can be started in parallel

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
During an update, the window SHALL show its progress and offer to stop it until the program is replaced. Stopping or closing the window at that time SHALL need no confirmation, since nothing has changed yet. While the program is being replaced, the window SHALL stay open.

#### Scenario: Download
- **WHEN** half of the program has been downloaded
- **THEN** the window says that the application is being updated and shows about 50%

#### Scenario: Stopping
- **WHEN** the user stops the update
- **THEN** the window goes back to the previous state and the link is still there

#### Scenario: Closing
- **WHEN** the user closes the window during the download
- **THEN** the application closes at once and the installed version is unchanged

#### Scenario: Replacement
- **WHEN** the program is being replaced and the new version is starting
- **THEN** the window says that it is restarting, cannot be closed, and closes by itself once the new version is shown

### Requirement: Result of an update
After an update, the window SHALL say in one sentence whether it succeeded. A failure SHALL be presented as harmless, since backups still work, and MUST NOT hide the backup button when a disk is connected. A problem that prevents backups SHALL be shown instead.

#### Scenario: Success
- **WHEN** the new version starts after an update
- **THEN** the window says that the application is up to date and gives its version

#### Scenario: Failure
- **WHEN** the update could not be done and a disk is connected
- **THEN** the window says so, says that backups work normally, and offers "Back up"

#### Scenario: Settings that the new version cannot read
- **WHEN** the new version starts and the settings are unreadable
- **THEN** the window says that backup is off rather than that the application is up to date
