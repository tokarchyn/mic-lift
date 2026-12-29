# Mic Lift guide

Everything Mic Lift does, switch by switch. To install it, see the
[README](../README.md#install).

- [Menu bar](#menu-bar)
- [Muting all microphones](#muting-all-microphones)
- [Mac microphone](#mac-microphone)
- [Enhancement](#enhancement)
- [Source microphone](#source-microphone)
- [Configure enhancement](#configure-enhancement)
- [Profiles](#profiles)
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
  it is live or what stops it, **Source Microphone** and **Profile**.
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
Turning it on makes **Mic Lift Enhanced** the Mac microphone and boosts the
source microphone into it. Turning it off, or quitting Mic Lift, switches
the Mac microphone back to the source microphone, because Mic Lift Enhanced
is silent without Mic Lift. Muting and unmuting never switch microphones.
Audio stays on the Mac.

If Mic Lift Enhanced isn’t installed, turning enhancement on opens a page
that offers to install it first. **Cancel** goes back without installing.
If the installer closes before Mic Lift Enhanced is ready, the page says
so and offers **Try Again**. If Mic Lift Enhanced goes missing while
enhancement is on, Mic Lift turns enhancement off.

The top of the window shows your voice whenever microphones aren’t muted.
Grey bars follow the Mac microphone, which is what apps hear, with its name
under them. While enhancement is live, blue bars show your enhanced voice,
with **Input RMS**, **Boost** and **Reduction** underneath. Mic Lift listens
for this only while the window is on screen, and asks for microphone access
the first time it needs it. Compare the **Source microphone**
and **Enhanced output** meters to see how much the levels change.

If another microphone becomes the Mac microphone while enhancement is live,
a warning appears under **Mac microphone** in the window and beside
**Mac Microphone** in the menu bar. Apps that use the default microphone then
hear that one without enhancement. Choose **Mic Lift Enhanced** to fix this.
Apps where you chose Mic Lift Enhanced yourself aren’t affected.

Open **Configure enhancement…** to record yourself and adjust the sound.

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

Click **Configure enhancement…** under the meters to record yourself, see
what Mic Lift does to your voice and adjust it.

### Record yourself

Click **Record** and say something you’d say on a call, then one line
quietly and one line loud, with a short pause after each. Mic Lift ticks off
your normal, quiet and loud voice as it hears them. Click **Stop** to hear
the result. **Cancel** or Escape keeps the last recording instead.

Mic Lift records the source microphone, even while Enhancement is off. Its
name is above the waveform. Mic Lift keeps up to 15 seconds, including
pauses. Select **Stop after a pause** to finish by itself after 1.2 seconds
of quiet.

Playback goes to the Mac’s sound output. On a call, use headphones to keep
the microphone from picking it up.

You only need to record once. Mic Lift keeps the last recording of each source
microphone and opens it the next time, also after you quit. **Record again**
replaces it. Recordings are sound files in
`~/Library/Application Support/Mic Lift/Recordings` that only your Mac user
account can open. Mic Lift doesn’t send them anywhere.

### Tune automatically

Click **Tune automatically** to set everything to suit your recording: Smart,
Max boost, the three lines, Reduce rumble and the limiter. The button shows
**Tuned** for a moment, and you can click it again after a new recording.

**Undo changes** appears beside it when your settings differ from the
[profile](#profiles) you started from, whether you or the tuning changed them.
Click it to go back to that profile. To take back only the last change, press
**⌘Z**.

Mic Lift aims to bring your quiet words close to the target while noise in
the pauses rises by no more than about 3 dB. It turns on Reduce rumble only when
that makes the pauses at least 3 dB quieter and barely changes your voice. The
line under the graph says what changed or what holds the result back, such as
a voice close to the room noise or a microphone set too loud. It needs about
a second of speech, and works best with a quiet line and clear pauses.

### Read the graph

Each bar is a moment of your recording. Grey is your microphone, blue is what
Mic Lift adds, and orange is what the limiter takes off. The numbers at the
top say how many dB each part gains.

Three settings are lines across the graph. Drag a line or its label:

- **Ceiling** is the highest level the peak limiter allows, from −12 to
  −1 dBFS (default −2).
- **Target** is the voice level Smart aims for, from −30 to −12 dBFS
  (default −18).
- **Threshold** is where Smart starts adding volume, from −72 to −30 dBFS
  (default −55). Boost fades in over the next 12 dB, so set it a little above
  the grey bars in the pauses. It stays at least 6 dB below the target.

The strip above the graph splits the recording into **Normal**, **Quiet**,
**Loud** and the **Room** between them. Click a part to loop it, then adjust
the settings while you listen. Click it again to stop. **Play all** plays the
whole recording. **Original** and **Enhanced** compare the same recording
without and with your settings, and change only the preview.

Click or drag on the graph to look at one moment. The line under it says how
much was added there and why, and highlights the setting that decided it.

### Settings

- **Smart** adds more when you speak softly and backs off as you get louder or
  peaks approach −6 dBFS. It goes by level, so loud room sounds can trigger it too.
- **Max boost** sets the most Smart can add, up to +60 dB. Raise it if quiet
  words get all of it and are still too quiet. +60 dB multiplies amplitude by
  1,000, including background noise.
- **Fixed** adds the same **Fixed boost** to everything. When you switch to
  Fixed, a boost above +24 dB resets to +15.6 dB.
- **Reduce rumble** uses a 75 Hz low cut to soften wind noise, footsteps
  and desk vibrations. Leave it off if the transmitter already filters bass.
- **Peak limiter** catches sudden loud sounds such as coughs or laughter.
  When it is off, a 0 dBFS overload guard remains. If it trims your voice all
  the time, lower the boost or the target.

Click the information icons for an explanation and a listening example. To
start over, choose **Default** in the [profile list](#profiles) in the main
window.

Settings are saved for each source microphone as you change them. Apps hear
them right away while enhancement is live.

The Wireless GO receiver’s 3.5 mm output gain does not affect USB. If you use
the transmitter’s GainAssist, compare Fixed and Smart before adding more
automatic processing.

### Keys

- **Space** plays or stops.
- **←** and **→** move by 50 ms. With a line’s label selected, the arrow keys
  change it by 1 dB, or by 5 dB with Shift.
- **⌘Z** and **⇧⌘Z** undo and redo changes to the settings, including a
  profile you switched to. They work in the main window too.
- **Escape** stops playback or cancels a recording.
- **⌘[** goes back.

## Profiles

A profile is a set of enhancement settings with a name. Every source
microphone has its own profiles.

The button beside the **Enhancement** switch shows the one you are using.
Click it to open the list, then click a row to use its settings right away.
The **Profile** menu in the menu bar switches between profiles while
enhancement is on.

<p align="center">
  <img src="images/profiles.png" width="594" alt="The profile list for the Wireless GO RX, with Desk selected, Couch and Default below it, three earlier settings with their dates, and the values of each">
</p>

- **Default** has Mic Lift’s own settings and is always there.
- When you change a setting, the profile stays as it was and the button says,
  for example, **Desk — Edited**. Settings that don’t come from a profile are
  called **Custom**, and settings from Tune automatically show when you tuned
  them.
- **Save…** beside a row names its settings. Use the name of an existing
  profile to replace it.
- **•••** beside a profile renames it or moves it to **Earlier**.

Each row shows its settings. The ones that differ from what you hear now stand
out. After you record yourself, **Play** at the top loops the recording, so you
can choose rows and compare them by ear.

### Earlier

Mic Lift remembers settings for you, so you can go back without having saved
them. When you move on to other settings, the ones you were using appear under
**Earlier** with the time you left them, how long you used them and the profile
they came from.

Settings you pass on the way, for less than 10 seconds, are left out, unless
you leave them by choosing a row or tuning. After a day, Mic Lift keeps those
you used for at least 10 minutes, the ones it tuned and the ones that were a
profile, up to 100 for each microphone.

### Copy from another microphone

Click **Copy from another microphone** at the bottom of the list to use a
profile you made for a different one. Every microphone has its own loudness, so
expect to adjust the boost and the threshold afterwards. The button is there
once another microphone has a profile or settings of its own.

### Keys in the list

- **↑** and **↓** move through the rows and use each one.
- **Space** plays or stops your recording.
- **Return** or **Escape** closes the list.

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
back to the source microphone, removes Mic Lift Enhanced, your settings and
recordings, Open at Login and microphone access, moves itself to the Trash
and quits. Mac audio restarts a few seconds later. If you cancel the
password prompt, nothing is removed.

If you already dragged Mic Lift to the Trash, remove Mic Lift Enhanced
with:

```sh
sudo rm -rf "/Library/Audio/Plug-Ins/HAL/Mic Lift Enhanced.driver"
sudo pkgutil --forget io.github.tokarchyn.miclift.enhanced.pkg
sudo killall coreaudiod
```

If you installed Mic Lift 1.5.1 or earlier, also run
`sudo pkgutil --forget io.github.tokarchyn.miclift.pkg`.

To remove your recordings too, delete the `Mic Lift` folder in
`~/Library/Application Support`.
