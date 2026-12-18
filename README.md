# Mic Lift

Mic Lift boosts a microphone you choose, a RØDE Wireless GO RX by default,
and sends the same mono signal to both channels of **Mic Lift Enhanced**, a
virtual microphone that Mic Lift installs. Audio stays on the Mac.
Guided tuning keeps temporary takes in memory. While enhancement is on,
Mic Lift Enhanced is the Mac’s microphone. Mic Lift can also mute and unmute every microphone
on the Mac from the menu bar or a shortcut.

## Build and test

Mic Lift is a Rust menu bar app for macOS 14 or later. It uses AppKit,
Core Audio and AVFoundation through Rust bindings. Install a current stable
Rust toolchain with Cargo and the Xcode Command Line Tools, then run
these commands from the repository root.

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
The tests generate samples in memory to check gain, peak limiting, clock
drift, stereo buffer layouts at 48 and 44.1 kHz, and sources at other
sample rates. They need no audio
devices or microphone access.

The build also compiles the Mic Lift Enhanced driver from `driver/` into
the app’s `Contents/PlugIns`.

To check connected devices and formats without starting audio, run
`"build/Mic Lift.app/Contents/MacOS/MicLift" --check`.

## Install and develop

`./install.sh` builds Mic Lift, quits any running copy, installs it as
`/Applications/Mic Lift.app` and opens it. Use this copy day to day.
When the Mic Lift Enhanced driver is missing or changed, the script also
asks for your password in a macOS dialog, installs the driver and restarts
Core Audio. That briefly cuts all audio on the Mac.

`./package.sh` builds the installer `Mic-Lift-<version>.pkg` in `build/`.
The installer adds the app and the driver, restarts Core Audio and opens
Mic Lift. With a Developer ID Installer certificate in the keychain, the
script also signs the installer, has Apple notarize it and staples the
result. Otherwise the installer is unsigned.

`./dev.sh` builds **Mic Lift Dev** into `build/dev` to try changes without
touching the installed copy. It has its own bundle identifier, settings,
login item and microphone permission, and shows **Dev** next to its menu
bar icon. The script quits the installed copy, runs Mic Lift Dev and shows
its output, then reopens the installed copy when you quit Mic Lift Dev or
press Ctrl-C. Mic Lift Dev uses the installed Mic Lift Enhanced driver.
Two running copies would both send audio to it, so only one runs at a time.

## Versions and releases

`CHANGELOG.toml` lists every version, newest first. The build takes the
app’s version from the top entry. To release, add an entry above the
others and push it to `main`:

```toml
[[release]]
version = "1.6"
new = ["A change people will notice."]
fixes = ["A problem that no longer happens."]
```

Either list can be left out, but not both. The **Release** workflow in
`.github/workflows/release.yml` runs on every push to `main`:

- When the top version has no `v<version>` tag yet, it builds on a GitHub
  macOS runner, signs the app, driver and installer with Developer ID and
  has Apple notarize the installer. Then it creates the tag and a GitHub
  release with the installer and the entry’s notes. If any step fails,
  nothing is published, and the next push to `main` or **Re-run jobs**
  on the failed run tries again.
- When the tag exists, it only checks `CHANGELOG.toml` on a Linux runner.
- A top version lower than the latest release fails the run.

**Run workflow** on the repository’s Actions tab, from `main`, builds,
signs and notarizes the installer and keeps it as a download on the run.
It never releases.

`python3 .github/changelog.py plan` says whether a push to `main` would
release, and `python3 .github/changelog.py notes` prints the release notes
of the top entry. Both need Python 3.11 or later.

### Who can change main and use the secrets

- Anyone can fork the repository and open a pull request. Only the
  repository admin can push to `main` directly. Everyone else goes through
  a pull request, and nobody can force-push or delete `main`.
- Only the admin can move or delete `v*` release tags.
- The signing secrets live in the `release` environment, and GitHub gives
  them only to jobs running on `main`. The Release workflow runs only on
  `main`, never for pull requests, so code in a pull request can’t reach
  the secrets. Forks never get them either.
- Workflows from outside contributors’ pull requests wait for the admin’s
  approval before they run, and workflows may use only actions made by
  GitHub, pinned to a commit.

One-time setup, with a paid Apple Developer Program membership:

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
5. To sign and notarize with `./package.sh` on this Mac too, keep the
   certificates in your keychain and store the same credentials as the
   `mic-lift` profile. It asks for the app-specific password:
   `xcrun notarytool store-credentials mic-lift --apple-id <email> --team-id <Team ID>`.

## Use with Wireless GO (Gen 3)

1. Connect the RX over USB and power on the receiver and transmitter.
   For one microphone, use Merged mode.
2. Open `Mic-Lift-<version>.pkg`, or run `./install.sh`. Enter your
   password when macOS asks. Mic Lift and Mic Lift Enhanced are installed
   and Mic Lift opens. Turn on **Enhancement** and allow microphone access.
   Mic Lift makes **Mic Lift Enhanced** the Mac microphone, so every app
   that follows the Mac’s default microphone hears the boosted voice.
   In apps where you chose a specific microphone, select **Mic Lift Enhanced**.
3. Leave **Smart** on and start with **Max boost** at +15.6 dB.
   During a pause, watch **Input RMS**. Set **Boost threshold** a few dB
   above that reading, then speak softly. Lower the threshold if quiet words
   need more lift. Raise it if room noise gets boosted.

## Menu bar

Closing the window keeps Mic Lift running, including any live audio.
Click the menu bar icon to show the window and see the current status.
The rest of the menu has three sections:

- **Mute All Microphones** and **Ignored Microphones**. While microphones
  are muted, a line under the first item lists any that are still on
  because they can’t be muted.
- **Enhancement** and, while enhancement is on, **Source Microphone**.
- **Mac Microphone**.

**Mute All Microphones**, **Enhancement** and **Open at Login** keep their
names and show a checkmark while they are on. Choose one to turn it on or off.

The icon is always a waveform:

- **Plain, with a slash:** microphones are muted.
- **Red:** microphones are on.
- **Sparkle in the corner:** enhancement is on and Mic Lift is boosting your voice.
- **Red with an exclamation mark:** you muted all microphones, but some
  can’t be muted and are still on. The menu lists them. Ignore them in
  **Ignored Microphones** to clear the warning.

The exclamation mark takes the sparkle’s place while enhancement is on.

## Muting all microphones

Turn on **Mute all microphones** in the window or menu bar to mute every
microphone macOS can mute, including Mic Lift Enhanced. Turn it off to
unmute them.
Apps where you chose a specific microphone are muted too. Some devices,
such as the Wireless GO RX, have no mute control. The menu lists them as
**can’t be muted**.

Mic Lift keeps every microphone in the same state when you connect one
or switch the Mac microphone. If the Mac microphone is muted or unmuted
somewhere else, Mic Lift follows it and updates the icon.

**Ignored microphones** in the window and menu bar lists
every microphone. Click one to ignore it or stop ignoring it. Mic Lift
never mutes or unmutes an ignored microphone and never warns about it,
even when it is the Mac microphone. Ignore a microphone that can’t be
muted, such as a virtual device, to keep it out of the warning line.

To mute and unmute from any app, click **Record Shortcut**
in the window and type a shortcut with ⌘, ⌥ or ⌃, or a function key.
Click the shortcut to record a new one. While recording, Delete clears
it and Escape cancels.

When Mic Lift quits, it unmutes the microphones it muted. If you left
them muted, it mutes them again the next time it opens.

## Source microphone

**Source microphone** in the window and **Source Microphone** in the menu
bar choose the microphone Mic Lift listens to. Until you choose one,
Mic Lift uses a connected Wireless GO RX. Any mono or stereo input works
at its own sample rate. Stereo sources are mixed to mono. Mic Lift
Enhanced is left out of the list because it carries Mic Lift’s own output.
Switching while audio is live restarts it on the new source. Mic Lift
remembers the choice. If that microphone is disconnected, it appears as
**not connected** until you reconnect it or choose another.

## Mac microphone

**Mac microphone** in the window and **Mac Microphone** in the menu bar
set the default input device for the whole Mac, the same setting as
System Settings → Sound → Input. Apps that use the default microphone
switch with it. Apps where you chose a specific microphone keep their
choice. Both lists update when you connect a device or change the input
elsewhere.

## Enhancement

Use **Enhancement** in the window or menu bar to turn voice processing on or off.
The waveform shows recent output peaks. Compare the **Source microphone**
and **Enhanced output** meters to see how much the levels change.
Turning it on makes **Mic Lift Enhanced** the Mac microphone and boosts the
source microphone into it. Turning it off, or quitting Mic Lift, switches
the Mac microphone back to the source microphone, because Mic Lift Enhanced
is silent without Mic Lift. Muting and unmuting never switch microphones.

Click the information icons beside **Voice gain**, **Audio processing** or
any of their settings for an explanation and a listening example.

## Startup and saved state

**Open at Login** in the menu uses the [macOS login item service](https://developer.apple.com/documentation/servicemanagement/smappservice/mainapp)
to launch Mic Lift when you sign in. If the menu says **Approve Open at Login…**,
click it and allow Mic Lift in System Settings.

Mic Lift remembers whether enhancement was on. If it was on when Mic Lift
quit, it starts again the next time Mic Lift opens and the controls stay
hidden. If the source microphone or Mic Lift Enhanced is unavailable, the
window shows the issue. An error, such as the source disconnecting, doesn’t turn
enhancement off. Mic Lift starts again when you connect a microphone or
choose another source. Turn off **Enhancement** to keep it off next time.

Leave enhancement on and turn on **Open at Login** to start boosting at login.

## Mic Lift Enhanced

Mic Lift Enhanced is a Core Audio driver in
`/Library/Audio/Plug-Ins/HAL/Mic Lift Enhanced.driver`. It adds two devices:

- **Mic Lift Enhanced**, an input that calling apps use as a microphone.
- **Mic Lift Enhanced Output**, a hidden output that only Mic Lift sends
  audio to. It never appears in Sound settings, so other Mac sound can’t
  reach the microphone.

Both are stereo at 44.1 or 48 kHz. Without Mic Lift running, the
microphone is silent.

If you used Mic Lift with BlackHole 2ch before, choose **Mic Lift Enhanced**
in apps where you picked BlackHole 2ch. Mic Lift no longer uses BlackHole,
so you can uninstall it if nothing else needs it.

To uninstall Mic Lift and its driver, quit Mic Lift and run:

```sh
sudo rm -rf "/Applications/Mic Lift.app" "/Library/Audio/Plug-Ins/HAL/Mic Lift Enhanced.driver"
sudo pkgutil --forget local.miclift.wirelessgo.pkg
sudo killall coreaudiod
```

## Tuning the voice

Click **Tune your voice…** to find Smart settings for the selected microphone.
If enhancement is running, your microphone still feeds Mic Lift Enhanced during setup.

1. **Record** a few seconds of room tone, then speak normally, quietly and
   loudly. Select any take to preview its prompt. **Start recording** guides you
   through the takes in order. To replace one, select it and click **Record again**.
   Mic Lift keeps recordings in memory and discards them when you leave tuning.
2. **Compare** up to six versions of the same clip. Switch between samples
   during playback to hear the same moment, or focus on a single section.
   **Settings** hides or shows the numbers. Pick two favorites, then choose
   one sound from those and any distinct settings in between.
3. **Decide** between your pick and a small adjustment when available.
   Compare the result with the original, then click **Apply** to save it
   for this microphone. **Cancel** leaves your settings unchanged.

Mic Lift tries up to 27 combinations of max boost, boost threshold and
target loudness. It keeps your rumble and limiter settings, skips near-duplicates,
and rejects versions that raise steady room noise by more than 6 dB or
need more than 3 dB of peak limiting. Fewer choices can mean fewer steps.

- **Smart** uses the input level after the optional filter. Below the
  **Boost threshold** (default −55 dBFS), extra gain fades to zero. Boost fades
  in over the next 12 dB. It backs off as the signal approaches the
  **Target loudness** (default −18 dBFS RMS) or peaks approach −6 dBFS. The target
  controls how much gain to add. Louder audio passes through to the limiter.
  This is level detection, so loud room sounds can also trigger it.
- **Max boost** sets the most Smart can add, up to +60 dB. Raise it
  gradually if the applied boost reaches the cap and speech is still too
  quiet. +60 dB multiplies amplitude by 1,000, including background noise.
- **Manual** applies fixed gain. For the 1.2 sound use +15.6 dB, **Reduce rumble**
  off and the limiter at −2 dBFS. When switching to Manual, any Smart
  maximum above +24 dB resets to +15.6 dB.
- **Reduce rumble** uses a 75 Hz low cut to soften wind noise, footsteps
  and desk vibrations. Leave it off if the transmitter already filters bass.
- **Peak limiter** catches sudden loud sounds such as coughs or laughter.
  The slider sets the ceiling from −12 to −1 dBFS (default −2). When the limiter
  is off, a 0 dBFS overload guard remains. If reduction is constant,
  lower the gain or target loudness.

**Reset** restores the audio defaults. Mic Lift remembers the audio
controls across launches.
The Wireless GO receiver’s 3.5 mm output gain does not affect USB.
If using transmitter GainAssist, compare Manual and Smart before adding
more automatic processing.

## License

Mic Lift is free software under the GNU General Public License v3.0. See
`LICENSE`. The driver is built from
[BlackHole](https://github.com/ExistentialAudio/BlackHole) 0.7.1 by
Existential Audio Inc., also GPL-3.0. `driver/README.md` lists the changes.
Mic Lift Enhanced is not an official BlackHole build.

## Design references

- [Shure MOTIV Mix controls](https://www.shure.com/en-US/docs/guide/motiv-mix)
- [OBS expander](https://obsproject.com/kb/expander-filter) and [limiter](https://obsproject.com/kb/limiter-filter)
- [Wireless GO Gen 3 gain modes](https://rode.com/en-pl/user-guides/wireless-go-gen-3/adjusting-gain-modes-and-levels)
