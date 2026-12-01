//! # Pure-Rust Audio Decoder (`symphonia`)
//!
//! Decodes AAC (MP4/M4A), MP3, Vorbis, FLAC, and WAV byte streams into interleaved
//! `S16LE` PCM samples in pure Rust without external subprocesses.

use std::io::Cursor;

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// Decoded PCM audio output `(sample_rate, channels, interleaved_i16_samples)`.
pub struct DecodedAudio {
    pub sample_rate: u32,
    pub channels: usize,
    pub samples: Vec<i16>,
}

/// Decodes an in-memory audio container (`mp4`/`aac`/`mp3`/`ogg`/`flac`/`wav`) to `i16` PCM.
pub fn decode_audio_to_pcm_s16le(data: &[u8], hint_ext: Option<&str>) -> Option<DecodedAudio> {
    let cursor = Cursor::new(data.to_vec());
    let mss = MediaSourceStream::new(Box::new(cursor), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = hint_ext {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .ok()?;
    let mut format = probed.format;
    let track = format.default_track()?;
    let track_id = track.id;
    let sample_rate = track.codec_params.sample_rate.unwrap_or(48_000);
    let channels = track.codec_params.channels.map(|c| c.count()).unwrap_or(2);

    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .ok()?;

    let mut out_samples = Vec::new();
    let mut sample_buf: Option<SampleBuffer<i16>> = None;

    while let Ok(packet) = format.next_packet() {
        if packet.track_id() != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(decoded) => {
                let spec = *decoded.spec();
                let buf = sample_buf.get_or_insert_with(|| {
                    SampleBuffer::<i16>::new(decoded.capacity() as u64, spec)
                });
                buf.copy_interleaved_ref(decoded);
                out_samples.extend_from_slice(buf.samples());
            }
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(_) => break,
        }
    }

    Some(DecodedAudio {
        sample_rate,
        channels,
        samples: out_samples,
    })
}

/// Converts decoded `DecodedAudio` into 48 kHz stereo interleaved `S16LE` bytes for raw PCM playback.
pub fn resample_to_48khz_stereo_s16le(dec: &DecodedAudio) -> Vec<u8> {
    let ch = dec.channels.max(1);
    let src_frames = dec.samples.len() / ch;
    if src_frames == 0 || dec.sample_rate == 0 {
        return Vec::new();
    }
    let dst_frames = ((src_frames as u64 * 48_000) / dec.sample_rate as u64).max(1) as usize;
    let mut out = Vec::with_capacity(dst_frames * 4);
    for df in 0..dst_frames {
        let sf = ((df as u64 * dec.sample_rate as u64) / 48_000) as usize;
        let sf = sf.min(src_frames - 1);
        let l = dec.samples[sf * ch];
        let r = if ch >= 2 { dec.samples[sf * ch + 1] } else { l };
        out.extend_from_slice(&l.to_le_bytes());
        out.extend_from_slice(&r.to_le_bytes());
    }
    out
}
