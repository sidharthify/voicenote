// SPDX-License-Identifier: GPL-3.0-or-later

// programs voicenote runs to get audio it can't make itself.

use std::env;
use std::io;

use anyhow::anyhow;

pub mod download;
pub mod speech;

fn on_path(program: &str) -> bool {
    env::var_os("PATH").is_some_and(|path| {
        env::split_paths(&path).any(|dir| {
            dir.join(program)
                .with_extension(env::consts::EXE_EXTENSION)
                .is_file()
        })
    })
}

fn missing(program: &str, error: io::Error) -> anyhow::Error {
    match error.kind() {
        io::ErrorKind::NotFound if crate::in_flatpak() => {
            anyhow!("{program} isn't included in the Flatpak")
        }
        io::ErrorKind::NotFound => anyhow!("{program} isn't installed"),
        _ => error.into(),
    }
}
