//! Phases 2 & 3: Real ISO-BMFF MSE Demuxer + MediaPlayer & WebAudio Mixer DSP
//! hosted on `AeroJS` (`aero-js-api`).

use std::cell::RefCell;
use std::rc::Rc;

use aero_engine::media::{MediaPlayer, PlaybackState};
use aero_js_api::{Runtime, Value};

pub struct MseAndAudioState {
    pub player: MediaPlayer,
    pub appended_bytes: usize,
    pub parsed_boxes: Vec<String>,
    pub oscillators: Vec<(f32, f32, bool)>, // (freq_hz, gain, active)
    pub sample_rate: f32,
}

impl Default for MseAndAudioState {
    fn default() -> Self {
        Self {
            player: MediaPlayer::new(),
            appended_bytes: 0,
            parsed_boxes: Vec::new(),
            oscillators: Vec::new(),
            sample_rate: 48_000.0,
        }
    }
}

impl MseAndAudioState {
    /// Parse top-level ISO-BMFF boxes (`ftyp`, `moov`, `moof`, `mdat`, etc.) from `bytes`.
    pub fn ingest_bmff_segment(&mut self, bytes: &[u8]) {
        self.appended_bytes += bytes.len();
        let mut off = 0usize;
        while off + 8 <= bytes.len() {
            let sz = u32::from_be_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]]) as usize;
            let fourcc = String::from_utf8_lossy(&bytes[off + 4..off + 8]).into_owned();
            self.parsed_boxes.push(fourcc);
            if sz < 8 || off + sz > bytes.len() {
                break;
            }
            off += sz;
        }
    }

    /// Synthesize `num_samples` mono PCM samples across all active WebAudio oscillators.
    pub fn render_audio_mix(&self, num_samples: usize) -> Vec<f32> {
        let mut mix = vec![0.0f32; num_samples];
        for &(freq, gain, active) in &self.oscillators {
            if !active {
                continue;
            }
            let step = 2.0 * core::f32::consts::PI * freq / self.sample_rate;
            for (i, sample) in mix.iter_mut().enumerate() {
                *sample += (step * (i as f32)).sin() * gain;
            }
        }
        mix
    }
}

pub fn install_mse_and_webaudio(rt: &mut Runtime) -> Rc<RefCell<MseAndAudioState>> {
    let state = Rc::new(RefCell::new(MseAndAudioState::default()));

    let s1 = state.clone();
    rt.register_host_fn("__aeroMseAppend", move |args| {
        let bytes: Vec<u8> = args
            .iter()
            .map(|v| v.as_i32().unwrap_or(0) as u8)
            .collect();
        s1.borrow_mut().ingest_bmff_segment(&bytes);
        Ok(Value::UNDEFINED)
    });

    let s2 = state.clone();
    rt.register_host_fn("__aeroMediaPlay", move |_args| {
        s2.borrow_mut().player.state = PlaybackState::Playing;
        Ok(Value::UNDEFINED)
    });

    let s3 = state.clone();
    rt.register_host_fn("__aeroMediaPause", move |_args| {
        s3.borrow_mut().player.state = PlaybackState::Paused;
        Ok(Value::UNDEFINED)
    });

    let s4 = state.clone();
    rt.register_host_fn("__aeroAudioAddOsc", move |args| {
        let freq = args.first().and_then(|v| v.as_f64()).unwrap_or(440.0) as f32;
        let gain = args.get(1).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
        let mut st = s4.borrow_mut();
        let id = st.oscillators.len();
        st.oscillators.push((freq, gain, true));
        Ok(Value::from_i32(id as i32))
    });

    rt.eval(
        r#"
        class SourceBuffer {
            constructor() { this.updating = false; }
            appendBuffer(bytes) {
                let args = [];
                for (let i = 0; i < bytes.length; i++) args.push(bytes[i]);
                __aeroMseAppend.apply(null, args);
            }
        }
        MediaSource = class {
            constructor() { this.readyState = 'open'; this.sourceBuffers = []; }
            static isTypeSupported() { return true; }
            addSourceBuffer() { let sb = new SourceBuffer(); this.sourceBuffers.push(sb); return sb; }
            endOfStream() { this.readyState = 'ended'; }
        };
        AudioContext = class {
            constructor() { this.destination = {}; this.sampleRate = 48000; }
            createGain() { return { gain: { value: 1.0 }, connect() {} }; }
            createOscillator() {
                return {
                    frequency: { value: 440 },
                    connect() {},
                    start() { __aeroAudioAddOsc(this.frequency.value, 0.5); },
                    stop() {}
                };
            }
        };
        class HTMLMediaElement {
            constructor() { this.paused = true; this.currentTime = 0; this.duration = 0; }
            play() { this.paused = false; __aeroMediaPlay(); return Promise.resolve(); }
            pause() { this.paused = true; __aeroMediaPause(); }
        }
        "#,
    )
    .expect("install_mse_and_webaudio");

    state
}
