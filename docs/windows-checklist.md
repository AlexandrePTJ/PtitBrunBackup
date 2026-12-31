# Windows checklist

What remains to be checked on a real Windows PC. The numbers are those of the tasks of the archived
change `initial-backup-app`. Use test folders and disks, not the only copy of anything.

## Program

- [ ] The checks pass on GitHub, and the `.exe` built there opens on Windows (1.3)
- [ ] The icon is shown in File Explorer, on a desktop shortcut and in the taskbar
- [ ] A second launch does not open a second application (5.5)
- [ ] The window can be moved, resized, maximized and read at 100% and 150% scaling (6.3)

## Updates

The steps are in [releasing.md](releasing.md).

- [ ] A draft is installed with `--update-from`, then a published version with one click. The desktop
      shortcut, the icon and the settings still work, and Defender shows no warning
- [ ] The network is cut during the download: the installed version still works
- [ ] The program is in `C:\Program Files`: the download page opens

## Disks

- [ ] A USB hard drive and a USB stick are found with their name, letter and free space; an internal
      disk is not (5.2)
- [ ] A backup runs with `--simulate-disk <folder>` and no disk; the real settings are unchanged (5.6)

## Backups

- [ ] With two real disks, together then in turn: settings, first backup, modification, deletion, then
      recovery from `_Archive`. The recovered files open (7.1)
- [ ] A document open in Word, then a disk unplugged during a copy, then a new backup: the messages are
      right and the disk is complete at the end (7.2)
- [ ] A disk unplugged while the window shows what will be copied
- [ ] A file whose path is longer than 260 characters is backed up, then archived (5.4)
- [ ] An online-only OneDrive file is copied or reported (7.3)
- [ ] With a sleep delay of 1 minute, the PC stays awake until the end of the copy, then sleeps (7.6)

## Texts and accessibility

- [ ] Each step of the user guide works as written (6.12)
- [ ] On a French Windows, no English text remains and no text is cut off (7.4)
- [ ] Without animations, in dark mode and with Narrator, the window follows the settings and each new
      state is announced (7.5)
