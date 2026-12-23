// SPDX-License-Identifier: GPL-3.0-or-later

use super::clip::{RATE, Samples, to_f32};
use super::{Command, Mode, Span};

const MAX_VOICES: usize = 32;
const FADE_FRAMES: usize = RATE as usize / 200;

// one mixer runs inside each output stream callback, so nothing here may
// allocate, lock or block. the voice list is allocated once up front and a
// press past the limit is dropped instead of growing it.
pub struct Mixer {
    voices: Vec<Voice>,
    volume: f32,
}

// positions and spans count frames, one left and right sample pair each.
struct Voice {
    id: u64,
    samples: Samples,
    gain: f32,
    span: Span,
    position: usize,
    fade: Option<usize>,
}

impl Mixer {
    pub fn new() -> Self {
        Self {
            voices: Vec::with_capacity(MAX_VOICES),
            volume: 1.0,
        }
    }

    pub fn apply(&mut self, command: Command) {
        match command {
            Command::Play {
                id,
                samples,
                gain,
                mode,
                span,
            } => self.play(id, samples, gain, mode, span),
            Command::Stop(id) => self.stop(|voice| voice.id == id),
            Command::StopAll => self.stop(|_| true),
            Command::SetVolume(volume) => self.volume = volume,
        }
    }

    pub fn is_playing(&self) -> bool {
        !self.voices.is_empty()
    }

    pub fn mix(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        for voice in &mut self.voices {
            voice.mix_into(out);
        }
        self.voices.retain(|voice| !voice.is_done());
        for sample in out {
            *sample = (*sample * self.volume).clamp(-1.0, 1.0);
        }
    }

    // hold plays like restart here. the ui sends a stop when the key is let go.
    fn play(&mut self, id: u64, samples: Samples, gain: f32, mode: Mode, span: Span) {
        let playing = self
            .voices
            .iter()
            .any(|voice| voice.id == id && voice.fade.is_none());
        if playing && mode != Mode::Overlap {
            self.stop(|voice| voice.id == id);
        }
        if playing && mode == Mode::Toggle {
            return;
        }
        let span = span.within(samples.len() / 2);
        if self.voices.len() < MAX_VOICES {
            self.voices.push(Voice {
                id,
                samples,
                gain,
                position: span.start,
                span,
                fade: None,
            });
        }
    }

    // stopped voices fade out over a few milliseconds instead of cutting off,
    // which would click.
    fn stop(&mut self, matches: impl Fn(&Voice) -> bool) {
        for voice in &mut self.voices {
            if matches(voice) && voice.fade.is_none() {
                voice.fade = Some(FADE_FRAMES);
            }
        }
    }
}

impl Default for Mixer {
    fn default() -> Self {
        Self::new()
    }
}

impl Voice {
    fn end(&self) -> usize {
        self.span.end
    }

    fn mix_into(&mut self, out: &mut [f32]) {
        let start = self.position;
        let end = self.end();
        let (out, _) = out.as_chunks_mut::<2>();
        let (frames, _) = self.samples[start * 2..end * 2].as_chunks::<2>();
        let count = out
            .len()
            .min(frames.len())
            .min(self.fade.unwrap_or(usize::MAX));
        for (index, ([out_left, out_right], [left, right])) in
            out.iter_mut().zip(frames).take(count).enumerate()
        {
            if let Some(frames_left) = &mut self.fade {
                *frames_left -= 1;
            }
            let gain = self.gain * envelope(self.span, end, start + index, self.fade);
            *out_left += to_f32(*left) * gain;
            *out_right += to_f32(*right) * gain;
        }
        self.position += count;
    }

    fn is_done(&self) -> bool {
        self.position >= self.end() || self.fade == Some(0)
    }
}

// trim fades and the short stop fade multiply, so a pad stopped during its
// fade out keeps going down from where it was.
fn envelope(span: Span, end: usize, position: usize, stop: Option<usize>) -> f32 {
    let fade_in = ramp(position - span.start, span.fade_in);
    let fade_out = ramp(end - position, span.fade_out);
    let stop = stop.map_or(1.0, |frames_left| frames_left as f32 / FADE_FRAMES as f32);
    fade_in * fade_out * stop
}

fn ramp(frames: usize, length: usize) -> f32 {
    if frames >= length {
        1.0
    } else {
        frames as f32 / length as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Span;
    use crate::engine::clip::to_i16;

    const BLOCK: usize = 256;

    fn clip(frames: usize) -> Samples {
        vec![to_i16(0.5); frames * 2].into()
    }

    fn play(mixer: &mut Mixer, id: u64, samples: &Samples, mode: Mode) {
        mixer.apply(Command::Play {
            id,
            samples: samples.clone(),
            gain: 1.0,
            mode,
            span: Span::whole(samples.len() / 2),
        });
    }

    fn play_span(mixer: &mut Mixer, samples: &Samples, span: Span) {
        mixer.apply(Command::Play {
            id: 1,
            samples: samples.clone(),
            gain: 1.0,
            mode: Mode::Restart,
            span,
        });
    }

    fn block(mixer: &mut Mixer) -> Vec<f32> {
        let mut out = vec![1.0; BLOCK * 2];
        mixer.mix(&mut out);
        out
    }

    fn run_out(mixer: &mut Mixer) {
        for _ in 0..FADE_FRAMES.div_ceil(BLOCK) {
            block(mixer);
        }
    }

    #[test]
    fn plays_clip_and_finishes() {
        let mut mixer = Mixer::new();
        play(&mut mixer, 1, &clip(BLOCK + 10), Mode::Restart);
        assert!(block(&mut mixer).iter().all(|&sample| sample == 0.5));
        let tail = block(&mut mixer);
        assert!(tail[..20].iter().all(|&sample| sample == 0.5));
        assert!(tail[20..].iter().all(|&sample| sample == 0.0));
        assert!(!mixer.is_playing());
    }

    #[test]
    fn overlap_layers_copies() {
        let mut mixer = Mixer::new();
        let samples = clip(BLOCK * 4);
        play(&mut mixer, 1, &samples, Mode::Overlap);
        play(&mut mixer, 1, &samples, Mode::Overlap);
        assert_eq!(block(&mut mixer)[0], 1.0);
    }

    #[test]
    fn restart_fades_old_copy_and_starts_new_one() {
        let mut mixer = Mixer::new();
        let samples = clip(BLOCK * 100);
        play(&mut mixer, 1, &samples, Mode::Restart);
        block(&mut mixer);
        play(&mut mixer, 1, &samples, Mode::Restart);
        run_out(&mut mixer);
        assert_eq!(mixer.voices.len(), 1);
        assert_eq!(
            mixer.voices[0].position,
            FADE_FRAMES.div_ceil(BLOCK) * BLOCK
        );
    }

    #[test]
    fn toggle_stops_then_starts_again() {
        let mut mixer = Mixer::new();
        let samples = clip(BLOCK * 100);
        play(&mut mixer, 1, &samples, Mode::Toggle);
        play(&mut mixer, 1, &samples, Mode::Toggle);
        run_out(&mut mixer);
        assert!(!mixer.is_playing());
        play(&mut mixer, 1, &samples, Mode::Toggle);
        assert!(mixer.is_playing());
    }

    #[test]
    fn hold_stops_on_release() {
        let mut mixer = Mixer::new();
        play(&mut mixer, 1, &clip(BLOCK * 100), Mode::Hold);
        block(&mut mixer);
        mixer.apply(Command::Stop(1));
        run_out(&mut mixer);
        assert!(!mixer.is_playing());
    }

    #[test]
    fn stop_only_touches_its_own_clip() {
        let mut mixer = Mixer::new();
        let samples = clip(BLOCK * 100);
        play(&mut mixer, 1, &samples, Mode::Restart);
        play(&mut mixer, 2, &samples, Mode::Restart);
        mixer.apply(Command::Stop(1));
        run_out(&mut mixer);
        assert_eq!(mixer.voices.len(), 1);
        assert_eq!(mixer.voices[0].id, 2);
    }

    #[test]
    fn stop_all_fades_out_without_jumping() {
        let mut mixer = Mixer::new();
        play(&mut mixer, 1, &clip(BLOCK * 100), Mode::Restart);
        block(&mut mixer);
        mixer.apply(Command::StopAll);
        let out = block(&mut mixer);
        assert!(out[0] <= 0.5 && out[0] > 0.45);
        assert!(out.windows(2).all(|pair| pair[1] <= pair[0]));
        run_out(&mut mixer);
        assert!(!mixer.is_playing());
    }

    #[test]
    fn volume_scales_output() {
        let mut mixer = Mixer::new();
        mixer.apply(Command::SetVolume(0.5));
        play(&mut mixer, 1, &clip(BLOCK), Mode::Restart);
        assert_eq!(block(&mut mixer)[0], 0.25);
    }

    #[test]
    fn loud_layers_never_clip() {
        let mut mixer = Mixer::new();
        let samples = clip(BLOCK);
        for _ in 0..8 {
            play(&mut mixer, 1, &samples, Mode::Overlap);
        }
        assert!(block(&mut mixer).iter().all(|&sample| sample == 1.0));
    }

    #[test]
    fn trim_plays_only_the_span() {
        let mut mixer = Mixer::new();
        let samples: Samples = (0..BLOCK as i16 * 2)
            .flat_map(|frame| [frame * 32; 2])
            .collect();
        let span = Span {
            start: 10,
            end: 20,
            ..Span::whole(BLOCK)
        };
        play_span(&mut mixer, &samples, span);
        let out = block(&mut mixer);
        assert_eq!(out[0], 10.0 / 1024.0);
        assert_eq!(out[2 * 9], 19.0 / 1024.0);
        assert!(out[2 * 10..].iter().all(|&sample| sample == 0.0));
        assert!(!mixer.is_playing());
    }

    #[test]
    fn fades_rise_and_fall() {
        let mut mixer = Mixer::new();
        let span = Span {
            fade_in: 100,
            fade_out: 100,
            ..Span::whole(BLOCK)
        };
        play_span(&mut mixer, &clip(BLOCK), span);
        let out = block(&mut mixer);
        assert_eq!(out[0], 0.0);
        assert!(out[2 * 50] > 0.2 && out[2 * 50] < 0.3);
        assert_eq!(out[2 * 128], 0.5);
        assert!(out[2 * (BLOCK - 1)] < 0.01);
    }

    #[test]
    fn span_past_the_clip_is_clamped() {
        let span = Span {
            start: 500,
            end: 900,
            fade_in: 300,
            fade_out: 300,
        };
        let span = span.within(600);
        assert_eq!((span.start, span.end), (500, 600));
        assert_eq!(span.fade_in + span.fade_out, 100);
        let mut mixer = Mixer::new();
        play_span(
            &mut mixer,
            &clip(BLOCK),
            Span {
                start: 900,
                ..Span::whole(1000)
            },
        );
        block(&mut mixer);
        assert!(!mixer.is_playing());
    }

    #[test]
    fn voice_limit_never_reallocates() {
        let mut mixer = Mixer::new();
        let capacity = mixer.voices.capacity();
        let samples = clip(BLOCK);
        for _ in 0..MAX_VOICES * 2 {
            play(&mut mixer, 1, &samples, Mode::Overlap);
        }
        assert_eq!(mixer.voices.len(), MAX_VOICES);
        assert_eq!(mixer.voices.capacity(), capacity);
    }
}
