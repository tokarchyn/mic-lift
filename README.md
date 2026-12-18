# Mic Lift 1.4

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

The build signs `build/1.4/Mic Lift.app` with your first Apple Development
certificate, so microphone access survives rebuilds. Set
`MIC_LIFT_SIGNING_IDENTITY` to use another identity, or `-` for an ad hoc
signature. Without a certificate the build signs ad hoc, and macOS may
ask for microphone access again after each build.
The tests generate samples in memory to check gain, peak limiting, clock
drift, stereo buffer layouts at 48 and 44.1 kHz, and sources at other
sample rates. They need no audio
devices or microphone access.

The build also compiles the Mic Lift Enhanced driver from `driver/` into
the app’s `Contents/PlugIns`.

To check connected devices and formats without starting audio, run
`"build/1.4/Mic Lift.app/Contents/MacOS/MicLift" --check`.

## Install and develop

`./install.sh` builds Mic Lift, quits any running copy, installs it as
`/Applications/Mic Lift.app` and opens it. Use this copy day to day.
When the Mic Lift Enhanced driver is missing or changed, the script also
asks for your password in a macOS dialog, installs the driver and restarts
Core Audio. That briefly cuts all audio on the Mac.

`./package.sh` builds the installer `Mic-Lift-<version>.pkg` in `build/1.4/`,
which `./release.sh` publishes. The installer adds the app and the driver,
restarts Core Audio and opens Mic Lift.

`./dev.sh` builds **Mic Lift Dev** into `build/dev` to try changes without
touching the installed copy. It has its own bundle identifier, settings,
login item and microphone permission, and shows **Dev** next to its menu
bar icon. The script quits the installed copy, runs Mic Lift Dev and shows
its output, then reopens the installed copy when you quit Mic Lift Dev or
press Ctrl-C. Mic Lift Dev uses the installed Mic Lift Enhanced driver.
Two running copies would both send audio to it, so only one runs at a time.

## Use with Wireless GO (Gen 3)

1. Connect the RX over USB and power on the receiver and transmitter.
   For one microphone, use Merged mode.
2. Open `Mic-Lift-<version>.pkg`, or run `./install.sh`. Enter your
   password when macOS asks. Mic Lift and Mic Lift Enhanced are installed
   and Mic Lift opens. Click **Start** and allow microphone access.
   Mic Lift makes **Mic Lift Enhanced** the Mac microphone, so every app
   that follows the Mac’s default microphone hears the boosted voice.
   In apps where you chose a specific microphone, select **Mic Lift Enhanced**.
3. Leave **Smart** on and start with **Max boost** at +15.6 dB.
   During a pause, watch **Input RMS**. Set **Quiet floor** a few dB
   above that reading, then speak softly. Lower the floor if quiet words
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

**Mute All Microphones** in the menu bar mutes every microphone macOS can
mute, including Mic Lift Enhanced, and shows a checkmark. Choose it again to
unmute them.
Apps where you chose a specific microphone are muted too. Some devices,
such as the Wireless GO RX, have no mute control. The menu lists them as
**can’t be muted**.

Mic Lift keeps every microphone in the same state when you connect one
or switch the Mac microphone. If the Mac microphone is muted or unmuted
somewhere else, Mic Lift follows it and updates the icon.

**Ignored Microphones** in the menu bar and **Ignore** in the window list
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

Enhancement is a switch of its own: **Start** and **Stop** in the window,
**Enhancement** in the menu bar, checked while it is on.
Turning it on makes **Mic Lift Enhanced** the Mac microphone and boosts the
source microphone into it. Turning it off, or quitting Mic Lift, switches
the Mac microphone back to the source microphone, because Mic Lift Enhanced
is silent without Mic Lift. Muting and unmuting never switch microphones.

## Startup and saved state

**Open at Login** in the menu uses the [macOS login item service](https://developer.apple.com/documentation/servicemanagement/smappservice/mainapp)
to launch Mic Lift when you sign in. If the menu says **Approve Open at Login…**,
click it and allow Mic Lift in System Settings.

Mic Lift remembers whether enhancement was on. If it was on when Mic Lift
quit, it starts again the next time Mic Lift opens and the controls stay
hidden. If the source microphone or Mic Lift Enhanced is unavailable, the
window shows the issue. An error, such as the source disconnecting, doesn’t turn
enhancement off. Mic Lift starts again when you connect a microphone or
choose another source. **Stop** keeps enhancement off next time.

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
   loudly. Follow the prompts as the guide advances. Click a completed take
   to redo it. Mic Lift keeps the takes in memory and never saves them to disk.
2. **Compare** up to six versions of the same clip. Switch between samples
   during playback to hear the same moment, or focus on a single section.
   **Settings** hides or shows the numbers. Pick two favorites, then choose
   one sound from those and any distinct settings in between.
3. **Decide** between your pick and a small adjustment when available.
   Compare the result with the original, then click **Apply** to save it
   for this microphone. **Cancel** leaves your settings unchanged.

Mic Lift tries up to 27 combinations of max boost, quiet floor and voice
target. It keeps your low cut and limiter settings, skips near-duplicates,
and rejects versions that raise steady room noise by more than 6 dB or
need more than 3 dB of peak limiting. Fewer choices can mean fewer steps.

- **Smart** uses the input level after the optional filter. Below the
  quiet floor (default −55 dBFS), extra gain fades to zero. Boost fades
  in over the next 12 dB. It backs off as the signal approaches the voice
  target (default −18 dBFS RMS) or peaks approach −6 dBFS. The target
  controls how much gain to add. Louder audio passes through to the limiter.
  This is level detection, so loud room sounds can also trigger it.
- **Max boost** sets the most Smart can add, up to +60 dB. Raise it
  gradually if the applied boost reaches the cap and speech is still too
  quiet. +60 dB multiplies amplitude by 1,000, including background noise.
- **Manual** applies fixed gain. For the 1.2 sound use +15.6 dB, low cut
  off and the limiter at −2 dBFS. When switching to Manual, any Smart
  maximum above +24 dB resets to +15.6 dB.
- **75 Hz low cut** reduces rumble. Leave it off if the transmitter
  already filters bass.
- **Peak limiter** sets the final sample ceiling from −12 to −1 dBFS
  (default −2). When off, a 0 dBFS overload guard remains.
  If reduction is constant, lower the gain or voice target.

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
