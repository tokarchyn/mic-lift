<p align="center">
  <img src="assets/MicLift.svg" width="128" height="128" alt="Mic Lift icon: a blue waveform on a dark rounded square">
</p>

<h1 align="center">Mic Lift</h1>

<p align="center">
  <b>Mute every mic with one shortcut. Switch mics in a click. Sound louder on every call.</b><br>
  A free menu bar app for Mac that works with Zoom, Meet, Teams, Discord and every other app.
</p>

<p align="center">
  <img alt="macOS 14+ on Apple silicon" src="https://img.shields.io/badge/macOS%2014%2B-Apple%20silicon-2f7bf5?style=flat-square&logo=apple&logoColor=white">
  <img alt="Native Rust" src="https://img.shields.io/badge/Rust-native-b7410e?style=flat-square&logo=rust&logoColor=white">
  <a href="LICENSE"><img alt="License: GPL-3.0" src="https://img.shields.io/badge/license-GPL--3.0-3a3a3a?style=flat-square"></a>
  <a href="https://github.com/tokarchyn/mic-lift/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/tokarchyn/mic-lift?style=flat-square&label=release&color=3a3a3a"></a>
</p>

<p align="center">
  <a href="https://github.com/tokarchyn/mic-lift/releases/latest"><img alt="Download for Mac" src="https://img.shields.io/badge/Download%20for%20Mac-0a84ff?style=for-the-badge&logo=apple&logoColor=white" height="40"></a>
</p>

<p align="center">
  <a href="docs/guide.md"><b>Guide</b></a> ·
  <a href="https://github.com/tokarchyn/mic-lift/releases">What’s new</a> ·
  <a href="https://github.com/tokarchyn/mic-lift/issues">Report an issue</a>
</p>

<br>

<p align="center">
  <img src="docs/images/window.png" width="100%" alt="The Mic Lift window with Mute all microphones, the Mac microphone and Enhancement">
</p>

- 🔒 **Private.** Your voice never leaves the Mac. No account, no tracking.
  The only time Mic Lift goes online is to check GitHub for a new version.
- 🪶 **Tiny and native.** A 1.6 MB Mac app written in Rust. No Electron,
  no web view.
- 💙 **Free and open source.** GPL-3.0. No trial, no subscription.

## Features

<table>
  <tr>
    <td width="50%" valign="top">
      <p align="center"><img src="docs/images/mute.png" width="59%" alt="The Mic Lift menu with Mute All Microphones checked under the menu bar icon, which shows a slash"></p>
      <h3>Mute every microphone at once</h3>
      One shortcut mutes every microphone the Mac can mute, in every app. If an app or Siri turns one back on, Mic Lift mutes it again right away. The menu bar icon always shows whether you’re live.
    </td>
    <td width="50%" valign="top">
      <p align="center"><img src="docs/images/microphones.png" width="100%" alt="The Mac Microphone submenu listing the connected microphones, with Mic Lift Enhanced checked"></p>
      <h3>Switch microphones in a click</h3>
      Pick the Mac’s microphone from the menu bar instead of System Settings. Every app that uses it follows along.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/images/enhancement.png" width="100%" alt="The Enhancement card with the levels of the source microphone and the enhanced output">
      <h3>Lift a quiet voice</h3>
      Smart boost lifts your quieter words and backs off as you get louder. <b>Reduce rumble</b> softens desk bumps and air conditioners, and the <b>peak limiter</b> catches sudden coughs and laughs. It works in every app through Mic Lift Enhanced, a virtual microphone that becomes the Mac microphone while enhancement is on.
    </td>
    <td width="50%" valign="top">
      <img src="docs/images/tune.png" width="100%" alt="A recording shown as a graph of grey bars with the boost in blue, split into normal, quiet and loud parts">
      <h3>Tune it to your voice</h3>
      Record yourself talking normally, quietly and loud, and see what Mic Lift does to each. <b>Tune automatically</b> fits every setting to your recording, or adjust them yourself while you listen. Name the settings you like as profiles. Every microphone has its own.
    </td>
  </tr>
</table>

## Install

1. Download `Mic-Lift-<version>.dmg` from the
   [latest release](https://github.com/tokarchyn/mic-lift/releases/latest),
   open it and drag Mic Lift to Applications.
2. Open Mic Lift. It appears in the menu bar, and muting and switching
   microphones work right away.
3. Turn on **Enhancement** when you want the boost. The first time, Mic Lift
   installs Mic Lift Enhanced, its virtual microphone. macOS asks for your
   password because it is an audio driver, and Mac sound pauses for a moment
   while audio restarts.

Mic Lift needs a Mac with Apple silicon and macOS 14 Sonoma or later.

Mic Lift tells you in the menu bar when a new version is out. To remove it
and everything it installed, choose **Uninstall Mic Lift…** there.

## Learn more

- [Mic Lift guide](docs/guide.md): every switch, menu item and setting,
  explained.
- [Releases](https://github.com/tokarchyn/mic-lift/releases): what’s new
  in each version.
- [Developing Mic Lift](docs/development.md) and
  [Releasing Mic Lift](docs/releasing.md): building, testing and
  publishing.

## License

Mic Lift is free software under the GNU General Public License v3.0. See
[LICENSE](LICENSE). Mic Lift Enhanced is built from
[BlackHole](https://github.com/ExistentialAudio/BlackHole) 0.7.1 by
Existential Audio Inc., also GPL-3.0, and
[driver/README.md](driver/README.md) lists the changes. It is not an
official BlackHole build.
