// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs::File;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler};
use symphonia::core::errors::Error;
use symphonia::core::formats::TrackType;
use symphonia::core::formats::probe::Hint;
use symphonia::core::io::MediaSourceStream;

pub const RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;

// clips are kept as interleaved stereo at the graph rate, so a mixer only
// ever copies samples and never converts anything in the audio callback.
pub fn decode(path: &Path) -> Result<Arc<[f32]>> {
    let (samples, channels, rate) =
        read(path).with_context(|| format!("can't decode {}", path.display()))?;
    let stereo = to_stereo(&samples, channels);
    Ok(resample(stereo, rate)?.into())
}

fn read(path: &Path) -> Result<(Vec<f32>, usize, u32)> {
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
    let mut decoder =
        symphonia::default::get_codecs().make_audio_decoder(params, &Default::default())?;

    let mut samples = Vec::new();
    let mut packet_samples = Vec::new();
    let mut spec = None;
    while let Some(packet) = format.next_packet()? {
        if packet.track_id != track_id {
            continue;
        }
        let buffer = match decoder.decode(&packet) {
            Ok(buffer) => buffer,
            Err(Error::DecodeError(_)) => continue,
            Err(error) => return Err(error.into()),
        };
        spec = Some((buffer.spec().channels().count(), buffer.spec().rate()));
        buffer.copy_to_vec_interleaved(&mut packet_samples);
        samples.extend_from_slice(&packet_samples);
    }
    let (channels, rate) = spec.context("no audio in file")?;
    Ok((samples, channels, rate))
}

fn to_stereo(samples: &[f32], channels: usize) -> Vec<f32> {
    samples
        .chunks_exact(channels)
        .flat_map(|frame| [frame[0], *frame.get(1).unwrap_or(&frame[0])])
        .collect()
}

fn resample(stereo: Vec<f32>, rate: u32) -> Result<Vec<f32>> {
    if rate == RATE {
        return Ok(stereo);
    }
    let frames = stereo.len() / CHANNELS;
    let input = InterleavedSlice::new(&stereo, CHANNELS, frames)?;
    let mut resampler = Fft::<f32>::new(
        rate as usize,
        RATE as usize,
        1024,
        CHANNELS,
        FixedSync::Input,
    )?;
    Ok(resampler.process_all(&input, frames, None)?.take_data())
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
    fn stereo_48k_is_untouched() {
        let samples = decode(&sine_wav("stereo", 2, RATE, 0.5)).unwrap();
        assert_eq!(samples.len(), RATE as usize * CHANNELS);
    }

    #[test]
    fn missing_file_is_an_error() {
        assert!(decode(Path::new("/nonexistent/clip.wav")).is_err());
    }
}
