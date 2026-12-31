# PtitBrunBackup user guide

## Backing up

1. Close Word, Outlook and your other applications: an open file may not be copied.
2. Open PtitBrunBackup and connect a backup disk. Its name appears after a few seconds.
3. Click **Back up**. After a few minutes, the window shows what will be copied.
4. Click **Start the backup**. You can now walk away, but leave the disk connected: the PC will not go
   to sleep by itself.
5. Read the result:

- **Your files are safe**: everything is backed up. Eject the disk before unplugging it.
- **Already up to date**: nothing had changed since the last backup. Eject the disk too.
- **Almost everything is safe**: click **See the list** to know what was not copied and what to do,
  then **Back up again**.
- **Another message**: the backup is not complete. The sentence below the title says what to do. Your
  files are still on the PC.

To stop a running backup, click **Stop**. It will be incomplete: do it again when you can.

## If a question appears

The application asks for your agreement when **many files have changed** or when a **folder is now
empty**. If you did not do this yourself, choose **Do not back up** and ask for help: your previous
backup will stay untouched.

## Switching disks

1. Eject and unplug the first disk (see below), then connect the second one.
2. Wait until its name appears, then click **Back up** and **Start the backup**.

When no disk is connected, the window shows how old the backup of each one is. Keep one of them away
from the PC, and avoid connecting both at the same time: an accident would then affect only one.

## Recovering a file

1. Connect a backup disk and open it in File Explorer, then open the `PtitBrunBackup` folder.
2. For the latest version, open the folder it was in, such as `Documents`.
3. For a deleted file or an older version, open `_Archive`, then the folder of the right date. Each
   one holds the files that were replaced or deleted by the backup of that day.
4. Copy the file to the PC. Do not move it, and do not work directly on the disk.

Old versions are kept for 180 days.

## Disconnecting a disk

1. Wait until the backup is finished.
2. Click the *Safely Remove Hardware* icon near the clock, then *Eject*.
3. Unplug the disk when Windows says so.

## Updating the application

When a new version exists, **Update** appears at the top of the window. Click it when you have a
minute: the application downloads the new version, then closes and opens again by itself. Your
settings and your backups do not change. To give up during the download, click **Stop**.

If the update could not be done, you can back up as usual and try again another day.

If the power goes out at that very moment and the application no longer opens, look in its folder: if
`ptitbrun-backup.old.exe` is there, rename it to `ptitbrun-backup.exe`, or ask for help.

## Changing the settings

Click **Settings** to choose the folders, the disks and the language. A disk must be connected to be
added. Removing a folder or a disk from the list never deletes what is already backed up. The
version number, useful when asking for help, is at the very bottom.
