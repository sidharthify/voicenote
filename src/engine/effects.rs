// SPDX-License-Identifier: GPL-3.0-or-later

use std::f32::consts::{PI, TAU};
use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Effect {
    #[default]
    None,
    PitchUp,
    PitchDown,
    Robot,
    Radio,
    Echo,
}

impl Effect {
    pub const ALL: [Self; 6] = [
        Self::None,
        Self::PitchUp,
        Self::PitchDown,
        Self::Robot,
        Self::Radio,
        Self::Echo,
    ];
}

impl fmt::Display for Effect {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::None => "No effect",
            Self::PitchUp => "Pitch up",
            Self::PitchDown => "Pitch down",
            Self::Robot => "Robot",
            Self::Radio => "Radio",
            Self::Echo => "Echo",
        })
    }
}

const PITCH_WINDOW: usize = 2048;
const ECHO_SECONDS: f32 = 0.28;
const ROBOT_HZ: f32 = 70.0;

// runs on a realtime thread. every buffer is sized once here, so
// switching effects only clears memory and never allocates.
pub struct Processor {
    rate: f32,
    effect: Effect,
    channels: [Channel; 2],
    robot_phase: f32,
}

struct Channel {
    echo: f32,
    delay: Vec<f32>,
    write: usize,
    pitch_phase: f32,
    low: Biquad,
    high: Biquad,
}

impl Processor {
    pub fn new(rate: f32) -> Self {
        let echo = ECHO_SECONDS * rate;
        let length = PITCH_WINDOW.max(echo as usize) + 2;
        let channel = || Channel {
            echo,
            delay: vec![0.0; length],
            write: 0,
            pitch_phase: 0.0,
            low: Biquad::lowpass(3000.0, rate),
            high: Biquad::highpass(400.0, rate),
        };
        Self {
            rate,
            effect: Effect::None,
            channels: [channel(), channel()],
            robot_phase: 0.0,
        }
    }

    pub fn set(&mut self, effect: Effect) {
        if effect == self.effect {
            return;
        }
        self.effect = effect;
        self.robot_phase = 0.0;
        for channel in &mut self.channels {
            channel.delay.fill(0.0);
            channel.write = 0;
            channel.pitch_phase = 0.0;
            channel.low.reset();
            channel.high.reset();
        }
    }

    pub fn is_on(&self) -> bool {
        self.effect != Effect::None
    }

    // works in place on interleaved stereo.
    pub fn process(&mut self, samples: &mut [f32]) {
        let (frames, _) = samples.as_chunks_mut::<2>();
        for frame in frames {
            let robot = (self.robot_phase * TAU).sin();
            self.robot_phase = (self.robot_phase + ROBOT_HZ / self.rate).fract();
            for (sample, channel) in frame.iter_mut().zip(&mut self.channels) {
                *sample = match self.effect {
                    Effect::None => *sample,
                    Effect::PitchUp => channel.pitch(*sample, 1.33),
                    Effect::PitchDown => channel.pitch(*sample, 0.75),
                    Effect::Robot => *sample * robot,
                    Effect::Radio => channel.radio(*sample),
                    Effect::Echo => channel.echo(*sample),
                };
            }
        }
    }
}

impl Channel {
    fn push(&mut self, sample: f32) {
        self.delay[self.write] = sample;
        self.write = (self.write + 1) % self.delay.len();
    }

    // a sample from this many samples ago, between two stored ones.
    fn read(&self, back: f32) -> f32 {
        let length = self.delay.len();
        let position = (self.write + length) as f32 - 1.0 - back;
        let index = position.floor() as usize;
        let fraction = position - position.floor();
        let first = self.delay[index % length];
        let second = self.delay[(index + 1) % length];
        first + (second - first) * fraction
    }

    // two read taps sweep through a short window at the new speed, half a
    // window apart, and crossfade so the jump back of one is never heard.
    fn pitch(&mut self, sample: f32, ratio: f32) -> f32 {
        self.push(sample);
        self.pitch_phase = (self.pitch_phase + (1.0 - ratio) / PITCH_WINDOW as f32).rem_euclid(1.0);
        let window = PITCH_WINDOW as f32;
        let taps = [self.pitch_phase, (self.pitch_phase + 0.5).fract()];
        taps.iter()
            .map(|&phase| self.read(phase * window) * (PI * phase).sin().powi(2))
            .sum()
    }

    fn radio(&mut self, sample: f32) -> f32 {
        let band = self.low.process(self.high.process(sample));
        (band * 2.5).tanh() * 0.7
    }

    fn echo(&mut self, sample: f32) -> f32 {
        let delayed = self.read(self.echo - 1.0);
        self.push(sample + delayed * 0.4);
        sample + delayed * 0.5
    }
}

// a two pole filter in the usual direct form, from the audio eq cookbook.
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    state: [f32; 4],
}

impl Biquad {
    fn new(frequency: f32, rate: f32, high: bool) -> Self {
        let omega = TAU * frequency / rate;
        let alpha = omega.sin() / (2.0 * std::f32::consts::FRAC_1_SQRT_2);
        let cos = omega.cos();
        let a0 = 1.0 + alpha;
        let (b0, b1) = if high {
            ((1.0 + cos) / 2.0, -(1.0 + cos))
        } else {
            ((1.0 - cos) / 2.0, 1.0 - cos)
        };
        Self {
            b: [b0 / a0, b1 / a0, b0 / a0],
            a: [-2.0 * cos / a0, (1.0 - alpha) / a0],
            state: [0.0; 4],
        }
    }

    fn lowpass(frequency: f32, rate: f32) -> Self {
        Self::new(frequency, rate, false)
    }

    fn highpass(frequency: f32, rate: f32) -> Self {
        Self::new(frequency, rate, true)
    }

    fn reset(&mut self) {
        self.state = [0.0; 4];
    }

    fn process(&mut self, input: f32) -> f32 {
        let [x1, x2, y1, y2] = self.state;
        let output =
            self.b[0] * input + self.b[1] * x1 + self.b[2] * x2 - self.a[0] * y1 - self.a[1] * y2;
        self.state = [input, x1, output, y1];
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: usize = 48_000;
    const RATE_F: f32 = RATE as f32;

    fn tone(hz: f32, seconds: f32) -> Vec<f32> {
        (0..(seconds * RATE_F) as usize)
            .flat_map(|frame| [0.5 * (TAU * hz * frame as f32 / RATE_F).sin(); 2])
            .collect()
    }

    fn run(effect: Effect, input: &[f32]) -> Vec<f32> {
        let mut processor = Processor::new(RATE_F);
        processor.set(effect);
        let mut samples = input.to_vec();
        for block in samples.chunks_mut(512) {
            processor.process(block);
        }
        samples
    }

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|sample| sample * sample).sum::<f32>() / samples.len() as f32).sqrt()
    }

    // rising zero crossings of the left channel, a rough pitch measure.
    fn crossings(samples: &[f32]) -> usize {
        let left: Vec<f32> = samples.iter().step_by(2).copied().collect();
        left.windows(2)
            .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
            .count()
    }

    #[test]
    fn no_effect_passes_through() {
        let input = tone(440.0, 0.1);
        assert_eq!(run(Effect::None, &input), input);
    }

    #[test]
    fn every_effect_stays_finite_and_bounded() {
        let input = tone(220.0, 0.5);
        for effect in Effect::ALL {
            let output = run(effect, &input);
            assert!(
                output
                    .iter()
                    .all(|sample| sample.is_finite() && sample.abs() < 2.0),
                "{effect}"
            );
        }
    }

    #[test]
    fn pitch_moves_the_tone() {
        let input = tone(300.0, 1.0);
        let skip = RATE;
        let original = crossings(&input[skip..]);
        let up = crossings(&run(Effect::PitchUp, &input)[skip..]) as f32 / original as f32;
        let down = crossings(&run(Effect::PitchDown, &input)[skip..]) as f32 / original as f32;
        assert!((up - 1.33).abs() < 0.1, "up {up}");
        assert!((down - 0.75).abs() < 0.1, "down {down}");
    }

    #[test]
    fn radio_cuts_low_rumble() {
        let low = rms(&run(Effect::Radio, &tone(60.0, 0.5))[4800..]);
        let mid = rms(&run(Effect::Radio, &tone(1000.0, 0.5))[4800..]);
        assert!(low < mid * 0.2, "low {low} mid {mid}");
    }

    #[test]
    fn echo_repeats_after_its_delay() {
        let mut input = vec![0.0; RATE];
        input[0] = 1.0;
        input[1] = 1.0;
        let output = run(Effect::Echo, &input);
        let delay = ((ECHO_SECONDS * RATE_F) as usize) * 2;
        let peak = output[2..]
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(index, _)| index + 2)
            .unwrap();
        assert!(peak.abs_diff(delay) <= 4, "peak at {peak}, want {delay}");
    }

    #[test]
    fn switching_effects_never_reallocates() {
        let mut processor = Processor::new(RATE_F);
        let capacity = processor.channels[0].delay.capacity();
        for effect in Effect::ALL {
            processor.set(effect);
            processor.process(&mut tone(100.0, 0.05));
        }
        assert_eq!(processor.channels[0].delay.capacity(), capacity);
    }
}
