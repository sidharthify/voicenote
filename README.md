<p align="center">
  <img src="assets/voicenote.svg" width="96" alt="">
</p>

<h1 align="center">voicenote</h1>

A soundboard for Linux. It plays sound clips into a virtual microphone, so people in Discord, games or calls hear them, and you hear them too.

voicenote is a work in progress. It runs and plays sounds today, but there's no release yet and things will change.

## What it does

voicenote adds a mic called "voicenote" to PipeWire. Your real mic is linked straight into it inside the PipeWire graph, so your voice reaches the other side untouched and with no added latency, and the clips you press are mixed in on top.

- A board of pads. Add clips with the file dialog, by dropping files on the window, or with Ctrl+O. Rename, reorder and remove them, and undo a removal.
- Two volume sliders, one for what others hear and one for what you hear, plus a volume per clip.
- Loudness matching. Each clip is measured once (EBU R128), so every pad plays at about the same level.
- Four playback modes per pad. Pressing again can restart the clip, layer another copy, or stop it, or the pad plays only while held.
- Stop all, from the button, Esc or the tray.
- A mic picker. voicenote follows the system default input unless you pick a specific mic.
- Full keyboard control. Arrows move between pads, Enter or Space plays, F2 renames, Delete removes, Ctrl+Z undoes, Shift+F10 opens a pad's menu, Ctrl+, opens settings and Ctrl+Q quits.
- Themes. It follows the system light or dark setting with Catppuccin, or you can pick any of iced's built-in themes.
- JetBrains Mono by default, any installed font, or a font file of your own.
- A tray icon, so the window can be closed while voicenote keeps running. This can be turned off in settings.

## Planned

- Global hotkeys per pad, through the GlobalShortcuts portal on Wayland with an X11 fallback
- Holding your push-to-talk key while a clip plays, so it actually transmits
- Instant replay, which saves the last 40 seconds of desktop audio as a new pad
- AppImage builds on GitHub Releases

Further out: ducking other audio, trimming and fades, importing with yt-dlp, CLI and D-Bus control, Piper text to speech into the mic, voice effects, and Windows and macOS builds.

## Install

There's no release yet, so for now it's Nix or a build from source.

With Nix:

```sh
nix run github:sidharthify/voicenote
```

On NixOS, add the flake as an input and put `inputs.voicenote.packages.x86_64-linux.default` in your packages. That also installs the desktop entry and icon.

From source, you need Rust, pkg-config, clang and the PipeWire 1.0 development headers:

```sh
cargo build --release
./target/release/voicenote
```

## Using it

1. Start voicenote. A mic called "voicenote" shows up in your sound settings.
2. Set your default input to voicenote, or pick it as the input in Discord, your game or your call app.
3. Add sounds and click a pad. Right-click a pad to rename it, move it, change how it plays or set its volume.

## Requirements and limits

- Linux with PipeWire 1.0 or newer.
- No Windows or macOS builds yet, and no voice effects.
- The tray needs a StatusNotifierItem host. KDE Plasma has one, GNOME needs the AppIndicator extension. Without one, closing the window quits voicenote.
- Opus files don't decode yet.

## For developers

```sh
nix develop
cargo run
cargo test
cargo clippy --all-targets -- -D warnings
```

Layout of `src/`:

- `app/` holds the iced state, messages, update and view, keyboard shortcuts and background tasks
- `ui/` holds the view pieces and `theme.rs`, where every style reads the theme palette
- `engine/` holds clip decoding and loudness (`clip.rs`), the mixer and the PipeWire backend
- `board/` holds the pads the user edits and the TOML config
- `desktop/` holds the tray and the about links

The PipeWire stream callbacks run on the real-time thread. They never allocate, lock, block, log or panic. Clips are decoded to 48 kHz stereo before a mixer ever sees them, and the UI keeps every clip alive until no mixer holds it, so memory is never freed inside a callback.

To add a theme, add a `Theme::custom(name, palette)` to `Choice::all` in `src/ui/theme.rs`. The styles pick it up from the palette.

## License

GPL-3.0-or-later, see `LICENSE`. JetBrains Mono is under the SIL Open Font License 1.1 and the Lucide icons are under the ISC license. Their license files are in `assets/`.
