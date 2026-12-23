// SPDX-License-Identifier: GPL-3.0-or-later

// on linux voicenote makes a mic of its own. windows only lets drivers do that,
// so there a plugin goes on the mics people already have.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::{change, state};
#[cfg(windows)]
pub use windows::{change, cli, state};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Add,
    Remove,
}

#[cfg_attr(target_os = "linux", allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    // nothing to set up, which is always the case on linux.
    BuiltIn,
    Missing,
    Ready,
}
