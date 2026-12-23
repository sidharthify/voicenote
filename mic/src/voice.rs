// SPDX-License-Identifier: GPL-3.0-or-later

use crate::effects::{Effect, Processor};
use crate::shared::{RATE, Shared};

// how far behind voicenote the plugin stays, in frames. voicenote writes every
// few milliseconds and windows reads about every 10, so this covers both.
const DELAY: f64 = RATE as f64 * 0.02;
const MOST_DELAY: f64 = RATE as f64 * 0.1;
// the most it speeds up or slows down to stay there, which nobody can hear.
const CATCH_UP: f64 = 0.001;

// adds voicenote's sounds and effect to one mic. it runs inside windows' audio
// process on its realtime thread, so nothing in here may allocate, block or
// panic.
pub struct Voice {
    channels: usize,
    rate: f32,
    position: Option<f64>,
    drained: u64,
    processor: Processor,
    beat: u32,
    quiet: usize,
}

impl Voice {
    pub fn new(shared: &Shared, channels: usize, rate: f32) -> Self {
        Self {
            channels: channels.max(1),
            rate,
            position: None,
            drained: shared.written(),
            processor: Processor::new(rate),
            beat: shared.beat(),
            quiet: rate as usize,
        }
    }

    // says whether it changed anything, since windows skips a block that's
    // marked as silent.
    pub fn mix(&mut self, shared: &Shared, samples: &mut [f32]) -> bool {
        let changed = self.apply_effect(shared, samples);
        self.add_sounds(shared, samples) || changed
    }

    fn apply_effect(&mut self, shared: &Shared, samples: &mut [f32]) -> bool {
        let beat = shared.beat();
        if beat == self.beat {
            self.quiet = self.quiet.saturating_add(samples.len() / self.channels);
        } else {
            self.beat = beat;
            self.quiet = 0;
        }
        let running = self.quiet < self.rate as usize;
        let effect = Effect::ALL
            .get(shared.effect() as usize)
            .filter(|_| running);
        self.processor.set(effect.copied().unwrap_or_default());
        if !self.processor.is_on() {
            return false;
        }
        for frame in samples.chunks_exact_mut(self.channels) {
            let mut pair = [frame[0], *frame.get(1).unwrap_or(&frame[0])];
            self.processor.process(&mut pair);
            for (sample, voice) in frame.iter_mut().zip(pair.iter().cycle()) {
                *sample = *voice;
            }
        }
        true
    }

    fn add_sounds(&mut self, shared: &Shared, samples: &mut [f32]) -> bool {
        let written = shared.written();
        let behind = |position: f64| written as f64 - position;
        let position = self
            .position
            .filter(|&position| (0.0..MOST_DELAY).contains(&behind(position)))
            .or_else(|| {
                (written.saturating_sub(self.drained) as f64 >= DELAY)
                    .then_some(written as f64 - DELAY)
            });
        let Some(mut position) = position else {
            self.position = None;
            self.drained = self.drained.min(written);
            return false;
        };
        let drift = ((behind(position) - DELAY) / DELAY).clamp(-1.0, 1.0);
        let step = f64::from(RATE) / f64::from(self.rate) * (1.0 + drift * CATCH_UP);
        self.position = None;
        self.drained = written;
        for frame in samples.chunks_exact_mut(self.channels) {
            let index = position as u64;
            if index + 1 >= written {
                return true;
            }
            let fraction = position.fract() as f32;
            let [before, after] = [shared.frame(index), shared.frame(index + 1)];
            let [left, right] =
                [0, 1].map(|side| before[side] + (after[side] - before[side]) * fraction);
            let sound = if self.channels == 1 {
                [(left + right) / 2.0; 2]
            } else {
                [left, right]
            };
            for (sample, sound) in frame.iter_mut().zip(sound.iter().cycle()) {
                *sample = (*sample + sound).clamp(-1.0, 1.0);
            }
            position += step;
        }
        self.position = Some(position);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOCK: usize = 480;

    fn shared() -> Box<Shared> {
        unsafe { Box::new_zeroed().assume_init() }
    }

    fn blocks(voice: &mut Voice, shared: &Shared, channels: usize, frames: usize) -> Vec<f32> {
        let mut samples = vec![0.0; frames * channels];
        voice.mix(shared, &mut samples);
        samples
    }

    #[test]
    fn leaves_the_mic_alone_when_nothing_plays() {
        let shared = shared();
        let mut voice = Voice::new(&shared, 1, 48_000.0);
        let mut samples = vec![0.25; BLOCK];
        assert!(!voice.mix(&shared, &mut samples));
        assert!(samples.iter().all(|&sample| sample == 0.25));
    }

    #[test]
    fn adds_a_steady_sound_without_gaps() {
        for (channels, rate) in [(1, 48_000.0), (2, 44_100.0), (1, 16_000.0), (4, 96_000.0)] {
            let shared = shared();
            let mut voice = Voice::new(&shared, channels, rate);
            let frames = (rate / 100.0) as usize;
            let mut heard = Vec::new();
            for _ in 0..500 {
                shared.write(&[0.5; BLOCK * 2]);
                heard.extend(blocks(&mut voice, &shared, channels, frames));
            }
            let start = heard.iter().position(|&sample| sample != 0.0).unwrap();
            assert!(start <= frames * channels * 2, "{rate} started at {start}");
            assert!(
                heard[start..].iter().all(|&sample| sample == 0.5),
                "{rate} has gaps"
            );
        }
    }

    #[test]
    fn follows_a_clock_that_runs_a_little_fast() {
        let shared = shared();
        let mut voice = Voice::new(&shared, 1, 48_000.0);
        let mut heard = Vec::new();
        for block in 0..60_000 {
            let extra = usize::from(block % 20 == 0);
            shared.write(&vec![0.5; (BLOCK + extra) * 2]);
            heard.extend(blocks(&mut voice, &shared, 1, BLOCK));
        }
        let start = heard.iter().position(|&sample| sample != 0.0).unwrap();
        assert!(heard[start..].iter().all(|&sample| sample == 0.5));
    }

    #[test]
    fn stops_when_the_sound_does_and_starts_again() {
        let shared = shared();
        let mut voice = Voice::new(&shared, 1, 48_000.0);
        for _ in 0..2 {
            for _ in 0..10 {
                shared.write(&[0.5; BLOCK * 2]);
                blocks(&mut voice, &shared, 1, BLOCK);
            }
            for _ in 0..10 {
                blocks(&mut voice, &shared, 1, BLOCK);
            }
            let after = blocks(&mut voice, &shared, 1, BLOCK);
            assert!(after.iter().all(|&sample| sample == 0.0));
        }
    }

    #[test]
    fn drops_the_effect_once_voicenote_is_gone() {
        let shared = shared();
        let mut voice = Voice::new(&shared, 1, 48_000.0);
        let robot = Effect::ALL
            .iter()
            .position(|&effect| effect == Effect::Robot);
        shared.report(robot.unwrap() as u32);
        let mut samples = vec![0.5; BLOCK];
        assert!(voice.mix(&shared, &mut samples));
        assert!(samples.iter().any(|&sample| sample != 0.5));
        let changed: Vec<bool> = (0..200)
            .map(|_| voice.mix(&shared, &mut [0.5; BLOCK]))
            .collect();
        assert!(changed[50]);
        assert!(!changed[199]);
    }
}
