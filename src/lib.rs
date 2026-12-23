// SPDX-License-Identifier: GPL-3.0-or-later

pub mod app;
pub mod board;
mod desktop;
pub mod engine;
mod files;
mod tools;
mod ui;

pub use desktop::control::cli;

pub const APP_ID: &str = "io.github.sidharthify.voicenote";

// flatpak puts this file at the root of every sandbox it starts.
#[cfg(target_os = "linux")]
fn in_flatpak() -> bool {
    std::path::Path::new("/.flatpak-info").exists()
}
