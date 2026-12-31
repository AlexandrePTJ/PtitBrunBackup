# Proposal

## Why

The application is installed on the PC of a non-technical person who lives away from the maintainer. Replacing the program by hand means travelling or taking remote control, so fixes would rarely reach them. The update system must be in place before the first installation, because the version that brings it can only be installed by hand.

## What Changes

- At launch, the application checks in the background whether a newer version has been published as a GitHub release. This is its first use of the network.
- When there is one, a discreet "Update" link appears next to "Settings". Nothing is downloaded before the user clicks.
- One click downloads the program, checks its signature, replaces the running program and starts the new version.
- If anything fails, including the start of the new version, the previous version stays or comes back, and backups work as before.
- Pushing a version tag makes GitHub test, build and sign the program, then prepare a draft release. The maintainer tries it, then publishes it with one click.

Out of scope: updating without a click, several update channels, partial downloads, release notes in the application, an installer, a Windows code signing certificate.

## Capabilities

### New Capabilities

- `application-updates`: finding a newer published version, checking its origin, installing it without risking the working one, and publishing versions.

### Modified Capabilities

- `main-window`: a link to update, and the progress and result of an update.

## Impact

- New code: an update module, network access and program replacement in the Windows layer, a few texts in both languages. The backup engine does not change.
- Dependencies: one library to check signatures and one to compute SHA-256. The network functions are those of Windows.
- Repository: a release workflow, a protected environment holding the signing key, and a page describing how to publish a version.
- Privacy: GitHub sees the IP address of the PC and the time of the check. No other information is sent.
- Limits: the program must be in a folder that the user can modify, and the network of a work PC may block the download.
