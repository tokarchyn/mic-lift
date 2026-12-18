# Mic Lift

- Always work in `/Users/tokarchyn/Documents/GitHub/mic-lift` on `main`, never in a `.claude/worktrees` worktree. Worktree builds are slow.
- Mic Lift is a macOS 14+ menu bar app written in Rust (AppKit, Core Audio and AVFoundation through objc2).
- Build with `./build.sh`, test with `./test.sh`.
- Check devices without starting audio: `"build/1.4/Mic Lift.app/Contents/MacOS/MicLift" --check`.
- The user's daily copy is `/Applications/Mic Lift.app`. Never run it from `build/`. Run `./install.sh`, which quits it and replaces it, only when the user asks. When the Mic Lift Enhanced driver changed, it also asks for the user's password in a macOS dialog, installs the driver to `/Library/Audio/Plug-Ins/HAL` and restarts Core Audio, which briefly cuts all audio on the Mac.
- To try a change in the real app, run `./dev.sh` in the background. It builds Mic Lift Dev (`local.miclift.wirelessgo.dev`, with its own settings, login item and microphone permission), quits the daily copy and reopens it when Mic Lift Dev quits. Quitting the daily copy cuts live audio, so ask before running it unless the user already agreed in this session.
- Leave macOS permission prompts (microphone, keychain, login items, administrator password) to the user. Never run `sudo`.
- The Mic Lift Enhanced driver is BlackHole 0.7.1's `driver/BlackHole.c` with its own names and settings, built by `build.sh` into the app's `Contents/PlugIns`. Mic Lift Dev uses whatever driver is installed. `./package.sh` builds the installer `.pkg`, which `release.sh` publishes.
- `./test.sh` and `--check` never touch live audio and can run at any time.
- Publish a GitHub release with `./release.sh <version> <notes-file>`, following `.claude/skills/release/SKILL.md`. Show the user the version and the release notes in chat and run it only after they approve both.
