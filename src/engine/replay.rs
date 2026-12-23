// SPDX-License-Identifier: GPL-3.0-or-later

use std::sync::atomic::{AtomicI16, AtomicUsize, Ordering};

use super::clip::{CHANNELS, RATE, to_i16};

pub const SECONDS: usize = 40;

// the last 40 seconds of desktop audio. the capture callback writes into it
// while the ui may copy it out at any moment, so samples are stored as
// atomics instead of behind a lock. a copy taken mid write can catch one block
// half old, which is inaudible.
pub struct Replay {
    samples: Box<[AtomicI16]>,
    written: AtomicUsize,
}

impl Replay {
    pub fn new() -> Self {
        Self::with_len(SECONDS * RATE as usize * CHANNELS)
    }

    fn with_len(len: usize) -> Self {
        Self {
            samples: (0..len).map(|_| AtomicI16::new(0)).collect(),
            written: AtomicUsize::new(0),
        }
    }

    // runs on the realtime thread. plain stores only.
    pub fn write(&self, samples: &[f32]) {
        let start = self.written.load(Ordering::Relaxed);
        let len = self.samples.len();
        for (offset, &sample) in samples.iter().enumerate() {
            self.samples[(start + offset) % len].store(to_i16(sample), Ordering::Relaxed);
        }
        self.written.store(start + samples.len(), Ordering::Release);
    }

    pub fn snapshot(&self) -> Vec<i16> {
        let written = self.written.load(Ordering::Acquire);
        let len = self.samples.len();
        (written.saturating_sub(len)..written)
            .map(|index| self.samples[index % len].load(Ordering::Relaxed))
            .collect()
    }
}

impl Default for Replay {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_everything_while_not_full() {
        let replay = Replay::with_len(8);
        replay.write(&[0.1, 0.2, 0.3]);
        assert_eq!(replay.snapshot(), [0.1, 0.2, 0.3].map(to_i16));
    }

    #[test]
    fn keeps_only_the_latest_once_full() {
        let replay = Replay::with_len(4);
        replay.write(&[0.1, 0.2, 0.3]);
        replay.write(&[0.4, 0.5, 0.6]);
        assert_eq!(replay.snapshot(), [0.3, 0.4, 0.5, 0.6].map(to_i16));
    }

    #[test]
    fn empty_until_written() {
        assert!(Replay::with_len(4).snapshot().is_empty());
    }

    #[test]
    fn holds_forty_seconds_of_stereo() {
        let replay = Replay::new();
        replay.write(&vec![0.5; RATE as usize * CHANNELS * (SECONDS + 5)]);
        assert_eq!(replay.snapshot().len(), RATE as usize * CHANNELS * SECONDS);
    }
}
