<p align="center">
  <img src="assets/voicenote.svg" width="96" alt="">
</p>

<h1 align="center">voicenote</h1>

<p align="center">
  <img src="docs/screenshot.png" alt="The voicenote window">
</p>

A soundboard for Linux. It plays sound clips into a virtual microphone, so people in Discord, games or calls hear them, and you hear them too.

voicenote is a work in progress. Everything below works today, but there's no tagged release yet and things will change.

## What it does

voicenote adds a mic called "voicenote" to PipeWire. Your real mic is linked straight into it inside the PipeWire graph, so your voice reaches the other side untouched and with no added latency, and the clips you press are mixed in on top.

- A board of pads. Add clips with the file dialog, by dropping files on the window, from a link through yt-dlp, or by typing a line for Piper to speak. Rename, reorder and remove them, and undo a removal.
- A panel per pad, opened with a right click, with its name, playback mode, hotkey and volume.
- An audio editor with a waveform. Drag the start and end, add fades, preview it, then save it as a new pad or in place of the old one. The original file is never changed. Downloads from a link open here before they become a pad.
- Two volume sliders, one for what others hear and one for what you hear.
- Loudness matching. Each clip is measured once (EBU R128), so every pad plays at about the same level.
- Four playback modes per pad. Pressing again can restart the clip, layer another copy, or stop it, or the pad plays only while held.
- Global hotkeys per pad, plus keys for stop all and replay. On Wayland they go through the GlobalShortcuts portal, on X11 voicenote grabs them itself.
- Push-to-talk holding. If your voice app uses push-to-talk, voicenote holds that key (or mouse side button) while a sound plays, so it actually transmits.
- Instant replay. voicenote keeps the last 40 seconds of desktop audio, never your mic, and Replay saves it as a pad.
- Voice effects on your mic: pitch up, pitch down, robot, radio and echo.
- A mic picker that starts on the system default input.
- A tray icon, so the window can be closed while voicenote keeps running. This can be turned off in settings.
- D-Bus control and a CLI, see below.
- Full keyboard control. Arrows move between pads, Enter or Space plays, F2 renames, Delete removes, Ctrl+Z undoes, Shift+F10 opens a pad's panel, Ctrl+O, Ctrl+L and Ctrl+T add sounds, Ctrl+, opens settings and Ctrl+Q quits.
- Themes. It follows the system light or dark setting with Catppuccin, or you can pick any of iced's built-in themes. JetBrains Mono by default, any installed font, or a font file of your own.

## Planned

- Windows and macOS builds

## Install

There's no tagged release yet. Once there is, an AppImage is on the [Releases](https://github.com/sidharthify/voicenote/releases/latest) page. Until then it's Nix or a build from source.

With Nix:

```sh
nix run github:sidharthify/voicenote
```

On NixOS, add the flake as an input and put `inputs.voicenote.packages.x86_64-linux.default` in your packages. That also installs the desktop entry and icon, and brings yt-dlp, ffmpeg and Piper along for link import and text to speech.

From source, you need Rust, pkg-config, clang and the PipeWire 1.0 development headers:

```sh
cargo build --release
./target/release/voicenote
```

Link import needs `yt-dlp` on your PATH (and `ffmpeg` to convert anything that isn't m4a), and text to speech needs `piper`.

## Using it

1. Start voicenote. A mic called "voicenote" shows up in your sound settings.
2. Set your default input to voicenote, or pick it as the input in Discord, your game or your call app.
3. Add sounds and click a pad. Right-click a pad to change how it plays, set its hotkey or edit its audio.

Downloads, replays, saved speech and edited audio go into a folder you can pick in settings. It's `~/.local/share/voicenote` until you do.

The first time you set a hotkey or a push-to-talk key, KDE asks once to allow it. Text to speech downloads a 63 MB voice (`en_US-lessac-medium`) from Hugging Face the first time, after asking. With a voice effect on, your mic runs through voicenote and reaches the other side about one PipeWire buffer later (around 20 ms at the usual setting). With no effect it stays linked directly.

## Command line

With voicenote running, the same binary controls it:

```sh
voicenote play airhorn
voicenote stop airhorn
voicenote stop-all
voicenote replay
voicenote list
voicenote show
```

These call the `io.github.sidharthify.voicenote1` interface on the session bus at `/io/github/sidharthify/voicenote`, which you can also use directly. Starting voicenote a second time just brings up the open window.

## Requirements and limits

- Linux with PipeWire 1.0 or newer.
- No Windows or macOS builds yet.
- Global hotkeys need the GlobalShortcuts portal, which KDE Plasma and GNOME 48 or newer have. Some wlroots compositors don't.
- Push-to-talk holding needs the RemoteDesktop portal.
- The tray needs a StatusNotifierItem host. KDE Plasma has one, GNOME needs the AppIndicator extension. Without one, closing the window quits voicenote.
- Opus files don't decode yet.

## For developers

```sh
nix develop
cargo run
cargo test
cargo clippy --all-targets -- -D warnings
```

`cargo test -- --ignored` also runs the tests that download from Hugging Face and call Piper.

Layout of `src/`:

- `app/` holds the iced state, messages, update and view, plus hotkeys, push-to-talk, speech, shortcuts and background tasks
- `ui/` holds the view pieces and `theme.rs`, where every style reads the theme palette
- `engine/` holds clip decoding and loudness, the mixer, effects, the replay buffer and the PipeWire backend
- `board/` holds the pads the user edits, their keys and the TOML config
- `desktop/` holds the portals, the tray, D-Bus control and the about links
- `tools/` runs yt-dlp and Piper

The PipeWire stream callbacks run on the real-time thread. They never allocate, lock, block, log or panic. Clips are decoded to 48 kHz stereo before a mixer ever sees them, and the UI keeps every clip alive until no mixer holds it, so memory is never freed inside a callback.

To add a theme, add a `Theme::custom(name, palette)` to `Choice::all` in `src/ui/theme.rs`. The styles pick it up from the palette.

## License

GPL-3.0-or-later, see `LICENSE`. JetBrains Mono is under the SIL Open Font License 1.1 and the Lucide icons are under the ISC license. Their license files are in `assets/`.
