# Developing Mic Lift

Mic Lift is a Rust menu bar app for macOS 14 or later. It uses AppKit,
Core Audio and AVFoundation through Rust bindings.

## Build and test

Install a current stable Rust toolchain with Cargo and the Xcode Command
Line Tools, then run these commands from the repository root.

```sh
./build.sh
./test.sh
```

The build signs `build/Mic Lift.app` and its driver with your
Developer ID Application certificate when the keychain has one, and
otherwise with your first Apple Development certificate. `./build.sh dev`
always uses Apple Development. Either way microphone access survives
rebuilds, though switching certificates makes macOS ask once more. Every
build turns on the hardened runtime with the microphone entitlement in
`entitlements.plist`. Set `MIC_LIFT_SIGNING_IDENTITY` to use another
identity, or `-` for an ad hoc signature. Without a certificate the build
signs ad hoc, and macOS may ask for microphone access again after each build.

The build also compiles the Mic Lift Enhanced driver from `driver/` into
`build/driver` and wraps it in the installer
`Contents/Resources/Mic Lift Enhanced.pkg` inside the app. Mic Lift opens
that installer when someone turns on enhancement and the driver is
missing or older than the app needs. `installer/Distribution.xml` sets its
title, its welcome and closing pages from `installer/resources`, its logo,
made from the app icon, and its limits: Apple silicon and macOS 14 or
later. `installer/scripts` removes the old driver first and restarts Core
Audio afterwards. With a Developer ID Installer certificate in the
keychain, the build signs the installer.

The driver’s `CFBundleVersion` in `driver/Info.plist` is a whole number.
The build copies it into the app’s `Info.plist` as
`MicLiftEnhancedVersion`, and Mic Lift asks people to update when the
installed driver’s number is lower. Raise it only when the app needs the
changed driver, because every raise asks each user for their password.

The tests generate samples in memory to check gain, peak limiting, clock
drift, stereo buffer layouts at 48 and 44.1 kHz, and sources at other
sample rates. They need no audio devices or microphone access.

To check connected devices and formats without starting audio, run
`"build/Mic Lift.app/Contents/MacOS/MicLift" --check`.

## Install a local build

`./install.sh` builds Mic Lift, quits any running copy, installs it as
`/Applications/Mic Lift.app` and opens it. Use this copy day to day.
When the Mic Lift Enhanced driver is missing or changed, the script also
asks for your password in a macOS dialog and runs the app’s driver
installer, which restarts Core Audio. That briefly cuts all audio on the
Mac.

## Try changes with Mic Lift Dev

`./dev.sh` builds **Mic Lift Dev** into `build/dev` to try changes without
touching the installed copy. It has its own bundle identifier, settings,
login item and microphone permission, and shows **Dev** next to its menu
bar icon. The script quits the installed copy, runs Mic Lift Dev and shows
its output, then reopens the installed copy when you quit Mic Lift Dev or
press Ctrl-C. Mic Lift Dev uses the installed Mic Lift Enhanced driver.
Two running copies would both send audio to it, so only one runs at a time.

Mic Lift Dev doesn’t check for updates. To try the update item, have it
check as if it were an older version. It checks when it opens if 6 hours
have passed since its last check, so delete `UpdateCheckedAt` to check
again sooner:

```sh
defaults write io.github.tokarchyn.miclift.dev CheckUpdatesAsVersion 1.0
defaults delete io.github.tokarchyn.miclift.dev UpdateCheckedAt
```

Delete `CheckUpdatesAsVersion` to turn the checks off again.

## Build the disk image

`./package.sh` builds `Mic-Lift-<version>.dmg` in `build/`, with the app
and a link to Applications to drag it to. With Developer ID Application
and Developer ID Installer certificates in the keychain, it runs
`./build.sh release`, which has Apple notarize the driver installer and
staples it before the app is signed, so it opens even offline. Then it
signs the disk image and has Apple notarize and staple it too.
`./notarize.sh` does both with the `mic-lift` notarytool profile.
Otherwise the disk image and the driver installer are unsigned.
[Releasing](releasing.md#one-time-setup) explains how to set up the
certificates and the profile.

## Design references

- [Shure MOTIV Mix controls](https://www.shure.com/en-US/docs/guide/motiv-mix)
- [OBS expander](https://obsproject.com/kb/expander-filter) and [limiter](https://obsproject.com/kb/limiter-filter)
- [Wireless GO Gen 3 gain modes](https://rode.com/en-pl/user-guides/wireless-go-gen-3/adjusting-gain-modes-and-levels)
