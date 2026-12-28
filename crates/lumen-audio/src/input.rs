//! Live audio capture.
//!
//! Two kinds of source:
//! - **Devices** via cpal: audio interfaces, BlackHole, and on Windows the
//!   "(loopback)" of an output device.
//! - **Apps** (macOS 14.2+): capture rekordbox's own output directly with a
//!   Core Audio process tap. See [`crate::mac_tap`].
//!
//! Either way the engine gets an [`AudioFeed`] (thread-safe handles to the
//! analyser and health counters); the [`AudioInput`] that owns the actual
//! stream stays on the UI thread and stops the capture when dropped.

use crate::analyzer::{Analyzer, Wake};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use lumen_core::AudioBands;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Counters updated from the audio thread so the probe can tell whether
/// sound is really arriving (a stream can open fine and deliver silence,
/// e.g. when macOS permission was refused).
#[derive(Default)]
pub struct StreamHealth {
    pub callbacks: AtomicU64,
    pub frames: AtomicU64,
    /// Peak absolute sample since last read, stored as f32 bits.
    peak_bits: AtomicU32,
    /// Milliseconds since `started` of the last callback that contained non-zero audio.
    pub last_sound_ms: AtomicU64,
    /// The same of the last callback, or of the silence filled in since (`AudioFeed::fill_silence`).
    heard_to_ms: AtomicU64,
    filling: std::sync::atomic::AtomicBool,
    /// Time from capture to our callback, as reported by the driver (µs).
    pub input_latency_us: AtomicU64,
    pub errors: AtomicU64,
    pub last_error: Mutex<Option<String>>,
    /// The device went away (pulled out, switched off): nothing more comes of this stream.
    gone: std::sync::atomic::AtomicBool,
}

impl StreamHealth {
    pub(crate) fn note_peak(&self, p: f32) {
        let mut cur = self.peak_bits.load(Ordering::Relaxed);
        while p > f32::from_bits(cur) {
            match self.peak_bits.compare_exchange_weak(cur, p.to_bits(), Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => break,
                Err(c) => cur = c,
            }
        }
    }

    /// Peak since the last call, then reset.
    pub fn take_peak(&self) -> f32 {
        f32::from_bits(self.peak_bits.swap(0f32.to_bits(), Ordering::Relaxed))
    }

    pub(crate) fn note_error(&self, e: String) {
        self.errors.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut l) = self.last_error.lock() {
            *l = Some(e);
        }
    }

    /// An error from the running stream, and whether it was its last.
    fn note_stream_error(&self, e: &cpal::Error) {
        use cpal::ErrorKind::*;
        // (Late once, told the system chose another device, or not given the priority it asked for: it goes on.)
        if !matches!(e.kind(), Xrun | DeviceChanged | RealtimeDenied) {
            self.gone.store(true, Ordering::Relaxed);
        }
        self.note_error(e.to_string());
    }

    /// Book-keeping for one buffer of mono samples, then analyse it.
    pub(crate) fn deliver(&self, started: Instant, analyzer: &Mutex<Analyzer>, mono: &[f32]) {
        let peak = mono.iter().fold(0f32, |m, s| m.max(s.abs()));
        self.callbacks.fetch_add(1, Ordering::Relaxed);
        self.frames.fetch_add(mono.len() as u64, Ordering::Relaxed);
        self.note_peak(peak);
        self.filling.store(false, Ordering::Relaxed);
        self.heard_to_ms.store(started.elapsed().as_millis() as u64, Ordering::Relaxed);
        if peak > 1e-5 {
            self.last_sound_ms.store(started.elapsed().as_millis() as u64, Ordering::Relaxed);
        }
        if let Ok(mut a) = analyzer.lock() {
            a.process(mono);
        }
    }
}

/// Nothing arriving for this long is silence (sound comes some 100 times a second), and how much is filled in at a time.
const NOTHING_MS: u64 = 200;
const FILL_MS: u64 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedKind {
    /// An input device (interface, BlackHole...).
    Device,
    /// Recording what an output device plays (Windows WASAPI loopback).
    Loopback,
    /// Captured straight from an app's output (macOS process tap).
    App,
}

/// Everything the light engine needs from a running capture. Cheap to clone,
/// safe to send to another thread.
#[derive(Clone)]
pub struct AudioFeed {
    pub analyzer: Arc<Mutex<Analyzer>>,
    pub health: Arc<StreamHealth>,
    pub started: Instant,
    pub name: String,
    pub kind: FeedKind,
    pub sample_rate: u32,
    pub channels: u16,
    pub sample_format: String,
}

impl AudioFeed {
    pub(crate) fn new(name: String, kind: FeedKind, sample_rate: u32, channels: u16, sample_format: String, wake: Option<Arc<Wake>>) -> Self {
        let mut a = Analyzer::new(sample_rate as f32);
        a.wake = wake;
        AudioFeed {
            analyzer: Arc::new(Mutex::new(a)),
            health: Arc::new(StreamHealth::default()),
            started: Instant::now(),
            name,
            kind,
            sample_rate,
            channels,
            sample_format,
        }
    }

    /// A feed you push samples into yourself (tests, network audio, plug-ins).
    pub fn manual(name: &str, sample_rate: u32, wake: Option<Arc<Wake>>) -> Self {
        AudioFeed::new(name.into(), FeedKind::Device, sample_rate, 1, "f32".into(), wake)
    }

    /// Analyse a buffer of mono samples, as a live stream would.
    pub fn push(&self, mono: &[f32]) {
        self.health.deliver(self.started, &self.analyzer, mono);
    }

    /// With nothing arriving for a moment, what is heard is silence.
    ///
    /// Windows sends nothing at all of what a device plays while no program
    /// plays to it. The last sound was then held for good: on 26 December the
    /// music stopped and the lights went on with its drop for 16 minutes.
    pub fn fill_silence(&self) {
        let now = self.started.elapsed().as_millis() as u64;
        let since = now.saturating_sub(self.health.heard_to_ms.load(Ordering::Relaxed));
        // (Nothing yet: it hasn't begun.)
        if since < NOTHING_MS || self.health.callbacks.load(Ordering::Relaxed) == 0 {
            return;
        }
        self.health.heard_to_ms.store(now.saturating_sub(NOTHING_MS - FILL_MS), Ordering::Relaxed);
        let fill = if self.health.filling.swap(true, Ordering::Relaxed) { since.saturating_sub(NOTHING_MS - FILL_MS) } else { since };
        if let Ok(mut a) = self.analyzer.lock() {
            a.process(&vec![0.0; (fill.min(1000) * self.sample_rate as u64 / 1000) as usize]);
        }
    }

    /// The device it came from is no longer there.
    pub fn gone(&self) -> bool {
        self.health.gone.load(Ordering::Relaxed)
    }

    pub fn bands(&self) -> AudioBands {
        self.analyzer.lock().map(|a| a.bands()).unwrap_or_default()
    }

    pub fn label(&self) -> String {
        match self.kind {
            FeedKind::Device => self.name.clone(),
            FeedKind::Loopback => format!("{} (loopback)", self.name),
            FeedKind::App => format!("{} (direct)", self.name),
        }
    }
}

/// A running capture. Keep it alive on the UI thread; dropping it stops the audio.
pub struct AudioInput {
    pub feed: AudioFeed,
    /// The device it is, when it is one and not an app.
    pub device: Option<String>,
    stream: Option<cpal::Stream>,
    _keep: Option<Box<dyn std::any::Any>>,
}

/// Closing the stream waits for its thread, and the system can keep that one
/// waiting for good once the sound card is pulled out: the window and the
/// lights would stand still with it. So it is closed to one side, and waited
/// for only as long as closing one takes.
impl Drop for AudioInput {
    fn drop(&mut self) {
        if let Some(stream) = self.stream.take() {
            aside(move || drop(stream), Duration::from_millis(250));
        }
    }
}

/// Do `work` on a thread of its own, and wait for it up to `most`.
fn aside(work: impl FnOnce() + Send + 'static, most: Duration) {
    let (tell, told) = std::sync::mpsc::channel();
    let run = move || {
        work();
        let _ = tell.send(());
    };
    if std::thread::Builder::new().name("close-sound".into()).spawn(run).is_ok() {
        let _ = told.recv_timeout(most);
    }
}

impl AudioInput {
    #[cfg(target_os = "macos")]
    pub(crate) fn new(feed: AudioFeed, keep: Box<dyn std::any::Any>) -> Self {
        AudioInput { feed, device: None, stream: None, _keep: Some(keep) }
    }

    /// Start capturing from a device. `id = None` uses the default input.
    pub fn start(id: Option<&str>, wake: Option<Arc<Wake>>) -> Result<Self, String> {
        let host = cpal::default_host();
        let device = match id {
            Some(id) => {
                let parsed = id.parse().map_err(|e| format!("bad device id: {e}"))?;
                host.device_by_id(&parsed).ok_or("device not found")?
            }
            None => host.default_input_device().ok_or("no default input device")?,
        };
        let loopback = !device.supports_input();
        let config = if loopback { device.default_output_config() } else { device.default_input_config() }.map_err(|e| e.to_string())?;
        let feed = AudioFeed::new(
            device.to_string(),
            if loopback { FeedKind::Loopback } else { FeedKind::Device },
            config.sample_rate(),
            config.channels(),
            config.sample_format().to_string(),
            wake,
        );
        let stream = match config.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, config.config(), feed.clone()),
            SampleFormat::I16 => build::<i16>(&device, config.config(), feed.clone()),
            SampleFormat::I32 => build::<i32>(&device, config.config(), feed.clone()),
            SampleFormat::U16 => build::<u16>(&device, config.config(), feed.clone()),
            other => Err(format!("unsupported sample format {other}")),
        }?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(AudioInput { feed, device: id.map(str::to_string), stream: Some(stream), _keep: None })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    /// Capturing from an output device (records what is being played).
    pub loopback: bool,
}

impl DeviceInfo {
    pub fn label(&self) -> String {
        if self.loopback {
            format!("{} (loopback)", self.name)
        } else {
            self.name.clone()
        }
    }
}

pub fn list_devices() -> Vec<DeviceInfo> {
    let host = cpal::default_host();
    let mut out = Vec::new();
    let Ok(devices) = host.devices() else { return out };
    for d in devices {
        let Ok(id) = d.id() else { continue };
        let name = d.to_string();
        if d.supports_input() {
            out.push(DeviceInfo { id: id.to_string(), name, loopback: false });
        } else if cfg!(target_os = "windows") && d.supports_output() {
            out.push(DeviceInfo { id: id.to_string(), name, loopback: true });
        }
    }
    out
}

fn build<T>(device: &cpal::Device, config: cpal::StreamConfig, feed: AudioFeed) -> Result<cpal::Stream, String>
where
    T: SizedSample + Send + 'static,
    f32: FromSample<T>,
{
    let channels = config.channels.max(1) as usize;
    let mut mono: Vec<f32> = Vec::new();
    let err_health = feed.health.clone();
    device
        .build_input_stream::<T, _, _>(
            config,
            move |data: &[T], info| {
                let ts = info.timestamp();
                let lat = ts.callback.duration_since(ts.capture);
                feed.health.input_latency_us.store(lat.as_micros() as u64, Ordering::Relaxed);
                mono.clear();
                mono.extend(
                    data.chunks(channels).map(|frame| frame.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / channels as f32),
                );
                feed.health.deliver(feed.started, &feed.analyzer, &mono);
            },
            move |e| err_health.note_stream_error(&e),
            None,
        )
        .map_err(|e| e.to_string())
}

// keep the trait in scope for f32::from_sample
#[allow(unused_imports)]
use Sample as _;

/// Default input device name, if any.
pub fn default_input_name() -> Option<String> {
    cpal::default_host().default_input_device().map(|d| d.to_string())
}

pub fn host_name() -> String {
    format!("{:?}", cpal::default_host().id())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumen_core::AudioBand;

    /// Trying it with a sound card taken away: the window and the lights
    /// stood still for good, waiting for its stream to close.
    #[test]
    fn a_stream_that_never_closes_holds_nobody_up() {
        let (release, held) = std::sync::mpsc::channel::<()>();
        let t = Instant::now();
        aside(move || { let _ = held.recv(); }, Duration::from_millis(50));
        assert!(t.elapsed() < Duration::from_millis(1000));
        drop(release);
        let done = Arc::new(AtomicU64::new(0));
        let d = done.clone();
        aside(move || d.store(1, Ordering::Relaxed), Duration::from_secs(5));
        assert_eq!(done.load(Ordering::Relaxed), 1, "one that closes is waited for");
    }

    /// A sound card pulled out in the middle of a set: Kickline went on
    /// listening to it, heard nothing for the rest of the night, and never
    /// took it up again when it was back.
    #[test]
    fn a_device_pulled_out_is_known_to_be_gone_and_a_hiccup_is_not() {
        use cpal::ErrorKind;
        let after = |kind: ErrorKind| {
            let feed = AudioFeed::manual("a sound card", 48_000, None);
            feed.health.note_stream_error(&cpal::Error::new(kind));
            assert_eq!(feed.health.errors.load(Ordering::Relaxed), 1);
            feed.gone()
        };
        assert!(after(ErrorKind::DeviceNotAvailable) && after(ErrorKind::StreamInvalidated));
        assert!(!after(ErrorKind::Xrun) && !after(ErrorKind::DeviceChanged) && !after(ErrorKind::RealtimeDenied));
        assert!(!AudioFeed::manual("a sound card", 48_000, None).gone());
    }

    /// Music, and then nothing at all, not even silence: Windows with every
    /// player closed. The level stood still at 0.18 for 16 minutes.
    #[test]
    fn no_sound_arriving_is_silence_and_not_the_last_sound_for_ever() {
        let feed = AudioFeed::manual("loopback", 48_000, None);
        let loud: Vec<f32> = (0..48_000).map(|i| (i as f32 * 0.05).sin() * 0.8).collect();
        feed.push(&loud);
        let level = |f: &AudioFeed| f.bands().raw[AudioBand::Level.index()];
        let before = level(&feed);
        feed.fill_silence();
        assert_eq!(level(&feed), before, "a buffer a little late is not the end of the music");
        let from = Instant::now();
        while from.elapsed().as_millis() < 700 {
            std::thread::sleep(std::time::Duration::from_millis(20));
            feed.fill_silence();
        }
        assert!(before > 0.1 && level(&feed) < 0.01, "{before} then {}", level(&feed));
        feed.push(&loud);
        assert!(level(&feed) > 0.1, "and the music is heard when it is back");
    }
}
