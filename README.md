# Mic Lift

Mic Lift boosts a microphone you choose and sends the same mono signal to both channels of **Mic Lift Enhanced**, a
virtual microphone that Mic Lift installs. Audio stays on the Mac.
Guided tuning keeps temporary takes in memory. While enhancement is on,
Mic Lift Enhanced is the Mac’s microphone. Mic Lift can also mute and unmute every microphone
on the Mac from the menu bar or a shortcut.

## Install

1. Download `Mic-Lift-<version>.pkg` from the
   [latest release](https://github.com/tokarchyn/mic-lift/releases/latest)
   and open it. Mic Lift needs a Mac with Apple silicon and macOS 14 or
   later.
2. Enter your password when macOS asks. The installer adds Mic Lift and
   Mic Lift Enhanced, restarts Mac audio and opens Mic Lift. It needs your
   password because Mic Lift Enhanced is an audio driver that goes in a
   system folder, `/Library/Audio/Plug-Ins/HAL`, and macOS only sees a new
   driver after Mac audio restarts. The restart cuts all sound on the Mac
   for a moment.

## Menu bar

Closing the window keeps Mic Lift running, including any live audio.
Click the menu bar icon to show the window and see the current status.
The rest of the menu has three sections:

- **Mute All Microphones** and **Ignored Microphones**. Lines under the
  first item say which microphones aren’t in the state you chose and why,
  and which one Mic Lift last set back after another app changed it.
- **Enhancement** and, while enhancement is on, **Source Microphone**.
- **Mac Microphone**.

**Mute All Microphones**, **Enhancement** and **Open at Login** keep their
names and show a checkmark while they are on. Choose one to turn it on or off.

The icon is always a waveform:

- **Plain, with a slash:** microphones are muted.
- **Red:** microphones are on.
- **Sparkle in the corner:** enhancement is on and Mic Lift is boosting your voice.
- **Red with an exclamation mark:** some microphones aren’t in the state
  you chose, for example because they can’t be muted or another app keeps
  turning them on. The menu lists them and says why. Ignore them in
  **Ignored Microphones** to clear the warning.

The exclamation mark takes the sparkle’s place while enhancement is on.

## Muting all microphones

**Mute All Microphones** in the menu bar mutes every microphone macOS can
mute, including Mic Lift Enhanced, and shows a checkmark. Choose it again to
unmute them.
Apps where you chose a specific microphone are muted too. Some devices,
such as the Wireless GO RX, have no mute control. The menu lists them as
**can’t be muted**.

Mic Lift keeps every microphone in the state you chose. When another app
mutes or unmutes one, Mic Lift sets it back right away, and it checks
every 2 seconds in case it missed a change. A line under
**Mute All Microphones** says what happened, such as
**Siri turned on MacBook Air Microphone · muted again just now**.

Siri does this on its own: while **Listen for** is on in Siri settings
and sound plays through the built-in speakers, macOS turns on the built-in
microphone so Siri can tell your voice from the sound playing, and mutes
it again when the sound stops. Mic Lift mutes it again at once.

If an app turns a microphone back on within 2 seconds three times in a
row, or Mic Lift has to set it back 10 times in 10 seconds, Mic Lift
stops and the menu says, for example, **Another app keeps turning on
Shure MVX2U**. Choose **Try Again** once that app lets go, or ignore the
microphone.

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
Mic Lift picks the first one in the list that isn’t built into the Mac
and isn’t a virtual or aggregate device. Any mono or stereo input works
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
so if nothing else needs it, uninstall it with:

```sh
sudo rm -rf /Library/Audio/Plug-Ins/HAL/BlackHole2ch.driver
sudo pkgutil --forget audio.existential.BlackHole2ch
sudo killall coreaudiod
```

To uninstall Mic Lift and its driver, quit Mic Lift and run:

```sh
sudo rm -rf "/Applications/Mic Lift.app" "/Library/Audio/Plug-Ins/HAL/Mic Lift Enhanced.driver"
sudo pkgutil --forget io.github.tokarchyn.miclift.pkg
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

## Development

[Developing Mic Lift](docs/development.md) covers building, testing and
trying changes. [Releasing Mic Lift](docs/releasing.md) covers versions,
the release workflow and signing.
