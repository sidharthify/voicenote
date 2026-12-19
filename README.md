<p align="center">
  <img src="assets/voicenote.svg" width="96" alt="">
</p>

<h1 align="center">voicenote</h1>

<p align="center">
  <img src="docs/screenshot.png" alt="The voicenote window">
</p>

<p align="center">
  <b>Download</b><br>
  <a href="https://github.com/sidharthify/voicenote/releases/latest/download/voicenote-setup-x86_64.exe">Windows installer</a>
  ·
  <a href="https://github.com/sidharthify/voicenote/releases/latest/download/voicenote-portable-x86_64.exe">Windows portable</a>
  ·
  <a href="https://github.com/sidharthify/voicenote/releases/latest/download/voicenote-x86_64.AppImage">Linux AppImage</a>
  ·
  <a href="https://github.com/sidharthify/voicenote/releases/latest/download/voicenote-x86_64.flatpak">Linux Flatpak</a>
</p>

<p align="center">
  Windows needs <a href="https://vb-audio.com/Cable/">VB-Cable</a> installed first.
</p>

## Overview
> [!NOTE]
> voicenote is still early. Everything below works, but expect rough edges and things moving around between releases.

---

voicenote is a soundboard for Linux and Windows. On Linux it adds a mic called "voicenote" to PipeWire, and whatever you play on it goes out to whoever's on the other end of your call, game or Discord server, while you hear it in your own headphones too. Your real mic gets linked straight into the voicenote mic inside the PipeWire graph, so your voice never actually passes through the app and doesn't pick up any extra latency, the sounds just get mixed in on top of it. All you have to do is pick voicenote as the input in your voice app (or set it as your default input) and add some sounds. Windows works a bit differently, so it has its own section [further down](#windows).

Every sound is a pad on the board. You can add them with the file dialog, by dropping files onto the window, from a link, or by typing something for it to say. Each clip gets its loudness measured once when you add it (EBU R128), so a quiet clip and a really loud one end up at about the same level and you don't blow anyone's ears out.

---

### Pads

Clicking a pad plays it, and right clicking it opens a panel on the side with its name, its hotkey, its volume and what pressing it again should do. It can restart the sound, layer another copy on top, stop it, or only play while you're holding it down. The two sliders up top are for what others hear and what you hear, and they're separate so you can keep your own headphones quiet without making the sounds any quieter for everyone else. Stop all is always there (Esc does the same thing).

Removing a pad shows an undo line for a few seconds, and Ctrl+Z works too. Everything can be done from the keyboard, the arrows move between pads, Enter or Space plays one, F2 renames it, Delete removes it, Shift+F10 opens its panel and Ctrl+, opens settings.

---

### Editing

**Edit audio** in a pad's panel opens the clip as a waveform. You drag the start and end handles to keep only the part you want, set a fade in and a fade out, and hit preview to hear just that bit. Saving asks whether you want it as a new pad or in place of the old one, and either way it writes a new file, so the original on your disk never gets touched.

Links go through yt-dlp. Paste a YouTube link (or anything else yt-dlp can handle), it downloads the audio with a progress bar, and the editor opens on it before it becomes a pad, because you almost never want the whole video.

---

### Text to speech

Type a line and voicenote says it into the mic with Piper, or saves it as a pad. The first time you use it, it asks to download a voice (`en_US-lessac-medium`, about 63 MB) from the Piper project on Hugging Face, and it keeps it from then on.

---

### Hotkeys and push-to-talk

Every pad can have a global hotkey, and so can stop all and saving a replay. On Wayland these go through the GlobalShortcuts portal, so KDE asks you once to allow them, and on X11 voicenote just grabs the keys itself.

If your voice app uses push-to-talk, set the same key in settings and voicenote holds it down for you while a sound plays, otherwise nobody hears anything. It goes down with the first sound and comes back up 150 ms after the last one ends, so the tail doesn't get cut off. It can be a keyboard key or a mouse side button (since that's what most people use), and it goes through the RemoteDesktop portal, which KDE also asks about once.

---

### Instant replay

voicenote keeps the last 40 seconds of whatever's playing on your desktop (never your mic) in memory. Press **Replay**, or its hotkey, and those 40 seconds get saved as a pad, which is great for clipping something funny someone just said.

---

### Voice effects

There's a picker next to the mic for pitch up, pitch down, robot, radio and echo. With an effect on, your mic has to go through voicenote to get processed, so it reaches the other side about one PipeWire buffer later (around 20 ms at the usual setting). With no effect it stays linked directly like before.

---

### Command line

With voicenote running, the same binary controls it, which is handy for scripts or binding a sound to something outside the app:

```sh
voicenote play airhorn
voicenote stop airhorn
voicenote stop-all
voicenote replay
voicenote list
voicenote show
```

These just call the `io.github.sidharthify.voicenote1` interface on the session bus (at `/io/github/sidharthify/voicenote`), which you can poke at directly too. Starting voicenote a second time brings up the window that's already open instead of starting another copy.

Things to keep in mind:
- You need PipeWire 1.0 or newer.
- Global hotkeys need the GlobalShortcuts portal, which KDE Plasma and GNOME 48 or newer have. Some wlroots compositors don't, and there's not much I can do about that.
- The tray icon needs a StatusNotifierItem host. KDE has one, GNOME needs the AppIndicator extension. Without one, closing the window just quits voicenote, so it never ends up running where you can't see it.
- Downloads, replays, saved speech and edits go into `~/.local/share/voicenote` until you pick another folder in settings, and each kind gets its own folder in there.
- The board and your settings live in `~/.config/voicenote/board.toml`, and you can edit it by hand if you want to.
- Link import needs `yt-dlp` on your PATH (and `ffmpeg` for anything that isn't m4a), and text to speech needs `piper`. The Nix package brings all three along.
- Opus files don't decode yet.
- There's no macOS build yet.

---

### Windows

Windows won't let an app add a mic without a signed driver, so voicenote needs [VB-Cable](https://vb-audio.com/Cable/) (it's free) to do the same job. voicenote plays into "CABLE Input", and in Discord or your game you pick **CABLE Output** as the mic. If VB-Cable isn't installed, voicenote tells you and links you to it.

The other differences from Linux:
- Your real mic always goes through voicenote here, since there's no graph to link it straight into the cable, so it reaches the other side about one audio block later (usually 10 to 20 ms) whether an effect is on or not.
- Hotkeys and push-to-talk just work without asking for anything, and instant replay records whatever your default output is playing.
- The command line talks to the running copy over a named pipe instead of D-Bus, but the commands are the same.
- The board, your settings and everything voicenote saves live in `%APPDATA%\voicenote`.
- Link import and text to speech need `yt-dlp.exe` (plus `ffmpeg.exe`) and `piper.exe` somewhere on your PATH.
- The exe isn't signed, so SmartScreen will probably warn you the first time. Click **More info** and then **Run anyway**.
- The Windows build is brand new, so if something's off please open an issue.

## Building

You need Rust, pkg-config, clang and the PipeWire development headers. With Nix all of that comes from the flake:

```sh
nix develop
cargo run
```

Without it:

```sh
cargo build --release
./target/release/voicenote
```

On Windows you only need Rust with the MSVC toolchain. aws-lc wants NASM there, so either install it or set `AWS_LC_SYS_PREBUILT_NASM=1` and it uses its own prebuilt objects, which is what CI does.

Tests are `cargo test`, and `cargo test -- --ignored` also runs the two that download from Hugging Face and call Piper. If you want to change something and need to know where it lives, [docs/CODE.md](./docs/CODE.md) goes over what every module does.

## Usage

Grab the AppImage from the [Releases](https://github.com/sidharthify/voicenote/releases/latest) page, make it executable and run it:

```sh
chmod +x voicenote-x86_64.AppImage
./voicenote-x86_64.AppImage
```

It's built on Ubuntu 24.04, so it needs a distro with glibc 2.39 or newer, which lines up with the ones that ship PipeWire 1.0 anyway. It uses your system's PipeWire and Wayland libraries instead of bundling its own, since those have to match what's actually running. Link import and text to speech need `yt-dlp` and `piper` installed on your system.

Or grab the Flatpak from the same page and install it, which pulls the runtime from Flathub the first time:

```sh
flatpak install --user voicenote-x86_64.flatpak
flatpak run io.github.sidharthify.voicenote
```

It comes with yt-dlp, so link import works out of the box, but text to speech isn't in it yet. It doesn't update on its own either (it's not on Flathub yet), so grab the new one when there's a release.

With Nix:

```sh
nix run github:sidharthify/voicenote
```

On NixOS, add the flake as an input and put `inputs.voicenote.packages.x86_64-linux.default` in your packages, which also installs the desktop entry and the icon.

On Windows, install [VB-Cable](https://vb-audio.com/Cable/) first, then grab one of these from the same Releases page:
- `voicenote-setup-x86_64.exe` installs it for just your user (no admin needed) with a Start menu entry and an uninstaller.
- `voicenote-portable-x86_64.exe` is the whole app in one file, you can just run it from anywhere.

## License

This project is licensed under the **GNU General Public License v3.0 or later (GPL-3.0-or-later)**.

Key points to be aware of:

* You are free to use, modify, and distribute the software.
* If you distribute it (or anything built from it), you have to make the source available under the same license.
* You must keep the copyright notice and the license text when redistributing.
* There is no warranty of any kind.

For full details, please refer to the [LICENSE](./LICENSE) file.

## Acknowledgments

### JetBrains Mono
The default font, bundled in `assets/fonts`. [`JetBrains Mono`](https://github.com/JetBrains/JetBrainsMono) is licensed under the [SIL Open Font License 1.1](./assets/fonts/OFL.txt).

> © The JetBrains Mono Project Authors.

### Lucide
The icons in `assets/icons` come from [`Lucide`](https://github.com/lucide-icons/lucide), licensed under the [ISC License](./assets/icons/LICENSE).

> © Lucide Icons and Contributors.

### Piper
Not bundled, but text to speech is all [`Piper`](https://github.com/OHF-Voice/piper1-gpl), and the voice comes from [`piper-voices`](https://huggingface.co/rhasspy/piper-voices).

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
