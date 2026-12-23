// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::thread;

use anyhow::{Context, Result, bail};
use futures_channel::mpsc::{UnboundedReceiver, unbounded};

use super::{command, find, managed, speech};

// where the official standalone builds are, and their size in megabytes.
// piper's last ones are from 2023, everything after that needs python.
#[cfg(windows)]
const YT_DLP: (&str, u32) = (
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe",
    24,
);
#[cfg(windows)]
const PIPER: (&str, u32) = (
    "https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_windows_amd64.zip",
    22,
);
#[cfg(not(windows))]
const YT_DLP: (&str, u32) = (
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux",
    41,
);
#[cfg(not(windows))]
const PIPER: (&str, u32) = (
    "https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_linux_x86_64.tar.gz",
    26,
);

// the parts of voicenote that need something downloaded first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    Links,
    Speech,
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    File,
    Program,
    Archive,
}

#[derive(Clone, Debug)]
pub struct Download {
    pub name: &'static str,
    pub source: &'static str,
    pub megabytes: u32,
    kind: Kind,
    files: Vec<(String, PathBuf)>,
}

#[derive(Clone, Debug)]
pub enum Event {
    Progress(f32),
    Done,
    Failed(String),
}

impl Feature {
    pub const ALL: [Self; 2] = [Self::Links, Self::Speech];

    pub fn missing(self) -> Vec<Download> {
        let downloads = match self {
            Self::Links => vec![program("yt-dlp", "yt-dlp", YT_DLP, Kind::Program)],
            Self::Speech => vec![program("piper", "Piper", PIPER, Kind::Archive), voice()],
        };
        downloads.into_iter().flatten().collect()
    }
}

fn program(
    program: &str,
    name: &'static str,
    (url, megabytes): (&str, u32),
    kind: Kind,
) -> Option<Download> {
    find(program).is_none().then(|| Download {
        name,
        source: "GitHub",
        megabytes,
        kind,
        files: vec![(url.to_owned(), managed(program))],
    })
}

fn voice() -> Option<Download> {
    let mut files = speech::voice_files().to_vec();
    files.retain(|(_, path)| !path.is_file());
    (!files.is_empty()).then_some(Download {
        name: "a voice",
        source: "Hugging Face",
        megabytes: 63,
        kind: Kind::File,
        files,
    })
}

pub fn start(downloads: Vec<Download>) -> UnboundedReceiver<Event> {
    let (events, receiver) = unbounded();
    thread::spawn(move || {
        let progress = |progress| {
            let _ = events.unbounded_send(Event::Progress(progress));
        };
        let event = match install(&downloads, progress) {
            Ok(()) => Event::Done,
            Err(error) => Event::Failed(format!("{error:#}")),
        };
        let _ = events.unbounded_send(event);
    });
    receiver
}

fn install(downloads: &[Download], progress: impl Fn(f32)) -> Result<()> {
    let total: u32 = downloads.iter().map(|download| download.megabytes).sum();
    let mut done = 0;
    for download in downloads {
        for (url, path) in &download.files {
            fetch(url, path, download.kind, |read| {
                done += read;
                progress((done as f32 / (total as f32 * 1e6)).min(1.0));
            })?;
        }
    }
    Ok(())
}

// everything lands under a temporary name first, so a cut off download never
// looks finished.
fn fetch(url: &str, path: &Path, kind: Kind, mut progress: impl FnMut(usize)) -> Result<()> {
    fs::create_dir_all(path.parent().context("no folder to download into")?)?;
    let partial = path.with_extension("partial");
    let mut response = ureq::get(url).call()?;
    let mut reader = response.body_mut().as_reader();
    let mut file = File::create(&partial)?;
    let mut buffer = vec![0; 1 << 16];
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read])?;
        progress(read);
    }
    drop(file);
    match kind {
        Kind::File => fs::rename(partial, path)?,
        Kind::Program => {
            make_executable(&partial)?;
            fs::rename(partial, path)?;
        }
        Kind::Archive => unpack(&partial, path)?,
    }
    Ok(())
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    Ok(())
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> Result<()> {
    Ok(())
}

// the archive holds one folder named after its program. it's unpacked next to
// where that folder goes and moved over whole. windows ships a tar that reads
// zips too.
fn unpack(archive: &Path, program: &Path) -> Result<()> {
    let folder = program.parent().context("no folder to unpack into")?;
    let unpacked = folder.with_extension("unpacked");
    let _ = fs::remove_dir_all(&unpacked);
    fs::create_dir_all(&unpacked)?;
    let output = command("tar")
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(&unpacked)
        .output()
        .context("couldn't run tar")?;
    if !output.status.success() {
        bail!("{}", String::from_utf8_lossy(&output.stderr).trim());
    }
    fs::remove_dir_all(folder)?;
    fs::rename(
        unpacked.join(folder.file_name().context("no folder name")?),
        folder,
    )?;
    fs::remove_dir(unpacked)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "downloads piper from github"]
    fn unpacks_piper() {
        let dir = std::env::temp_dir().join("voicenote-install");
        let _ = fs::remove_dir_all(&dir);
        let path = dir
            .join("piper/piper")
            .with_extension(std::env::consts::EXE_EXTENSION);
        fetch(PIPER.0, &path, Kind::Archive, |_| {}).unwrap();
        assert!(
            command(&path)
                .arg("--version")
                .output()
                .unwrap()
                .status
                .success()
        );
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }
}
