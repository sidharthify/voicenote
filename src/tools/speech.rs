// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use anyhow::{Context, Result, bail};

use super::{command, data_dir, find};

const VOICE: &str = "en_US-lessac-medium";
const VOICE_URL: &str =
    "https://huggingface.co/rhasspy/piper-voices/resolve/main/en/en_US/lessac/medium";

// what windows ends a program with when a dll it needs isn't there.
const DLL_NOT_FOUND: i32 = 0xC000_0135_u32 as i32;

// the voice and its settings, as where they come from and where they're kept.
pub(super) fn voice_files() -> [(String, PathBuf); 2] {
    ["onnx", "onnx.json"].map(|extension| {
        let name = format!("{VOICE}.{extension}");
        let path = data_dir().join("voices").join(&name);
        (format!("{VOICE_URL}/{name}"), path)
    })
}

pub fn speak(text: &str, out: &Path) -> Result<()> {
    let program = find("piper").context("Piper isn't installed")?;
    let [(_, model), _] = voice_files();
    if let Some(dir) = out.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut child = command(program)
        .arg("--model")
        .arg(model)
        .arg("--output_file")
        .arg(out)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    let written = child
        .stdin
        .take()
        .context("no stdin")?
        .write_all(text.as_bytes());
    let output = child.wait_with_output()?;
    if output.status.code() == Some(DLL_NOT_FOUND) {
        bail!(
            "Piper needs the Visual C++ runtime from https://aka.ms/vs/17/release/vc_redist.x64.exe"
        );
    }
    if !output.status.success() {
        let errors = String::from_utf8_lossy(&output.stderr);
        bail!("{}", errors.lines().last().unwrap_or("piper failed"));
    }
    written?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs piper and the voice"]
    fn speaks_a_line() {
        let path = std::env::temp_dir().join("voicenote-speech.wav");
        speak("testing voicenote", &path).unwrap();
        assert!(fs::metadata(&path).unwrap().len() > 1000);
    }
}
