# PtitBrunBackup: design brief

Design the interface of a small Windows desktop application that backs up a few folders to external
hard drives. The backup engine already exists and works. A first interface was built and rejected:
**start from scratch**, do not try to guess or improve it.

The UI technology is open. Design what is right for the user; the technology will follow.

## The user

One person, on their work PC. Not technical, and not interested in becoming so. They want to know two
things: *are my files safe?* and *what do I have to do now?*

They own two external drives and back up to one, then the other, usually connecting them in turn.
They open the application every few days or weeks, so nothing can rely on habit: it must be obvious
again each time.

A second person, comfortable with computers, configures the application once and helps from time to
time. Settings are mostly for them.

## What success looks like

- Within two seconds, without reading much, the user knows whether they are up to date.
- There is one obvious thing to do at any time, and a single click starts a backup.
- During a backup, they can walk away, and understand the result at a glance when they come back.
- When something goes wrong, they know whether it is serious and what to do, without feeling at fault.
- It feels calm, trustworthy and a little warm. Not an IT tool, not a toy.

## How it works

1. The user connects a drive. The application recognizes it by itself within seconds.
2. They click **Back up**. The application looks for changes, then copies them.
3. If two authorized drives are connected, both are done one after the other, from the same click.
4. The result is shown for each drive, with a reminder about a drive that was not connected.

Good to know:

- Only drives chosen in the settings are used. Any other USB device is ignored.
- Replaced or deleted files are kept on the drive for 180 days. They are recovered with File
  Explorer, not in the application.
- There is no schedule, no cloud, no account and no notification.

## Screens and states

### Main window

Information available for each authorized drive: name, connected or not, drive letter and free space
if connected, date of the last completed backup (or never).

| State | What the user must understand | Possible action |
|---|---|---|
| Not configured | Folders or drives must be chosen first | Open settings |
| No drive connected | Which drives can be connected, and how old each backup is | None: connect a drive |
| One drive of two connected | Ready; the other drive has its own age | Back up |
| Both drives connected | Ready; both will be done | Back up |
| Looking for changes | Working, duration unknown | Close, with confirmation |
| Copying | Which drive, overall percentage | Close, with confirmation |
| Finished: success | Everything is safe on this drive | Switch drives, or close the window |
| Finished: some items not copied | Mostly fine; a few items need attention | See the list, back up again |
| Finished: failed | Not backed up, and why | Depends on the reason |
| Settings unreadable | Backup is disabled, help is needed | Open settings |
| Two drives with the same identity | Neither will be used until one is unplugged | None: unplug one |

A finished backup can mix results: success on one drive, failure on the other.

Reasons for failure: drive unplugged during the backup, not enough room (with the amount missing),
drive full, refused by the user, interrupted by the user, no folder found, drive not writable.

### Questions that interrupt

- **Many changes detected.** Many files changed or disappeared since the last backup of this drive.
  It is either normal (a big cleanup) or a sign of trouble (a virus, a mistake). The safe choice is
  not to back up. Shown before copying, once per drive concerned. Data: drive, folder, number of
  files affected out of the total, or "this folder is now empty". This is the most delicate moment of
  the application: it must be taken seriously without causing panic.
- **Closing during a backup.** The backup would be incomplete. The safe choice is to continue.

### List of items not copied

From zero to several hundred lines. Each has a full path, often long, and a reason: open in another
application, access denied, modified during the backup, too large for the drive, folder not found,
and a few rarer ones.

### Settings

- **Folders**: list, add with the Windows folder picker, remove. A folder can be refused, with an
  explanation (already covered by another folder, located on a backup drive).
- **Drives**: authorized ones, connected or not, and other connected ones that can be authorized. A
  drive must be connected to be added.
- **Language**: Automatic, English, Français. Applies immediately.
- Save and Cancel for folders and drives. Removing something never deletes existing backups: this is
  worth making clear.

It is a separate window today; that can change.

## Open questions for the design

- What is the main subject of the window: the drives, the button, or one overall status such as
  "You are up to date"?
- When does an old backup become a concern, and how is that shown without nagging? No threshold is
  defined yet.
- How should the rhythm of two drives be expressed, so that connecting the second one comes naturally?
- How can the result of the last backup remain meaningful when the window is reopened days later?
- How much personality: illustration, icon, tone of voice?

## Constraints

- **Languages**: English and French, both complete. French is often 30% longer. Nothing may be cut
  off, and no text may be part of an image.
- **Plain words**: no jargon such as sync, volume, mirror or archive in the main window.
- **Readability**: comfortable text size, strong contrast (WCAG AA), and never color alone to convey
  a state.
- **Keyboard and screen reader**: everything reachable, with a visible focus.
- **Window**: small and resizable, about 560 × 520 as a starting point. Windows display scaling from
  100% to 200%.
- **Themes**: light first; a dark version is welcome.
- **Real content**: one to four drives, names from "E:" to 32 characters, unnamed drives, paths over
  100 characters.

## Sample content

Use this rather than placeholder text.

| | English | French |
|---|---|---|
| Drives | BACKUP 1 (E:), BACKUP 2 | SAUVEGARDE 1 (E:), SAUVEGARDE 2 |
| Free space | 410 GB free | 410 Go libres |
| Age | Last backup: 6 days ago / 3 weeks ago / never | Dernière sauvegarde : il y a 6 jours / il y a 3 semaines / jamais |
| Main action | Back up | Sauvegarder |
| No drive | Connect a backup disk to start | Branchez un disque de sauvegarde pour commencer |
| Copying | Backing up to BACKUP 1… 31% | Sauvegarde vers SAUVEGARDE 1… 31 % |
| Success | Backup successful. | Sauvegarde réussie. |
| Partial | Backup finished, but 2 items were not copied. | Sauvegarde terminée, mais 2 éléments n’ont pas été copiés. |
| Unplugged | Backup interrupted: the disk is no longer connected. Reconnect it and start again. | Sauvegarde interrompue : le disque n’est plus branché. Rebranchez-le et recommencez. |
| Other drive | Remember BACKUP 2 too, it was not connected. Last backup: 3 weeks ago. | Pensez aussi à SAUVEGARDE 2, qui n’était pas branché. Dernière sauvegarde : il y a 3 semaines. |
| Many changes | Documents: 412 of the 1,038 files already backed up were changed or deleted. | Documents : 412 des 1 038 fichiers déjà sauvegardés ont été modifiés ou supprimés. |
| Safe choice | Do not back up | Ne pas sauvegarder |
| Risky choice | Continue anyway | Continuer quand même |
| Item not copied | C:\Users\User\Documents\Clients\2026\Quotes\Quote 118.docx: open in another application | C:\Users\User\Documents\Clients\2026\Devis\Devis 118.docx : ouvert dans une autre application |

These texts can be rewritten if the design calls for it, in both languages.

## What to produce

**First round.** Two or three clearly different directions, in French, each showing the same three
states of the main window: one drive of two connected, copying, and finished with the second drive
still to do. For each, say in a few lines what idea it is built on.

**Once a direction is chosen.**

1. Every state of the main window, both questions, the list of items not copied, and the settings.
2. The longest French texts, four drives, and the smallest window size.
3. The rules needed to build it: colors, type sizes, spacing, components and their states, and what
   moves when the window is resized.
