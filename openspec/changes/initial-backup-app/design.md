# Design

## Context

New project, developed on Linux and run on Windows 10/11 without administrator rights. The repository will be hosted on GitHub. Motivation: see proposal.md. Expected behavior: see specs/.

## Goals / Non-Goals

**Goals:**
- Test all backup logic on Linux, without Windows or the interface.
- Ship a single `.exe` that needs no installation.
- Keep Windows-specific code in a thin layer.
- Make a missing translation a build or test failure, not a surprise at runtime.

**Non-Goals:**
- Supporting Linux or macOS as a target.
- Copying locked files through VSS, which requires administrator rights.
- Verifying content by hash at every backup.
- Supporting languages other than English and French for now.

## Decisions

### Rust and Slint
Rust produces a standalone executable and forces I/O errors to be handled. Slint provides a declarative interface, and its software renderer avoids depending on the graphics driver.
The choice was reviewed against the final design: dashed frames, SVG illustrations, an embedded font, a custom title bar, dark theme and animation were all reproduced in a prototype, since removed (commit `620f330`), within 1 to 2 pixels of the mockups.
Rejected: egui (centered, wrapping and resizable layouts are harder, no gain here), Tauri (closest to the HTML mockups but adds a web stack and WebView2; fallback if the prototype fails on Windows), C#/Avalonia (viable, Rust preferred).

### Interface design
`design-ptitbrunbackup/` is the reference: `DESIGN.md`, then `ecrans/X1-Regles.html` for colors and sizes, `ecrans/X2-Textes.html` for texts, then the screens. The mockups are not code to reuse. Differences decided afterwards:

- Success advises ejecting the disk. File contents are flushed, but the final renames are not, and flushing a whole volume requires administrator rights. "You can unplug the disk" would therefore not be guaranteed.
- Stopping during the search says that the previous backup is untouched, since nothing has been written.
- The question asked by "Stop" speaks of stopping, not closing, because the window stays open.
- "Settings" is hidden during a backup.
- Several folders with unusual changes give one question each. The engine asks once per disk with the list of folders, so the interface asks in turn and answers no at the first refusal.

The window draws its own title bar, as in the mockups. If it misbehaves on Windows, the system title bar comes back and "Settings" moves just below it.

### From engine to screen
The box closes in 1.1 s at the end of the copy and stays closed for 0.4 s, instead of the 300 ms of the design, which nobody noticed.

A pure function turns the disks, the settings, the running backup and its reports into a screen description, tested without a window. The Slint files only draw it. The engine is unchanged: whether a disk was modified before an interruption is deduced from its start event.

### Built-in copy engine
Rejected: rsync (requires Cygwin/MSYS2 or WSL, mainly useful over a network) and Robocopy (overall progress hard to extract, text output to parse, no dated archive).

### Three modules
```
ui (Slint) <--channel--> engine (pure Rust)
    |
    +------> platform (trait) --> Windows implementation
                              --> simulated disks (trials, on Windows too)
                              --> fake implementation (dev and tests)
```
The engine receives paths, a clock and a cancellation signal. It runs in a dedicated thread and emits events: analysis, progress, confirmation required, end. It never produces display text: errors and results are typed values that the interface translates.

### Analyze, then execute
1. **Analysis**, without writing: a single scan of the sources, then of the copy on each connected disk, producing one plan per disk (to copy, to archive, errors, bytes).
2. **Checks** per disk: missing folders, massive change, free space. A rejected disk is set aside and the others continue.
3. **Review**: the interface shows the plans and the engine waits, for as long as needed. The answer is given per disk: start, cancel, or lost.
4. **Execution** of the plans, one disk after the other.
5. **Finalization** of each disk as soon as its plan ends: purge, configuration copy, recording its date.

All disks are analyzed before the first copy so that questions and the review are grouped, and the user can walk away once the copy has started. The downside is that the plan of the second disk may be out of date: source metadata is read again when copying, and a file that has since disappeared is ignored until the next backup.

The review makes this delay unlimited, hence three precautions:
- When the user starts the copy, the interface checks that each disk still has the identifier and the drive letter that were compared. Otherwise another disk could be written.
- A disk unplugged during the review does not come back into it, since it may have been changed elsewhere.
- A source folder that can no longer be found is reported as missing. Its files used to be ignored one by one, as deleted files are, and the backup looked successful.

A file deleted, then restored during the review still has its copy moved to `_Archive`; the next backup copies it again.

A directory that cannot be read is excluded from the plan: its content must never be interpreted as deleted.

Disks are processed serially rather than in parallel, which avoids concurrent reads of the source disk and keeps progress and errors simple. Copying the first disk to the second is rejected because an error would propagate.

### Replacing a file
1. Copy to a temporary name `*.ptitbrun-tmp` in the destination folder, carry over the modification date, then flush to disk.
2. Rename the old version into `_Archive`.
3. Rename the temporary file to its final name.

An interruption between 2 and 3 leaves the file missing from the up-to-date copy but present in `_Archive`; the next backup copies it again. If the size or date of the source changes during the copy, the file is reported as not copied. Remaining temporary files are deleted at the start of the next run.

### Comparison by size and date
The tolerance is 2 seconds because FAT32 and exFAT have limited precision. Hashing would require reading all data every time. Names are compared ignoring case, as on Windows.

### Disk identification
The volume serial number (`GetVolumeInformationW`) is the identifier, and the configuration holds a list of them. A sector-by-sector clone has the same number, hence the refusal to use duplicates. Many USB hard drives are reported as `DRIVE_FIXED`, so external disks are determined by bus type (`IOCTL_STORAGE_QUERY_PROPERTY`, USB bus) rather than by `GetDriveTypeW` alone. Presence is polled every 2 seconds, which is simpler than `WM_DEVICECHANGE` and sufficient.

### Configuration and state
`%APPDATA%\PtitBrunBackup\config.toml` holds the settings and `state.toml` the last backup date of each disk, indexed by volume identifier. Both are written through a temporary file and then renamed.

```toml
version = 1
language = "auto"          # auto, en, fr
retention_days = 180

[[disks]]
volume_id = "7A3F-19C2"
name = "BACKUP 1"

[[disks]]
volume_id = "B214-88E0"
name = "BACKUP 2"

[[folders]]
source = 'C:\Users\User\Documents'
destination = "Documents"

[[removed_folders]]
source = 'C:\Old\Photos'
destination = "Photos"
```

`removed_folders` reserves names already assigned: a disconnected disk may still hold the copy of a removed folder, which the application cannot check at that moment. `retention_days` can only be changed in the file. TOML is preferred to JSON for readability and unescaped Windows paths.

Changing the language rewrites the last saved configuration with only the `language` field updated, so pending edits in the settings are not saved by accident.

### Translations
English is the source language in code, and French is provided as a gettext `.po` file embedded in the executable. The prototype confirmed that Slint covers the need by itself: `with_bundled_translations` in the build script, plurals in `@tr`, and `select_bundled_translation` to switch at runtime. Fluent, the planned fallback, is not needed.

Texts that depend on data (errors, sizes, ages) are functions of a Slint global, `Texts`, called from Rust. Everything therefore goes through a single translation file. After a change of language, the application recomputes all displayed texts. A test compares the interface files with the French file and fails on any missing, unused or inconsistent entry.

The Windows folder picker is drawn by the system and follows the Windows language, not the application setting.

### Previous versions
Each disk has its own. One folder per backup, `_Archive\YYYY-MM-DD_HHMM`, with a `_2`, `_3`… suffix on collision, created only when needed. `_Archive` is understandable in both languages and never translated, otherwise changing the language would split the history. Age is read from the name, not from metadata. The purge ignores unrecognized names and future dates.

### Long paths
Windows access uses the `\\?\` prefix to exceed 260 characters, especially under `_Archive` where paths get longer.

### Repository and continuous integration
Code, comments, commits and documentation are in English; the user guide exists in English and French. GitHub Actions runs the tests on Linux and Windows and builds the `.exe` on Windows. This makes cross-compilation from Linux optional. The project code is under the MIT license, subject to checking compatibility with the chosen Slint license.

## Risks / Trade-offs

- [Disk unplugged right after a success] → The message advises ejecting it; an interrupted rename leaves the file in `_Archive` and the next backup copies it again.
- [OneDrive files available online only] → Reading them triggers a download; a failure is reported as a file not copied. To be checked on the target PC, where Documents may be redirected to OneDrive.
- [Open Outlook archive or document] → Reported at the end; the guide advises closing applications before backing up.
- [FAT32 disk: 4 GB file limit, dates shifted by daylight saving] → Recommend NTFS or exFAT; the copy failure is reported.
- [Large file modified often] → Each version stays in `_Archive` for 180 days; the space check prevents running out of space mid-copy.
- [Ransomware] → The safeguard warns about a massive change but does not protect a disk left connected; the guide advises disconnecting disks and, ideally, not connecting both at once.
- [Second disk forgotten] → The age of each disk is shown whenever no disk is connected. The result deliberately does not mention the absent disk.
- [Unencrypted data] → Anyone can read a lost disk; BitLocker remains possible independently of the application.
- [Unsigned executable] → SmartScreen may warn at first launch; documented in the README.
- [Slint license] → Check its terms and attribution requirements before adding the dependency.
- [Public repository] → No personal paths, names or disk identifiers in code, tests or documentation.

## Migration Plan

Copy the executable to the PC, create a shortcut, configure folders and disks, run a first backup on each disk, then open a few files from each. Rollback: delete the executable and `%APPDATA%\PtitBrunBackup`; the copies remain readable.
