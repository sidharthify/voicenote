# <img src="assets/voicenote.svg" width="32" alt=""> voicenote

This repository contains a soundboard for Linux and Windows that plays sounds into your mic, so everyone in your call, game or Discord server hears them.

![The voicenote window](docs/screenshot.png)

**Download:** [Windows installer](https://github.com/sidharthify/voicenote/releases/latest/download/voicenote-setup-x86_64.exe) · [Windows portable](https://github.com/sidharthify/voicenote/releases/latest/download/voicenote-portable-x86_64.exe) · [Linux AppImage](https://github.com/sidharthify/voicenote/releases/latest/download/voicenote-x86_64.AppImage) · [Linux Flatpak](https://github.com/sidharthify/voicenote/releases/latest/download/voicenote-x86_64.flatpak)

## Overview
> [!NOTE]
> voicenote is still early. Everything below works, but expect rough edges and things moving around between releases. Please **[read the wiki](https://github.com/sidharthify/voicenote/wiki)** if you get stuck.

On Linux, voicenote adds a mic called "voicenote" to PipeWire, and you pick it as the input in your voice app. On Windows it adds itself to the mic you already have. Either way you hear the sounds in your own headphones too, and your voice doesn't pick up any extra latency unless you turn on a voice effect.

Things to keep in mind:
- On Linux you need **PipeWire 1.0** or newer.
- On Windows, **Set up mic** asks for admin rights once and turns on a system-wide setting that lets unsigned audio plugins load. [This page](https://github.com/sidharthify/voicenote/wiki/voicenote-on-Windows) goes over what it changes and how to undo it.
- Links need yt-dlp and text to speech needs Piper. Most builds don't come with them, but voicenote can download both for you.

The following list goes over what you can do with `voicenote`:
- **Pads**: Every sound is a pad with its own volume, hotkey and playback mode, and they all end up at about the same loudness.
- **Editing**: Trim a clip on its waveform and add fades, without touching the original file.
- **Links**: Paste a YouTube link (or anything else yt-dlp can handle) and cut out the part you want.
- **Text to speech**: Type a line and voicenote says it into the mic, or saves it as a pad.
- **Hotkeys and push-to-talk**: Play pads from inside a game, with your push-to-talk key held down while a sound plays.
- **Instant replay**: Save the last 40 seconds of whatever was playing on your desktop as a pad.
- **Voice effects**: Pitch up, pitch down, robot, radio and echo for your own voice.
- **Command line**: Control the running app from scripts.

## Wiki

There's a wiki that explains how to install voicenote, what each part of it does and how the code is laid out:
1. [Table of contents](https://github.com/sidharthify/voicenote/wiki)
2. [Introduction](https://github.com/sidharthify/voicenote/wiki/Introduction)
3. [Installing voicenote](https://github.com/sidharthify/voicenote/wiki/Installing-voicenote)
4. [Using voicenote](https://github.com/sidharthify/voicenote/wiki/Using-voicenote)
5. [voicenote on Windows](https://github.com/sidharthify/voicenote/wiki/voicenote-on-Windows)
6. [Building and project structure](https://github.com/sidharthify/voicenote/wiki/Building-and-project-structure)

## License

This project is licensed under the **GNU General Public License v3.0 or later (GPL-3.0-or-later)**.

Key points to be aware of:

* You are free to use, modify, and distribute the software.
* If you distribute it (or anything built from it), you have to make the source available under the same license.
* You must keep the copyright notice and the license text when redistributing.
* There is no warranty of any kind.

For full details, please refer to the [LICENSE](./LICENSE) file.

### Copyright & developers

- **© 2026 sidharthify**
- Developed by:
    - sidharthify ([`@sidharthify`](https://github.com/sidharthify))

## Acknowledgments

### JetBrains Mono
The default font, bundled in `assets/fonts`. [`JetBrains Mono`](https://github.com/JetBrains/JetBrainsMono) is licensed under the [SIL Open Font License 1.1](./assets/fonts/OFL.txt).

> © The JetBrains Mono Project Authors.

> <small>_Original source: https://github.com/JetBrains/JetBrainsMono_</small>

### Lucide
The icons in `assets/icons` come from [`Lucide`](https://github.com/lucide-icons/lucide), licensed under the [ISC License](./assets/icons/LICENSE).

> © Lucide Icons and Contributors.

> <small>_Original source: https://github.com/lucide-icons/lucide_</small>

### Piper
Not bundled, but text to speech is all [`Piper`](https://github.com/rhasspy/piper), and the voice comes from [`piper-voices`](https://huggingface.co/rhasspy/piper-voices).

### yt-dlp
Also not bundled. Every link import is [`yt-dlp`](https://github.com/yt-dlp/yt-dlp) doing the actual work.

### iced and pipewire-rs
The window is [`iced`](https://github.com/iced-rs/iced), and everything that talks to PipeWire goes through [`pipewire-rs`](https://gitlab.freedesktop.org/pipewire/pipewire-rs). The Catppuccin themes are the ones iced ships with.

## Disclaimer

This software is provided **"as is"** without any warranty of any kind, express or implied. By using it, you acknowledge that:

* Whatever you press goes out to everyone in the call, so be careful with the loud ones.
* Holding your push-to-talk key means everyone hears your mic for as long as a sound plays, not just the sound.
* You are solely responsible for any consequences resulting from the use, misuse, or inability to use this software.
* The maintainers and contributors of this project are **not liable for any damage**, data loss or device malfunction that may arise.
