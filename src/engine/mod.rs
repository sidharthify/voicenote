// SPDX-License-Identifier: GPL-3.0-or-later

pub mod mixer;
#[cfg(target_os = "linux")]
mod pipewire;

use std::sync::Arc;

use anyhow::Result;
use rtrb::{Producer, RingBuffer};
use serde::{Deserialize, Serialize};

const QUEUE: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    Mic,
    Monitor,
}

pub struct Engine {
    queues: [Producer<Command>; 2],
    held: Vec<Arc<[f32]>>,
    _backend: pipewire::Backend,
}

impl Engine {
    pub fn start() -> Result<Self> {
        let (to_mic, to_mic_rx) = RingBuffer::new(QUEUE);
        let (monitor, monitor_rx) = RingBuffer::new(QUEUE);
        Ok(Self {
            queues: [to_mic, monitor],
            held: Vec::new(),
            _backend: pipewire::Backend::start(to_mic_rx, monitor_rx)?,
        })
    }

    // every clip sent to a mixer is held here until no mixer has it anymore,
    // so its memory is never freed inside an audio callback.
    pub fn send(&mut self, command: Command) {
        if let Command::Play { samples, .. } = &command
            && !self.held.iter().any(|held| Arc::ptr_eq(held, samples))
        {
            self.held.push(samples.clone());
        }
        for queue in &mut self.queues {
            let _ = queue.push(command.clone());
        }
        self.held.retain(|held| Arc::strong_count(held) > 1);
    }

    pub fn set_volume(&mut self, output: Output, volume: f32) {
        let _ = self.queues[output as usize].push(Command::SetVolume(volume));
    }
}
