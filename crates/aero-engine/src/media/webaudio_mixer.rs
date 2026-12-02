//! # Continuous Web Audio Mixer, BiquadFilter, & Analyser Engine
//!
//! Provides a real background 48 kHz stereo audio mixer thread feeding [`DirectAudioSink`],
//! supporting scheduled `AudioBufferSourceNode` playback (`when`, `offset`, `duration`, `loop`),
//! 2nd-order IIR [`BiquadFilterState`] DSP, and [`AnalyserState`] time/frequency-domain analysis.

use std::collections::VecDeque;
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use super::DirectAudioSink;

pub const SAMPLE_RATE: f32 = 48_000.0;
const BLOCK_FRAMES: usize = 480; // 10 ms @ 48 kHz

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BiquadFilterType {
    Lowpass,
    Highpass,
    Bandpass,
    Notch,
    Allpass,
    Lowshelf,
    Highshelf,
    Peaking,
}

impl BiquadFilterType {
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "highpass" => Self::Highpass,
            "bandpass" => Self::Bandpass,
            "notch" => Self::Notch,
            "allpass" => Self::Allpass,
            "lowshelf" => Self::Lowshelf,
            "highshelf" => Self::Highshelf,
            "peaking" => Self::Peaking,
            _ => Self::Lowpass,
        }
    }
}

/// Stereo 2nd-order IIR biquad filter (RBJ Audio EQ Cookbook).
#[derive(Debug, Clone)]
pub struct BiquadFilterState {
    pub kind: BiquadFilterType,
    pub frequency: f32,
    pub q: f32,
    pub gain_db: f32,
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: [f32; 2],
    x2: [f32; 2],
    y1: [f32; 2],
    y2: [f32; 2],
}

impl BiquadFilterState {
    pub fn new(kind: BiquadFilterType, frequency: f32, q: f32, gain_db: f32) -> Self {
        let mut s = Self {
            kind,
            frequency,
            q,
            gain_db,
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            x1: [0.0; 2],
            x2: [0.0; 2],
            y1: [0.0; 2],
            y2: [0.0; 2],
        };
        s.recompute();
        s
    }

    pub fn recompute(&mut self) {
        let f0 = self.frequency.clamp(10.0, SAMPLE_RATE * 0.45);
        let q = self.q.max(0.001);
        let w0 = 2.0 * PI * f0 / SAMPLE_RATE;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q);
        let a_lin = 10.0f32.powf(self.gain_db / 40.0);

        let (b0, b1, b2, a0, a1, a2) = match self.kind {
            BiquadFilterType::Lowpass => (
                (1.0 - cos_w0) * 0.5,
                1.0 - cos_w0,
                (1.0 - cos_w0) * 0.5,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            BiquadFilterType::Highpass => (
                (1.0 + cos_w0) * 0.5,
                -(1.0 + cos_w0),
                (1.0 + cos_w0) * 0.5,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            BiquadFilterType::Bandpass => (
                alpha,
                0.0,
                -alpha,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            BiquadFilterType::Notch => (
                1.0,
                -2.0 * cos_w0,
                1.0,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            BiquadFilterType::Allpass => (
                1.0 - alpha,
                -2.0 * cos_w0,
                1.0 + alpha,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            BiquadFilterType::Peaking => (
                1.0 + alpha * a_lin,
                -2.0 * cos_w0,
                1.0 - alpha * a_lin,
                1.0 + alpha / a_lin,
                -2.0 * cos_w0,
                1.0 - alpha / a_lin,
            ),
            BiquadFilterType::Lowshelf => {
                let s2a = 2.0 * a_lin.sqrt() * alpha;
                (
                    a_lin * ((a_lin + 1.0) - (a_lin - 1.0) * cos_w0 + s2a),
                    2.0 * a_lin * ((a_lin - 1.0) - (a_lin + 1.0) * cos_w0),
                    a_lin * ((a_lin + 1.0) - (a_lin - 1.0) * cos_w0 - s2a),
                    (a_lin + 1.0) + (a_lin - 1.0) * cos_w0 + s2a,
                    -2.0 * ((a_lin - 1.0) + (a_lin + 1.0) * cos_w0),
                    (a_lin + 1.0) + (a_lin - 1.0) * cos_w0 - s2a,
                )
            }
            BiquadFilterType::Highshelf => {
                let s2a = 2.0 * a_lin.sqrt() * alpha;
                (
                    a_lin * ((a_lin + 1.0) + (a_lin - 1.0) * cos_w0 + s2a),
                    -2.0 * a_lin * ((a_lin - 1.0) + (a_lin + 1.0) * cos_w0),
                    a_lin * ((a_lin + 1.0) + (a_lin - 1.0) * cos_w0 - s2a),
                    (a_lin + 1.0) - (a_lin - 1.0) * cos_w0 + s2a,
                    2.0 * ((a_lin - 1.0) - (a_lin + 1.0) * cos_w0),
                    (a_lin + 1.0) - (a_lin - 1.0) * cos_w0 - s2a,
                )
            }
        };

        let inv_a0 = 1.0 / a0.max(1e-9);
        self.b0 = b0 * inv_a0;
        self.b1 = b1 * inv_a0;
        self.b2 = b2 * inv_a0;
        self.a1 = a1 * inv_a0;
        self.a2 = a2 * inv_a0;
    }

    #[inline]
    pub fn process_sample(&mut self, ch: usize, x: f32) -> f32 {
        let c = ch.min(1);
        let y = self.b0 * x + self.b1 * self.x1[c] + self.b2 * self.x2[c]
            - self.a1 * self.y1[c]
            - self.a2 * self.y2[c];
        self.x2[c] = self.x1[c];
        self.x1[c] = x;
        self.y2[c] = self.y1[c];
        self.y1[c] = y;
        y
    }
}

/// Real-time audio analyser ring buffer supporting time-domain and DFT frequency-domain queries.
#[derive(Debug, Clone)]
pub struct AnalyserState {
    pub fft_size: usize,
    ring: VecDeque<f32>,
}

impl AnalyserState {
    pub fn new(fft_size: usize) -> Self {
        let sz = fft_size.clamp(32, 2048).next_power_of_two();
        Self {
            fft_size: sz,
            ring: VecDeque::from(vec![0.0; sz]),
        }
    }

    pub fn push_mono(&mut self, sample: f32) {
        if self.ring.len() >= self.fft_size {
            self.ring.pop_front();
        }
        self.ring.push_back(sample);
    }

    pub fn float_time_domain(&self) -> Vec<f32> {
        self.ring.iter().copied().collect()
    }

    pub fn byte_time_domain(&self) -> Vec<u8> {
        self.ring
            .iter()
            .map(|&s| ((s + 1.0) * 128.0).clamp(0.0, 255.0) as u8)
            .collect()
    }

    pub fn float_frequency_data(&self) -> Vec<f32> {
        let n = self.fft_size;
        let bins = n / 2;
        let samples: Vec<f32> = self.ring.iter().copied().collect();
        let mut out = Vec::with_capacity(bins);
        for k in 0..bins {
            let mut re = 0.0f32;
            let mut im = 0.0f32;
            let freq_step = 2.0 * PI * (k as f32) / (n as f32);
            for (i, &s) in samples.iter().enumerate() {
                // Hann window
                let w = 0.5 * (1.0 - (2.0 * PI * (i as f32) / ((n - 1).max(1) as f32)).cos());
                let angle = freq_step * (i as f32);
                re += s * w * angle.cos();
                im -= s * w * angle.sin();
            }
            let mag = (re * re + im * im).sqrt() / (n as f32).max(1.0);
            let db = if mag > 1e-7 { 20.0 * mag.log10() } else { -140.0 };
            out.push(db);
        }
        out
    }

    pub fn byte_frequency_data(&self, min_db: f32, max_db: f32) -> Vec<u8> {
        let span = (max_db - min_db).max(1.0);
        self.float_frequency_data()
            .into_iter()
            .map(|db| (((db - min_db) / span) * 255.0).clamp(0.0, 255.0) as u8)
            .collect()
    }
}

/// A scheduled Web Audio `AudioBufferSourceNode` voice.
#[derive(Debug, Clone)]
pub struct ScheduledVoice {
    pub id: u64,
    pub ch0: Vec<f32>,
    pub ch1: Vec<f32>,
    pub start_frame: u64,
    pub end_frame: Option<u64>,
    pub cursor: f64,
    pub rate: f64,
    pub loop_enabled: bool,
    pub loop_start: usize,
    pub loop_end: usize,
    pub gain: f32,
    pub filter: Option<BiquadFilterState>,
    pub stopped: bool,
}

struct MixerInner {
    voices: Vec<ScheduledVoice>,
    analyser: AnalyserState,
}

/// Continuous 48 kHz stereo Web Audio mixer with background playback thread.
pub struct WebAudioMixer {
    inner: Arc<Mutex<MixerInner>>,
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    current_frame: Arc<AtomicU64>,
    next_voice_id: AtomicU64,
}

impl WebAudioMixer {
    pub fn start(open_device: bool) -> Self {
        let inner = Arc::new(Mutex::new(MixerInner {
            voices: Vec::new(),
            analyser: AnalyserState::new(256),
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let paused = Arc::new(AtomicBool::new(false));
        let current_frame = Arc::new(AtomicU64::new(0));

        if open_device {
            let inner_bg = inner.clone();
            let stop_bg = stop.clone();
            let paused_bg = paused.clone();
            let frame_bg = current_frame.clone();
            std::thread::spawn(move || {
                let sink = DirectAudioSink::open_48khz_stereo_s16le("Aero WebAudio");
                while !stop_bg.load(Ordering::Relaxed) {
                    if !paused_bg.load(Ordering::Relaxed) {
                        let pcm = Self::render_block(&inner_bg, &frame_bg, BLOCK_FRAMES);
                        if let Some(ref s) = sink {
                            let _ = s.write_s16le(&pcm);
                        }
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            });
        }

        Self {
            inner,
            stop,
            paused,
            current_frame,
            next_voice_id: AtomicU64::new(1),
        }
    }

    pub fn current_time_sec(&self) -> f64 {
        self.current_frame.load(Ordering::Relaxed) as f64 / SAMPLE_RATE as f64
    }

    pub fn set_paused(&self, p: bool) {
        self.paused.store(p, Ordering::Relaxed);
    }

    pub fn schedule_voice(&self, mut voice: ScheduledVoice) -> u64 {
        let id = self.next_voice_id.fetch_add(1, Ordering::Relaxed);
        voice.id = id;
        if let Ok(mut g) = self.inner.lock() {
            g.voices.push(voice);
        }
        id
    }

    pub fn stop_voice(&self, voice_id: u64) {
        if let Ok(mut g) = self.inner.lock() {
            for v in &mut g.voices {
                if v.id == voice_id {
                    v.stopped = true;
                }
            }
        }
    }

    pub fn analyser_byte_time_domain(&self) -> Vec<u8> {
        self.inner
            .lock()
            .map(|g| g.analyser.byte_time_domain())
            .unwrap_or_default()
    }

    pub fn analyser_float_frequency(&self) -> Vec<f32> {
        self.inner
            .lock()
            .map(|g| g.analyser.float_frequency_data())
            .unwrap_or_default()
    }

    /// Deterministically renders `frames` samples (used by the background thread and unit tests).
    pub fn render_block_for_test(&self, frames: usize) -> Vec<u8> {
        Self::render_block(&self.inner, &self.current_frame, frames)
    }

    fn render_block(
        inner: &Arc<Mutex<MixerInner>>,
        current_frame: &Arc<AtomicU64>,
        frames: usize,
    ) -> Vec<u8> {
        let base_frame = current_frame.fetch_add(frames as u64, Ordering::Relaxed);
        let mut out = Vec::with_capacity(frames * 4);
        let Ok(mut guard) = inner.lock() else {
            return vec![0u8; frames * 4];
        };

        let mut mix_l = vec![0.0f32; frames];
        let mut mix_r = vec![0.0f32; frames];

        for v in &mut guard.voices {
            if v.stopped || v.ch0.is_empty() {
                continue;
            }
            let len = v.ch0.len();
            let loop_end = if v.loop_end > v.loop_start && v.loop_end <= len {
                v.loop_end
            } else {
                len
            };
            for i in 0..frames {
                let gf = base_frame + i as u64;
                if gf < v.start_frame {
                    continue;
                }
                if let Some(ef) = v.end_frame {
                    if gf >= ef {
                        v.stopped = true;
                        break;
                    }
                }
                let mut idx = v.cursor as usize;
                if idx >= loop_end {
                    if v.loop_enabled && loop_end > v.loop_start {
                        let span = (loop_end - v.loop_start) as f64;
                        v.cursor = v.loop_start as f64 + ((v.cursor - v.loop_start as f64) % span);
                        idx = v.cursor as usize;
                    } else {
                        v.stopped = true;
                        break;
                    }
                }
                let mut sl = v.ch0.get(idx).copied().unwrap_or(0.0) * v.gain;
                let mut sr = v.ch1.get(idx).copied().unwrap_or(sl) * v.gain;
                if let Some(ref mut filt) = v.filter {
                    sl = filt.process_sample(0, sl);
                    sr = filt.process_sample(1, sr);
                }
                mix_l[i] += sl;
                mix_r[i] += sr;
                v.cursor += v.rate.max(0.01);
            }
        }

        guard.voices.retain(|v| !v.stopped);

        for i in 0..frames {
            let l = mix_l[i].clamp(-1.0, 1.0);
            let r = mix_r[i].clamp(-1.0, 1.0);
            guard.analyser.push_mono((l + r) * 0.5);
            out.extend_from_slice(&((l * 32767.0) as i16).to_le_bytes());
            out.extend_from_slice(&((r * 32767.0) as i16).to_le_bytes());
        }
        out
    }
}

impl Drop for WebAudioMixer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
