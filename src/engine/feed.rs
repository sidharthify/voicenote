// SPDX-License-Identifier: GPL-3.0-or-later

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use rtrb::Consumer;
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};

use super::Command;
use super::clip::{CHANNELS, RATE};
use super::effects::Effect;
use super::mixer::Mixer;
use super::shared::View;

const TICK: Duration = Duration::from_millis(5);
const RETRY: Duration = Duration::from_millis(500);
const MOST_FRAMES: usize = RATE as usize / 10;
// the plugin only starts once it's a little behind, so short sounds need some
// silence after them to come out whole.
const TAIL: u32 = RATE / 5;

// mixes what others hear and hands it to the mic plugin. no device asks for
// this audio, so it runs on its own clock and the plugin follows along.
pub fn run(mut commands: Consumer<Command>, mut effects: Consumer<Effect>, quit: Arc<AtomicBool>) {
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
    let mut mixer = Mixer::new();
    let mut samples = vec![0.0; MOST_FRAMES * CHANNELS];
    let mut effect = Effect::None;
    let mut view = View::open().ok();
    let mut tried = Instant::now();
    let mut last = Instant::now();
    let mut owed = 0.0;
    let mut tail = 0;
    while !quit.load(Ordering::Relaxed) {
        thread::sleep(TICK);
        while let Ok(command) = commands.pop() {
            mixer.apply(command);
        }
        while let Ok(chosen) = effects.pop() {
            effect = chosen;
        }
        if view.is_none() && tried.elapsed() > RETRY {
            tried = Instant::now();
            view = View::open().ok();
        }
        owed += last.elapsed().as_secs_f64() * f64::from(RATE);
        last = Instant::now();
        let frames = (owed as usize).min(MOST_FRAMES);
        owed = owed.fract();
        if mixer.is_playing() {
            tail = TAIL;
        }
        if tail > 0 {
            tail = tail.saturating_sub(frames as u32);
            let samples = &mut samples[..frames * CHANNELS];
            mixer.mix(samples);
            if let Some(view) = &view {
                view.write(samples);
            }
        }
        if let Some(view) = &view {
            view.report(effect as u32);
        }
    }
}
