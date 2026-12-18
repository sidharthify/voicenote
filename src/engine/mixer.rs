// SPDX-License-Identifier: GPL-3.0-or-later

use std::sync::Arc;

use super::clip::RATE;
use super::{Command, Mode};

const MAX_VOICES: usize = 32;
const FADE_FRAMES: usize = RATE as usize / 200;

// one mixer runs inside each output stream callback, so nothing here may
// allocate, lock or block. the voice list is allocated once up front and a
// press past the limit is dropped instead of growing it.
pub struct Mixer {
    voices: Vec<Voice>,
    volume: f32,
}

struct Voice {
    id: u64,
    samples: Arc<[f32]>,
    gain: f32,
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
            } => self.play(id, samples, gain, mode),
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
    fn play(&mut self, id: u64, samples: Arc<[f32]>, gain: f32, mode: Mode) {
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
        if self.voices.len() < MAX_VOICES {
            self.voices.push(Voice {
                id,
                samples,
                gain,
                position: 0,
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
    fn mix_into(&mut self, out: &mut [f32]) {
        let (out, _) = out.as_chunks_mut::<2>();
        let (remaining, _) = self.samples[self.position..].as_chunks::<2>();
        let frames = out
            .len()
            .min(remaining.len())
            .min(self.fade.unwrap_or(usize::MAX));
        for ([out_left, out_right], [left, right]) in out.iter_mut().zip(remaining).take(frames) {
            let gain = match &mut self.fade {
                Some(frames_left) => {
                    *frames_left -= 1;
                    self.gain * *frames_left as f32 / FADE_FRAMES as f32
                }
                None => self.gain,
            };
            *out_left += left * gain;
            *out_right += right * gain;
        }
        self.position += frames * 2;
    }

    fn is_done(&self) -> bool {
        self.position == self.samples.len() || self.fade == Some(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOCK: usize = 256;

    fn clip(frames: usize) -> Arc<[f32]> {
        vec![0.5; frames * 2].into()
    }

    fn play(mixer: &mut Mixer, id: u64, samples: &Arc<[f32]>, mode: Mode) {
        mixer.apply(Command::Play {
            id,
            samples: samples.clone(),
            gain: 1.0,
            mode,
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
            FADE_FRAMES.div_ceil(BLOCK) * BLOCK * 2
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
