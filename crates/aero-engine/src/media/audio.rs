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

/// Direct in-process audio output sink supporting:
/// - Linux: `libpulse-simple.so.0` (PipeWire-Pulse / PulseAudio) with `libasound.so.2` (ALSA) fallback
/// - macOS: CoreAudio `AudioToolbox.framework` (`AudioQueue` + `PcmRingBuffer` callback)
/// - Windows: `winmm.dll` (`waveOutOpen` / `waveOutWrite`)
pub struct DirectAudioSink {
    #[cfg(target_os = "linux")]
    inner: LinuxAudioBackend,
    #[cfg(target_os = "macos")]
    inner: CoreAudioHandle,
    #[cfg(target_os = "windows")]
    inner: WindowsAudioHandle,
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    _private: (),
}

#[cfg(target_os = "linux")]
enum LinuxAudioBackend {
    Pulse(PulseSimpleHandle),
    Alsa(AlsaPcmHandle),
}

#[cfg(target_os = "linux")]
struct AlsaPcmHandle {
    lib: *mut libc::c_void,
    pcm: *mut libc::c_void,
    writei_fn:
        unsafe extern "C" fn(*mut libc::c_void, *const libc::c_void, libc::c_ulong) -> libc::c_long,
    prepare_fn: unsafe extern "C" fn(*mut libc::c_void) -> libc::c_int,
    drain_fn: unsafe extern "C" fn(*mut libc::c_void) -> libc::c_int,
    close_fn: unsafe extern "C" fn(*mut libc::c_void) -> libc::c_int,
}

#[cfg(target_os = "linux")]
unsafe impl Send for AlsaPcmHandle {}

#[cfg(target_os = "linux")]
impl Drop for AlsaPcmHandle {
    fn drop(&mut self) {
        unsafe {
            (self.close_fn)(self.pcm);
            libc::dlclose(self.lib);
        }
    }
}

#[cfg(target_os = "macos")]
struct CoreAudioHandle {
    queue: *mut libc::c_void,
    ring: std::sync::Arc<std::sync::Mutex<PcmRingBuffer>>,
    dispose_fn: unsafe extern "C" fn(*mut libc::c_void, u8) -> i32,
}

#[cfg(target_os = "macos")]
unsafe impl Send for CoreAudioHandle {}

#[cfg(target_os = "macos")]
impl Drop for CoreAudioHandle {
    fn drop(&mut self) {
        unsafe {
            (self.dispose_fn)(self.queue, 1);
        }
    }
}

#[cfg(target_os = "windows")]
struct WindowsAudioHandle {
    h_wave_out: *mut libc::c_void,
}

#[cfg(target_os = "windows")]
unsafe impl Send for WindowsAudioHandle {}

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
                if !pa.is_null() {
                    return Some(Self {
                        inner: LinuxAudioBackend::Pulse(PulseSimpleHandle {
                            lib,
                            pa,
                            write_fn,
                            drain_fn,
                            free_fn,
                        }),
                    });
                }
                libc::dlclose(lib);
            }
            // ALSA (`libasound.so.2`) fallback when PulseAudio/PipeWire-Pulse is unavailable
            unsafe {
                let lib = libc::dlopen(c"libasound.so.2".as_ptr(), libc::RTLD_LAZY);
                if lib.is_null() {
                    return None;
                }
                type SndPcmOpenFn = unsafe extern "C" fn(
                    *mut *mut libc::c_void,
                    *const libc::c_char,
                    libc::c_int,
                    libc::c_int,
                ) -> libc::c_int;
                type SndPcmSetParamsFn = unsafe extern "C" fn(
                    *mut libc::c_void,
                    libc::c_int,
                    libc::c_int,
                    libc::c_uint,
                    libc::c_uint,
                    libc::c_int,
                    libc::c_uint,
                ) -> libc::c_int;
                type SndPcmWriteiFn = unsafe extern "C" fn(
                    *mut libc::c_void,
                    *const libc::c_void,
                    libc::c_ulong,
                ) -> libc::c_long;
                type SndPcmIntFn = unsafe extern "C" fn(*mut libc::c_void) -> libc::c_int;
                let sym_open = libc::dlsym(lib, c"snd_pcm_open".as_ptr());
                let sym_params = libc::dlsym(lib, c"snd_pcm_set_params".as_ptr());
                let sym_writei = libc::dlsym(lib, c"snd_pcm_writei".as_ptr());
                let sym_prepare = libc::dlsym(lib, c"snd_pcm_prepare".as_ptr());
                let sym_drain = libc::dlsym(lib, c"snd_pcm_drain".as_ptr());
                let sym_close = libc::dlsym(lib, c"snd_pcm_close".as_ptr());
                if sym_open.is_null()
                    || sym_params.is_null()
                    || sym_writei.is_null()
                    || sym_prepare.is_null()
                    || sym_drain.is_null()
                    || sym_close.is_null()
                {
                    libc::dlclose(lib);
                    return None;
                }
                let open_fn: SndPcmOpenFn = std::mem::transmute(sym_open);
                let set_params_fn: SndPcmSetParamsFn = std::mem::transmute(sym_params);
                let writei_fn: SndPcmWriteiFn = std::mem::transmute(sym_writei);
                let prepare_fn: SndPcmIntFn = std::mem::transmute(sym_prepare);
                let drain_fn: SndPcmIntFn = std::mem::transmute(sym_drain);
                let close_fn: SndPcmIntFn = std::mem::transmute(sym_close);

                let mut pcm: *mut libc::c_void = ptr::null_mut();
                if open_fn(&mut pcm, c"default".as_ptr(), 0, 0) < 0 || pcm.is_null() {
                    libc::dlclose(lib);
                    return None;
                }
                // SND_PCM_FORMAT_S16_LE = 2, SND_PCM_ACCESS_RW_INTERLEAVED = 3, 2 ch, 48000 Hz
                if set_params_fn(pcm, 2, 3, 2, 48_000, 1, 50_000) < 0 {
                    close_fn(pcm);
                    libc::dlclose(lib);
                    return None;
                }
                Some(Self {
                    inner: LinuxAudioBackend::Alsa(AlsaPcmHandle {
                        lib,
                        pcm,
                        writei_fn,
                        prepare_fn,
                        drain_fn,
                        close_fn,
                    }),
                })
            }
        }
        #[cfg(target_os = "macos")]
        {
            let _ = app_name;
            #[repr(C)]
            struct AudioStreamBasicDescription {
                sample_rate: f64,
                format_id: u32,
                format_flags: u32,
                bytes_per_packet: u32,
                frames_per_packet: u32,
                bytes_per_frame: u32,
                channels_per_frame: u32,
                bits_per_channel: u32,
                reserved: u32,
            }
            #[repr(C)]
            struct AudioQueueBuffer {
                audio_data_bytes_capacity: u32,
                audio_data: *mut u8,
                audio_data_byte_size: u32,
                user_data: *mut libc::c_void,
                packet_description_capacity: u32,
                packet_descriptions: *mut libc::c_void,
                packet_description_count: u32,
            }
            type AqOutputCallback =
                unsafe extern "C" fn(*mut libc::c_void, *mut libc::c_void, *mut AudioQueueBuffer);
            type AqNewOutputFn = unsafe extern "C" fn(
                *const AudioStreamBasicDescription,
                AqOutputCallback,
                *mut libc::c_void,
                *mut libc::c_void,
                *mut libc::c_void,
                u32,
                *mut *mut libc::c_void,
            ) -> i32;
            type AqAllocBufFn =
                unsafe extern "C" fn(*mut libc::c_void, u32, *mut *mut AudioQueueBuffer) -> i32;
            type AqEnqueueFn = unsafe extern "C" fn(
                *mut libc::c_void,
                *mut AudioQueueBuffer,
                u32,
                *const libc::c_void,
            ) -> i32;
            type AqStartFn = unsafe extern "C" fn(*mut libc::c_void, *const libc::c_void) -> i32;
            type AqDisposeFn = unsafe extern "C" fn(*mut libc::c_void, u8) -> i32;

            static mut AQ_ENQUEUE_PTR: Option<AqEnqueueFn> = None;
            unsafe extern "C" fn aq_callback(
                user_data: *mut libc::c_void,
                queue: *mut libc::c_void,
                buf: *mut AudioQueueBuffer,
            ) {
                if user_data.is_null() || buf.is_null() {
                    return;
                }
                let ring = &*(user_data as *const std::sync::Mutex<PcmRingBuffer>);
                let cap = (*buf).audio_data_bytes_capacity as usize;
                let dst = std::slice::from_raw_parts_mut((*buf).audio_data, cap);
                let n = if let Ok(mut g) = ring.lock() {
                    g.pop_bytes(dst)
                } else {
                    0
                };
                if n < cap {
                    dst[n..cap].fill(0);
                }
                (*buf).audio_data_byte_size = cap as u32;
                if let Some(enq) = AQ_ENQUEUE_PTR {
                    let _ = enq(queue, buf, 0, std::ptr::null());
                }
            }

            unsafe {
                let lib = libc::dlopen(
                    c"/System/Library/Frameworks/AudioToolbox.framework/AudioToolbox".as_ptr(),
                    libc::RTLD_LAZY,
                );
                if lib.is_null() {
                    return None;
                }
                let sym_new = libc::dlsym(lib, c"AudioQueueNewOutput".as_ptr());
                let sym_alloc = libc::dlsym(lib, c"AudioQueueAllocateBuffer".as_ptr());
                let sym_enq = libc::dlsym(lib, c"AudioQueueEnqueueBuffer".as_ptr());
                let sym_start = libc::dlsym(lib, c"AudioQueueStart".as_ptr());
                let sym_disp = libc::dlsym(lib, c"AudioQueueDispose".as_ptr());
                if sym_new.is_null()
                    || sym_alloc.is_null()
                    || sym_enq.is_null()
                    || sym_start.is_null()
                    || sym_disp.is_null()
                {
                    return None;
                }
                let new_fn: AqNewOutputFn = std::mem::transmute(sym_new);
                let alloc_fn: AqAllocBufFn = std::mem::transmute(sym_alloc);
                let enq_fn: AqEnqueueFn = std::mem::transmute(sym_enq);
                let start_fn: AqStartFn = std::mem::transmute(sym_start);
                let dispose_fn: AqDisposeFn = std::mem::transmute(sym_disp);
                AQ_ENQUEUE_PTR = Some(enq_fn);

                let asbd = AudioStreamBasicDescription {
                    sample_rate: 48_000.0,
                    format_id: u32::from_be_bytes(*b"lpcm"),
                    format_flags: 12,
                    bytes_per_packet: 4,
                    frames_per_packet: 1,
                    bytes_per_frame: 4,
                    channels_per_frame: 2,
                    bits_per_channel: 16,
                    reserved: 0,
                };
                let ring =
                    std::sync::Arc::new(std::sync::Mutex::new(PcmRingBuffer::new(48_000 * 4)));
                let ring_ptr = std::sync::Arc::as_ptr(&ring) as *mut libc::c_void;
                let mut queue: *mut libc::c_void = std::ptr::null_mut();
                if new_fn(
                    &asbd,
                    aq_callback,
                    ring_ptr,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                    &mut queue,
                ) != 0
                    || queue.is_null()
                {
                    return None;
                }
                for _ in 0..3 {
                    let mut abuf: *mut AudioQueueBuffer = std::ptr::null_mut();
                    if alloc_fn(queue, 8192, &mut abuf) == 0 && !abuf.is_null() {
                        std::ptr::write_bytes((*abuf).audio_data, 0, 8192);
                        (*abuf).audio_data_byte_size = 8192;
                        let _ = enq_fn(queue, abuf, 0, std::ptr::null());
                    }
                }
                if start_fn(queue, std::ptr::null()) != 0 {
                    dispose_fn(queue, 1);
                    return None;
                }
                Some(Self {
                    inner: CoreAudioHandle {
                        queue,
                        ring,
                        dispose_fn,
                    },
                })
            }
        }
        #[cfg(target_os = "windows")]
        {
            let _ = app_name;
            #[repr(C)]
            struct WaveFormatEx {
                w_format_tag: u16,
                n_channels: u16,
                n_samples_per_sec: u32,
                n_avg_bytes_per_sec: u32,
                n_block_align: u16,
                w_bits_per_sample: u16,
                cb_size: u16,
            }
            extern "system" {
                fn waveOutOpen(
                    phwo: *mut *mut libc::c_void,
                    u_device_id: u32,
                    pwfx: *const WaveFormatEx,
                    dw_callback: usize,
                    dw_instance: usize,
                    fdw_open: u32,
                ) -> u32;
            }
            let fmt = WaveFormatEx {
                w_format_tag: 1,
                n_channels: 2,
                n_samples_per_sec: 48_000,
                n_avg_bytes_per_sec: 48_000 * 4,
                n_block_align: 4,
                w_bits_per_sample: 16,
                cb_size: 0,
            };
            let mut h_wave_out: *mut libc::c_void = std::ptr::null_mut();
            let rc = unsafe { waveOutOpen(&mut h_wave_out, u32::MAX, &fmt, 0, 0, 0) };
            if rc == 0 && !h_wave_out.is_null() {
                Some(Self {
                    inner: WindowsAudioHandle { h_wave_out },
                })
            } else {
                None
            }
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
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
        match &self.inner {
            LinuxAudioBackend::Pulse(p) => {
                let mut err: libc::c_int = 0;
                let rc = unsafe {
                    (p.write_fn)(
                        p.pa,
                        pcm_bytes.as_ptr() as *const libc::c_void,
                        pcm_bytes.len(),
                        &mut err,
                    )
                };
                rc >= 0
            }
            LinuxAudioBackend::Alsa(a) => {
                let frames = (pcm_bytes.len() / 4) as libc::c_ulong;
                let rc = unsafe {
                    (a.writei_fn)(a.pcm, pcm_bytes.as_ptr() as *const libc::c_void, frames)
                };
                if rc < 0 {
                    unsafe {
                        let _ = (a.prepare_fn)(a.pcm);
                    }
                    false
                } else {
                    true
                }
            }
        }
        #[cfg(target_os = "macos")]
        {
            if let Ok(mut g) = self.inner.ring.lock() {
                g.push_bytes(pcm_bytes);
                true
            } else {
                false
            }
        }
        #[cfg(target_os = "windows")]
        {
            #[repr(C)]
            struct WaveHdr {
                lp_data: *mut u8,
                dw_buffer_length: u32,
                dw_bytes_recorded: u32,
                dw_user: usize,
                dw_flags: u32,
                dw_loops: u32,
                lp_next: *mut WaveHdr,
                reserved: usize,
            }
            extern "system" {
                fn waveOutPrepareHeader(
                    hwo: *mut libc::c_void,
                    pwh: *mut WaveHdr,
                    cbwh: u32,
                ) -> u32;
                fn waveOutWrite(hwo: *mut libc::c_void, pwh: *mut WaveHdr, cbwh: u32) -> u32;
                fn waveOutUnprepareHeader(
                    hwo: *mut libc::c_void,
                    pwh: *mut WaveHdr,
                    cbwh: u32,
                ) -> u32;
            }
            let mut copy = pcm_bytes.to_vec();
            let mut hdr = WaveHdr {
                lp_data: copy.as_mut_ptr(),
                dw_buffer_length: copy.len() as u32,
                dw_bytes_recorded: 0,
                dw_user: 0,
                dw_flags: 0,
                dw_loops: 0,
                lp_next: std::ptr::null_mut(),
                reserved: 0,
            };
            unsafe {
                let sz = std::mem::size_of::<WaveHdr>() as u32;
                if waveOutPrepareHeader(self.inner.h_wave_out, &mut hdr, sz) != 0 {
                    return false;
                }
                let rc = waveOutWrite(self.inner.h_wave_out, &mut hdr, sz);
                let _ = waveOutUnprepareHeader(self.inner.h_wave_out, &mut hdr, sz);
                rc == 0
            }
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            let _ = pcm_bytes;
            false
        }
    }

    /// Drains any buffered audio samples before closing.
    pub fn drain(&self) {
        #[cfg(target_os = "linux")]
        match &self.inner {
            LinuxAudioBackend::Pulse(p) => unsafe {
                let mut err: libc::c_int = 0;
                let _ = (p.drain_fn)(p.pa, &mut err);
            },
            LinuxAudioBackend::Alsa(a) => unsafe {
                let _ = (a.drain_fn)(a.pcm);
            },
        }
    }
}

/// Lock-guarded PCM byte ring buffer for OS audio callbacks and master clock tracking.
#[derive(Debug, Clone)]
pub struct PcmRingBuffer {
    buf: Vec<u8>,
    read_pos: usize,
    write_pos: usize,
    len: usize,
    pub total_written_bytes: u64,
    pub total_played_bytes: u64,
}

impl PcmRingBuffer {
    pub fn new(capacity_bytes: usize) -> Self {
        let cap = capacity_bytes.max(4096);
        Self {
            buf: vec![0u8; cap],
            read_pos: 0,
            write_pos: 0,
            len: 0,
            total_written_bytes: 0,
            total_played_bytes: 0,
        }
    }

    pub fn push_bytes(&mut self, data: &[u8]) -> usize {
        let cap = self.buf.len();
        let avail = cap.saturating_sub(self.len);
        let n = data.len().min(avail);
        for &b in &data[..n] {
            self.buf[self.write_pos] = b;
            self.write_pos = (self.write_pos + 1) % cap;
        }
        self.len += n;
        self.total_written_bytes += n as u64;
        n
    }

    pub fn pop_bytes(&mut self, dst: &mut [u8]) -> usize {
        let cap = self.buf.len();
        let n = dst.len().min(self.len);
        for out in &mut dst[..n] {
            *out = self.buf[self.read_pos];
            self.read_pos = (self.read_pos + 1) % cap;
        }
        self.len -= n;
        self.total_played_bytes += n as u64;
        n
    }

    pub fn buffered_bytes(&self) -> usize {
        self.len
    }
}

/// A/V synchronization decision for the video presentation loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvSyncDecision {
    Present,
    Drop,
    Duplicate,
}

/// Sample-accurate master audio clock (48 kHz stereo S16LE = 192,000 bytes/sec).
#[derive(Debug, Clone, Copy)]
pub struct MasterAudioClock {
    pub sample_rate: u32,
    pub channels: u16,
    pub played_frames: u64,
}

impl Default for MasterAudioClock {
    fn default() -> Self {
        Self::new(48_000, 2)
    }
}

impl MasterAudioClock {
    pub fn new(sample_rate: u32, channels: u16) -> Self {
        Self {
            sample_rate: sample_rate.max(1),
            channels: channels.max(1),
            played_frames: 0,
        }
    }

    pub fn advance_bytes(&mut self, bytes_played: usize) {
        let bpf = (self.channels as usize) * 2;
        self.played_frames += (bytes_played / bpf.max(2)) as u64;
    }

    pub fn audio_pts_ms(&self) -> u64 {
        (self.played_frames * 1000) / (self.sample_rate as u64)
    }

    /// Evaluates whether a decoded video frame at `video_pts_ms` should be presented,
    /// dropped (late > 40 ms), or duplicated/held (early > 20 ms).
    pub fn sync_video_frame(&self, video_pts_ms: u64) -> AvSyncDecision {
        let audio_ms = self.audio_pts_ms();
        let diff = video_pts_ms as i64 - audio_ms as i64;
        if diff < -40 {
            AvSyncDecision::Drop
        } else if diff > 20 {
            AvSyncDecision::Duplicate
        } else {
            AvSyncDecision::Present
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
