# PtitBrunBackup user guide

## Backing up

1. Close Word, Outlook and your other applications: an open file may not be copied.
2. Connect a backup disk and open PtitBrunBackup. A green dot appears next to the disk.
3. Click **Back up** and wait for the result.

- **Green**: everything is backed up.
- **Orange**: some items were not copied. Click **Details** to see which ones, close the
  applications using them, then back up again.
- **Red**: the backup was not done or was interrupted. The message explains why.

If the application reports **many changes** that you did not make, choose **Do not back up** and ask
for help.

## Switching disks

1. Disconnect the first disk (see below) and connect the second one.
2. Wait for its green dot, then click **Back up** again.

The window shows the date of the last backup of each disk. Keep one of them away from the PC, and
avoid connecting both at the same time: an accident would then affect only one.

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

## Changing the settings

Click **Settings** to choose the folders, the disks and the language. A disk must be connected to be
added. Removing a folder or a disk from the list never deletes what is already backed up.
