// SPDX-License-Identifier: GPL-3.0-or-later

use super::clip::{CHANNELS, RATE};

// turns whatever a capture device hands over (any channel count, any rate)
// into the mixer's 48 khz stereo. it runs inside capture callbacks, so the
// output buffer is sized once and a block that would overflow it is cut short
// instead of growing it. linear interpolation is plenty for a voice and for
// the replay buffer.
pub struct Converter {
    channels: usize,
    step: f64,
    position: f64,
    last: [f32; 2],
    out: Vec<f32>,
    len: usize,
}

impl Converter {
    pub fn new(channels: usize, rate: u32, most_frames: usize) -> Self {
        let ratio = RATE as f64 / rate as f64;
        let capacity = ((most_frames as f64 * ratio).ceil() as usize + 2) * CHANNELS;
        Self {
            channels: channels.max(1),
            step: rate as f64 / RATE as f64,
            position: 0.0,
            last: [0.0; 2],
            out: vec![0.0; capacity],
            len: 0,
        }
    }

    pub fn convert(&mut self, input: &[f32]) -> &[f32] {
        self.len = 0;
        for frame in input.chunks_exact(self.channels) {
            let current = [frame[0], *frame.get(1).unwrap_or(&frame[0])];
            while self.position < 1.0 && self.len + CHANNELS <= self.out.len() {
                let fraction = self.position as f32;
                for (channel, (&before, &after)) in self.last.iter().zip(&current).enumerate() {
                    self.out[self.len + channel] = before + (after - before) * fraction;
                }
                self.len += CHANNELS;
                self.position += self.step;
            }
            self.position = (self.position - 1.0).max(0.0);
            self.last = current;
        }
        &self.out[..self.len]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames(converter: &mut Converter, input: &[f32]) -> usize {
        converter.convert(input).len() / CHANNELS
    }

    #[test]
    fn same_rate_stereo_comes_out_the_same_after_one_frame() {
        let mut converter = Converter::new(2, RATE, 512);
        let input: Vec<f32> = (0..512).map(|sample| sample as f32).collect();
        let out = converter.convert(&input).to_vec();
        assert_eq!(out.len(), input.len());
        assert_eq!(&out[2..], &input[..input.len() - 2]);
    }

    #[test]
    fn mono_is_copied_to_both_sides() {
        let mut converter = Converter::new(1, RATE, 16);
        let out = converter.convert(&[0.5; 16]).to_vec();
        assert!(out[2..].chunks(2).all(|frame| frame == [0.5, 0.5]));
    }

    #[test]
    fn extra_channels_are_dropped() {
        let mut converter = Converter::new(4, RATE, 8);
        let input: Vec<f32> = (0..8).flat_map(|_| [0.1, 0.2, 0.9, 0.9]).collect();
        let out = converter.convert(&input).to_vec();
        assert_eq!(&out[out.len() - 2..], &[0.1, 0.2]);
    }

    #[test]
    fn resamples_44k_to_48k_over_time() {
        let mut converter = Converter::new(2, 44_100, 441);
        let block = vec![0.0; 441 * 2];
        let made: usize = (0..100).map(|_| frames(&mut converter, &block)).sum();
        assert!(made.abs_diff(48_000) <= 2, "{made}");
    }

    #[test]
    fn never_grows_past_its_buffer() {
        let mut converter = Converter::new(2, 8_000, 16);
        let made = frames(&mut converter, &vec![0.0; 1024 * 2]);
        assert!(made * CHANNELS <= converter.out.capacity());
    }
}
