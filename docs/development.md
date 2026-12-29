# Developing Mic Lift

Mic Lift is a Rust menu bar app for macOS 14 or later on Apple silicon. It
uses AppKit, Core Audio and AVFoundation through the objc2 bindings, and
ships its own audio driver, Mic Lift Enhanced.

## Requirements

- A Mac with Apple silicon and macOS 14 or later
- A current stable Rust toolchain with Cargo
- The Xcode Command Line Tools
- Python 3.11 or later, for `.github/changelog.py`

## Build and test

Run these from the repository root:

```sh
./build.sh
./test.sh
```

`./build.sh` builds `build/Mic Lift.app`. Its version is the newest
`[[release]]` entry in `CHANGELOG.toml`.

`./test.sh` checks the audio pipeline (gain, limiting, clock drift,
stereo layouts and resampling), keeping microphones muted and naming the
app that changed them, recording, saved recordings and looped playback,
automatic tuning, profiles and their history, the settings graph, update
checks, driver installs and updates, uninstalling, and the window layout.
The tests make their audio in memory and never touch audio devices or need
microphone access.

To list connected devices and formats without starting audio:

```sh
"build/Mic Lift.app/Contents/MacOS/MicLift" --check
```

## Signing

The build signs the app and the driver with the first match of:

1. `MIC_LIFT_SIGNING_IDENTITY`, or `-` for an ad hoc signature
2. a Developer ID Application certificate in the keychain, except for
   `./build.sh dev`
3. an Apple Development certificate
4. an ad hoc signature

Every build turns on the hardened runtime with the microphone entitlement
in `entitlements.plist`. With a certificate, microphone access survives
rebuilds, and switching certificates makes macOS ask once more. With an ad
hoc signature, macOS may ask after every build. A Developer ID Installer
certificate, when there is one, also signs the driver installer, except
for `./build.sh dev`.

## Run your build

**Mic Lift Dev** is for trying changes. `./dev.sh` builds it into
`build/dev`, quits the running Mic Lift, opens Mic Lift Dev and shows its
output, which it also writes to `build/dev/MicLift.log`. When you quit
Mic Lift Dev or press Ctrl-C, the script reopens the copy it quit.
Mic Lift Dev has its own bundle identifier, settings, login item and
microphone access, and shows **Dev** next to its menu bar icon. It uses
the installed Mic Lift Enhanced, and only one copy runs at a time because
both would send audio to it.

Mic Lift Dev doesn’t check for updates. To try the update item, have it
check as if it were an older version. It checks when it opens if 6 hours
have passed since the last check, so delete `UpdateCheckedAt` to check
again now:

```sh
defaults write io.github.tokarchyn.miclift.dev CheckUpdatesAsVersion 1.0
defaults delete io.github.tokarchyn.miclift.dev UpdateCheckedAt
```

Delete `CheckUpdatesAsVersion` to turn the checks off again.

**`./install.sh`** replaces your everyday copy. It builds Mic Lift, quits
any running copy, installs it as `/Applications/Mic Lift.app` and opens
it. When the driver is missing or its `CFBundleVersion` is lower than the
built one’s, it also asks for your password in a macOS dialog and runs the
driver installer, which restarts Core Audio and briefly cuts all sound on
the Mac. To try a driver change without raising the version, open
`build/Mic Lift.app/Contents/Resources/Mic Lift Enhanced.pkg` yourself.

## Mic Lift Enhanced

The driver is BlackHole 0.7.1’s `driver/BlackHole.c`, compiled with
Mic Lift’s names and settings. [driver/README.md](../driver/README.md)
lists the changes and the two devices it adds. The build puts it in
`build/driver` and wraps it in an installer,
`Contents/Resources/Mic Lift Enhanced.pkg` inside the app, which Mic Lift
opens when someone turns on Enhancement and the driver is missing or too
old.

- `installer/Distribution.xml` sets the installer’s title, its pages from
  `installer/resources`, its logo made from the app icon, and its limits:
  Apple silicon and macOS 14 or later.
- `installer/scripts/preinstall` removes the old driver.
  `installer/scripts/postinstall` forgets the receipts of retired Mic Lift
  installers and restarts Core Audio.

`CFBundleVersion` in `driver/Info.plist` is a whole number. The build
copies it into the app’s `Info.plist` as `MicLiftEnhancedVersion`, and
Mic Lift asks people to update when the installed driver’s number is
lower. Raise it only when the app needs the changed driver, because every
raise asks each user for their password.

## Disk image

`./package.sh` builds `build/Mic-Lift-<version>.dmg` with the app and a
link to Applications. With Developer ID Application and Developer ID
Installer certificates in the keychain, it also:

1. runs `./build.sh release`, which has Apple notarize and staple the
   driver installer before the app is signed, so it opens even offline
2. signs the disk image, then has Apple notarize and staple it

`./notarize.sh <file>` does the notarizing and stapling with the
`mic-lift` notarytool profile, or the one named in
`MIC_LIFT_NOTARY_PROFILE`. Without both certificates, the disk image is
unsigned. [Releasing](releasing.md#one-time-setup) explains how to set up
the certificates and the profile.

## Changes

List every change people will notice under `[unreleased]` at the top of
`CHANGELOG.toml`, in the words of the release notes. A push to `main`
never releases those. [Releasing](releasing.md) explains how they become
a version.

## Design references

- [Shure MOTIV Mix controls](https://www.shure.com/en-US/docs/guide/motiv-mix)
- [OBS expander](https://obsproject.com/kb/expander-filter) and [limiter](https://obsproject.com/kb/limiter-filter)
- [Wireless GO Gen 3 gain modes](https://rode.com/en-pl/user-guides/wireless-go-gen-3/adjusting-gain-modes-and-levels)
