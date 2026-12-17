# Mic Lift

- Always work in `/Users/tokarchyn/Documents/GitHub/mic-lift` on `main`, never in a `.claude/worktrees` worktree. Worktree builds are slow.
- Mic Lift is a macOS 14+ menu bar app written in Rust (AppKit, Core Audio and AVFoundation through objc2).
- Build with `./build.sh`, test with `./test.sh`.
- Check devices without starting audio: `"build/1.4/Mic Lift.app/Contents/MacOS/MicLift" --check`.
