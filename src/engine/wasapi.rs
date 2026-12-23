// SPDX-License-Identifier: GPL-3.0-or-later

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, Device, ErrorKind, Host, SampleFormat, Stream, StreamConfig};
use futures_channel::mpsc::UnboundedSender;
use rtrb::Consumer;

use super::clip::{CHANNELS, RATE};
use super::convert::Converter;
use super::effects::Effect;
use super::feed;
use super::mixer::Mixer;
use super::replay::Replay;
use super::{Command, Mics, Source};

const MOST_FRAMES: usize = 8192;
const POLL: Duration = Duration::from_secs(2);

pub struct Backend {
    quit: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Backend {
    pub fn start(
        to_mic: Consumer<Command>,
        monitor: Consumer<Command>,
        _mic: Option<String>,
        mics: UnboundedSender<Mics>,
        replay: Arc<Replay>,
        effects: Consumer<Effect>,
    ) -> Result<Self> {
        let (ready, ready_rx) = mpsc::channel();
        let quit = Arc::new(AtomicBool::new(false));
        let quit_audio = quit.clone();
        let audio = thread::Builder::new()
            .name("audio".into())
            .spawn(move || run(monitor, replay, mics, &quit_audio, &ready))?;
        ready_rx
            .recv()
            .map_err(|_| anyhow!("the audio thread died"))??;
        let quit_feed = quit.clone();
        let feed = thread::Builder::new()
            .name("mic feed".into())
            .spawn(move || feed::run(to_mic, effects, quit_feed))?;
        Ok(Self {
            quit,
            threads: vec![audio, feed],
        })
    }

    // sounds go to every mic the plugin is on, so there's nothing to pick, and
    // the plugin always has the mic, so effects don't need relinking.
    pub fn use_mic(&self, _name: Option<String>) {}

    pub fn use_effects(&self, _on: bool) {}
}

impl Drop for Backend {
    fn drop(&mut self) {
        self.quit.store(true, Ordering::Relaxed);
        for thread in self.threads.drain(..) {
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}

// what the speakers play. it sits behind a mutex so a stream can be rebuilt for
// a new device without losing its sounds, and the callback only ever try_locks
// it, which never blocks. only one stream holds it at a time, so the lock is
// never actually contended.
struct Output {
    mixer: Mixer,
    commands: Consumer<Command>,
}

type Shared = Arc<Mutex<Output>>;

fn run(
    commands: Consumer<Command>,
    replay: Arc<Replay>,
    mics: UnboundedSender<Mics>,
    quit: &AtomicBool,
    ready: &Sender<Result<()>>,
) {
    let host = cpal::default_host();
    let monitor = Arc::new(Mutex::new(Output {
        mixer: Mixer::new(),
        commands,
    }));
    let mut speakers = match Speakers::open(&host, &monitor, &replay) {
        Ok(speakers) => Some(speakers),
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let _ = ready.send(Ok(()));
    let mut reported = Mics::default();
    while !quit.load(Ordering::Relaxed) {
        let listed = list_mics(&host);
        if listed != reported {
            reported = listed.clone();
            let _ = mics.unbounded_send(listed);
        }
        if speakers
            .as_ref()
            .is_none_or(|speakers| speakers.moved(&host))
        {
            drop(speakers.take());
            speakers = Speakers::open(&host, &monitor, &replay).ok();
        }
        thread::park_timeout(POLL);
    }
}

fn name(device: &Device) -> String {
    device
        .description()
        .map(|description| description.name().to_owned())
        .unwrap_or_default()
}

fn id(device: &Device) -> Option<String> {
    device.id().ok().map(|id| id.to_string())
}

fn list_mics(host: &Host) -> Mics {
    let sources = host
        .input_devices()
        .into_iter()
        .flatten()
        .filter_map(|device| {
            Some(Source {
                name: id(&device)?,
                description: name(&device),
            })
        })
        .collect();
    let default = host.default_input_device().as_ref().and_then(id);
    Mics { sources, default }
}

// the default output, which gets the monitor stream and is what the replay
// records. both follow it when it changes, like plugging in headphones, and
// start over when windows drops them, like when its audio service restarts.
struct Speakers {
    id: Option<String>,
    broken: Arc<AtomicBool>,
    _monitor: Stream,
    _replay: Stream,
}

impl Speakers {
    fn open(host: &Host, monitor: &Shared, replay: &Arc<Replay>) -> Result<Self> {
        let device = host
            .default_output_device()
            .context("there's no output device")?;
        let replay = replay.clone();
        let broken = Arc::new(AtomicBool::new(false));
        Ok(Self {
            id: id(&device),
            _monitor: output(&device, monitor.clone(), broken.clone())?,
            _replay: capture(&device, broken.clone(), move |samples| {
                replay.write(samples)
            })?,
            broken,
        })
    }

    fn moved(&self, host: &Host) -> bool {
        self.broken.load(Ordering::Relaxed)
            || host.default_output_device().as_ref().and_then(id) != self.id
    }
}

// outputs take any format and windows converts it, so they always run at
// the mixer's rate in stereo and the mixer writes straight into them.
fn output(device: &Device, shared: Shared, broken: Arc<AtomicBool>) -> Result<Stream> {
    let config = StreamConfig {
        channels: CHANNELS as u16,
        sample_rate: RATE,
        buffer_size: BufferSize::Default,
    };
    let stream = device.build_output_stream(
        config,
        move |out: &mut [f32], _| match shared.try_lock() {
            Ok(mut output) => output.mix(out),
            Err(_) => out.fill(0.0),
        },
        move |error| report(&error, &broken),
        None,
    )?;
    stream.play()?;
    Ok(stream)
}

// a block that came late is over already, anything else ends the stream.
fn report(error: &cpal::Error, broken: &AtomicBool) {
    if error.kind() != ErrorKind::Xrun {
        broken.store(true, Ordering::Relaxed);
    }
}

impl Output {
    fn mix(&mut self, out: &mut [f32]) {
        while let Ok(command) = self.commands.pop() {
            self.mixer.apply(command);
        }
        self.mixer.mix(out);
    }
}

// captures only take the device's own format, so each block goes through a
// converter to 48 khz stereo first. an output device captured this way is
// windows loopback, which records what it plays.
fn capture(
    device: &Device,
    broken: Arc<AtomicBool>,
    mut sink: impl FnMut(&[f32]) + Send + 'static,
) -> Result<Stream> {
    let supported = device
        .default_input_config()
        .or_else(|_| device.default_output_config())?;
    if supported.sample_format() != SampleFormat::F32 {
        bail!("{} doesn't offer float samples", name(device));
    }
    let config = supported.config();
    let mut converter = Converter::new(config.channels as usize, config.sample_rate, MOST_FRAMES);
    let stream = device.build_input_stream(
        config,
        move |samples: &[f32], _| sink(converter.convert(samples)),
        move |error| report(&error, &broken),
        None,
    )?;
    stream.play()?;
    Ok(stream)
}
