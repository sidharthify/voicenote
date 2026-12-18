// SPDX-License-Identifier: GPL-3.0-or-later

pub mod mixer;

use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Restart,
    Overlap,
    Toggle,
    Hold,
}

#[derive(Clone, Debug)]
pub enum Command {
    Play {
        id: u64,
        samples: Arc<[f32]>,
        gain: f32,
        mode: Mode,
    },
    Stop(u64),
    StopAll,
    SetVolume(f32),
}
