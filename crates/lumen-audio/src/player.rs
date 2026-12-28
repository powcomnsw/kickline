//! Playing a music file, for listening to a track while its parts are put
//! right. (Kickline's only sound: it never plays anything by itself.)
//!
//! The file is read as it plays, a third of a second ahead, so that a long
//! track takes no more memory than a short one. One thread owns the player
//! (`Player::run_for`): it reads ahead, and hands over what has been heard since
//! (`Player::heard`) for the preview of the lights.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase};

/// A music file read a piece at a time, in stereo, from any place in it.
pub struct Reader {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    id: u32,
    base: Option<TimeBase>,
    pub rate: u32,
    /// The next frame to come out, counted from the start of the file.
    at: u64,
    /// After a jump: nothing before this frame is let out.
    from: u64,
    raw: Vec<f32>,
}

/// Read this much before the place jumped to: the first moments after a jump
/// in an MP3 lean on what came before them.
const RUN_UP_S: f64 = 0.15;

impl Reader {
    pub fn open(path: &Path) -> Result<Reader, String> {
        let name = path.display();
        let file = std::fs::File::open(path).map_err(|e| format!("{name}: {e}"))?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let unreadable = |e: &dyn std::fmt::Display| format!("{name}: not a music file Kickline can read ({e})");
        let format = symphonia::default::get_probe().probe(&hint, mss, FormatOptions::default(), MetadataOptions::default()).map_err(|e| unreadable(&e))?;
        let track = format.default_track(TrackType::Audio).ok_or_else(|| unreadable(&"no sound in it"))?;
        let (id, base) = (track.id, track.time_base);
        let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or_else(|| unreadable(&"no sound in it"))?;
        let rate = params.sample_rate.filter(|r| *r > 0).ok_or_else(|| unreadable(&"no sample rate in it"))?;
        let decoder = symphonia::default::get_codecs().make_audio_decoder(params, &AudioDecoderOptions::default()).map_err(|e| unreadable(&e))?;
        Ok(Reader { format, decoder, id, base, rate, at: 0, from: 0, raw: Vec::new() })
    }

    /// Go on from this place (seconds).
    pub fn seek(&mut self, s: f64) -> Result<(), String> {
        let s = s.max(0.0);
        let time = Time::try_from_secs_f64((s - RUN_UP_S).max(0.0)).ok_or("no such place in the track")?;
        let to = self.format.seek(SeekMode::Accurate, SeekTo::Time { time, track_id: Some(self.id) }).map_err(|e| format!("couldn't go to that place in the track ({e})"))?;
        self.decoder.reset();
        self.at = self.frame_of(to.actual_ts);
        self.from = (s * self.rate as f64).round() as u64;
        Ok(())
    }

    fn frame_of(&self, ts: symphonia::core::units::Timestamp) -> u64 {
        let s = self.base.and_then(|b| b.calc_time(ts)).map_or(0.0, |t| t.as_secs_f64());
        (s * self.rate as f64).round().max(0.0) as u64
    }

    /// The next piece: where it starts (seconds) and its frames. None at the end.
    pub fn next(&mut self, out: &mut Vec<[f32; 2]>) -> Option<f64> {
        loop {
            let packet = self.format.next_packet().ok()??;
            if packet.track_id != self.id {
                continue;
            }
            let audio = match self.decoder.decode(&packet) {
                Ok(a) => a,
                // A damaged stretch: its time goes by in silence.
                Err(Error::DecodeError(_)) => {
                    let n = self.base.map_or(0, |b| (packet.dur.get() as f64 * b.numer.get() as f64 / b.denom.get() as f64 * self.rate as f64) as u64);
                    self.at += n;
                    continue;
                }
                Err(_) => return None,
            };
            let channels = audio.spec().channels().count().max(1);
            self.raw.resize(audio.samples_interleaved(), 0.0);
            audio.copy_to_slice_interleaved(&mut self.raw);
            let n = (self.raw.len() / channels) as u64;
            let skip = self.from.saturating_sub(self.at).min(n);
            let start = self.at + skip;
            self.at += n;
            if skip == n {
                continue;
            }
            out.clear();
            out.extend(self.raw.chunks_exact(channels).skip(skip as usize).map(|f| match f {
                [m] => [*m, *m],
                f => [f[0], f[1]],
            }));
            return Some(start as f64 / self.rate as f64);
        }
    }
}

/// From the file's sample rate to the output's, four samples at a time (Catmull-Rom).
struct Resampler {
    step: f64,
    /// The last four frames, and how far between the middle two the next one is.
    last: [[f32; 2]; 4],
    frac: f64,
}

impl Resampler {
    fn new(from: u32, to: u32) -> Self {
        Resampler { step: from as f64 / to.max(1) as f64, last: [[0.0; 2]; 4], frac: 1.0 }
    }

    fn push(&mut self, f: [f32; 2], out: &mut Vec<[f32; 2]>) {
        self.last.rotate_left(1);
        self.last[3] = f;
        self.frac -= 1.0;
        while self.frac < 1.0 {
            let t = self.frac.max(0.0) as f32;
            let [a, b, c, d] = self.last;
            out.push([0, 1].map(|i| b[i] + 0.5 * t * (c[i] - a[i] + t * (2.0 * a[i] - 5.0 * b[i] + 4.0 * c[i] - d[i] + t * (3.0 * (b[i] - c[i]) + d[i] - a[i])))));
            self.frac += self.step;
        }
    }
}

/// A piece of sound on its way to the output.
struct Piece {
    /// Since which jump: older ones are thrown away unheard.
    jump: u64,
    /// Its first frame's place in the track (seconds), and its number in everything read.
    pos_s: f64,
    number: u64,
    frames: Vec<[f32; 2]>,
}

/// What the output, the player's thread and the window share.
#[derive(Default)]
pub struct Shared {
    playing: AtomicBool,
    volume: AtomicU32,
    jump: AtomicU64,
    failed: AtomicBool,
    heard: Mutex<Option<HeardTo>>,
}

/// The newest frame given to the output.
#[derive(Clone, Copy, Debug)]
struct HeardTo {
    jump: u64,
    pos_s: f64,
    number: u64,
    /// When it is heard.
    at: Instant,
    playing: bool,
}

/// The output's side: fills what the sound card asks for.
struct Speaker {
    shared: Arc<Shared>,
    pieces: Receiver<Piece>,
    now: Option<(Piece, usize)>,
    rate: f64,
    gain: f32,
    /// The last frame played, and how much of it still sounds: a jump doesn't click.
    last: [f32; 2],
    tail: f32,
    jump: u64,
}

/// How long it takes to go silent, come back, or go over to another place (seconds).
const RAMP_S: f32 = 0.006;

impl Speaker {
    fn fill<T: Sample + FromSample<f32>>(&mut self, out: &mut [T], channels: usize, heard_at: Instant) {
        let step = 1.0 / (RAMP_S * self.rate as f32);
        let volume = f32::from_bits(self.shared.volume.load(Ordering::Relaxed)).clamp(0.0, 1.0);
        let playing = self.shared.playing.load(Ordering::Relaxed);
        let jump = self.shared.jump.load(Ordering::Acquire);
        if jump != self.jump {
            (self.jump, self.now, self.tail) = (jump, None, 1.0);
        }
        let want = if playing { volume } else { 0.0 };
        let mut newest = None;
        for (i, frame) in out.chunks_mut(channels.max(1)).enumerate() {
            self.gain += (want - self.gain).clamp(-step, step);
            let mut f = [0.0; 2];
            if playing || self.gain > 0.0 {
                while self.now.as_ref().is_none_or(|(p, k)| *k >= p.frames.len()) {
                    match self.pieces.try_recv() {
                        Ok(p) if p.jump == self.jump => self.now = Some((p, 0)),
                        Ok(_) => continue,
                        Err(_) => {
                            self.now = None;
                            break;
                        }
                    }
                }
                if let Some((p, k)) = &mut self.now {
                    f = p.frames[*k];
                    newest = Some((p.pos_s, p.number, *k, i));
                    *k += 1;
                }
            }
            self.tail = (self.tail - step).max(0.0);
            let f = [0, 1].map(|c| f[c] * (1.0 - self.tail) + self.last[c] * self.tail);
            if self.tail == 0.0 {
                self.last = f;
            }
            let v = f.map(|x| (x * self.gain).clamp(-1.0, 1.0));
            // (To the first two channels; a mono output gets both.)
            for (c, s) in frame.iter_mut().enumerate() {
                *s = T::from_sample(if channels == 1 { (v[0] + v[1]) / 2.0 } else if c < 2 { v[c] } else { 0.0 });
            }
        }
        if let Ok(mut h) = self.shared.heard.lock() {
            match newest {
                Some((pos_s, number, k, i)) => {
                    let at = heard_at + Duration::from_secs_f64(i as f64 / self.rate);
                    *h = Some(HeardTo { jump: self.jump, pos_s: pos_s + k as f64 / self.rate, number: number + k as u64, at, playing });
                }
                None => {
                    if let Some(h) = h.as_mut() {
                        h.playing = false;
                    }
                }
            }
        }
    }
}

/// An output to play on.
#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub id: String,
    pub name: String,
    /// What the computer plays on unless told otherwise.
    pub usual: bool,
}

/// The outputs there are (it can take a moment: not while drawing).
pub fn outputs() -> Vec<Output> {
    let host = cpal::default_host();
    let usual = host.default_output_device().and_then(|d| d.id().ok()).map(|i| i.to_string());
    let Ok(all) = host.devices() else { return Vec::new() };
    let mut out: Vec<Output> = all.filter(|d| d.supports_output()).filter_map(|d| Some((d.id().ok()?.to_string(), d.to_string()))).map(|(id, name)| Output { usual: usual.as_ref() == Some(&id), id, name }).collect();
    out.sort_by_key(|o| !o.usual);
    out
}

/// A track ready to be played on an output. Belongs to one thread.
pub struct Player {
    pub shared: Arc<Shared>,
    reader: Reader,
    resampler: Resampler,
    rate: u32,
    to: SyncSender<Piece>,
    waiting: Option<Piece>,
    number: u64,
    /// Played round: from, to (seconds).
    around: Option<(f64, f64)>,
    ended: bool,
    /// What was read and isn't heard yet, in mono, and the number of its first frame.
    unheard: VecDeque<f32>,
    unheard_from: u64,
    buf: Vec<[f32; 2]>,
    _stream: Option<cpal::Stream>,
}

/// Frames in a piece, and how many pieces wait their turn: a third of a second.
const PIECE: usize = 512;
const AHEAD: usize = 32;

impl Player {
    /// Open `file` on the output `id`, silent.
    pub fn open(file: &Path, id: &str) -> Result<Player, String> {
        let reader = Reader::open(file)?;
        let host = cpal::default_host();
        let device = host.device_by_id(&id.parse().map_err(|e| format!("bad device id: {e}"))?).ok_or("That output is gone.")?;
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        let (mut player, speaker) = Player::made(reader, config.sample_rate());
        let stream = match config.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, config.config(), speaker),
            SampleFormat::I16 => build::<i16>(&device, config.config(), speaker),
            SampleFormat::I32 => build::<i32>(&device, config.config(), speaker),
            SampleFormat::U16 => build::<u16>(&device, config.config(), speaker),
            other => Err(format!("unsupported sample format {other}")),
        }?;
        stream.play().map_err(|e| e.to_string())?;
        player._stream = Some(stream);
        Ok(player)
    }

    fn made(reader: Reader, rate: u32) -> (Player, Speaker) {
        let (to, pieces) = std::sync::mpsc::sync_channel(AHEAD);
        let shared = Arc::new(Shared::default());
        let speaker = Speaker { shared: shared.clone(), pieces, now: None, rate: rate as f64, gain: 0.0, last: [0.0; 2], tail: 0.0, jump: 0 };
        let resampler = Resampler::new(reader.rate, rate);
        (Player { shared, reader, resampler, rate, to, waiting: None, number: 0, around: None, ended: false, unheard: VecDeque::new(), unheard_from: 0, buf: Vec::new(), _stream: None }, speaker)
    }

    /// Samples a second of what `heard` hands over.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn play(&self, on: bool) {
        self.shared.playing.store(on, Ordering::Relaxed);
    }

    pub fn volume(&self, v: f32) {
        self.shared.volume.store(v.to_bits(), Ordering::Relaxed);
    }

    /// The output went away.
    pub fn failed(&self) -> bool {
        self.shared.failed.load(Ordering::Relaxed)
    }

    /// The track has played to its end.
    pub fn ended(&self) -> bool {
        self.ended && self.waiting.is_none() && self.shared.heard.lock().is_ok_and(|h| h.is_none_or(|h| !h.playing))
    }

    /// Go on from this place, at once.
    pub fn go_to(&mut self, s: f64) -> Result<(), String> {
        self.reader.seek(s)?;
        self.shared.jump.fetch_add(1, Ordering::Release);
        self.resampler = Resampler::new(self.reader.rate, self.rate);
        (self.waiting, self.ended) = (None, false);
        self.unheard.clear();
        self.unheard_from = self.number;
        Ok(())
    }

    /// Play round and round between two places (none: straight on).
    pub fn around(&mut self, ends: Option<(f64, f64)>) {
        self.around = ends.filter(|(a, b)| b > a);
    }

    /// Read ahead as far as there is room.
    pub fn read_ahead(&mut self) {
        let jump = self.shared.jump.load(Ordering::Relaxed);
        loop {
            if let Some(p) = self.waiting.take() {
                if let Err(TrySendError::Full(p)) = self.to.try_send(p) {
                    self.waiting = Some(p);
                    return;
                }
            }
            if self.ended {
                return;
            }
            let Some(mut pos_s) = self.reader.next(&mut self.buf) else {
                match self.around {
                    // (The stretch reaches to the end of the track.)
                    Some((a, _)) if self.reader.seek(a).is_ok() => continue,
                    _ => {
                        self.ended = true;
                        return;
                    }
                }
            };
            // Past the end of the stretch played round: back to its start, without a gap.
            let mut back = None;
            if let Some((a, b)) = self.around {
                let left = ((b - pos_s) * self.reader.rate as f64).round().max(0.0) as usize;
                if left < self.buf.len() {
                    self.buf.truncate(left);
                    back = Some(a);
                }
            }
            let mut frames = Vec::with_capacity(PIECE);
            for f in &self.buf {
                self.resampler.push(*f, &mut frames);
            }
            if let Some(a) = back {
                if self.reader.seek(a).is_err() {
                    self.ended = true;
                }
            }
            // (One frame of an MP3 is a piece or two.)
            for part in frames.chunks(PIECE) {
                let piece = Piece { jump, pos_s, number: self.number, frames: part.to_vec() };
                self.number += part.len() as u64;
                pos_s += part.len() as f64 / self.rate as f64;
                self.unheard.extend(part.iter().map(|f| (f[0] + f[1]) / 2.0));
                match self.waiting {
                    // (A second piece of the same read goes with the first.)
                    Some(ref mut w) => w.frames.extend(piece.frames),
                    None => {
                        if let Err(TrySendError::Full(p)) = self.to.try_send(piece) {
                            self.waiting = Some(p);
                        }
                    }
                }
            }
        }
    }

    /// The place being heard at `now` (seconds in the file), and whether it is playing.
    pub fn place(&self, now: Instant) -> Option<(f64, bool)> {
        let h = (*self.shared.heard.lock().ok()?)?;
        if h.jump != self.shared.jump.load(Ordering::Relaxed) {
            return None;
        }
        let since = if now > h.at { (now - h.at).as_secs_f64().min(0.1) } else { -(h.at - now).as_secs_f64() };
        Some((h.pos_s + if h.playing { since } else { 0.0 }, h.playing))
    }

    /// The sound heard since the last time (mono), up to `now`.
    pub fn heard(&mut self, now: Instant) -> Vec<f32> {
        let Some(h) = self.shared.heard.lock().ok().and_then(|h| *h).filter(|h| h.jump == self.shared.jump.load(Ordering::Relaxed)) else { return Vec::new() };
        let ahead = h.at.saturating_duration_since(now).as_secs_f64() * self.rate as f64;
        let to = (h.number + 1).saturating_sub(ahead as u64);
        let n = (to.saturating_sub(self.unheard_from) as usize).min(self.unheard.len());
        self.unheard_from += n as u64;
        self.unheard.drain(..n).collect()
    }
}

fn build<T: SizedSample + FromSample<f32> + Send + 'static>(device: &cpal::Device, config: cpal::StreamConfig, mut speaker: Speaker) -> Result<cpal::Stream, String> {
    let channels = config.channels as usize;
    let shared = speaker.shared.clone();
    device
        .build_output_stream::<T, _, _>(
            config,
            move |out: &mut [T], info| {
                let ts = info.timestamp();
                speaker.fill(out, channels, Instant::now() + ts.playback.duration_since(ts.callback).min(Duration::from_millis(500)));
            },
            move |_| shared.failed.store(true, Ordering::Relaxed),
            None,
        )
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("kickline-player-{}-{name}", std::process::id()))
    }

    /// Ten seconds in which every moment sounds different: a sine rising from 200 Hz by 100 Hz a second, stereo.
    fn wav(rate: u32) -> (std::path::PathBuf, Vec<f32>) {
        let sound: Vec<f32> = (0..rate * 10).map(|i| i as f64 / rate as f64).map(|t| (std::f64::consts::TAU * (200.0 * t + 50.0 * t * t)).sin() as f32 * 0.5).collect();
        let mut b = Vec::new();
        let data = sound.len() as u32 * 4;
        b.extend(b"RIFF");
        b.extend((36 + data).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend([1u16, 2].iter().flat_map(|v| v.to_le_bytes()));
        b.extend([rate, rate * 4].iter().flat_map(|v| v.to_le_bytes()));
        b.extend([4u16, 16].iter().flat_map(|v| v.to_le_bytes()));
        b.extend(b"data");
        b.extend(data.to_le_bytes());
        for s in &sound {
            let v = ((s * 32767.0) as i16).to_le_bytes();
            b.extend([v, v].concat());
        }
        static N: AtomicU32 = AtomicU32::new(0);
        let path = scratch(&format!("{}.wav", N.fetch_add(1, Ordering::Relaxed)));
        std::fs::write(&path, b).unwrap();
        (path, sound)
    }

    /// Plays on an output of our own making; what came out of its left channel.
    fn listen(p: &mut Player, s: &mut Speaker, seconds: f64) -> Vec<f32> {
        let mut out = Vec::new();
        for _ in 0..(seconds * p.rate as f64 / 480.0) as usize {
            p.read_ahead();
            let mut b = [0f32; 960];
            s.fill(&mut b, 2, Instant::now());
            out.extend(b.iter().step_by(2));
        }
        out
    }

    fn made(rate: u32) -> (Player, Speaker, Vec<f32>) {
        let (path, sound) = wav(rate);
        let (p, s) = Player::made(Reader::open(&path).unwrap(), rate);
        let _ = std::fs::remove_file(path);
        p.volume(1.0);
        p.play(true);
        (p, s, sound)
    }

    #[test]
    fn what_comes_out_is_the_track_and_the_place_is_right() {
        let (mut p, mut s, sound) = made(48_000);
        let out = listen(&mut p, &mut s, 1.0);
        // (The two frames the resampler holds back.)
        for i in (2000..40_000).step_by(997) {
            assert!((out[i] - sound[i - 2]).abs() < 0.001, "at {i}: {} for {}", out[i], sound[i - 2]);
        }
        let (at, on) = p.place(Instant::now()).unwrap();
        assert!(on && (at - 1.0).abs() < 0.03, "{at}");
        // The lights hear it too.
        let heard = p.heard(Instant::now() + Duration::from_secs(1));
        assert!((heard.len() as i64 - 48_000).abs() < 100 && (heard[30_000] - out[30_000]).abs() < 1e-4);
    }

    #[test]
    fn a_jump_goes_to_the_very_place_and_does_not_click() {
        let (mut p, mut s, sound) = made(48_000);
        let before = listen(&mut p, &mut s, 0.5);
        p.go_to(6.25).unwrap();
        assert!(p.place(Instant::now()).is_none(), "not where it was before");
        let out = listen(&mut p, &mut s, 0.5);
        for i in (1000..20_000).step_by(997) {
            let want = sound[(6.25 * 48_000.0) as usize + i - 2];
            assert!((out[i] - want).abs() < 0.001, "at {i}: {} for {want}", out[i]);
        }
        let (at, _) = p.place(Instant::now()).unwrap();
        assert!((at - 6.75).abs() < 0.03, "{at}");
        let all = [before, out].concat();
        let most = all.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        // (850 Hz at half the full level moves by 0.056 a sample.)
        assert!(most < 0.065, "a click: {most}");
    }

    #[test]
    fn a_stretch_goes_round_without_a_gap() {
        let (mut p, mut s, sound) = made(48_000);
        p.around(Some((2.0, 3.0)));
        p.go_to(2.5).unwrap();
        let out = listen(&mut p, &mut s, 2.0);
        let at = |i: usize, s_: f64| (out[i] - sound[(s_ * 48_000.0f64).round() as usize - 2]).abs() < 0.002;
        assert!(at(12_000, 2.75) && at(36_000, 2.25) && at(72_480, 2.01), "twice round");
        assert!(at(84_000, 2.25), "and on");
    }

    #[test]
    fn paused_it_is_silent_and_stays_where_it_is() {
        let (mut p, mut s, _) = made(44_100);
        listen(&mut p, &mut s, 0.5);
        p.play(false);
        listen(&mut p, &mut s, 0.1);
        let (at, on) = p.place(Instant::now()).unwrap();
        let out = listen(&mut p, &mut s, 0.3);
        assert!(!on && out.iter().all(|v| *v == 0.0));
        assert_eq!(p.place(Instant::now()).unwrap().0, at);
        p.play(true);
        listen(&mut p, &mut s, 0.1);
        assert!(p.place(Instant::now()).unwrap().0 > at + 0.05);
    }

    #[test]
    fn it_ends_with_the_track() {
        let (mut p, mut s, _) = made(44_100);
        p.go_to(9.8).unwrap();
        listen(&mut p, &mut s, 0.1);
        assert!(!p.ended());
        listen(&mut p, &mut s, 0.3);
        assert!(p.ended());
        p.go_to(1.0).unwrap();
        listen(&mut p, &mut s, 0.1);
        assert!(!p.ended() && p.place(Instant::now()).unwrap().1);
    }

    #[test]
    fn another_sample_rate_keeps_the_pitch_and_the_time() {
        let (path, _) = wav(44_100);
        let (mut p, mut s) = Player::made(Reader::open(&path).unwrap(), 48_000);
        let _ = std::fs::remove_file(path);
        p.volume(1.0);
        p.play(true);
        let out = listen(&mut p, &mut s, 5.0);
        // At 4 s the sine is at 600 Hz: 60 rises through nothing in a tenth of a second.
        let rises = out[189_600..194_400].windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!((59..=61).contains(&rises), "{rises}");
        assert!((p.place(Instant::now()).unwrap().0 - 5.0).abs() < 0.03);
    }

    /// The parts were measured with the file read from its start: a jump in an
    /// MP3 or an .m4a has to come out at that same count. Needs files made for it:
    /// `PLAYER_FILES=a.mp3,b.m4a cargo test -p lumen-audio jumps_in -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn jumps_in_compressed_files_agree_with_reading_from_the_start() {
        for f in std::env::var("PLAYER_FILES").unwrap().split(',') {
            let whole = {
                let (mut r, mut all, mut b) = (Reader::open(Path::new(f)).unwrap(), Vec::new(), Vec::new());
                while r.next(&mut b).is_some() {
                    all.extend(b.iter().map(|f| (f[0] + f[1]) / 2.0));
                }
                all
            };
            let mono = crate::trackfile::decode_mono(Path::new(f), 44_100).unwrap();
            let mut r = Reader::open(Path::new(f)).unwrap();
            for s in [0.0, 3.0, 61.7, 200.123, 7.5] {
                let t = Instant::now();
                r.seek(s).unwrap();
                let (mut got, mut b) = (Vec::new(), Vec::new());
                let first = r.next(&mut b).unwrap();
                let took = t.elapsed();
                got.extend(b.iter().map(|f| (f[0] + f[1]) / 2.0));
                while got.len() < 4000 {
                    r.next(&mut b).unwrap();
                    got.extend(b.iter().map(|f| (f[0] + f[1]) / 2.0));
                }
                let at = (first * r.rate as f64).round() as i64;
                let off = (-3000i64..3000).filter(|o| at + o >= 0).min_by(|a, b| {
                    let e = |o: i64| (0..4000).map(|i| (got[i] - whole.get((at + o) as usize + i).copied().unwrap_or(9.0)).powi(2)).sum::<f32>();
                    e(*a).total_cmp(&e(*b))
                });
                println!("{f} to {s}: starts at {first:.4}, off by {off:?} frames, took {took:?}; whole {} mono {}", whole.len(), mono.len());
            }
        }
    }
}
