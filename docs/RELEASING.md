# Making a release

A tag with the number of the version does all the work. GitHub builds the installers,
tests the installed app, updates an older version to it, signs everything and writes a
**draft**. Nobody sees the draft before you press **Publish**. From then on, every copy of
Sky-Dev finds the new version within a day.

## Once: the key for updates

Every copy of Sky-Dev only installs updates that were signed with your key. Make it once,
on your own computer, in the folder of the project:

```powershell
node .github/scripts/make-update-key.mjs
```

It needs the [GitHub CLI](https://cli.github.com), signed in as the owner of the
repository, and `npm ci` in `apps/desktop`. The script

- makes the key and puts it into the folder "Sky-Dev update key" in your user folder
- gives GitHub a copy, as the secret `TAURI_SIGNING_PRIVATE_KEY`
- writes the public half into `apps/desktop/src-tauri/tauri.conf.json`. Commit that

**Keep a copy of the folder in a safe place.** If the key is lost, the copies that people
have can never update again. If somebody else gets it, they could send their own program to
your users. A copy of Sky-Dev that was built without the key says that it cannot update
itself.

## Once: certificates

Without them everything works, but Windows and macOS warn people who download the app. Add
these as secrets of the repository (Settings, Secrets and variables, Actions). The next
release uses them by itself.

### Windows

| Secret | What it is |
|---|---|
| `WINDOWS_CERTIFICATE` | The certificate for signing with its private key, a `.pfx` file as Base64 |
| `WINDOWS_CERTIFICATE_PASSWORD` | The password of that file |

Both are needed. If one is missing, the release stops at once and says so.

Since 2023, the shops keep the private key on a USB stick or in their own cloud, and it
cannot be exported as a file. For such a certificate, one script has to call the program of
the shop instead: `.github/scripts/sign-windows.ps1`. Before you buy one, ask whether it can
be used from GitHub Actions.

- **Free for open source:** the [SignPath Foundation](https://signpath.org) signs the
  releases of projects that it accepts. Its name is then shown as the publisher. The project
  has to be released and known to some people first.
- **Microsoft's Artifact Signing** is cheap, but in December 2026 it was only open to
  companies in the USA, Canada, the EU and the UK, and to persons in the USA and Canada.

### macOS

You need a membership in the [Apple Developer Program](https://developer.apple.com/programs/),
which is paid each year, and there a certificate of the kind "Developer ID Application".

| Secret | What it is |
|---|---|
| `APPLE_CERTIFICATE` | That certificate with its private key, exported from Keychain Access as a `.p12` file, as Base64 |
| `APPLE_CERTIFICATE_PASSWORD` | The password of that file |
| `APPLE_ID` | The email address of your Apple account |
| `APPLE_PASSWORD` | A password for this one purpose ("app-specific password") from account.apple.com. Not your own |
| `APPLE_TEAM_ID` | Ten letters and digits, on the page Membership |

All five are needed. If one is missing, the release stops at once and says so.

Without a certificate, a Mac takes each version for another app. Then people have to allow
seeing the screen and using the mouse again after every update.

Apple also checks each release for harmful software ("notarization"). That is part of the
workflow and takes some minutes.

## Each time

1. Write the new number into `Cargo.toml` (`[workspace.package]`) and run
   `cargo update --workspace`, which writes it into `Cargo.lock`.
2. Write what is new into `CHANGELOG.md`, under a heading with that number. The app shows
   this text, so write it for people who use it.
3. Bring both to `main`. If the checks are green, tag that commit and push the tag:

   ```powershell
   git tag v0.10.0
   ```

   ```powershell
   git push origin v0.10.0
   ```

4. The workflow **Release** takes about an hour. Then the draft is under **Releases**.
   Download the installer from there, try it, and press **Publish release**.

## If something is wrong

- **A check fails, or you find a mistake in the draft.** Nothing was published. Repair it,
  delete the draft if there is one and the tag (`git push origin :v0.10.0`), and tag again.
- **A published version is bad.** Publish a newer one with the repair. An older one would
  not reach anybody: Sky-Dev never goes back to a lower number.
- **Nobody is offered the new version.** The release has to be marked as the latest one, and
  the file `latest.json` has to be in it.

## What is in a release

| File | For |
|---|---|
| `Sky-Dev_*_x64-setup.exe` | Windows, for most people |
| `Sky-Dev_*_x64_en-US.msi` | Windows, for companies. Installs for everybody on the PC and asks for an administrator |
| `Sky-Dev_*_arm64-setup.exe` | Windows on ARM processors |
| `Sky-Dev_*_universal.dmg` | Every Mac with macOS 13 or newer |
| `Sky-Dev_*_universal.app.tar.gz` | The same for Macs that update themselves |
| `*.sig`, `latest.json` | What the updater checks and reads |
| `SHA256SUMS.txt` | To check a download |

GitHub also notes from which source each file was built. To check that:
`gh attestation verify FILE --repo aiwithrakshi-dev/sky-dev`.

## The rehearsal

A pull request that changes the workflow or its scripts runs all of it, with a key and
certificates that are made for the moment. It updates an older version to the new one on
Windows and on a Mac, and publishes nothing. What it cannot rehearse is Apple's check and a
real certificate.
