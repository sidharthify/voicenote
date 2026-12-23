# How the code is laid out

voicenote is one Rust crate. `main.rs` either starts the app or, when it gets a command like `play`, hands it to the CLI, and everything else lives under `src/` in a folder per job. The UI never reaches into the audio side directly, it only sends commands to the engine and gets told about inputs and the replay buffer.

## The audio path

This is the part worth reading first, since most of the rules come from it.

```
real mic ──────────────────────────────┐
                                       ▼
voicenote-to-mic stream ──────► voicenote (virtual mic) ──► Discord, games
voicenote-monitor stream ─────► default output (your headphones)
default output monitor ───────► voicenote-replay ──► 40 s ring buffer
```

The virtual mic is a `support.null-audio-sink` with `media.class = Audio/Source/Virtual`, owned by the app so it goes away when voicenote quits. The real mic is linked into it as a plain PipeWire link, which is why your voice gets no extra latency. WirePlumber won't route a playback stream into a source, so the to-mic stream gets linked by hand the same way. With a voice effect on, the mic gets linked into `voicenote-mic-in` instead, comes through a lock-free queue into the to-mic callback, gets processed there and goes out mixed with the sounds.

The UI sends commands (play, stop, stop all, volume) over an `rtrb` queue to each output stream, and each stream has its own mixer, which is what keeps the two volume sliders independent with nothing shared between them. Both mixers hold the same decoded clips through `Arc<[i16]>`, so a second copy only costs a playhead.

Every stream callback runs on PipeWire's real-time thread, so it never allocates, locks, blocks, logs or panics. Clips are decoded and resampled to 48 kHz stereo before a mixer ever sees them, the mixer's voice list and the effects' delay lines are sized once up front, and the UI keeps every clip it sends alive until no mixer holds it anymore, so memory never gets freed inside a callback.

## `app/`

The iced side. `mod.rs` has the state, the messages, `view` and the subscriptions, and `update.rs` handles every message. The rest are split out by feature:

- `editor.rs` opens a pad or a download in the editor, previews it and saves it
- `hotkeys.rs` turns pads and settings into global shortcut bindings and catches the next key press when one is being set
- `talk.rs` holds the push-to-talk key while something plays
- `speech.rs` runs text to speech and plays or saves the result
- `setup.rs` tracks what each feature still needs downloaded and runs those downloads
- `keys.rs` maps the in-app keyboard shortcuts
- `tasks.rs` has the background work, like decoding clips, the file dialogs, fonts and writing WAVs

## `ui/`

View pieces only, nothing in here holds state. `theme.rs` has every custom style and reads all of its colors from the active theme's palette, which is why every built-in iced theme works without touching the styles. To add a theme, add a `Theme::custom(name, palette)` to `Choice::all` in there. The rest are the top and status bars, the board and pads, the pad panel, settings, the add menu and link sheet, the speech sheet and the editor with its waveform canvas.

## `engine/`

Everything that touches audio, and the only part with platform code in it.

- `clip.rs` decodes with symphonia (and libopus for Opus), resamples with rubato a packet at a time into 16 bit samples and measures loudness with ebur128
- `mixer.rs` is the mixer that runs in each output callback, with the playback modes and the short fade on stop
- `effects.rs` has the voice effects, all of them with their buffers allocated once
- `edit.rs` is the editor's model, the kept part and fades, rendering them out and the waveform peaks
- `replay.rs` is the 40 second ring buffer, written from the capture callback with atomics so the UI can copy it out any time
- `voice.rs` mixes the real mic, with its effect, into the stream that goes to the mic on Linux
- `pipewire.rs` is the Linux backend, the virtual mic, the links, the streams and the replay and mic captures
- `wasapi.rs` is the Windows backend over cpal, which plays to your speakers, records them for the replay and follows device changes
- `feed.rs` mixes what others hear on Windows and `shared.rs` is the memory it goes through to the mic plugin
- `convert.rs` brings Windows captures, whatever their rate and channels, to 48 kHz stereo
- `mod.rs` has the `Engine` handle the UI talks to

A macOS port would add its own backend next to those two and feed the same mixer, everything else in here is already platform free.

## `mic/`

The Windows mic plugin, a crate of its own that `build.rs` compiles into a DLL and puts inside the executable. Windows loads it into its audio process, so a crash in here takes everyone's audio down. `lib.rs` is the COM object Windows talks to, written by hand because Windows wraps it in an object of its own. `voice.rs` adds the sounds and the effect to the mic, on Windows' realtime thread. It shares `effects.rs` and `shared.rs` with the app, and `VERSION` in `shared.rs` has to go up whenever the plugin changes, so people who already have it get asked to update.

## `board/`

What the user edits and what gets saved. `mod.rs` has the pads with undo, `config.rs` loads and saves `board.toml`, `trigger.rs` is a hotkey combination and `talk.rs` is a push-to-talk key with its evdev code.

## `desktop/`

Talking to the desktop. Each piece is a folder with a file per platform and the shared parts in its `mod.rs`. `hotkeys/` has the GlobalShortcuts portal and the key grabbing that X11 and Windows share, `talk/` presses the push-to-talk key through the RemoteDesktop portal or SendInput, `tray/` is the StatusNotifierItem tray and the Windows one, `control/` is the CLI with D-Bus or a named pipe under it, and `mic/` adds the mic plugin to Windows' mics and takes it off again. The GitHub contributor list for settings is in `about.rs`.

## `tools/`

Programs voicenote runs for audio it can't make itself, yt-dlp in `download.rs` and Piper in `speech.rs`. `install.rs` knows what each of those features needs, where the official builds are, and downloads them into the data folder. A program on PATH always wins over a downloaded one.
