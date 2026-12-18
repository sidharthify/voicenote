// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

use anyhow::{Context, Result, bail};
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

use super::missing;

const VOICE: &str = "en_US-lessac-medium";
const VOICE_URL: &str =
    "https://huggingface.co/rhasspy/piper-voices/resolve/main/en/en_US/lessac/medium";
pub const VOICE_SIZE: &str = "63 MB";

fn voices() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_default()
        .join("voicenote/voices")
}

fn files() -> [(String, PathBuf); 2] {
    ["onnx", "onnx.json"].map(|extension| {
        let name = format!("{VOICE}.{extension}");
        (format!("{VOICE_URL}/{name}"), voices().join(name))
    })
}

pub fn has_voice() -> bool {
    files().iter().all(|(_, path)| path.is_file())
}

#[derive(Clone, Debug)]
pub enum Event {
    Progress(f32),
    Done,
    Failed(String),
}

// the voice is fetched once from the piper project's hugging face page and
// kept in the data dir. each file lands under a temporary name first, so a
// cut off download never looks finished.
pub fn download_voice() -> UnboundedReceiver<Event> {
    let (events, receiver) = unbounded();
    thread::spawn(move || {
        let event = match fetch(&events) {
            Ok(()) => Event::Done,
            Err(error) => Event::Failed(format!("{error:#}")),
        };
        let _ = events.unbounded_send(event);
    });
    receiver
}

fn fetch(events: &UnboundedSender<Event>) -> Result<()> {
    fs::create_dir_all(voices())?;
    for (url, path) in files() {
        if !path.is_file() {
            fetch_file(&url, &path, |progress| {
                let _ = events.unbounded_send(Event::Progress(progress));
            })?;
        }
    }
    Ok(())
}

fn fetch_file(url: &str, path: &Path, mut progress: impl FnMut(f32)) -> Result<()> {
    let mut response = ureq::get(url).call()?;
    let total = response.body().content_length().unwrap_or(0);
    let mut reader = response.body_mut().as_reader();
    let partial = path.with_extension("partial");
    let mut file = File::create(&partial)?;
    let mut buffer = vec![0; 1 << 16];
    let mut done = 0;
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read])?;
        done += read as u64;
        if total > 0 {
            progress(done as f32 / total as f32);
        }
    }
    fs::rename(partial, path)?;
    Ok(())
}

pub fn speak(text: &str, out: &Path) -> Result<()> {
    let [(_, model), _] = files();
    if let Some(dir) = out.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut child = Command::new("piper")
        .arg("--model")
        .arg(model)
        .arg("--output_file")
        .arg(out)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| missing("piper", error))?;
    child
        .stdin
        .take()
        .context("no stdin")?
        .write_all(text.as_bytes())?;
    let output = child.wait_with_output()?;
    if !output.status.success() {
        let errors = String::from_utf8_lossy(&output.stderr);
        bail!("{}", errors.lines().last().unwrap_or("piper failed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("voicenote-speech-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    #[ignore = "downloads from hugging face"]
    fn fetches_a_file() {
        let path = temp("fetch").join("voice.json");
        let [_, (url, _)] = files();
        fetch_file(&url, &path, |_| {}).unwrap();
        assert!(fs::read_to_string(&path).unwrap().contains("sample_rate"));
    }

    #[test]
    #[ignore = "needs piper and the voice"]
    fn speaks_a_line() {
        let path = temp("speak").join("line.wav");
        speak("testing voicenote", &path).unwrap();
        assert!(fs::metadata(&path).unwrap().len() > 1000);
    }
}
