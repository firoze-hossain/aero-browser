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
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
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

/// Direct in-process audio output sink using `libpulse-simple.so.0` via runtime `dlopen`
/// (works with both PipeWire-Pulse and PulseAudio without requiring compile-time `-dev` headers).
pub struct DirectAudioSink {
    #[cfg(target_os = "linux")]
    inner: PulseSimpleHandle,
    #[cfg(not(target_os = "linux"))]
    _private: (),
}

#[cfg(target_os = "linux")]
struct PulseSimpleHandle {
    lib: *mut libc::c_void,
    pa: *mut libc::c_void,
    write_fn: unsafe extern "C" fn(
        *mut libc::c_void,
        *const libc::c_void,
        usize,
        *mut libc::c_int,
    ) -> libc::c_int,
    drain_fn: unsafe extern "C" fn(*mut libc::c_void, *mut libc::c_int) -> libc::c_int,
    free_fn: unsafe extern "C" fn(*mut libc::c_void),
}

// SAFETY: `pa_simple*` handle is owned exclusively by one `DirectAudioSink` (moved to the audio playback thread).
#[cfg(target_os = "linux")]
unsafe impl Send for PulseSimpleHandle {}

#[cfg(target_os = "linux")]
#[repr(C)]
struct PaSampleSpec {
    format: libc::c_int,
    rate: u32,
    channels: u8,
}

impl DirectAudioSink {
    /// Opens a 48 kHz stereo `S16LE` playback stream directly in-process via `libpulse-simple.so.0`.
    pub fn open_48khz_stereo_s16le(app_name: &str) -> Option<Self> {
        #[cfg(target_os = "linux")]
        {
            use std::ffi::CString;
            use std::ptr;

            const PA_SAMPLE_S16LE: libc::c_int = 3;
            const PA_STREAM_PLAYBACK: libc::c_int = 1;

            type PaSimpleNewFn = unsafe extern "C" fn(
                *const libc::c_char,
                *const libc::c_char,
                libc::c_int,
                *const libc::c_char,
                *const libc::c_char,
                *const PaSampleSpec,
                *const libc::c_void,
                *const libc::c_void,
                *mut libc::c_int,
            ) -> *mut libc::c_void;
            type PaSimpleWriteFn = unsafe extern "C" fn(
                *mut libc::c_void,
                *const libc::c_void,
                usize,
                *mut libc::c_int,
            ) -> libc::c_int;
            type PaSimpleDrainFn =
                unsafe extern "C" fn(*mut libc::c_void, *mut libc::c_int) -> libc::c_int;
            type PaSimpleFreeFn = unsafe extern "C" fn(*mut libc::c_void);

            unsafe {
                let lib = libc::dlopen(c"libpulse-simple.so.0".as_ptr(), libc::RTLD_LAZY);
                if lib.is_null() {
                    return None;
                }
                let sym_new = libc::dlsym(lib, c"pa_simple_new".as_ptr());
                let sym_write = libc::dlsym(lib, c"pa_simple_write".as_ptr());
                let sym_drain = libc::dlsym(lib, c"pa_simple_drain".as_ptr());
                let sym_free = libc::dlsym(lib, c"pa_simple_free".as_ptr());
                if sym_new.is_null()
                    || sym_write.is_null()
                    || sym_drain.is_null()
                    || sym_free.is_null()
                {
                    libc::dlclose(lib);
                    return None;
                }
                let pa_new: PaSimpleNewFn = std::mem::transmute(sym_new);
                let write_fn: PaSimpleWriteFn = std::mem::transmute(sym_write);
                let drain_fn: PaSimpleDrainFn = std::mem::transmute(sym_drain);
                let free_fn: PaSimpleFreeFn = std::mem::transmute(sym_free);

                let c_app = CString::new(app_name).ok()?;
                let c_stream = c"Media Playback";
                let spec = PaSampleSpec {
                    format: PA_SAMPLE_S16LE,
                    rate: 48_000,
                    channels: 2,
                };
                let mut err: libc::c_int = 0;
                let pa = pa_new(
                    ptr::null(),
                    c_app.as_ptr(),
                    PA_STREAM_PLAYBACK,
                    ptr::null(),
                    c_stream.as_ptr(),
                    &spec,
                    ptr::null(),
                    ptr::null(),
                    &mut err,
                );
                if pa.is_null() {
                    libc::dlclose(lib);
                    return None;
                }
                Some(Self {
                    inner: PulseSimpleHandle {
                        lib,
                        pa,
                        write_fn,
                        drain_fn,
                        free_fn,
                    },
                })
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = app_name;
            None
        }
    }

    /// Writes interleaved 48 kHz stereo `S16LE` PCM bytes directly to the audio device.
    pub fn write_s16le(&self, pcm_bytes: &[u8]) -> bool {
        if pcm_bytes.is_empty() {
            return true;
        }
        #[cfg(target_os = "linux")]
        {
            let mut err: libc::c_int = 0;
            let rc = unsafe {
                (self.inner.write_fn)(
                    self.inner.pa,
                    pcm_bytes.as_ptr() as *const libc::c_void,
                    pcm_bytes.len(),
                    &mut err,
                )
            };
            rc >= 0
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = pcm_bytes;
            false
        }
    }

    /// Drains any buffered audio samples before closing.
    pub fn drain(&self) {
        #[cfg(target_os = "linux")]
        unsafe {
            let mut err: libc::c_int = 0;
            let _ = (self.inner.drain_fn)(self.inner.pa, &mut err);
        }
    }
}

#[cfg(target_os = "linux")]
impl Drop for PulseSimpleHandle {
    fn drop(&mut self) {
        unsafe {
            (self.free_fn)(self.pa);
            libc::dlclose(self.lib);
        }
    }
}
