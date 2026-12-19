// SPDX-License-Identifier: GPL-3.0-or-later

#[cfg(target_os = "linux")]
mod portal;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use portal::{Talk, start};
#[cfg(windows)]
pub use windows::{Talk, start};

#[derive(Clone, Debug)]
pub enum Event {
    // the portal hands this out once it's allowed, so the next start skips
    // the dialog.
    Allowed(Option<String>),
    Failed(String),
}
