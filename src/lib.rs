// SPDX-License-Identifier: GPL-3.0-or-later

pub mod app;
pub mod board;
mod desktop;
pub mod engine;
mod tools;
mod ui;

pub use desktop::control::cli;

pub const APP_ID: &str = "io.github.sidharthify.voicenote";
