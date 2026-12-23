// SPDX-License-Identifier: GPL-3.0-or-later

// programs voicenote runs to get audio it can't make itself.

use std::env;
use std::ffi::OsStr;
use std::path::PathBuf;
use std::process::Command;

pub mod download;
pub mod install;
pub mod speech;

fn data_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_default().join("voicenote")
}

fn on_path(program: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .map(|dir| dir.join(program).with_extension(env::consts::EXE_EXTENSION))
        .find(|path| path.is_file())
}

// where voicenote keeps the copy it downloaded itself.
fn managed(program: &str) -> PathBuf {
    data_dir()
        .join("tools")
        .join(program)
        .join(program)
        .with_extension(env::consts::EXE_EXTENSION)
}

fn find(program: &str) -> Option<PathBuf> {
    on_path(program).or_else(|| Some(managed(program)).filter(|path| path.is_file()))
}

// windows opens a console window for every program run from a gui one unless
// it's told not to.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}
