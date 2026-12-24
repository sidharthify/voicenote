// SPDX-License-Identifier: GPL-3.0-or-later

use super::Span;
use super::clip::{CHANNELS, RATE, to_f32, to_i16};

const SHORTEST: f32 = 0.05;
const RATE_F: f32 = RATE as f32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Start,
    End,
    FadeIn,
    FadeOut,
}

// the part of a clip to keep and how it fades, in seconds, for a clip this
// long. start always stays a little before end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edit {
    pub length: f32,
    // the clip's exact frame count. length is a rounded f32, so multiplying it
    // back by the rate can land a frame past the end of a long clip.
    frames: usize,
    pub start: f32,
    pub end: f32,
    pub fade_in: f32,
    pub fade_out: f32,
}

impl Edit {
    pub fn new(samples: &[i16]) -> Self {
        Self::whole(samples.len() / CHANNELS)
    }

    pub fn set(&mut self, edge: Edge, seconds: f32) {
        let seconds = seconds.clamp(0.0, self.length);
        match edge {
            Edge::Start => self.start = seconds.min(self.end - SHORTEST).max(0.0),
            Edge::End => self.end = seconds.max(self.start + SHORTEST).min(self.length),
            Edge::FadeIn => self.fade_in = seconds,
            Edge::FadeOut => self.fade_out = seconds,
        }
    }

    pub fn is_untouched(&self) -> bool {
        *self == Self::whole(self.frames)
    }

    fn whole(frames: usize) -> Self {
        let length = frames as f32 / RATE_F;
        Self {
            length,
            frames,
            start: 0.0,
            end: length,
            fade_in: 0.0,
            fade_out: 0.0,
        }
    }

    pub fn span(&self) -> Span {
        let frames = |seconds: f32| ((seconds * RATE_F).round() as usize).min(self.frames);
        Span {
            start: frames(self.start),
            end: frames(self.end),
            fade_in: frames(self.fade_in),
            fade_out: frames(self.fade_out),
        }
        .within(self.frames)
    }

    // the kept part with its fades baked in, ready to be written out.
    pub fn render(&self, samples: &[i16]) -> Vec<i16> {
        let span = self.span();
        let length = span.end - span.start;
        let (frames, _) = samples.as_chunks::<2>();
        frames[span.start..span.end]
            .iter()
            .enumerate()
            .flat_map(|(index, frame)| {
                let gain = ramp(index, span.fade_in) * ramp(length - index, span.fade_out);
                frame.map(|sample| to_i16(to_f32(sample) * gain))
            })
            .collect()
    }
}

fn ramp(frames: usize, length: usize) -> f32 {
    if frames >= length {
        1.0
    } else {
        frames as f32 / length as f32
    }
}

// the loudest sample in each of this many slices, for drawing a waveform.
pub fn peaks(samples: &[i16], buckets: usize) -> Vec<f32> {
    let size = samples.len().div_ceil(buckets).max(1);
    samples
        .chunks(size)
        .map(|chunk| {
            chunk
                .iter()
                .fold(0.0_f32, |peak, &sample| peak.max(to_f32(sample).abs()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(seconds: f32) -> Vec<i16> {
        vec![to_i16(0.5); (seconds * RATE_F) as usize * CHANNELS]
    }

    #[test]
    fn starts_as_the_whole_clip() {
        let edit = Edit::new(&clip(2.0));
        assert_eq!((edit.start, edit.end), (0.0, 2.0));
        assert!(edit.is_untouched());
        assert_eq!(edit.render(&clip(2.0)).len(), clip(2.0).len());
    }

    #[test]
    fn keeps_start_before_end() {
        let mut edit = Edit::new(&clip(4.0));
        edit.set(Edge::End, 1.0);
        edit.set(Edge::Start, 3.0);
        assert_eq!(edit.end, 1.0);
        assert!(edit.start < 1.0);
        edit.set(Edge::End, 9.0);
        assert_eq!(edit.end, 4.0);
        assert!(!edit.is_untouched());
    }

    #[test]
    fn long_clips_keep_every_frame() {
        // 128 s and a bit: its length as an f32 rounds back up to a frame the
        // clip doesn't have, which used to panic while rendering.
        let samples = vec![0; 12_288_014];
        let edit = Edit::new(&samples);
        assert_eq!(edit.span().end, samples.len() / 2);
        assert_eq!(edit.render(&samples).len(), samples.len());
    }

    #[test]
    fn renders_only_the_kept_part() {
        let mut edit = Edit::new(&clip(2.0));
        edit.set(Edge::Start, 0.5);
        edit.set(Edge::End, 1.5);
        assert_eq!(edit.render(&clip(2.0)).len(), RATE as usize * CHANNELS);
    }

    #[test]
    fn fades_start_and_end_at_silence() {
        let mut edit = Edit::new(&clip(1.0));
        edit.set(Edge::FadeIn, 0.25);
        edit.set(Edge::FadeOut, 0.25);
        let out = edit.render(&clip(1.0));
        assert_eq!(out[0], 0);
        assert!(to_f32(out[out.len() - 1]) < 0.001);
        assert_eq!(out[out.len() / 2], to_i16(0.5));
    }

    #[test]
    fn peaks_find_the_loudest_sample() {
        let mut samples = vec![to_i16(0.125); 100];
        samples[42] = to_i16(-0.875);
        let peaks = peaks(&samples, 10);
        assert_eq!(peaks.len(), 10);
        assert_eq!(peaks[4], 0.875);
        assert_eq!(peaks[0], 0.125);
    }
}
