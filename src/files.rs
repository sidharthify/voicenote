// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

// new audio is named after what it is, with a number when that name is taken,
// so each file gives its pad a readable name and nothing gets overwritten.
pub fn free_path(dir: &Path, stem: &str, extension: &str) -> Result<PathBuf> {
    fs::create_dir_all(dir)?;
    (1..)
        .map(|number| match number {
            1 => dir.join(format!("{stem}.{extension}")),
            _ => dir.join(format!("{stem} {number}.{extension}")),
        })
        .find(|path| !path.exists())
        .context("no free file name")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_names_that_are_taken() {
        let dir = std::env::temp_dir().join("voicenote-free-path");
        let _ = fs::remove_dir_all(&dir);
        let first = free_path(&dir, "a.b", "wav").unwrap();
        assert_eq!(first, dir.join("a.b.wav"));
        fs::write(&first, "").unwrap();
        assert_eq!(
            free_path(&dir, "a.b", "wav").unwrap(),
            dir.join("a.b 2.wav")
        );
    }
}
