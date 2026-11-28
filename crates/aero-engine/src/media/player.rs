//! # Aero Media Player State Machine
//!
//! Pure-Rust, `no_std + alloc` HTML5 `<video>` / `<audio>` playback controller.

#![allow(unused)]

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{
    borrow::ToOwned,
    string::String,
    vec::Vec,
};

use crate::media::image::ImageSurface;
use crate::media::streaming::{CaptionCue, MediaSourceBuffer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    Idle,
    Loading,
    Buffering,
    Playing,
    Paused,
    Ended,
    Error,
}

/// HTML5 `<video>` / `<audio>` playback engine.
#[derive(Debug, Clone)]
pub struct MediaPlayer {
    pub src: String,
    pub state: PlaybackState,
    pub current_time_sec: f64,
    pub duration_sec: f64,
    pub playback_rate: f64,
    pub volume: f32,
    pub muted: bool,
    pub loop_playback: bool,
    pub captions: Vec<CaptionCue>,
    pub source_buffers: Vec<MediaSourceBuffer>,
    pub current_frame: Option<ImageSurface>,
}

impl Default for MediaPlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl MediaPlayer {
    pub fn new() -> Self {
        MediaPlayer {
            src: String::new(),
            state: PlaybackState::Idle,
            current_time_sec: 0.0,
            duration_sec: 0.0,
            playback_rate: 1.0,
            volume: 1.0,
            muted: false,
            loop_playback: false,
            captions: Vec::new(),
            source_buffers: Vec::new(),
            current_frame: None,
        }
    }

    pub fn load(&mut self, src: &str, duration_sec: f64) {
        self.src = src.to_owned();
        self.duration_sec = duration_sec.max(0.0);
        self.current_time_sec = 0.0;
        self.state = PlaybackState::Paused;
    }

    pub fn play(&mut self) {
        if self.state != PlaybackState::Error && self.state != PlaybackState::Idle {
            if self.state == PlaybackState::Ended {
                self.current_time_sec = 0.0;
            }
            self.state = PlaybackState::Playing;
        }
    }

    pub fn pause(&mut self) {
        if self.state == PlaybackState::Playing || self.state == PlaybackState::Buffering {
            self.state = PlaybackState::Paused;
        }
    }

    pub fn seek(&mut self, time_sec: f64) {
        self.current_time_sec = time_sec.clamp(0.0, self.duration_sec.max(0.0));
        if self.duration_sec > 0.0 && self.current_time_sec >= self.duration_sec {
            self.state = PlaybackState::Ended;
        }
    }

    pub fn tick(&mut self, delta_sec: f64) {
        if self.state != PlaybackState::Playing {
            return;
        }
        self.current_time_sec += delta_sec * self.playback_rate;
        if self.duration_sec > 0.0 && self.current_time_sec >= self.duration_sec {
            if self.loop_playback {
                self.current_time_sec = 0.0;
            } else {
                self.current_time_sec = self.duration_sec;
                self.state = PlaybackState::Ended;
            }
        }
    }

    /// Returns the active subtitle/caption text at `current_time_sec`.
    pub fn active_caption(&self) -> Option<&str> {
        for cue in &self.captions {
            if self.current_time_sec >= cue.start_sec && self.current_time_sec <= cue.end_sec {
                return Some(&cue.text);
            }
        }
        None
    }
}
