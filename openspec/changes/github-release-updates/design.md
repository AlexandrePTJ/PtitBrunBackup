# Design

## Context

The application is a single `.exe` without an installer, started from a shortcut, without administrator rights. It has never used the network. It is built by GitHub Actions with a static C runtime, and by hand with mingw for trials. Motivation: see proposal.md. Expected behavior: see specs/.

## Goals / Non-Goals

**Goals:**
- Test everything except the network and process functions of Windows on Linux.
- Leave no moment at which a failure requires someone to come and repair the PC.
- Keep the backup engine untouched.

**Non-Goals:**
- Protecting against someone who controls the GitHub account of the maintainer (see Risks).
- Resuming an interrupted download: the program is about 15 MB.

## Decisions

### Files of a release
| File | Content |
|---|---|
| `ptitbrun-backup.exe` | The program built by GitHub |
| `update.toml` | Format, version, size and SHA-256 of the program |
| `update.toml.sig` | Ed25519 signature of the exact bytes of `update.toml` |

The application reads `releases/latest/download/update.toml` and its signature from the repository. This address ignores drafts and prereleases, needs no account and does not count against the limits of the GitHub API, which is why the API is not used. The program is then downloaded from the address of its own version, so that a release published in between cannot mix two versions.

Signing a description rather than the program makes the version part of what is signed: an old program cannot be passed off as a new one. The signature is checked before the file is parsed.

### Two known public keys
The application embeds two public keys. The private key of the first is a GitHub secret. The private key of the second never goes to GitHub: it is kept by the maintainer, and is only used if the first is lost or stolen, to publish a version that embeds new keys. Without it, losing the only key would require replacing the program by hand.

Alternatives: signing on the PC of the maintainer (safer, declined to keep publishing automatic); a checksum alone (stored next to the program, so it only detects damaged downloads); Authenticode (yearly cost, and still worth adding later against SmartScreen warnings).

### Network
WinHTTP, from the `windows` crate already used: it follows the proxy and certificates of Windows, and avoids embedding a TLS library. Only HTTPS is accepted, including after a redirection. Sizes are limited (a few KB for the description, the signed size for the program) and each step has a time limit.

A small trait, `Source`, gives the files of a release. It has two implementations: GitHub, and a local folder given with `--update-from <folder>`. The second serves the tests on Linux and the trial of drafts; it is safe because the signature is still required.

### Replacing the program
Windows does not allow overwriting a running program, but allows renaming it. With `app.exe` the current name of the program, whatever it is:

```
 1. create and delete app.new.exe     fails -> folder not writable: open the download page
 2. download in memory, check size and SHA-256
 3. write app.new.exe
    rename app.exe     -> app.old.exe
    rename app.new.exe -> app.exe     fails -> rename app.old.exe back
 4. release the instance lock, start app.exe --updated
 5. wait up to 30 s for its confirmation
      confirmed        -> exit
      exited or silent -> end it, rename back, take the lock again and tell the user
```

An unchecked program is never written on the PC, and a stopped download leaves nothing behind. The previous version keeps running during step 5, so it has nothing to restart if the new one fails.

The new version confirms once its window has been shown, by creating a file in the data folder that contains its version, and then deletes `app.old.exe`. Whatever is left is deleted at the next launch. Renaming and starting are tried again for a few seconds, since an antivirus may hold a new file.

This is tested on Linux and Windows by a small real program that replaces itself (`tests/replacement.rs`).

### State of the window
The update is a separate state of the controller, exclusive with a running backup, like the settings. It reuses the progress bar and the existing illustrations. The result is a state that ends like the result of a backup: when the user acts or connects a disk.

In a 440-pixel window, two links and three buttons leave no room for the name of the application in French. The name is shortened or hidden first; it stays in the taskbar.

### Release workflow
A separate workflow, triggered by tags `v*`:

```
 check tag  ->  tests (Linux, Windows)  ->  build (Windows)  ->  sign and create the draft
 no secret      no secret                   no secret            environment "release"
```

- The key is a secret of the `release` environment, restricted to tags `v*`. Only the last job uses it and has write access to the repository.
- That job runs no code of the project: it signs with `openssl`, already present on the runner, and creates the draft with `gh`.
- It then checks the signature with the public key embedded in the application, so that a wrong key is found before publishing.
- Third-party actions of this workflow are pinned to a commit.
- The tests are shared with the existing workflow through a reusable workflow, so that they cannot differ.

## Risks / Trade-offs

- [GitHub account taken over] → The attacker could have their own program signed. Two-factor authentication, the restricted environment and pinned actions reduce the risk; the spare key allows taking back control afterwards. Accepted in exchange for automatic publishing.
- [Power cut between the two renames of step 3] → The program would be missing from its place, with `app.old.exe` beside it. The two operations follow each other immediately; the user guide says what to do. `ReplaceFile` would not help: Windows does not document it as atomic either.
- [Antivirus blocking a program that replaces itself] → The previous version comes back. To be tried on Windows with Defender, then on the target PC.
- [Network of the work PC blocking GitHub] → No link appears and backups work. The program is then replaced by hand.
- [Bad version published] → It is tried as a draft first. If it starts but is faulty, a newer version must be published, since older ones are refused.
- [Settings format changing one day] → The application refuses formats it does not know, and a version put back must read its settings. A change of format will need its own conversion and must not happen before the start is confirmed.
- [Application left open for days] → The check is only done at launch. Accepted.

## Migration Plan

1. Create the two key pairs, store the first private key in the `release` environment and the spare one outside GitHub.
2. Publish the first version with the update system, and install it by hand.
3. Publish a second version to check the whole path on a real PC.

Rollback: a version without the update system can be installed by hand at any time; the settings are the same.
