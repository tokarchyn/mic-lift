# Mic Lift 1.4

Mic Lift boosts a microphone you choose, a RØDE Wireless GO RX by default,
and sends the same mono signal to both channels of BlackHole 2ch. Audio stays on the Mac.
Mic Lift does not record it. It changes the Mac’s default microphone
only when you pick one.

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

To check connected devices and formats without starting audio, run
`"build/1.4/Mic Lift.app/Contents/MacOS/MicLift" --check`.

## Install and develop

`./install.sh` builds Mic Lift, quits any running copy, installs it as
`/Applications/Mic Lift.app` and opens it. Use this copy day to day.

`./dev.sh` builds **Mic Lift Dev** into `build/dev` to try changes without
touching the installed copy. It has its own bundle identifier, settings,
login item and microphone permission, and shows **Dev** next to its menu
bar icon. The script quits the installed copy, runs Mic Lift Dev and shows
its output, then reopens the installed copy when you quit Mic Lift Dev or
press Ctrl-C. Two running copies would both send audio to BlackHole, so
only one runs at a time.

## Use with Wireless GO (Gen 3)

1. Install BlackHole 2ch separately and restart the Mac. Keep Mac sound
   output on speakers or headphones. Other audio sent to BlackHole will
   mix with the microphone.
2. Connect the RX over USB and power on the receiver and transmitter.
   For one microphone, use Merged mode. BlackHole 2ch supports 48 or
   44.1 kHz in Mic Lift.
3. Run `./install.sh`. It quits any earlier copy of Mic Lift, installs
   `/Applications/Mic Lift.app` and opens it. Click **Start** and allow
   microphone access.
   Select **BlackHole 2ch** as the microphone in your calling app, or
   pick it under **Mac microphone** to use it in every app that follows
   the Mac’s default microphone.
4. Leave **Smart** on and start with **Max boost** at +15.6 dB.
   During a pause, watch **Input RMS**. Set **Quiet floor** a few dB
   above that reading, then speak softly. Lower the floor if quiet words
   need more lift. Raise it if room noise gets boosted.

## Menu bar

Closing the window keeps Mic Lift running, including any live audio.
Click the menu bar icon to see the current status, start or
stop audio, show the controls again, switch the source or Mac microphone,
or quit.
A waveform means audio is live. A slashed microphone means
capture is off.

## Source microphone

**Source microphone** in the window and **Source Microphone** in the menu
bar choose the microphone Mic Lift listens to. Until you choose one,
Mic Lift uses a connected Wireless GO RX. Any mono or stereo input works
at its own sample rate. Stereo sources are mixed to mono. BlackHole 2ch
is left out of the list because it carries Mic Lift’s own output.
Switching while audio is live restarts it on the new source. Mic Lift
remembers the choice. If that microphone is disconnected, it appears as
**not connected** until you reconnect it or choose another.

## Mac microphone

**Mac microphone** in the window and **Mac Microphone** in the menu bar
set the default input device for the whole Mac, the same setting as
System Settings → Sound → Input. Apps that use the default microphone
switch with it. Apps where you chose a specific microphone keep their
choice. Pick **BlackHole 2ch** to send the boosted mic to every app that
uses the Mac microphone. Both lists update when you connect a device or
change the input elsewhere.

## Startup and saved state

**Open at Login** in the menu uses the [macOS login item service](https://developer.apple.com/documentation/servicemanagement/smappservice/mainapp)
to launch Mic Lift when you sign in. If the menu says **Approve Open at Login…**,
click it and allow Mic Lift in System Settings.

Mic Lift remembers whether audio was on. If audio was live when Mic Lift
quit, it starts again the next time Mic Lift opens and the controls stay
hidden. If the source microphone or BlackHole is unavailable, the window
shows the issue. Correct it and press **Start**. **Stop Audio** keeps the
mic off next time. An error, such as the source disconnecting, doesn’t count as
Stop, so Mic Lift tries again at the next launch.

Leave audio on and turn on **Open at Login** to start boosting at login.

## Tuning the voice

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

## Design references

- [Shure MOTIV Mix controls](https://www.shure.com/en-US/docs/guide/motiv-mix)
- [OBS expander](https://obsproject.com/kb/expander-filter) and [limiter](https://obsproject.com/kb/limiter-filter)
- [Wireless GO Gen 3 gain modes](https://rode.com/en-pl/user-guides/wireless-go-gen-3/adjusting-gain-modes-and-levels)
