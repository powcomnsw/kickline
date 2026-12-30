//! How fast it all goes: the picture, the lights, the sound that comes in.

use crate::log;
use std::time::Duration;

/// Rolling performance and audio-health numbers, updated every frame.
#[derive(Default)]
pub struct Metrics {
    pub frame_ms: std::collections::VecDeque<f32>,
    pub render_ms: f32,
    pub dmx_ms: f32,
    pub audio_cb_per_sec: f64,
    pub audio_peak: f32,
    pub audio_secs_since_sound: Option<f64>,
    pub audio_errors_seen: u64,
    last_audio_sample: Option<(std::time::Instant, u64)>,
    pub hits_at_start: [u64; 3],
    pub audio_started: Option<std::time::Instant>,
    /// Engine send intervals (ms).
    pub output_ms: std::collections::VecDeque<f32>,
    /// Detected hit -> DMX packet sent (ms), smoothed.
    hit_ms: f32,
    hit_count: u64,
    pub input_latency_ms: f32,
}

impl Metrics {
    pub fn frame(&mut self, dt_ms: f32) {
        if self.frame_ms.len() >= 600 {
            self.frame_ms.pop_front();
        }
        self.frame_ms.push_back(dt_ms);
    }

    pub fn output_tick(&mut self, dt_ms: f32) {
        if self.output_ms.len() >= 400 {
            self.output_ms.pop_front();
        }
        self.output_ms.push_back(dt_ms);
    }

    /// Packets per second actually achieved.
    pub fn output_hz(&self) -> f32 {
        if self.output_ms.is_empty() {
            return 0.0;
        }
        let avg = self.output_ms.iter().sum::<f32>() / self.output_ms.len() as f32;
        if avg > 0.0 {
            1000.0 / avg
        } else {
            0.0
        }
    }

    pub fn note_hit_latency(&mut self, ms: f32, _early_send: bool) {
        self.hit_count += 1;
        if self.hit_count == 1 {
            self.hit_ms = ms;
        } else {
            self.hit_ms += (ms - self.hit_ms) * 0.2;
        }
    }

    /// (smoothed ms from hit detection to DMX sent, number of hits measured)
    pub fn hit_latency(&self) -> (f32, u64) {
        (self.hit_ms, self.hit_count)
    }

    pub fn reset_audio(&mut self) {
        self.hit_ms = 0.0;
        self.hit_count = 0;
        self.input_latency_ms = 0.0;
        self.last_audio_sample = None;
        self.audio_errors_seen = 0;
    }

    pub fn smooth(v: &mut f32, x: f32) {
        *v += (x - *v) * 0.05;
    }

    pub fn frame_stats(&self) -> (f32, f32, f32) {
        Self::stats(&self.frame_ms)
    }

    fn stats(src: &std::collections::VecDeque<f32>) -> (f32, f32, f32) {
        if src.is_empty() {
            return (0.0, 0.0, 0.0);
        }
        let mut v: Vec<f32> = src.iter().copied().collect();
        v.sort_by(|a, b| a.total_cmp(b));
        let avg = v.iter().sum::<f32>() / v.len() as f32;
        let p95 = v[(v.len() as f32 * 0.95) as usize - usize::from(v.len() > 1)];
        (avg, p95, *v.last().unwrap())
    }

    /// Once per second: callback rate and peak of the live input.
    pub fn sample_audio(&mut self, input: Option<&lumen_audio::AudioFeed>) {
        let Some(input) = input else {
            self.last_audio_sample = None;
            self.audio_cb_per_sec = 0.0;
            self.audio_secs_since_sound = None;
            return;
        };
        let now = std::time::Instant::now();
        let cbs = input
            .health
            .callbacks
            .load(std::sync::atomic::Ordering::Relaxed);
        match self.last_audio_sample {
            Some((t, prev)) if now.duration_since(t) >= Duration::from_secs(1) => {
                self.audio_cb_per_sec = (cbs - prev) as f64 / now.duration_since(t).as_secs_f64();
                self.audio_peak = input.health.take_peak();
                let last = input
                    .health
                    .last_sound_ms
                    .load(std::sync::atomic::Ordering::Relaxed);
                let age = input.started.elapsed().as_secs_f64() - last as f64 / 1000.0;
                self.audio_secs_since_sound = Some(if last == 0 {
                    input.started.elapsed().as_secs_f64()
                } else {
                    age
                });
                self.last_audio_sample = Some((now, cbs));
                self.input_latency_ms = input
                    .health
                    .input_latency_us
                    .load(std::sync::atomic::Ordering::Relaxed)
                    as f32
                    / 1000.0;
                let errs = input
                    .health
                    .errors
                    .load(std::sync::atomic::Ordering::Relaxed);
                if errs > self.audio_errors_seen {
                    let msg = input
                        .health
                        .last_error
                        .lock()
                        .ok()
                        .and_then(|e| e.clone())
                        .unwrap_or_default();
                    log::warn("audio", format!("stream error ({} total): {msg}", errs));
                    self.audio_errors_seen = errs;
                }
            }
            None => self.last_audio_sample = Some((now, cbs)),
            _ => {}
        }
    }
}
