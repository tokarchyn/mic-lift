---
name: release
description: Publish a new version of Mic Lift as a GitHub release with release notes. Use when the user asks to release, publish or ship Mic Lift, cut a version, or update the GitHub release. The version and the release notes always go to the user in chat for approval before anything is published.
---

# Release Mic Lift

`./release.sh <version> <notes-file>` publishes a release from the committed `main`:

1. Sets the version in `Info.plist` (and raises `CFBundleVersion` by one), `Cargo.toml`, `Cargo.lock`, and the `build/<version>/` paths and title in `README.md` and `AGENTS.md`, then commits only those files as "Release <version>". If `Info.plist` already has that version, it skips this step.
2. Builds the release installer with `./package.sh` from a clean export of `HEAD`, so uncommitted work never ships. The build cache lives in `build/release-target`.
3. Copies the installer to `build/releases/Mic-Lift-<version>.pkg`. It installs the app in `/Applications` and the Mic Lift Enhanced driver in `/Library/Audio/Plug-Ins/HAL`.
4. Tags `v<version>`, pushes `main` and the tag, and creates the GitHub release with the installer and the notes.

The build signs the app and driver with the user's Apple Development certificate. The installer isn't signed or notarized, so macOS blocks it after a download until the user allows it.

Mic Lift is GPL-3.0 because its driver comes from BlackHole. Everyone who gets the installer must be able to get the source. If `gh repo view --json visibility` says the repository is private, tell the user before publishing.

## Steps

1. **See what is being released.**
   - `git status --short`: only committed work ships. If there are uncommitted changes, name them to the user. Other sessions may be working in this checkout.
   - `git fetch --tags origin`, then the last release tag: `git describe --tags --abbrev=0 --match 'v*'`. No tag means this is the first release.
   - Changes since then: `git log --oneline <tag>..HEAD`, or the whole log for the first release. Read the diffs of anything whose subject is unclear.
   - Current version: `plutil -extract CFBundleShortVersionString raw Info.plist`.
2. **Propose a version.**
   - New features: raise the minor version, for example 1.5 to 1.6.
   - Only fixes: add or raise a patch number, for example 1.5 to 1.5.1.
   - A major version only when the user asks for one.
   - If no tag exists yet for the version in `Info.plist`, offering that version as it is also works.
3. **Draft the release notes** in Markdown for people who use the app, not for developers. Write in plain words, one line per change, from the commits.

   ```markdown
   ## What's new
   - …

   ## Fixes
   - …

   ## Install
   1. Download `Mic-Lift-<version>.pkg` and open it. Mic Lift needs macOS 14 or later.
   2. The installer isn't notarized, so macOS blocks it the first time. Open **System Settings → Privacy & Security** and click **Open Anyway**.
   3. Enter your password when asked. The installer adds Mic Lift and its **Mic Lift Enhanced** microphone, restarts Mac audio and opens Mic Lift.
   ```

   Leave out **Fixes** when there are none. Always keep **Install**.
4. **Ask for approval in chat.** Show the version and the complete notes in a fenced `markdown` block. Ask the user to approve them or say what to change.
   - Never run `./release.sh` until the user approves both the version and the notes in their own message.
   - After any change, show the full version and notes again and wait for a new approval.
   - An approval covers only that release.
5. **Publish.**
   - Write the approved notes, unchanged, to a file in your scratchpad.
   - Run `./release.sh <version> <that file>`. It builds from scratch the first time and takes a few minutes, so run it in the background when you can.
6. **Report** the release URL from the script's last line. Also say that `/Applications/Mic Lift.app` isn't updated; `./install.sh` does that, and only when the user asks.

## If it fails

- **Before the push:** nothing is public yet. There may be a local "Release <version>" commit. Fix the problem and run the same command again; it skips the version step because `Info.plist` already has the version.
- **After the tag is pushed but before the release exists:** the script prints the `gh release create` command that finishes the job.
- **Published tags and releases:** never delete, move or edit them unless the user asks.
