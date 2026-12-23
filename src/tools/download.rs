// SPDX-License-Identifier: GPL-3.0-or-later

use std::ffi::OsStr;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

use super::{command, find, managed, on_path};
use crate::files::free_path;

const UPDATE_AFTER: Duration = Duration::from_secs(7 * 24 * 60 * 60);

#[derive(Clone, Debug)]
pub enum Event {
    Progress(f32),
    Done(PathBuf),
    Failed(String),
}

// yt-dlp errors read like "[generic] id: Unable to download webpage: <details>",
// so the extractor prefix and the low level details are cut off.
fn reason(error: &str) -> &str {
    let error = match error
        .strip_prefix('[')
        .and_then(|rest| rest.split_once("] "))
    {
        Some((_, rest)) => rest.split_once(": ").map_or(rest, |(_, message)| message),
        None => error,
    };
    error.split_once(": ").map_or(error, |(message, _)| message)
}

pub fn start(url: String, dir: PathBuf) -> UnboundedReceiver<Event> {
    let (events, receiver) = unbounded();
    thread::spawn(move || {
        let event = match run(&url, &dir, &events) {
            Ok(path) => Event::Done(path),
            Err(error) => Event::Failed(format!("{error:#}")),
        };
        let _ = events.unbounded_send(event);
    });
    receiver
}

// sites change all the time and an old yt-dlp stops working with them, so the
// copy voicenote downloaded updates itself once it's a week old. the import
// still goes ahead with the old one when that fails.
fn update(program: &Path) {
    let old = program
        .metadata()
        .and_then(|metadata| metadata.modified())
        .is_ok_and(|modified| modified.elapsed().is_ok_and(|age| age > UPDATE_AFTER));
    if old && program == managed("yt-dlp") {
        let _ = command(program).arg("-U").output();
    }
}

// yt-dlp prints a percentage per line while it downloads, then the video's id
// and the final file path once it's done. with ffmpeg around it also converts to flac, which
// always decodes. without it, m4a is the format the decoder reads directly.
fn run(url: &str, dir: &Path, events: &UnboundedSender<Event>) -> Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let program = find("yt-dlp").context("yt-dlp isn't installed")?;
    update(&program);
    let mut command = command(program);
    command
        .args([
            "--no-playlist",
            "--newline",
            "--encoding",
            "utf-8",
            "--print",
            "after_move:%(id)s\t%(filepath)s",
        ])
        .args(["--progress-template", "download:%(progress._percent_str)s"])
        .arg("-o")
        .arg(dir.join("%(title).80B [%(id)s].%(ext)s"));
    if on_path("ffmpeg").is_some() {
        command.args(["-x", "--audio-format", "flac"]);
    } else {
        command.args(["-f", "bestaudio[ext=m4a]/bestaudio"]);
    }
    let mut child = command
        .arg(url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let mut stderr = child.stderr.take().context("no stderr")?;
    let errors = thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        text
    });
    let mut saved = None;
    for line in BufReader::new(child.stdout.take().context("no stdout")?).lines() {
        let line = line?;
        let line = line.trim();
        match line
            .strip_suffix('%')
            .map(|percent| percent.trim().parse::<f32>())
        {
            Some(Ok(percent)) => {
                let _ = events.unbounded_send(Event::Progress(percent / 100.0));
            }
            _ => {
                saved = line
                    .split_once('\t')
                    .map(|(id, path)| (id.to_owned(), PathBuf::from(path)))
                    .or(saved);
            }
        }
    }
    let status = child.wait()?;
    let errors = errors.join().unwrap_or_default();
    if !status.success() {
        let reason = errors
            .lines()
            .rev()
            .find_map(|line| line.strip_prefix("ERROR: "))
            .map_or("yt-dlp failed", reason);
        bail!("{reason}");
    }
    let (id, path) = saved.context("yt-dlp didn't say where it saved the file")?;
    drop_id(&path, &id)
}

// the id keeps two videos with the same title apart while they download, but
// nobody wants it in the name of a pad.
fn drop_id(path: &Path, id: &str) -> Result<PathBuf> {
    let part = |part: Option<&OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
    let stem = part(path.file_stem());
    let title = stem.strip_suffix(&format!(" [{id}]")).unwrap_or(&stem);
    let dir = path.parent().context("no download folder")?;
    let clean = free_path(dir, title, &part(path.extension()))?;
    fs::rename(path, &clean)?;
    Ok(clean)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_the_id_from_the_name() {
        let dir = std::env::temp_dir().join("voicenote-drop-id");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Song [live] [abc-1].m4a");
        fs::write(&path, "").unwrap();
        assert_eq!(
            drop_id(&path, "abc-1").unwrap(),
            dir.join("Song [live].m4a")
        );
        assert!(!path.exists());
    }

    #[test]
    fn trims_yt_dlp_errors() {
        assert_eq!(
            reason("[generic] nothing: Unable to download webpage: HTTPSConnection(host=x)"),
            "Unable to download webpage"
        );
        assert_eq!(
            reason("[youtube] abc: Video unavailable. This video is private"),
            "Video unavailable. This video is private"
        );
        assert_eq!(reason("Unsupported URL"), "Unsupported URL");
    }
}
