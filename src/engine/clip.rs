// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs::File;
use std::path::Path;
use std::sync::{Arc, LazyLock};

use anyhow::{Context, Result};
use ebur128::{EbuR128, Mode};
use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::errors::Error;
use symphonia::core::formats::TrackType;
use symphonia::core::formats::probe::Hint;
use symphonia::core::io::MediaSourceStream;
use symphonia_adapter_libopus::OpusDecoder;

pub const RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;

const TARGET_LUFS: f64 = -16.0;
const FULL_SCALE: f32 = 32768.0;

// symphonia has no opus decoder of its own, so libopus fills in.
static CODECS: LazyLock<CodecRegistry> = LazyLock::new(|| {
    let mut codecs = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut codecs);
    codecs.register_audio_decoder::<OpusDecoder>();
    codecs
});

// clips are kept as interleaved stereo at the graph rate, so a mixer never
// resamples anything in the audio callback. 16 bits take half the memory of
// floats, and nobody can tell them apart in a call.
pub type Samples = Arc<[i16]>;

pub fn to_i16(sample: f32) -> i16 {
    (sample * FULL_SCALE).round() as i16
}

pub fn to_f32(sample: i16) -> f32 {
    f32::from(sample) / FULL_SCALE
}

pub fn decode(path: &Path) -> Result<Samples> {
    let samples = read(path).with_context(|| format!("can't decode {}", path.display()))?;
    Ok(samples.into())
}

// the gain that brings a clip to the target loudness, measured once on
// import. boosting a quiet clip stops short of clipping its loudest sample.
pub fn gain(samples: &[i16]) -> Result<f32> {
    let mut meter = EbuR128::new(CHANNELS as u32, RATE, Mode::I | Mode::SAMPLE_PEAK)?;
    meter.add_frames_i16(samples)?;
    let loudness = meter.loudness_global()?;
    let peak = meter.sample_peak(0)?.max(meter.sample_peak(1)?);
    if !loudness.is_finite() || peak == 0.0 {
        return Ok(1.0);
    }
    let gain = 10f64.powf((TARGET_LUFS - loudness) / 20.0).min(1.0 / peak);
    Ok(gain as f32)
}

fn read(path: &Path) -> Result<Vec<i16>> {
    let stream = MediaSourceStream::new(Box::new(File::open(path)?), Default::default());
    let mut hint = Hint::new();
    if let Some(extension) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(extension);
    }
    let mut format = symphonia::default::get_probe().probe(
        &hint,
        stream,
        Default::default(),
        Default::default(),
    )?;
    let track = format
        .default_track(TrackType::Audio)
        .context("no audio track")?;
    let track_id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|params| params.audio())
        .context("no audio track")?;
    let mut decoder = CODECS.make_audio_decoder(params, &Default::default())?;

    let mut collector: Option<Collector> = None;
    let mut samples = Vec::new();
    while let Some(packet) = format.next_packet()? {
        if packet.track_id != track_id {
            continue;
        }
        let buffer = match decoder.decode(&packet) {
            Ok(buffer) => buffer,
            Err(Error::DecodeError(_)) => continue,
            Err(error) => return Err(error.into()),
        };
        let channels = buffer.spec().channels().count();
        let rate = buffer.spec().rate();
        buffer.copy_to_vec_interleaved(&mut samples);
        let collector = match &mut collector {
            Some(collector) => collector,
            None => collector.insert(Collector::new(rate)?),
        };
        collector.push(&samples, channels)?;
    }
    collector.context("no audio in file")?.finish()
}

// gathers a clip while it decodes. each packet is resampled and stored right
// away, so a long file never sits in memory as floats.
struct Collector {
    resampler: Option<Fft<f32>>,
    pending: Vec<f32>,
    received: usize,
    skip: usize,
    samples: Vec<i16>,
}

impl Collector {
    fn new(rate: u32) -> Result<Self> {
        let resampler = (rate != RATE)
            .then(|| {
                Fft::new(
                    rate as usize,
                    RATE as usize,
                    1024,
                    CHANNELS,
                    FixedSync::Input,
                )
            })
            .transpose()?;
        Ok(Self {
            skip: resampler.as_ref().map_or(0, Resampler::output_delay) * CHANNELS,
            resampler,
            pending: Vec::new(),
            received: 0,
            samples: Vec::new(),
        })
    }

    fn push(&mut self, packet: &[f32], channels: usize) -> Result<()> {
        let stereo = packet
            .chunks_exact(channels)
            .flat_map(|frame| [frame[0], *frame.get(1).unwrap_or(&frame[0])]);
        let Some(resampler) = &self.resampler else {
            self.samples.extend(stereo.map(to_i16));
            return Ok(());
        };
        self.pending.extend(stereo);
        self.received += packet.len() / channels;
        let chunk = resampler.input_frames_next() * CHANNELS;
        while self.pending.len() >= chunk {
            self.resample(chunk)?;
        }
        Ok(())
    }

    // the resampler holds on to the end of the clip until silence pushes it out.
    fn finish(mut self) -> Result<Vec<i16>> {
        if let Some(resampler) = &self.resampler {
            let chunk = resampler.input_frames_next() * CHANNELS;
            let frames = (self.received as f64 * resampler.resample_ratio()).ceil() as usize;
            while self.samples.len() < frames * CHANNELS {
                self.pending.resize(chunk, 0.0);
                self.resample(chunk)?;
            }
            self.samples.truncate(frames * CHANNELS);
        }
        Ok(self.samples)
    }

    fn resample(&mut self, chunk: usize) -> Result<()> {
        let Some(resampler) = &mut self.resampler else {
            return Ok(());
        };
        let input = InterleavedSlice::new(&self.pending[..chunk], CHANNELS, chunk / CHANNELS)?;
        let output = resampler.process(&input, None)?.take_data();
        self.pending.drain(..chunk);
        let skipped = self.skip.min(output.len());
        self.skip -= skipped;
        self.samples
            .extend(output[skipped..].iter().copied().map(to_i16));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;
    use std::path::PathBuf;

    fn sine_wav(name: &str, channels: u16, rate: u32, amplitude: f32) -> PathBuf {
        let path = std::env::temp_dir().join(format!("voicenote-{name}.wav"));
        let spec = hound::WavSpec {
            channels,
            sample_rate: rate,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut writer = hound::WavWriter::create(&path, spec).unwrap();
        for i in 0..rate {
            let sample = amplitude * (TAU * 1000.0 * i as f32 / rate as f32).sin();
            for _ in 0..channels {
                writer.write_sample(sample).unwrap();
            }
        }
        writer.finalize().unwrap();
        path
    }

    fn loudness(samples: &[i16]) -> f64 {
        let mut meter = EbuR128::new(2, RATE, Mode::I).unwrap();
        meter.add_frames_i16(samples).unwrap();
        meter.loudness_global().unwrap()
    }

    #[test]
    fn mono_44k_becomes_stereo_48k() {
        let samples = decode(&sine_wav("mono", 1, 44_100, 0.5)).unwrap();
        let frames = samples.len() / CHANNELS;
        assert!(frames.abs_diff(RATE as usize) < 64, "{frames} frames");
        assert!(
            samples
                .as_chunks::<2>()
                .0
                .iter()
                .all(|[left, right]| left == right)
        );
    }

    #[test]
    fn resampling_keeps_the_sound_in_place() {
        let samples = decode(&sine_wav("place", 2, 44_100, 0.5)).unwrap();
        for (index, frame) in samples
            .as_chunks::<2>()
            .0
            .iter()
            .enumerate()
            .skip(2000)
            .take(40_000)
        {
            let expected = 0.5 * (TAU * 1000.0 * index as f32 / RATE as f32).sin();
            let sample = to_f32(frame[0]);
            assert!(
                (sample - expected).abs() < 0.01,
                "{sample} at {index}, not {expected}"
            );
        }
    }

    #[test]
    fn stereo_48k_is_untouched() {
        let samples = decode(&sine_wav("stereo", 2, RATE, 0.5)).unwrap();
        assert_eq!(samples.len(), RATE as usize * CHANNELS);
    }

    #[test]
    fn quiet_and_loud_clips_end_up_equally_loud() {
        let levels: Vec<f64> = [0.05, 0.5]
            .iter()
            .map(|&amplitude| {
                let samples = decode(&sine_wav(&format!("level-{amplitude}"), 2, RATE, amplitude));
                let samples = samples.unwrap();
                let gain = gain(&samples).unwrap();
                let scaled: Vec<i16> = samples
                    .iter()
                    .map(|&sample| to_i16(to_f32(sample) * gain))
                    .collect();
                loudness(&scaled)
            })
            .collect();
        assert!((levels[0] - TARGET_LUFS).abs() < 0.5, "{levels:?}");
        assert!((levels[1] - TARGET_LUFS).abs() < 0.5, "{levels:?}");
    }

    #[test]
    fn gain_never_clips() {
        let mut samples = decode(&sine_wav("spike", 2, RATE, 0.01)).unwrap().to_vec();
        samples[1000] = to_i16(0.9);
        let gain = gain(&samples).unwrap();
        assert!(gain < 0.9 / 0.01);
        assert!(
            samples
                .iter()
                .all(|&sample| (to_f32(sample) * gain).abs() <= 1.0)
        );
    }

    #[test]
    fn silence_keeps_unity_gain() {
        assert_eq!(gain(&vec![0; RATE as usize * CHANNELS]).unwrap(), 1.0);
    }

    #[test]
    fn missing_file_is_an_error() {
        assert!(decode(Path::new("/nonexistent/clip.wav")).is_err());
    }
}
