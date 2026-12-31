# Publishing a version

Installed applications offer the latest published release. A draft is invisible to them.

## Usual steps

1. On `develop`, change `version` in `Cargo.toml`, run `cargo check` to update `Cargo.lock`, commit,
   then merge into `main` once the checks pass. The version must be higher than the previous one, in
   the form `1.2.3`.
2. Tag this commit of `main` and push the tag:

   ```sh
   git tag v0.2.0 main && git push origin v0.2.0
   ```

3. GitHub runs all the tests, builds and signs the program, then creates a draft in
   [Releases](https://github.com/AlexandrePTJ/PtitBrunBackup/releases). It holds
   `ptitbrun-backup.exe`, `update.toml` and `update.toml.sig`.
4. Try the draft: download its three files to a folder of a Windows PC which has the previous
   version, then start that version from a terminal:

   ```bat
   .\ptitbrun-backup.exe --update-from C:\Test\draft
   ```

   Click **Update**. The application must restart, say that it is up to date, and still have its
   settings. Then make a backup. Add `--simulate-disk <folder>` to try without the real settings.
5. Edit the draft and click **Publish release**. Leave *Set as a pre-release* unchecked.

If the draft is bad, delete it with its tag, fix the problem and start again. Once published, a
version cannot be withdrawn from the PCs that installed it: applications refuse older versions, so
publish a newer one.

## Signing keys

An application only installs a program signed with one of the two keys whose public parts are in
`keys/`, embedded in the program:

| Key | Private part |
|---|---|
| `release.der` | Secret `SIGNING_KEY` of the `release` environment on GitHub, only readable by tags `v*`, with a copy kept by the maintainer |
| `spare.der` | Kept by the maintainer only, never on GitHub |

GitHub never shows a secret again: keep a copy of both private keys in a safe place, such as a
password manager. If both are lost, the program must be replaced by hand on each PC.

### Replacing a lost or stolen key

1. Create two new pairs, outside the repository for the private parts:

   ```sh
   for name in release spare; do
     openssl genpkey -algorithm ed25519 -out $name-private-key.pem
     openssl pkey -in $name-private-key.pem -pubout -outform DER -out keys/$name.der
   done
   ```

2. Replace the secret, then prepare a new version as usual. Installed applications do not trust its
   signature yet:

   ```sh
   gh secret set SIGNING_KEY --env release < release-private-key.pem
   ```

3. Download `update.toml` from the draft, check that it describes the right program, sign it with
   the **old spare key**, and replace the signature of the draft:

   ```sh
   openssl pkeyutl -sign -rawin -inkey old-spare-private-key.pem -in update.toml -out update.toml.sig
   gh release upload v0.3.0 update.toml.sig --clobber
   ```

4. Publish it, and wait until every PC has installed it before publishing another version: older
   applications do not know the new keys.
