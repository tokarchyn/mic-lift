---
name: release
description: Publish a new version of Mic Lift as a GitHub release with release notes. Use when the user asks to release, publish or ship Mic Lift, cut a version, or update the GitHub release. The version and the release notes always go to the user in chat for approval before anything is published.
---

# Release Mic Lift

A release is a new entry at the top of `CHANGELOG.toml`, pushed to `main`:

1. The build takes the app's version from the top entry, so nothing else needs a version change.
2. Every push to `main` runs the **Release** workflow (`.github/workflows/release.yml`). Its first job runs `python3 .github/changelog.py plan` on Linux. When the top version has no `v<version>` tag yet, it releases.
3. A second job on a GitHub macOS runner tests, builds `Mic-Lift-<version>.dmg`, signs the app, the Mic Lift Enhanced driver, its installer and the disk image with Developer ID, and has Apple notarize the driver installer and the disk image. Only then does it create the tag `v<version>` at the pushed commit and a release with the disk image and notes from the entry. It takes about 15 minutes.

The workflow needs six secrets in the `release` environment, listed in `docs/releasing.md` under **One-time setup**. If `gh secret list --env release` doesn't show all of them, tell the user before publishing.

Mic Lift is GPL-3.0 because its driver comes from BlackHole. Everyone who gets the app must be able to get the source. If `gh repo view --json visibility` says the repository is private, tell the user before publishing.

The workflow runs only on `main`, and only jobs on `main` get the `release` environment's secrets. Never add a trigger for pull requests, `pull_request_target` or other branches to a workflow that uses those secrets.

## Steps

1. **See what is being released.**
   - `git status --short` and `git log --oneline origin/main..HEAD`: the push publishes every commit on `main`, and only committed work. Name uncommitted changes and unpushed commits to the user. Other sessions may be working in this checkout.
   - `python3 .github/changelog.py plan`. If it says the top version isn't released yet, an entry is already waiting: review it with the user instead of adding another.
   - `python3 .github/changelog.py notes unreleased` prints the changes collected in the `[unreleased]` table, if any. They are the start of the new entry.
   - The last release tag: `git fetch --tags origin`, then `git describe --tags --abbrev=0 --match 'v*'`. No tag means this is the first release.
   - Changes since then: `git log --oneline <tag>..HEAD`, or the whole log for the first release. Read the diffs of anything whose subject is unclear.
2. **Propose a version** above the top entry and the last tag.
   - New features: raise the minor version, for example 1.5 to 1.6.
   - Only fixes: add or raise a patch number, for example 1.5 to 1.5.1.
   - A major version only when the user asks for one.
3. **Draft the entry** at the top of `CHANGELOG.toml`, for people who use the app, not for developers. Write in plain words, one string per change, from the commits.

   ```toml
   [[release]]
   version = "1.6"
   new = [
     "…",
   ]
   fixes = [
     "…",
   ]
   ```

   Leave out `fixes` or `new` when it has nothing. Move the changes from `[unreleased]` into the entry and remove that table. Then run `python3 .github/changelog.py notes`. It checks the file and prints the release notes, which add a fixed **Install** section.
4. **Ask for approval in chat.** Show the version and the complete printed notes in a fenced `markdown` block. Ask the user to approve them or say what to change.
   - Never push the entry until the user approves both the version and the notes in their own message.
   - After any change, show the full version and notes again and wait for a new approval.
   - An approval covers only that release.
5. **Publish.**
   - Commit `CHANGELOG.toml` as "Release <version>", together with only the other changes the user asked to include.
   - `git push origin main`.
   - Find the run: `gh run list --workflow release.yml --commit "$(git rev-parse HEAD)"`, then `gh run watch <run> --exit-status`. Run the watch in the background when you can.
6. **Report** the release URL from `gh release view v<version> --json url --jq .url`. Also say that `/Applications/Mic Lift.app` isn't updated; `./install.sh` does that, and only when the user asks.

## If it fails

- **The plan job fails:** nothing is built. Its log names the problem in `CHANGELOG.toml`. Fix it, then push again.
- **The package job fails:** nothing is published, because the tag and release come last. Read why with `gh run view <run> --log-failed`. Its first step names any missing secret. If the fix needs no new commit, such as a secret, rerun with `gh run rerun <run> --failed`. If it needs a code change, tell the user: once the fix is pushed, that push releases the same version from the new commit.
- **Until the release exists,** any push to `main` releases the top version. Tell the user before pushing anything else.
- **Published tags and releases:** never delete, move or edit them unless the user asks.
