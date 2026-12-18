// SPDX-License-Identifier: GPL-3.0-or-later

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, Device, Host, SampleFormat, Stream, StreamConfig};
use futures_channel::mpsc::UnboundedSender;
use rtrb::{Consumer, Producer, RingBuffer};

use super::clip::{CHANNELS, RATE};
use super::convert::Converter;
use super::effects::Effect;
use super::mixer::Mixer;
use super::replay::Replay;
use super::voice::MicIn;
use super::{Command, Mics, Source};

// windows can't make a virtual mic without a signed driver, so voicenote
// plays into vb-cable and the voice app listens to the cable's other end.
const CABLE: &str = "CABLE Input";
pub const CABLE_URL: &str = "https://vb-audio.com/Cable/";
const MOST_FRAMES: usize = 8192;
const MIC_QUEUE: usize = MOST_FRAMES * CHANNELS * 4;
const POLL: Duration = Duration::from_secs(2);

enum Control {
    UseMic(Option<String>),
    Quit,
}

pub struct Backend {
    control: Sender<Control>,
    thread: Option<JoinHandle<()>>,
}

impl Backend {
    pub fn start(
        to_mic: Consumer<Command>,
        monitor: Consumer<Command>,
        mic: Option<String>,
        mics: UnboundedSender<Mics>,
        replay: Arc<Replay>,
        effects: Consumer<Effect>,
    ) -> Result<Self> {
        let (ready, ready_rx) = mpsc::channel();
        let (control, control_rx) = mpsc::channel();
        let thread = thread::Builder::new().name("audio".into()).spawn(move || {
            let setup = Setup {
                to_mic,
                monitor,
                effects,
                replay,
            };
            if let Err(error) = run(setup, mic, mics, control_rx, &ready) {
                let _ = ready.send(Err(error));
            }
        })?;
        ready_rx
            .recv()
            .map_err(|_| anyhow!("the audio thread died"))??;
        Ok(Self {
            control,
            thread: Some(thread),
        })
    }

    pub fn use_mic(&self, name: Option<String>) {
        let _ = self.control.send(Control::UseMic(name));
    }

    // the mic always runs through voicenote here, so turning an effect on or
    // off has nothing to relink.
    pub fn use_effects(&self, _on: bool) {}
}

impl Drop for Backend {
    fn drop(&mut self) {
        let _ = self.control.send(Control::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Setup {
    to_mic: Consumer<Command>,
    monitor: Consumer<Command>,
    effects: Consumer<Effect>,
    replay: Arc<Replay>,
}

// what an output callback mixes. it sits behind a mutex so a stream can be
// rebuilt for a new device without losing its sounds, and the callback only
// ever try_locks it, which never blocks. only one stream holds it at a time,
// so the lock is never actually contended.
struct Output {
    mixer: Mixer,
    commands: Consumer<Command>,
    voice: Option<MicIn>,
}

type Shared<T> = Arc<Mutex<T>>;

fn run(
    setup: Setup,
    chosen: Option<String>,
    mics: UnboundedSender<Mics>,
    control: mpsc::Receiver<Control>,
    ready: &Sender<Result<()>>,
) -> Result<()> {
    let host = cpal::default_host();
    let cable = host
        .output_devices()?
        .find(|device| name(device).contains(CABLE))
        .with_context(|| format!("VB-Cable isn't installed. Get it from {CABLE_URL}"))?;
    let (mic_in, mic_out) = RingBuffer::new(MIC_QUEUE);
    let to_mic = Arc::new(Mutex::new(Output {
        mixer: Mixer::new(),
        commands: setup.to_mic,
        voice: Some(MicIn::new(mic_out, setup.effects, MOST_FRAMES * CHANNELS)),
    }));
    let monitor = Arc::new(Mutex::new(Output {
        mixer: Mixer::new(),
        commands: setup.monitor,
        voice: None,
    }));
    let mic_in = Arc::new(Mutex::new(mic_in));

    let _to_mic = output(&cable, to_mic)?;
    let mut speakers = Speakers::open(&host, &monitor, &setup.replay)?;
    let mut mic = Mic::default();
    let mut chosen = chosen;
    let mut reported = Mics::default();
    let _ = ready.send(Ok(()));

    loop {
        match control.recv_timeout(POLL) {
            Ok(Control::UseMic(name)) => chosen = name,
            Ok(Control::Quit) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Err(RecvTimeoutError::Timeout) => {}
        }
        let listed = list_mics(&host);
        mic.follow(&host, &listed, chosen.as_deref(), &mic_in);
        if listed != reported {
            reported = listed.clone();
            let _ = mics.unbounded_send(listed);
        }
        if speakers.moved(&host) {
            speakers = Speakers::open(&host, &monitor, &setup.replay)?;
        }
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

// every input except the cable's own end, which would feed voicenote back
// into itself.
fn list_mics(host: &Host) -> Mics {
    let sources = host
        .input_devices()
        .into_iter()
        .flatten()
        .filter_map(|device| {
            let description = name(&device);
            let name = id(&device)?;
            (!description.contains("CABLE")).then_some(Source { name, description })
        })
        .collect();
    let default = host.default_input_device().as_ref().and_then(id);
    Mics { sources, default }
}

// the default output, which gets the monitor stream and is what the replay
// records. both follow it when it changes, like plugging in headphones.
struct Speakers {
    id: Option<String>,
    _monitor: Stream,
    _replay: Stream,
}

impl Speakers {
    fn open(host: &Host, monitor: &Shared<Output>, replay: &Arc<Replay>) -> Result<Self> {
        let device = host
            .default_output_device()
            .context("there's no output device")?;
        let replay = replay.clone();
        Ok(Self {
            id: id(&device),
            _monitor: output(&device, monitor.clone())?,
            _replay: capture(&device, move |samples| replay.write(samples))?,
        })
    }

    fn moved(&self, host: &Host) -> bool {
        host.default_output_device().as_ref().and_then(id) != self.id
    }
}

// the mic in use is the picked one while it's plugged in, and the system
// default otherwise, the same as on linux.
#[derive(Default)]
struct Mic {
    id: Option<String>,
    _stream: Option<Stream>,
}

impl Mic {
    fn follow(
        &mut self,
        host: &Host,
        mics: &Mics,
        chosen: Option<&str>,
        queue: &Shared<Producer<f32>>,
    ) {
        let wanted = chosen
            .filter(|name| mics.sources.iter().any(|source| source.name == *name))
            .or(mics.default.as_deref())
            .map(str::to_owned);
        if wanted == self.id {
            return;
        }
        self._stream = None;
        let device = wanted.as_deref().and_then(|wanted| {
            host.input_devices()
                .ok()?
                .find(|device| id(device).as_deref() == Some(wanted))
        });
        let queue = queue.clone();
        self._stream = device.and_then(|device| {
            capture(&device, move |samples| {
                if let Ok(mut queue) = queue.try_lock() {
                    for &sample in samples {
                        let _ = queue.push(sample);
                    }
                }
            })
            .ok()
        });
        self.id = wanted;
    }
}

// outputs take any format and windows converts it, so they always run at
// the mixer's rate in stereo and the mixer writes straight into them.
fn output(device: &Device, shared: Shared<Output>) -> Result<Stream> {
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
        |_| {},
        None,
    )?;
    stream.play()?;
    Ok(stream)
}

impl Output {
    fn mix(&mut self, out: &mut [f32]) {
        while let Ok(command) = self.commands.pop() {
            self.mixer.apply(command);
        }
        self.mixer.mix(out);
        if let Some(voice) = &mut self.voice {
            voice.mix_into(out);
        }
    }
}

// captures only take the device's own format, so each block goes through a
// converter to 48 khz stereo first. an output device captured this way is
// windows loopback, which records what it plays.
fn capture(device: &Device, mut sink: impl FnMut(&[f32]) + Send + 'static) -> Result<Stream> {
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
        |_| {},
        None,
    )?;
    stream.play()?;
    Ok(stream)
}
