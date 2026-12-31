# Tasks

## 1. Trusted description of a version

- [x] 1.1 Read `update.toml` and compare versions; verify with tests for a newer, equal and older version, an unknown format and an invalid file
- [x] 1.2 Check the signature against the two embedded public keys before parsing; verify with tests for each key, an unknown key, an altered file and a missing signature
- [x] 1.3 Add the `Source` trait with the local folder and `--update-from <folder>`, and document it in the README; verify with tests that size limits apply and that invalid arguments are explained

## 2. Replacing the program

- [x] 2.1 Download to a file next to the program, with progress, cancellation, size and SHA-256 checks; verify with tests that an interrupted, too long or altered download leaves only the installed program
- [x] 2.2 Swap the programs, wait for the confirmation and put the previous one back if needed; verify with tests for a success, a failure of each rename, a new version that exits, one that stays silent and a program renamed by the user
- [x] 2.3 Confirm the start with `--updated` and clean up leftovers at launch; verify with tests that settings and dates are unchanged and that a confirmation for another version is ignored

## 3. Windows

- [ ] 3.1 Download through WinHTTP with time limits, HTTPS only and a generic application name; verify in a Windows test on GitHub Actions with a public file, a missing file and an unknown host
- [ ] 3.2 Start and watch the new version, release the instance lock before, and open the download page if the folder cannot be modified; verify in a Windows test that a small running program replaces itself, then that it comes back when the new one fails

## 4. Window

- [x] 4.1 Check in the background at launch, except in a simulation without `--update-from`; verify with interface tests that a slow or failing source changes nothing
- [x] 4.2 Show the "Update" link beside "Settings"; verify with tests that it follows the visibility of "Settings" and keeps the focus on "Back up", and with pictures at 440 pixels in both languages
- [x] 4.3 Show the progress, stopping and closing; verify with tests that no backup can start meanwhile and that stopping goes back to the previous state
- [x] 4.4 Show the result, with all texts in English and French; verify with tests for a success and a failure, with and without a disk, and using only the keyboard
- [x] 4.5 Explain updates in both user guides, including what to do if the program is missing after a power cut; verify that the names of the buttons match the application

## 5. Publishing

- [ ] 5.1 Create the two key pairs with the maintainer, embed the public keys, store the first private key in the `release` environment restricted to tags `v*`; verify that a run on a branch cannot read it and that the maintainer has a copy of both
- [ ] 5.2 Share the tests between the two workflows and add the release workflow; verify that a wrong tag, a tag outside `main` and a failing test create no release
- [ ] 5.3 Sign, check the signature with the embedded key and create the draft; verify that the draft holds the three files and is not visible to the application
- [ ] 5.4 Write `docs/releasing.md`: changing the version, tagging, trying the draft, publishing, and replacing a lost or stolen key; verify by following it for the first release

## 6. Validation on Windows

- [ ] 6.1 In the virtual machine, update from a draft with `--update-from`, then from a published release; verify the shortcut, the settings, the icon and the reaction of Defender
- [ ] 6.2 Cut the network during the download, then update a program located in `C:\Program Files`; verify that the installed version still works
