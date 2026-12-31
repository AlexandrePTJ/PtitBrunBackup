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
- [ ] 5.6 Add `--simulate-disk <folder>` to use folders as external disks; verify with tests, then on Windows that a backup runs without any disk and that the real settings are unchanged

## 6. Interface

The first interface was rejected. Tasks 6.3 to 6.12 replace it, following `design-ptitbrunbackup/`.

- [x] 6.1 Set up English and French texts and an automated completeness check run by CI; verify that removing a French entry makes the check fail
- [x] 6.2 Detect connection and disconnection by polling; verify a state change within 5 seconds
- [ ] 6.3 Prototype the copy screen with the title bar, font, illustration, animation, dashed frame and dark theme; verify on Windows that it can be moved, resized, maximized and read at 100% and 150% scaling
- [x] 6.4 Compute the screen to show from the disks, settings, backup and reports, without a window; verify with a test for every state of the main-window spec, including the 14-day limit, three disks and an unexpected end
- [x] 6.5 Write all texts in English and French from `X2-Textes.html`, with the differences recorded in design.md and the reasons it does not cover; verify with tests in both languages for 0, 1 and several items
- [x] 6.6 Build everyday use (G1 to G7) and connect the engine; verify each screen against its mockup and that the window stays responsive during a large copy
- [x] 6.7 Build the questions (Q1 to Q3) and "Stop"; verify accepting, refusing, two folders on one disk, stopping during the search and the copy, closing, and a backup that ends while the question is shown
- [x] 6.8 Build the problems (H1 to H7) and the list (L1); verify each screen against its mockup, a mixed result and the return of the button after reconnecting the disk
- [x] 6.9 Build the settings (R1) in the same window, with the language choice; verify authorizing two disks connected in turn, explained rejections, that cancelling changes nothing, the immediate language switch and the unreadable configuration case
- [x] 6.10 Handle sizes, dark theme, reduced animations (read from Windows), the box that closes at the end of the copy, keyboard and screen reader (S1 to S5); verify the smallest window with a 32-character disk name in both languages and a full backup with the keyboard only
- [x] 6.11 Remove the first interface and the prototype; verify that no unused text, image or component remains and that all tests pass
- [ ] 6.12 Update the one-page user guides in English and French and the README; verify each step by following it in the application
- [x] 6.13 Keep the PC awake during a backup only, and show the version in the settings; verify with tests
- [x] 6.14 Show the files, the current one and the time left during a copy; verify with tests on the texts and on a simulated backup
- [x] 6.15 Show what will be copied before the first copy, and say when everything is already up to date; verify with tests that nothing is written before the user agrees, cancelling, closing, a changed file, a missing folder, a disk unplugged or replaced, and both languages

## 7. Validation on Windows

- [ ] 7.1 Run the full scenario with two real disks, connected together then in turn: configuration, first backup, modification, deletion, recovery from `_Archive`; verify that recovered files open
- [ ] 7.2 Test a document open in Word, a disconnection during a copy, then resuming; verify the messages and the state of the disk
- [ ] 7.3 Test a OneDrive folder containing an online-only file; verify that it is copied or reported
- [ ] 7.4 Review the application in French on a French Windows; verify that no English text remains and that no text is cut off
- [ ] 7.5 Turn off animations, switch Windows to dark mode and run Narrator; verify that the window follows both settings and that each new state is announced
- [ ] 7.6 Set the sleep delay to 1 minute and run a longer backup; verify that the PC stays awake until the end, then sleeps
