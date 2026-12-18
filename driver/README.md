# Mic Lift Enhanced driver

`BlackHole.c` is the driver from [BlackHole](https://github.com/ExistentialAudio/BlackHole) 0.7.1 by Existential Audio Inc., licensed under GPL-3.0 (see `LICENSE` in this folder).

Changed for Mic Lift on 2026-12-17: the box name and model name come from `kBox_Name`, and the box manufacturer from `kManufacturer_Name`, instead of always being "BlackHole Box", "BlackHole" and "Existential Audio Inc.".

`build.sh` compiles it with its own names and settings into `Mic Lift Enhanced.driver`. It isn't an official BlackHole build and doesn't use the BlackHole name or icon.

- **Mic Lift Enhanced** is a visible input-only device that calling apps use as a microphone.
- **Mic Lift Enhanced Output** is a hidden output-only device that Mic Lift sends the boosted audio to. Mic Lift finds it by its UID, `MicLiftEnhanced_2_UID`.
- Both devices are stereo and run at 44.1 or 48 kHz.
