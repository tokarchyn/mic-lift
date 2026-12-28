# Releasing Mic Lift

A push to `main` releases Mic Lift when the newest version in
`CHANGELOG.toml` has no `v<version>` tag yet.

## Versions and notes

`CHANGELOG.toml` lists every version, newest first. The build takes the
app’s version from the newest entry. To release, add an entry above the
others and push it to `main`:

```toml
[[release]]
version = "1.9"
new = ["A change people will notice."]
fixes = ["A problem that no longer happens."]
```

- A version looks like `1.5` or `1.5.1` and is higher than the one below it.
- `new` and `fixes` are lists of sentences. Either can be left out, but
  not both.
- For sub points, write the change as a `"""` string and start each further
  line with two spaces and a dash.
- The release notes list `new` under **What’s new** and `fixes` under
  **Fixes**, then add the install steps from `.github/changelog.py`.

## Collecting changes

To collect changes before choosing a version, list them in an
`[unreleased]` table at the top, with `new` and `fixes` but no version:

```toml
[unreleased]
new = ["A change that ships with the next release."]
```

Pushes never release it, and the build keeps the version of the newest
`[[release]]` entry. To release, move its lists into a new `[[release]]`
entry with a version and remove the table.

## Before you push

These need Python 3.11 or later:

```sh
python3 .github/changelog.py plan
python3 .github/changelog.py notes
python3 .github/changelog.py notes unreleased
```

`plan` says whether a push to `main` would release. `notes` prints the
release notes of the newest entry, `notes 1.7` those of another version,
and `notes unreleased` the changes waiting under `[unreleased]`.

## Release workflow

The **Release** workflow in `.github/workflows/release.yml` runs on every
push to `main`:

- It checks `CHANGELOG.toml` on a Linux runner. A newest version lower
  than the latest release fails the run.
- When the newest version has no tag yet, it runs the tests on a GitHub
  macOS runner, then builds and signs the app, the driver, the driver
  installer and the disk image with Developer ID, and has Apple notarize
  the driver installer and the disk image. Then it creates the tag and a
  GitHub release with the disk image and the notes.
- If any step fails, nothing is published. The next push to `main`, or
  **Re-run jobs** on the failed run, tries again.

**Run workflow** on the repository’s Actions tab, from `main`, builds,
signs and notarizes the disk image and keeps it as a download on the run.
It never releases.

## Who can change main and use the secrets

- Anyone can fork the repository and open a pull request. Only the
  repository admin can push to `main` directly. Everyone else goes through
  a pull request, and nobody can force-push or delete `main`.
- Only the admin can move or delete `v*` release tags.
- The signing secrets live in the `release` environment, and GitHub gives
  them only to jobs running on `main`. The Release workflow runs only on
  `main`, never for pull requests, so code in a pull request can’t reach
  the secrets. Forks never get them either.
- The workflow’s token can only read the repository, except in the job
  that publishes the release.
- Workflows from outside contributors’ pull requests wait for the admin’s
  approval before they run, and workflows may use only actions made by
  GitHub, pinned to a commit.

## One-time setup

This needs a paid Apple Developer Program membership.

1. In Xcode → Settings → Accounts, select your team, click
   **Manage Certificates…** and add a **Developer ID Application** and a
   **Developer ID Installer** certificate.
2. Right-click each one, choose **Export Certificate…**, and save them as
   `DeveloperIDApplication.p12` and `DeveloperIDInstaller.p12` with the
   same password.
3. Create an app-specific password at appleid.apple.com → Sign-In and
   Security → App-Specific Passwords.
4. Add the secrets to the `release` environment. A `gh secret set`
   without piped input asks for the value:

   ```sh
   base64 -i DeveloperIDApplication.p12 | gh secret set DEVELOPER_ID_APPLICATION_P12 --env release
   base64 -i DeveloperIDInstaller.p12 | gh secret set DEVELOPER_ID_INSTALLER_P12 --env release
   gh secret set P12_PASSWORD --env release
   gh secret set APPLE_ID --env release
   gh secret set APPLE_TEAM_ID --env release
   gh secret set APPLE_APP_PASSWORD --env release
   ```

   `APPLE_ID` is your Apple Account email, `APPLE_TEAM_ID` is the Team ID
   from developer.apple.com/account → Membership details, and
   `APPLE_APP_PASSWORD` is the app-specific password. Then delete the
   `.p12` files or keep them somewhere safe.
5. To sign and notarize with `./package.sh` on your Mac too, keep the
   certificates in your keychain and store the same credentials as the
   `mic-lift` notarytool profile. It asks for the app-specific password:

   ```sh
   xcrun notarytool store-credentials mic-lift --apple-id <email> --team-id <Team ID>
   ```
