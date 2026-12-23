---
name: docs
description: Write, rewrite, audit or review Mic Lift's documentation (README.md, docs/guide.md, docs/development.md, docs/releasing.md, driver/README.md), make or refresh the screenshots in docs/images, or change the GitHub repository description. Use it also after a change the docs describe, such as a new feature, setting or script.
---

# Write Mic Lift’s documentation

Mic Lift is a small consumer app. Its docs say what it does, plainly, and stop. Short is fine. Never add text to fill a section.

## Where things go

| File | For | Holds |
| --- | --- | --- |
| `README.md` | people deciding whether to download | the pitch, four features, install, links |
| `docs/guide.md` | people using the app | every switch, menu item, setting, warning and manual removal command |
| `docs/development.md` | people changing the code | requirements, build, tests, signing, Mic Lift Dev, the driver, the disk image |
| `docs/releasing.md` | the maintainer | changelog format, the release workflow, repository protections, one-time setup |
| `driver/README.md` | anyone reading the driver | what changed from BlackHole and the devices it adds |
| `CHANGELOG.toml` | release notes | user-facing changes, under `[unreleased]` until a version is chosen |

Two places repeat the install steps and must agree: the README’s **Install** section and `INSTALL` in `.github/changelog.py`, which ends every release note.

When a commit changes what a doc describes, update that doc in the same commit. A new UI element belongs in the guide. The README changes only when one of its four features changes.

## The README

It is a product page, laid out like PhotoCraft’s, in this order:

1. The icon (`assets/MicLift.svg`), then `<h1 align="center">Mic Lift</h1>`.
2. A bold one-line tagline, then one plain line under it.
3. One row of flat-square badges with true facts only: macOS 14+ on Apple silicon, Rust, the license, the latest release. Never “100% Rust”, because the driver is C.
4. A for-the-badge **Download for Mac** button linking to the latest release.
5. A links row: Guide, What’s new, Report an issue.
6. The window screenshot at full width, with no caption.
7. The selling points as a bulleted list: private, tiny and native, free and open source.
8. **Features** as a two-column table with a screenshot in each cell: muting, switching microphones, enhancement, tuning. No other feature gets a block.
9. **Install** in three steps, then short lines on the requirements, updates and uninstalling.
10. **Learn more** links, then **License** with the BlackHole credit.

Rules:

- Each feature says what it does in one short paragraph.
- Leave out UI details: info buttons, popovers, tooltips, meters, waveforms, exact menu item names, captions that describe widgets, and lines like “plug it in and it shows up”. Ask whether someone deciding to download would care.
- Make no promise the project hasn’t made, such as “free forever” or “no upsell”.
- Make no claim the code doesn’t back. Write “every microphone the Mac can mute”, not “every microphone”.
- Tables have at most two columns, so the page reads on a phone.

## Style for every doc

- Short, plain sentences in the present tense, addressed to “you”.
- UI names in bold, spelled exactly as the app shows them. Check the strings in `src/`.
- Curly apostrophes and quotes (’ “ ”), … in UI names, → for settings paths, a true minus in values (−18 dBFS). No em or en dashes.
- Commands in fenced `sh` blocks. Ordered rules, such as which certificate signs the build, as numbered lists.
- Say a thing once and link to it from elsewhere.

## Check every claim

Before writing or approving a sentence, find what makes it true:

- App behavior: the code in `src/` and its tests.
- Scripts: `build.sh`, `dev.sh`, `install.sh`, `package.sh`, `notarize.sh`, `test.sh`, `installer/`.
- Releases: `.github/workflows/release.yml` and `.github/changelog.py`.
- Repository settings: `gh api repos/tokarchyn/mic-lift/rulesets`, `…/environments/release`, `…/actions/permissions`, `…/actions/permissions/selected-actions`, `…/actions/permissions/fork-pr-contributor-approval`.
- Sizes and versions: `du -sh "build/Mic Lift.app"`, `gh release view`.

Then check the links and anchors:

```sh
python3 .claude/skills/docs/check_links.py
```

## Screenshots

They live in `docs/images` as 2x PNGs: `window.png`, `mute.png`, `microphones.png`, `enhancement.png` and `tune.png`.

**The window, the Enhancement card and the tuning page** come from the app’s own views, drawn offscreen with demo devices. This needs no permission and never touches audio or the installed app:

```sh
python3 .claude/skills/docs/screenshots/render.py <scratch folder> <voice folder> docs/images
```

It needs Python 3 with Pillow. The voice folder holds `normal.aiff`, `short.aiff`, `soft.aiff` and `loud.aiff`: 22.05 kHz 16-bit takes of a voice, which the tuning page compares. They aren’t in the repository, because `.gitignore` keeps audio out, so ask the user where they are. If only `short.aiff` is missing, make it with `say -o <voice folder>/short.aiff --data-format=BEI16@22050 "Bat. [[slnc 400]] Dead. [[slnc 400]] Cap."`. The script exports `HEAD` into the scratch folder, adds a harness that fills the window with demo devices and consistent levels, and draws the window as the focused one so switches use the accent color. It then adds rounded corners and a shadow, and crops the Enhancement card. When the UI changes, update the harness in `render.py` so the demo still reads like real use. Input RMS stays below the input peak, the output equals the input plus the boost, and reduction is 0 while the output is below the limiter.

**The menu bar shots** need a real capture. The user grants **Screen Recording** and **Accessibility** to the app that runs your shell. Follow the parent processes with `ps -o ppid=,comm= -p <pid>` to find it. In the Claude desktop app it is Claude Code’s own `claude.app` under `~/Library/Application Support/Claude/`, not Claude.app. Granting them is the user’s call. Open one System Settings page at a time with `open "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"` (or `Privacy_ScreenCapture`).

1. Capture on the Retina display, not a 1x monitor. A short Swift script that prints `NSScreen.screens` gives each display’s frame and scale, and `screencapture -x -D <n>` captures display `n`, counted from 1. A display with the Cocoa frame (x, y, w, h) starts at (x, H − y − h) in global points, where H is the main display’s height.
2. Open the menu with a click on the icon: `swiftc .claude/skills/docs/screenshots/pointer.swift -o <scratch>/pointer`, then `<scratch>/pointer <x> <y> click` in global points.
3. Hovering doesn’t open submenus. Use System Events arrow keys: key code 125 down, 124 right, 36 Return, 53 Escape.
4. Do the whole sequence in one command, because the menu can close between calls.
5. Mute All mutes the user’s real microphones. Check `pmset -g assertions` for an app using a microphone first. Turn it back off right after the capture, and confirm that `osascript -e 'tell application "System Events" to tell (first process whose name is "MicLift") to get description of every menu bar item of menu bar 2'` says “Mic Lift: Microphones on”.
6. Capture the same screen with no menu open. `.claude/skills/docs/screenshots/cutout.py measure` compares the two to find a menu’s exact box. Read the highlighted icon’s box from a zoomed crop. Then `cutout.py compose` cuts the icon and menus out, with 24-pixel corners and a soft shadow. Never include other windows or other apps’ menu bar icons.
7. Highlight a microphone that fits the message, not the first item. BlackHole 2ch is off-message, because Mic Lift no longer uses it.

Then, for every image:

- View it. Device names must not contain anyone’s name, and nothing personal from the screen may show.
- In the features table, size images relative to each other so text appears at the same scale: widths in proportion to their pixel widths, the widest at `100%`.

## Repository description

Follow Silence’s pattern, about 125 characters: `<platform> <kind> app. <what it does, in three short clauses>.` The current one is “Mac menu bar mic app. Mute every microphone with one shortcut, switch mics in a click, and boost a quiet voice in every app.” Offer options. Apply only the text the user picks, with `gh repo edit tokarchyn/mic-lift --description "…"`.

## Steps

1. Read the doc and everything it describes. List its claims and check each one.
2. Edit in the working tree. Tell the user what was wrong, what changed and why, and what you checked.
3. Commit and push only when the user asks. Commit only your own files, because other sessions may be editing this checkout. Before pushing to `main`, run `python3 .github/changelog.py plan` as `AGENTS.md` says.
4. After pushing, open `https://github.com/tokarchyn/mic-lift` in the browser and check that the images load, the layout holds and the anchors work. GitHub can serve the old README for a minute after a push.
