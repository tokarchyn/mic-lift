# Mic Lift 1.3

Mic Lift boosts a RØDE Wireless GO RX microphone and sends the same mono
signal to both channels of BlackHole 2ch. Audio stays on the Mac.
Mic Lift does not record it or change the default audio devices.

## Build and test

On macOS 14 or later with Xcode Command Line Tools, run these commands
from the repository root.

```sh
./build.sh
./test.sh
```

The build creates and verifies an ad hoc signature on `build/1.3/Mic Lift.app`.
The tests generate samples in memory to check gain, peak limiting, clock
drift and stereo buffer layouts at 48 and 44.1 kHz. They need no audio
devices or microphone access.

## Use with Wireless GO (Gen 3)

1. Install BlackHole 2ch separately and restart the Mac. Keep Mac sound
   output on speakers or headphones. Other audio sent to BlackHole will
   mix with the microphone.
2. Connect the RX over USB and power on the receiver and transmitter.
   For one microphone, use Merged mode. The RX needs 48 kHz stereo.
   BlackHole 2ch supports 48 or 44.1 kHz in Mic Lift.
3. Open `build/1.3/Mic Lift.app`, click **Start** and allow microphone access.
   Select **BlackHole 2ch** as the microphone in your calling app.
4. Leave **Smart** on and start with **Max boost** at +15.6 dB.
   During a pause, watch **Input RMS**. Set **Quiet floor** a few dB
   above that reading, then speak softly. Lower the floor if quiet words
   need more lift. Raise it if room noise gets boosted.

Keep Mic Lift running during the call. Click **Stop** or quit when done.
Run only one version at a time to avoid mixing two copies in BlackHole.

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
  (default −2). When unchecked, a 0 dBFS overload guard remains.
  If reduction is constant, lower the gain or voice target.

**Reset** restores the launch defaults. Controls last for this session.
The Wireless GO receiver’s 3.5 mm output gain does not affect USB.
If using transmitter GainAssist, compare Manual and Smart before adding
more automatic processing.

## Design references

- [Shure MOTIV Mix controls](https://www.shure.com/en-US/docs/guide/motiv-mix)
- [OBS expander](https://obsproject.com/kb/expander-filter) and [limiter](https://obsproject.com/kb/limiter-filter)
- [Wireless GO Gen 3 gain modes](https://rode.com/en-pl/user-guides/wireless-go-gen-3/adjusting-gain-modes-and-levels)
