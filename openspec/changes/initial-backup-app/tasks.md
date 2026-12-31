# Tasks

## 1. Foundation

- [x] 1.1 Create the Rust project with `engine`, `platform` and `ui` modules and a `.gitignore`; verify that `cargo test` passes on Linux
- [x] 1.2 Check the Slint license terms, add the `LICENSE` file and state the conclusion and any required attribution in the README; verify that both files exist and agree
- [ ] 1.3 Add a GitHub Actions workflow that runs tests on Linux and Windows and builds the `.exe`; verify that it passes on GitHub and that the downloaded `.exe` opens an empty window on Windows
- [x] 1.4 Prototype translation with embedded French, a plural and a runtime switch, then record the chosen mechanism in design.md; verify the switch on a test window

## 2. Configuration

- [x] 2.1 Read and write `config.toml` (language, disks, folders, removed folders) and `state.toml` (date per disk) atomically; verify with round-trip tests using two disks and an invalid file left intact
- [x] 2.2 Assign destination names; verify with tests for duplicates, case, reserved name, name of a removed folder and folder added back
- [x] 2.3 Reject identical folders, nested folders and folders on an authorized disk; verify with one test per case

## 3. Analysis

- [x] 3.1 Scan sources and copies without following links; verify with tests for an empty folder, a looping link and an unreadable subfolder
- [x] 3.2 Produce one backup plan per disk (size, date within 2 seconds, case); verify with tests for addition, modification, deletion, no change and two disks of different ages
- [x] 3.3 Add per-disk safeguards: missing source, emptied source, massive change, insufficient space; verify with tests at the threshold boundaries and that nothing is written to the disk set aside

## 4. Execution

- [x] 4.1 Copy through a temporary file with date carried over, byte progress and cancellation; verify that cancelling mid-copy leaves no partial file under its final name
- [x] 4.2 Move replaced or deleted files to `_Archive`; verify with tests for preserved path, collision within the same minute and a file that became a folder
- [x] 4.3 Continue after a file error and produce a typed report without display text; verify that an unreadable file keeps its previous copy and that losing a disk stops the backup of that disk
- [x] 4.4 Clean up temporary files and resume after an interruption; verify with a test interrupting each step of the replacement
- [x] 4.5 Finalize each disk: purge, configuration copy, last backup date; verify with tests at 180 and 181 days, foreign name, future date and interrupted backup
- [x] 4.6 Chain the connected disks: analyses and confirmations first, then serial copies; verify with tests for two successful disks, failure of the first, refusal on one and a file that disappears between analysis and copy

## 5. Windows platform

- [x] 5.1 Define the platform interface and its fake implementation; verify that the application starts on Linux with two simulated disks and that two volumes with the same identifier are reported and unused
- [ ] 5.2 List external volumes with name, letter, identifier and free space; verify on Windows with a USB hard drive, a USB stick and an internal disk
- [x] 5.3 Read the Windows display language and map it to a supported language; verify with tests for `fr-FR`, `fr-CA`, `en-US` and `de-DE`
- [ ] 5.4 Support paths longer than 260 characters; verify on Windows by backing up and archiving such a file
- [ ] 5.5 Enforce a single instance; verify on Windows with a second launch

## 6. Interface

- [x] 6.1 Set up English and French texts and an automated completeness check run by CI; verify that removing a French entry makes the check fail
- [x] 6.2 Build the main window and its states (not configured, no disk, one of two disks, two disks, running, finished); verify each state in both languages with the fake platform
- [x] 6.3 Detect connection and disconnection by polling; verify a state change within 5 seconds
- [x] 6.4 Connect the engine: overall progress with current disk, confirmations, per-disk report, list of files not copied and reminder for the disconnected disk; verify that the window stays responsive during a large copy
- [x] 6.5 Translate every engine error and result, with plurals, relative dates and sizes; verify with tests in both languages for 0, 1 and several items
- [x] 6.6 Ask for confirmation when closing during a backup; verify both continuing and interrupting
- [x] 6.7 Build the configuration window (folders, authorized disks, save, cancel); verify authorizing two disks connected in turn, that cancelling changes nothing and that rejections are explained
- [x] 6.8 Add the language choice; verify the immediate switch, persistence, the return to Automatic, cancelling with unsaved folder changes and the unreadable configuration case
- [ ] 6.9 Write a one-page user guide in English and French (back up, switch disks, recover an old file, disconnect a disk); verify each step by following it in the application

## 7. Validation on Windows

- [ ] 7.1 Run the full scenario with two real disks, connected together then in turn: configuration, first backup, modification, deletion, recovery from `_Archive`; verify that recovered files open
- [ ] 7.2 Test a document open in Word, a disconnection during a copy, then resuming; verify the messages and the state of the disk
- [ ] 7.3 Test a OneDrive folder containing an online-only file; verify that it is copied or reported
- [ ] 7.4 Review the application in French on a French Windows; verify that no English text remains and that no text is cut off
