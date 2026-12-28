# Mic Lift guide

Everything Mic Lift does, switch by switch. To install it, see the
[README](../README.md#install).

- [Menu bar](#menu-bar)
- [Muting all microphones](#muting-all-microphones)
- [Mac microphone](#mac-microphone)
- [Enhancement](#enhancement)
- [Source microphone](#source-microphone)
- [Configure enhancement](#configure-enhancement)
- [Tuning the voice](#tuning-the-voice)
- [Startup and saved state](#startup-and-saved-state)
- [Updates](#updates)
- [Mic Lift Enhanced](#mic-lift-enhanced)
- [Uninstalling](#uninstalling)

## Menu bar

Closing the window keeps Mic Lift running, including any live audio.
Choose **Show Application** in the menu bar to show the window. The rest
of the menu has four sections:

- **Mute All Microphones** and **Ignored Microphones**. Lines under the
  first item say which microphones aren’t in the state you chose and why,
  and which one Mic Lift last set back after another app changed it.
- **Enhancement** and, while enhancement is on, a line that says whether
  it is live or what stops it, and **Source Microphone**.
- **Mac Microphone**.
- **Open at Login**, **Uninstall Mic Lift…**, **Download Mic Lift
  <version>…** while a newer version is out, and **Quit Mic Lift**.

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

Turn on **Mute all microphones** in the window or menu bar to mute every
microphone macOS can mute, including Mic Lift Enhanced. Turn it off to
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

## Mac microphone

**Mac microphone** in the window and **Mac Microphone** in the menu bar
set the default input device for the whole Mac, the same setting as
System Settings → Sound → Input. Apps that use the default microphone
switch with it. Apps where you chose a specific microphone keep their
choice. Both lists update when you connect a device or change the input
elsewhere.

## Enhancement

Use **Enhancement** in the window or menu bar to turn voice processing on or off.
The top of the window shows your voice whenever microphones aren’t muted.
Grey bars follow the Mac microphone, which is what apps hear, with its name
under them. While enhancement is live, blue bars show your enhanced voice,
with **Input RMS**, **Boost** and **Reduction** underneath. Mic Lift listens
for this only while the window is on screen, and asks for microphone access
the first time it needs it. Compare the **Source microphone**
and **Enhanced output** meters to see how much the levels change.
If Mic Lift Enhanced isn’t installed, turning enhancement on opens a page
that offers to install it first. **Cancel** goes back without installing.
If the installer closes before Mic Lift Enhanced is ready, the page says
so and offers **Try Again**. If Mic Lift Enhanced goes missing while
enhancement is on, Mic Lift turns enhancement off.
Turning it on makes **Mic Lift Enhanced** the Mac microphone and boosts the
source microphone into it. Turning it off, or quitting Mic Lift, switches
the Mac microphone back to the source microphone, because Mic Lift Enhanced
is silent without Mic Lift. Muting and unmuting never switch microphones.
Audio stays on the Mac.

Open **Configure enhancement…** to adjust the sound or try a recording.
Click the information icons beside **Voice gain**, **Audio processing** or
any of their settings for an explanation and a listening example.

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

## Configure enhancement

Click **Configure enhancement…** below the output meter. You can adjust
the settings right away or record your voice to see how they work.

1. Check the input name at the top. With **Live enhancement** on, Mic Lift
   records the source microphone. With it off, it records the Mac microphone.
2. Click **Record**, say a phrase, pause, then speak more softly. Click
   **Stop** to hear the result. Mic Lift keeps up to 15 seconds, including
   pauses. For a quick check, select **Stop after a pause** to finish after
   1.2 seconds of quiet and trim silence around your voice.
3. Switch between **Original** and **Enhanced** to compare the same take.
   This changes only the preview. Choose **Enhanced** to hear adjustments
   as you make them. Settings are saved automatically and affect apps
   while **Live enhancement** is on.

Playback goes to the Mac’s sound output. On a call, use headphones to
keep the microphone from picking it up. **Back** stops playback and keeps
your take in memory. **Record again** replaces it. Closing the window or
switching to another microphone clears it.

### Inspect a recording

Pause and click a word to see why the gain changes there. The numbers
follow the white line.

- **Voice level** compares the input after the optional rumble filter with
  the output after processing. The dashed **Held level** line shows the
  louder sounds Smart remembers between words.
- **Gain** compares the **Desired** boost with the **Applied** boost as it
  catches up. **Limiter cut** shows how much the limiter takes back.

Drag on either graph and release to continue listening from that point.
When paused, click **Play** to start there. After clicking the graph,
use **←** and **→** to step by one millisecond or **Space** to play
or pause. **Zoom in** shows a quarter of a second. Drag on the small
waveform to jump anywhere in the recording while zoomed in. **Full clip**
brings back the entire take.

## Tuning the voice

In **Configure enhancement**, click **Tune your voice…** to find Smart
settings for the selected microphone.
If enhancement is running, your microphone still feeds Mic Lift Enhanced during setup.

1. **Record** five short takes: a few seconds of room tone, your normal voice,
   three short words with a pause after each, your quiet voice and one brief
   loud phrase. Select any take to preview its prompt. **Start recording**
   guides you through the takes in order. To replace one, select it and click **Record again**.
   Mic Lift keeps recordings in memory and discards them when you leave tuning.
2. **Compare** up to six versions of the same clip, from the gentlest boost to
   the strongest. Switch between samples during playback to hear the same
   moment, or focus on a single section. **Short** plays only the short words,
   to check that one-word phrases such as voice commands come through whole.
   **Settings** hides or shows the numbers. Pick two favorites, then choose
   one sound from those and any distinct settings in between.
3. **Decide** between your pick and a small adjustment when available.
   Compare the result with the original, then click **Apply** to save it
   for this microphone. **Cancel** leaves your settings unchanged.

Mic Lift tries 11 max boost values. The strongest brings your quiet voice up to
your target loudness, within 12 to 60 dB, and the gentlest is about a sixth of
that. For each one, it finds the lowest boost threshold that keeps room noise
between words from rising more than about 3 dB, even when the room is louder
while you speak than in the room tone take. It keeps your target loudness,
rumble and limiter settings, skips near-duplicates, and rejects versions that
lift the noise more or need more than 3 dB of peak limiting. Fewer choices can
mean fewer steps.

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

## Startup and saved state

**Open at Login** in the menu uses the [macOS login item service](https://developer.apple.com/documentation/servicemanagement/smappservice/mainapp)
to launch Mic Lift when you sign in. If the menu says **Approve Open at Login…**,
click it and allow Mic Lift in System Settings.

Mic Lift remembers whether enhancement was on. If it was on when Mic Lift
quit, it starts again the next time Mic Lift opens and the controls stay
hidden. If Mic Lift Enhanced is missing or older than this Mic Lift needs,
Mic Lift turns enhancement off and offers to install or update it. If the source microphone or Mic Lift Enhanced is unavailable, the
window shows the issue. An error, such as the source disconnecting, doesn’t turn
enhancement off. Mic Lift starts again when you connect a microphone or
choose another source. Turn off **Enhancement** to keep it off next time.

Leave enhancement on and turn on **Open at Login** to start boosting at login.

## Updates

Every 6 hours, Mic Lift asks GitHub for the newest
[release](https://github.com/tokarchyn/mic-lift/releases). When it is
newer than the running copy, **Download Mic Lift <version>…**, marked
with a blue arrow, appears in the menu bar above **Quit Mic Lift**.
Choose it to open the release page,
which lists what changed and has the disk image. Quit Mic Lift, open the
disk image and drag Mic Lift to Applications to replace the old copy.

This check is the only time Mic Lift connects to the internet. GitHub sees
what any web request shows, such as your IP address, and nothing about
your microphones or settings. If the check fails, for example while the
Mac is offline, Mic Lift tries again within the hour.

## Mic Lift Enhanced

Mic Lift Enhanced is a Core Audio driver in
`/Library/Audio/Plug-Ins/HAL/Mic Lift Enhanced.driver`. It adds two devices:

- **Mic Lift Enhanced**, an input that calling apps use as a microphone.
- **Mic Lift Enhanced Output**, a hidden output that only Mic Lift sends
  audio to. It never appears in Sound settings, so other Mac sound can’t
  reach the microphone.

Both are stereo at 44.1 or 48 kHz, and Mic Lift sends the same mono
signal to both channels. Without Mic Lift running, the microphone is silent.

The installer asks for your password because the driver goes in that
system folder, and it restarts Mac audio because macOS only sees a new
driver after that. The restart cuts all sound on the Mac for a moment.

Mic Lift carries the Mic Lift Enhanced installer inside the app. When a
new Mic Lift needs a newer Mic Lift Enhanced, turning on enhancement
offers **Update…**, which runs the same installer. Updates that don’t
change the driver never ask for your password.

When Mac audio restarts, for example after Mic Lift Enhanced is installed,
Mic Lift finds the microphones again, sets each one back to the Mute All
switch’s state and restarts enhancement if it was on.

If you used Mic Lift with BlackHole 2ch before, choose **Mic Lift Enhanced**
in apps where you picked BlackHole 2ch. Mic Lift no longer uses BlackHole,
so if nothing else needs it, uninstall it with:

```sh
sudo rm -rf /Library/Audio/Plug-Ins/HAL/BlackHole2ch.driver
sudo pkgutil --forget audio.existential.BlackHole2ch
sudo killall coreaudiod
```

## Uninstalling

Choose **Uninstall Mic Lift…** in the menu bar. A page in the window says
what will be removed. Click **Uninstall…** and enter your password. Mic
Lift then turns muted microphones back on, switches the Mac microphone
back to the source microphone, removes Mic Lift Enhanced, your settings,
Open at Login and microphone access, moves itself to the Trash and quits.
Mac audio restarts a few seconds later. If you cancel the password
prompt, nothing is removed.

If you already dragged Mic Lift to the Trash, remove Mic Lift Enhanced
with:

```sh
sudo rm -rf "/Library/Audio/Plug-Ins/HAL/Mic Lift Enhanced.driver"
sudo pkgutil --forget io.github.tokarchyn.miclift.enhanced.pkg
sudo killall coreaudiod
```

If you installed Mic Lift 1.5.1 or earlier, also run
`sudo pkgutil --forget io.github.tokarchyn.miclift.pkg`.
