// SPDX-License-Identifier: GPL-3.0-or-later

use rtrb::Consumer;

use super::effects::{Effect, Processor};

// the real mic's samples on their way into the to mic stream, and the effect
// to put on them. on linux they only arrive while an effect is on, since the
// mic is otherwise linked straight into the virtual mic, and an empty queue
// just mixes in silence. on windows the mic always comes through here.
pub struct MicIn {
    input: Consumer<f32>,
    effects: Consumer<Effect>,
    processor: Processor,
    scratch: Vec<f32>,
}

impl MicIn {
    pub fn new(input: Consumer<f32>, effects: Consumer<Effect>, most_samples: usize) -> Self {
        Self {
            input,
            effects,
            processor: Processor::new(),
            scratch: vec![0.0; most_samples],
        }
    }

    // runs on the realtime thread like the mixer. when capture runs ahead of
    // playback the oldest samples are dropped, so the delay stays at about
    // one block.
    pub fn mix_into(&mut self, out: &mut [f32]) {
        while let Ok(effect) = self.effects.pop() {
            self.processor.set(effect);
        }
        let extra = self.input.slots().saturating_sub(out.len() * 2);
        if let Ok(chunk) = self.input.read_chunk(extra) {
            chunk.commit_all();
        }
        let len = out.len().min(self.scratch.len());
        let voice = &mut self.scratch[..len];
        for sample in voice.iter_mut() {
            *sample = self.input.pop().unwrap_or(0.0);
        }
        self.processor.process(voice);
        for (out, sample) in out.iter_mut().zip(voice.iter()) {
            *out = (*out + sample).clamp(-1.0, 1.0);
        }
    }
}
