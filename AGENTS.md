# Mic Lift

- Always work in `/Users/tokarchyn/Documents/GitHub/mic-lift` on `main`, never in a `.claude/worktrees` worktree. Worktree builds are slow.
- Mic Lift is a macOS 14+ menu bar app written in Rust (AppKit, Core Audio and AVFoundation through objc2).
- Build with `./build.sh`, test with `./test.sh`.
- Check devices without starting audio: `"build/Mic Lift.app/Contents/MacOS/MicLift" --check`.
- The user's daily copy is `/Applications/Mic Lift.app`. Never run it from `build/`. Run `./install.sh`, which quits it and replaces it, only when the user asks. When the Mic Lift Enhanced driver changed, it also asks for the user's password in a macOS dialog, installs the driver to `/Library/Audio/Plug-Ins/HAL` and restarts Core Audio, which briefly cuts all audio on the Mac.
- To try a change in the real app, run `./dev.sh` in the background. It builds Mic Lift Dev (`io.github.tokarchyn.miclift.dev`, with its own settings, login item and microphone permission), quits the daily copy and reopens it when Mic Lift Dev quits. Quitting the daily copy cuts live audio, so ask before running it unless the user already agreed in this session.
- Leave macOS permission prompts (microphone, keychain, login items, administrator password) to the user. Never run `sudo`.
- The Mic Lift Enhanced driver is BlackHole 0.7.1's `driver/BlackHole.c` with its own names and settings, built by `build.sh` into the app's `Contents/PlugIns`. Mic Lift Dev uses whatever driver is installed. `./package.sh` builds the installer `.pkg`, and signs and notarizes it when the keychain has the Developer ID certificates and the `mic-lift` notarytool profile.
- `./test.sh` and `--check` never touch live audio and can run at any time.
- The app's version is the newest entry at the top of `CHANGELOG.toml`. Every push to `main` runs `.github/workflows/release.yml`, and when that version has no `v<version>` tag yet, the push publishes it as a GitHub release with a signed installer. So before any push to `main`, check `python3 .github/changelog.py plan`. If it says the push releases, push only after the user has approved that version and its notes in chat. To release, follow `.claude/skills/release/SKILL.md`.
- The repository is public. Signing secrets live in the `release` environment, which only `main` can use. Never add a workflow trigger for pull requests, `pull_request_target` or other branches to a job that uses them, and never move them to repository secrets.
