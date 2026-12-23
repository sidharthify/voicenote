// SPDX-License-Identifier: GPL-3.0-or-later

pub mod clip;
#[cfg(any(windows, test))]
mod convert;
pub mod edit;
pub mod effects;
pub mod mixer;
#[cfg(target_os = "linux")]
mod pipewire;
pub mod replay;
mod voice;
#[cfg(windows)]
mod wasapi;

use std::sync::Arc;

use anyhow::Result;
use futures_channel::mpsc::{UnboundedReceiver, unbounded};
use rtrb::{Producer, RingBuffer};
use serde::{Deserialize, Serialize};

#[cfg(target_os = "linux")]
use pipewire::Backend;
#[cfg(windows)]
use wasapi::Backend;

const QUEUE: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Restart,
    Overlap,
    Toggle,
    Hold,
}

// the part of a clip to play and how long it fades in and out, in frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub fade_in: usize,
    pub fade_out: usize,
}

impl Span {
    pub fn whole(frames: usize) -> Self {
        Self {
            start: 0,
            end: frames,
            fade_in: 0,
            fade_out: 0,
        }
    }

    // a span that fits inside a clip of this many frames, with fades that
    // don't overlap.
    pub fn within(self, frames: usize) -> Self {
        let end = self.end.min(frames);
        let start = self.start.min(end);
        let length = end - start;
        let fade_in = self.fade_in.min(length);
        Self {
            start,
            end,
            fade_in,
            fade_out: self.fade_out.min(length - fade_in),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Command {
    Play {
        id: u64,
        samples: clip::Samples,
        gain: f32,
        mode: Mode,
        span: Span,
    },
    Stop(u64),
    StopAll,
    SetVolume(f32),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Source {
    pub name: String,
    pub description: String,
}

impl std::fmt::Display for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.description)
    }
}

// something the user has to install before any sound can play, and where to
// get it.
#[derive(Clone, Copy, Debug)]
pub struct Missing {
    pub name: &'static str,
    pub url: &'static str,
}

impl std::fmt::Display for Missing {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} isn't installed", self.name)
    }
}

impl std::error::Error for Missing {}

// every input the user could pick, plus the node name of the system default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mics {
    pub sources: Vec<Source>,
    pub default: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    Mic,
    Monitor,
}

pub struct Engine {
    queues: [Producer<Command>; 2],
    held: Vec<clip::Samples>,
    backend: Backend,
    replay: Arc<replay::Replay>,
    effects: Producer<effects::Effect>,
}

impl Engine {
    // mic is the node name of the input to use, or None for the system default.
    // the receiver hears about every change to the inputs on the system.
    pub fn start(mic: Option<String>) -> Result<(Self, UnboundedReceiver<Mics>)> {
        let (to_mic, to_mic_rx) = RingBuffer::new(QUEUE);
        let (monitor, monitor_rx) = RingBuffer::new(QUEUE);
        let (mics, mics_rx) = unbounded();
        let replay = Arc::new(replay::Replay::new());
        let (effects, effects_rx) = RingBuffer::new(8);
        let backend = Backend::start(to_mic_rx, monitor_rx, mic, mics, replay.clone(), effects_rx)?;
        let engine = Self {
            queues: [to_mic, monitor],
            held: Vec::new(),
            backend,
            replay,
            effects,
        };
        Ok((engine, mics_rx))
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

    // the last 40 seconds of desktop audio as interleaved stereo.
    pub fn replay(&self) -> Vec<i16> {
        self.replay.snapshot()
    }

    // an effect means the mic has to pass through voicenote, so the graph is
    // relinked whenever it turns on or off.
    pub fn set_effect(&mut self, effect: effects::Effect) {
        let _ = self.effects.push(effect);
        self.backend.use_effects(effect != effects::Effect::None);
    }

    pub fn use_mic(&self, name: Option<String>) {
        self.backend.use_mic(name);
    }

    pub fn set_volume(&mut self, output: Output, volume: f32) {
        let _ = self.queues[output as usize].push(Command::SetVolume(volume));
    }
}
