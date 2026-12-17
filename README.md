# Mic Lift 1.2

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

The build creates and verifies an ad hoc signature on `build/Mic Lift.app`.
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
3. Open `build/Mic Lift.app`, click **Start** and allow microphone access.
   Select **BlackHole 2ch** as the microphone in your calling app.
4. Start at +15.6 dB and aim for speech peaks around −12 to −6 dBFS on
   the boosted meter. The limiter caps sample peaks at −2 dBFS. Reduce
   gain if the limiter is active most of the time.

Keep Mic Lift running during the call. Click **Stop** or quit when done.
Select another microphone in the calling app to continue without Mic Lift.
