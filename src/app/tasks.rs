// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use iced::futures::channel::oneshot;
use iced::{Task, font};

use super::{AUDIO, Audio, Failed, Message};
use crate::board::Clip;
use crate::desktop::tray;
use crate::engine::clip::{self, CHANNELS, RATE};
use crate::engine::effects::Effect;
use crate::engine::{Engine, Missing, Output};
use crate::ui::theme::DEFAULT_FAMILY;

pub(super) fn start_tray() -> (Option<tray::Running>, Task<Message>) {
    match tray::start() {
        Ok((running, actions)) => (Some(running), Task::run(actions, Message::Tray)),
        Err(_) => (None, Task::none()),
    }
}

pub(super) fn start_engine(
    mic_volume: f32,
    monitor_volume: f32,
    mic: Option<String>,
    effect: Effect,
) -> (Result<Engine, Failed>, Task<Message>) {
    match Engine::start(mic) {
        Ok((mut engine, mics)) => {
            engine.set_volume(Output::Mic, mic_volume);
            engine.set_volume(Output::Monitor, monitor_volume);
            engine.set_effect(effect);
            (Ok(engine), Task::run(mics, Message::Mics))
        }
        Err(error) => {
            let get = error
                .downcast_ref::<Missing>()
                .map(|missing| (format!("Get {}", missing.name), missing.url));
            let text = format!("{error:#}");
            (Err(Failed { text, get }), Task::none())
        }
    }
}

pub(super) fn load(clip: &Clip) -> Task<Message> {
    let (id, path, gain) = (clip.id, clip.path.clone(), clip.gain);
    Task::perform(
        off_thread(move || decode(&path, gain)),
        move |(audio, gain)| Message::Loaded(id, audio, gain),
    )
}

pub(super) fn decode(path: &Path, gain: Option<f32>) -> (Audio, Option<f32>) {
    match clip::decode(path) {
        Ok(samples) => {
            let gain = gain.or_else(|| clip::gain(&samples).ok());
            (Audio::Ready(samples), gain)
        }
        Err(_) if !path.exists() => (Audio::Missing, gain),
        Err(_) => (Audio::Broken, gain),
    }
}

pub(super) async fn pick(title: &str) -> Vec<PathBuf> {
    rfd::AsyncFileDialog::new()
        .set_title(title)
        .add_filter("Audio", AUDIO)
        .pick_files()
        .await
        .unwrap_or_default()
        .iter()
        .map(|file| file.path().to_owned())
        .collect()
}

pub(super) fn fonts_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_default().join("voicenote/fonts")
}

pub(super) fn families() -> Vec<String> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    db.load_fonts_dir(fonts_dir());
    let mut names: Vec<String> = db
        .faces()
        .filter_map(|face| face.families.first())
        .map(|(name, _)| name.clone())
        .filter(|name| name != DEFAULT_FAMILY)
        .collect();
    names.sort_unstable_by_key(|name| name.to_lowercase());
    names.dedup();
    names
}

// fonts the user added live in the data dir, so they keep working after the
// original file moves. they're loaded into iced on every start.
pub(super) fn custom_fonts() -> Task<Message> {
    let read = off_thread(|| {
        fs::read_dir(fonts_dir())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| fs::read(entry.path()).ok())
            .collect::<Vec<_>>()
    });
    Task::future(read).then(|files| Task::batch(files.into_iter().map(font::load)).discard())
}

// nothing comes back when the dialog is cancelled.
pub(super) async fn pick_font() -> Option<Result<(Vec<u8>, String), String>> {
    let file = rfd::AsyncFileDialog::new()
        .set_title("Add font file")
        .add_filter("Font", &["ttf", "otf"])
        .pick_file()
        .await?;
    let path = file.path().to_owned();
    let installed = off_thread(move || install_font(&path)).await;
    Some(installed.map_err(|error| format!("Couldn't add that font. {error:#}")))
}

pub(super) fn install_font(path: &Path) -> Result<(Vec<u8>, String)> {
    let bytes = fs::read(path)?;
    let mut db = fontdb::Database::new();
    db.load_font_data(bytes.clone());
    let family = db
        .faces()
        .find_map(|face| face.families.first())
        .map(|(name, _)| name.clone())
        .context("it isn't a font file")?;
    let dir = fonts_dir();
    fs::create_dir_all(&dir)?;
    fs::copy(path, dir.join(path.file_name().context("no file name")?))?;
    Ok((bytes, family))
}

// decoding is slow enough to stall the window, so it runs on its own thread.
pub(super) async fn off_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let (sender, receiver) = oneshot::channel();
    std::thread::spawn(move || {
        let _ = sender.send(work());
    });
    receiver.await.expect("worker thread panicked")
}

pub(super) fn save_replay(samples: &[i16], dir: &Path) -> Result<PathBuf> {
    if samples.is_empty() {
        anyhow::bail!("nothing has played since voicenote started");
    }
    let path = free_path(dir, "Replay")?;
    write_wav(&path, samples)?;
    Ok(path)
}

// new audio is named after what it is, with a number when that name is taken,
// so each file gives its pad a readable name and nothing gets overwritten.
pub(super) fn free_path(dir: &Path, stem: &str) -> Result<PathBuf> {
    fs::create_dir_all(dir)?;
    (1..)
        .map(|number| match number {
            1 => dir.join(format!("{stem}.wav")),
            _ => dir.join(format!("{stem} {number}.wav")),
        })
        .find(|path| !path.exists())
        .context("no free file name")
}

pub(super) fn write_wav(path: &Path, samples: &[i16]) -> Result<()> {
    let spec = hound::WavSpec {
        channels: CHANNELS as u16,
        sample_rate: RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec)?;
    for &sample in samples {
        writer.write_sample(sample)?;
    }
    writer.finalize()?;
    Ok(())
}
