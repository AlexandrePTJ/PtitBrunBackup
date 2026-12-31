# PtitBrunBackup

A very simple backup application for one situation: copying a few folders of a Windows PC to
external hard drives, with a single button. The interface is in English and French.

- **One way only**: the files of the PC are never modified.
- **Several disks**: all connected backup disks are updated one after the other.
- **Nothing is lost by mistake**: replaced and deleted files are kept for 180 days in dated folders.
- **For everyone**: one state and one main action at a time, usable with the keyboard only, in light
  or dark, with or without animations.
- **No lock-in**: the copies are ordinary files, readable in File Explorer.

User guide: [English](docs/user-guide.en.md) · [Français](docs/user-guide.fr.md)

## Installation

There is no installer: copy `ptitbrun-backup.exe` from the
[latest release](https://github.com/AlexandrePTJ/PtitBrunBackup/releases/latest) to the PC (Windows 10
or 11, 64 bits), in a folder that the user can modify, and create a shortcut. The executable is not signed, so Windows SmartScreen may show a warning at the first
launch: choose *More info*, then *Run anyway*.

Format the backup disks as NTFS or exFAT. FAT32 does not accept files over 4 GB.

## Updates

At launch, the application checks whether a newer version has been published on GitHub. If so, an
**Update** link appears next to **Settings**: one click downloads it, checks its signature, replaces
the program and restarts it. The previous version comes back if the new one does not start.

- Nothing is downloaded without this click, and no update can start during a backup.
- GitHub sees the IP address of the PC, as for any visit. Nothing else is sent.
- The program must be in a folder that the user can modify, so not in `C:\Program Files`. Otherwise,
  the link opens the download page.

[Publishing a version](docs/releasing.md) is described separately.

## Where things are stored

| Location | Content |
|---|---|
| `%APPDATA%\PtitBrunBackup\config.toml` | Settings. `retention_days` can only be changed here. |
| `%APPDATA%\PtitBrunBackup\state.toml` | Date of the last backup of each disk |
| `<disk>\PtitBrunBackup\<folder>` | Up-to-date copy of each folder |
| `<disk>\PtitBrunBackup\_Archive\<date>` | Replaced and deleted files |

The backup is not encrypted: anyone who finds a disk can read it. BitLocker can be used
independently.

## Trying it without a disk

Folders can stand for external disks, on Windows too:

```bat
mkdir C:\Test\HOME
mkdir C:\Test\OFFICE
.\ptitbrun-backup.exe --simulate-disk C:\Test\HOME --simulate-disk C:\Test\OFFICE
```

- The title bar shows *(simulation)*, and real external disks are ignored.
- The settings are separate, in `%APPDATA%\PtitBrunBackup-simulation`. The first time, choose the
  folders to back up and add the simulated disks, as with real ones.
- Renaming or moving a folder unplugs the disk, giving it back its name plugs it in again. Do it
  during a backup to simulate a disconnection; Windows only refuses while a large file is written.
- Two simulated disks whose `.volume-id` files have the same content cannot be told apart, like a
  disk and its clone.
- A backup with files to copy takes 20 seconds, however small they are, so that its progress can be
  seen. Change this with `--simulate-duration <seconds>`; 0 is the real speed. If nothing changed
  since the last backup, only the search is shown, as with real disks.
- Updates are not looked for, unless `--update-from <folder>` gives the files of a release. This
  option also works without simulated disks.
- Files are really copied, and the free space is the one of the disk that holds the folder.

## Development

The toolchain is defined in `rust-toolchain.toml`. The application only targets Windows, but
everything except disk detection can be developed and tested on Linux:

```sh
cargo test

# Simulated PC: subfolders of `disks` are connected disks, subfolders of `pc` can be backed up.
mkdir -p dev/disks/ONE dev/disks/TWO dev/pc/Documents
PTITBRUN_DEV_DIR=dev cargo run

# Draw every screen in both languages
mkdir -p dev/snapshots && cargo run --example snapshots -- dev/snapshots
```

GitHub Actions runs the tests on Linux and Windows and builds the executable. To build it from
Linux instead, with `mingw-w64` installed:

```sh
cargo build --release --target x86_64-pc-windows-gnu
```

Texts are written in English in `ui/*.slint` with `@tr(...)`, and translated in
`translations/fr/LC_MESSAGES/ptitbrun-backup.po`. `cargo test` fails if a translation is missing.

The specifications and the design are in [openspec](openspec/).

## License

The code of this project is under the [MIT license](LICENSE).

The interface uses [Slint](https://slint.dev), under its
[Royalty-free license 2.0](https://github.com/slint-ui/slint/blob/master/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md).
It allows distributing desktop applications, whatever the license of their own code, provided that
Slint is credited. The badge below does it, since this page is public and is where the application
is downloaded from: keep it.

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-light.svg)](https://slint.dev)

The interface uses the [Nunito](https://github.com/googlefonts/nunito) font, embedded in the program,
under the [SIL Open Font License 1.1](ui/fonts/OFL.txt).
