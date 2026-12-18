// SPDX-License-Identifier: GPL-3.0-or-later

#[cfg(target_os = "linux")]
mod sni;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use sni::{Running, start};
#[cfg(windows)]
pub use windows::{Running, start};

#[derive(Clone, Copy, Debug)]
pub enum Action {
    Show,
    StopAll,
    Quit,
}

const ITEMS: [(&str, Action); 3] = [
    ("Show voicenote", Action::Show),
    ("Stop all", Action::StopAll),
    ("Quit", Action::Quit),
];
