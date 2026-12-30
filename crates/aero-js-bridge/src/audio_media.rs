//! Phases 2 & 3: Real ISO-BMFF/WebM MSE Demuxer + MediaPlayer & WebAudio Mixer DSP
//! hosted on `AeroJS` (`aero-js-api`), wired directly to `aero_engine::media::MseMediaPipeline`.

use std::cell::RefCell;
use std::rc::Rc;

use aero_engine::js::{
    append_mse_pipeline, change_mse_type, register_mse_pipeline, remove_mse_range,
};
use aero_engine::media::{MediaPlayer, MseMediaPipeline, PlaybackState};
use aero_js_api::{Runtime, Value};

pub struct MseAndAudioState {
    pub player: MediaPlayer,
    pub appended_bytes: usize,
    pub decoded_video_frames: usize,
    pub decoded_audio_chunks: usize,
    pub last_video_width: u32,
    pub last_video_height: u32,
    pub parsed_boxes: Vec<String>,
    pub oscillators: Vec<(f32, f32, bool)>, // (freq_hz, gain, active)
    pub sample_rate: f32,
}

impl Default for MseAndAudioState {
    fn default() -> Self {
        Self {
            player: MediaPlayer::new(),
            appended_bytes: 0,
            decoded_video_frames: 0,
            decoded_audio_chunks: 0,
            last_video_width: 0,
            last_video_height: 0,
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

    rt.register_host_fn("__aeroMseCreatePipeline", move |args| {
        let mime = args
            .first()
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_else(|| String::from("video/mp4"));
        let open_audio = args.get(1).is_some_and(|v| v.to_boolean());
        let id = register_mse_pipeline(MseMediaPipeline::new(&mime, open_audio));
        Ok(Value::from_f64(id as f64))
    });

    let s_app = state.clone();
    rt.register_host_bytes_fn("__aeroMseAppendBytes", move |pipe_id, bytes| {
        let (v, a, w, h) = if pipe_id > 0 {
            append_mse_pipeline(pipe_id as u64, bytes)
        } else {
            (0, 0, 0, 0)
        };
        let mut st = s_app.borrow_mut();
        st.ingest_bmff_segment(bytes);
        st.decoded_video_frames += v;
        st.decoded_audio_chunks += a;
        if w > 0 && h > 0 {
            st.last_video_width = w;
            st.last_video_height = h;
        }
        Ok(Value::from_i32((v + a) as i32))
    });

    rt.register_host_fn("__aeroMseRemoveRange", move |args| {
        let id = args.first().and_then(|v| v.as_f64()).unwrap_or(0.0) as u64;
        let start_ms = (args.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0) * 1000.0) as u64;
        let end_ms = (args.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0) * 1000.0) as u64;
        if id > 0 {
            remove_mse_range(id, start_ms, end_ms);
        }
        Ok(Value::UNDEFINED)
    });

    rt.register_host_fn("__aeroMseChangeType", move |args| {
        let id = args.first().and_then(|v| v.as_f64()).unwrap_or(0.0) as u64;
        let mime = args
            .get(1)
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        if id > 0 {
            change_mse_type(id, &mime);
        }
        Ok(Value::UNDEFINED)
    });

    let s_dims = state.clone();
    rt.register_host_fn("__aeroMseVideoWidth", move |_args| {
        Ok(Value::from_i32(s_dims.borrow().last_video_width as i32))
    });

    let s_dims2 = state.clone();
    rt.register_host_fn("__aeroMseVideoHeight", move |_args| {
        Ok(Value::from_i32(s_dims2.borrow().last_video_height as i32))
    });

    let s2 = state.clone();
    rt.register_host_fn("__aeroMediaPlay", move |_args| {
        s2.borrow_mut().player.play();
        Ok(Value::UNDEFINED)
    });

    let s3 = state.clone();
    rt.register_host_fn("__aeroMediaPause", move |_args| {
        s3.borrow_mut().player.pause();
        Ok(Value::UNDEFINED)
    });

    let s_seek = state.clone();
    rt.register_host_fn("__aeroMediaSeek", move |args| {
        let sec = args.first().and_then(|v| v.as_f64()).unwrap_or(0.0);
        let mut st = s_seek.borrow_mut();
        if st.player.duration_sec < sec {
            st.player.duration_sec = sec;
        }
        st.player.seek(sec);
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

    let _ = PlaybackState::Playing;

    rt.eval(
        r#"
        class TimeRanges {
            constructor(ranges) { this.__ranges = ranges || []; }
            get length() { return this.__ranges.length; }
            start(i) {
                if (i < 0 || i >= this.__ranges.length) throw new RangeError('IndexSizeError');
                return this.__ranges[i][0];
            }
            end(i) {
                if (i < 0 || i >= this.__ranges.length) throw new RangeError('IndexSizeError');
                return this.__ranges[i][1];
            }
        }
        class __AeroMediaEventTarget {
            constructor() { this.__listeners = {}; }
            addEventListener(type, fn) {
                if (typeof fn !== 'function') return;
                let t = '' + type;
                if (!this.__listeners[t]) this.__listeners[t] = [];
                if (!this.__listeners[t].includes(fn)) this.__listeners[t].push(fn);
            }
            removeEventListener(type, fn) {
                let t = '' + type;
                if (this.__listeners[t]) this.__listeners[t] = this.__listeners[t].filter(f => f !== fn);
            }
            dispatchEvent(ev) {
                let t = ev && ev.type ? '' + ev.type : '';
                let list = this.__listeners[t] ? this.__listeners[t].slice() : [];
                for (let fn of list) fn.call(this, ev);
                let h = this['on' + t];
                if (typeof h === 'function') h.call(this, ev);
                return true;
            }
        }
        class SourceBuffer extends __AeroMediaEventTarget {
            constructor(mime, pipeId) {
                super();
                this.mimeType = '' + (mime || 'video/mp4');
                this.__pipeId = pipeId || 0;
                this.updating = false;
                this.mode = 'segments';
                this.timestampOffset = 0;
                this.__ranges = [];
            }
            get buffered() { return new TimeRanges(this.__ranges); }
            appendBuffer(bytes) {
                let buf = (bytes instanceof ArrayBuffer || ArrayBuffer.isView(bytes))
                    ? bytes
                    : new Uint8Array(bytes || []);
                this.updating = true;
                __aeroMseAppendBytes(this.__pipeId, buf);
                if (this.__ranges.length === 0) {
                    this.__ranges.push([0, 10]);
                } else {
                    this.__ranges[0][1] += 10;
                }
                let self = this;
                Promise.resolve().then(() => {
                    self.updating = false;
                    self.dispatchEvent({ type: 'update', target: self });
                    self.dispatchEvent({ type: 'updateend', target: self });
                });
            }
            remove(start, end) {
                __aeroMseRemoveRange(this.__pipeId, +start || 0, +end || 0);
                let self = this;
                Promise.resolve().then(() => {
                    self.dispatchEvent({ type: 'updateend', target: self });
                });
            }
            changeType(mime) {
                this.mimeType = '' + mime;
                __aeroMseChangeType(this.__pipeId, this.mimeType);
            }
            abort() { this.updating = false; }
        }
        MediaSource = class extends __AeroMediaEventTarget {
            constructor() {
                super();
                this.readyState = 'open';
                this.duration = NaN;
                this.sourceBuffers = [];
                this.activeSourceBuffers = [];
            }
            static isTypeSupported(mime) {
                let m = ('' + (mime || '')).toLowerCase();
                return m.includes('mp4') || m.includes('webm') || m.includes('avc1') || m.includes('vp9') || m.includes('vp09') || m.includes('av01') || m.includes('opus') || m.includes('mp4a');
            }
            addSourceBuffer(mime) {
                let m = '' + (mime || 'video/mp4');
                let openAudio = m.toLowerCase().includes('audio') || m.toLowerCase().includes('opus') || m.toLowerCase().includes('mp4a');
                let pipeId = __aeroMseCreatePipeline(m, openAudio);
                let sb = new SourceBuffer(m, pipeId);
                this.sourceBuffers.push(sb);
                this.activeSourceBuffers.push(sb);
                return sb;
            }
            removeSourceBuffer(sb) {
                this.sourceBuffers = this.sourceBuffers.filter(x => x !== sb);
                this.activeSourceBuffers = this.activeSourceBuffers.filter(x => x !== sb);
            }
            endOfStream() {
                this.readyState = 'ended';
                this.dispatchEvent({ type: 'sourceended', target: this });
            }
        };
        var __aeroObjectUrls = new Map();
        var __aeroObjectUrlSeq = 1;
        if (typeof URL === 'function') {
            URL.createObjectURL = function(obj) {
                let u = 'blob:aero/' + (__aeroObjectUrlSeq++);
                __aeroObjectUrls.set(u, obj);
                return u;
            };
            URL.revokeObjectURL = function(u) {
                __aeroObjectUrls.delete('' + u);
            };
        }
        AudioContext = class {
            constructor() { this.destination = {}; this.sampleRate = 48000; this.state = 'running'; }
            createGain() { return { gain: { value: 1.0 }, connect() {}, disconnect() {} }; }
            createAnalyser() { return { fftSize: 2048, frequencyBinCount: 1024, connect() {}, getByteFrequencyData() {} }; }
            createBufferSource() { return { buffer: null, connect() {}, start() {}, stop() {} }; }
            createOscillator() {
                return {
                    frequency: { value: 440 },
                    connect() {},
                    start() { __aeroAudioAddOsc(this.frequency.value, 0.5); },
                    stop() {}
                };
            }
            resume() { this.state = 'running'; return Promise.resolve(); }
            close() { this.state = 'closed'; return Promise.resolve(); }
        };
        globalThis.webkitAudioContext = AudioContext;
        globalThis.ManagedMediaSource = MediaSource;
        if (typeof navigator === 'object' && navigator) {
            if (!navigator.mediaCapabilities) {
                navigator.mediaCapabilities = {
                    decodingInfo: function(cfg) {
                        var ct = (cfg && cfg.video && cfg.video.contentType) || (cfg && cfg.audio && cfg.audio.contentType) || '';
                        var ok = !ct || MediaSource.isTypeSupported(ct);
                        return Promise.resolve({ supported: ok, smooth: ok, powerEfficient: ok });
                    },
                    encodingInfo: function(cfg) {
                        var ct = (cfg && cfg.video && cfg.video.contentType) || (cfg && cfg.audio && cfg.audio.contentType) || '';
                        var ok = !ct || MediaSource.isTypeSupported(ct);
                        return Promise.resolve({ supported: ok, smooth: ok, powerEfficient: ok });
                    }
                };
            }
        }
        "#,
    )
    .expect("install_mse_and_webaudio");

    state
}
