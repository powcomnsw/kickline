//! Listening to a track while its parts are put right (`parts_ui`): the
//! player, and what the lights would do at the place being heard.
//!
//! The preview is a second engine of its own with a copy of the show. It
//! hears the player instead of the set and sends nothing, so nothing done here
//! can disturb the lights of a set, what Auto is playing or its history. It has a
//! thread of its own too, behind the lights' in the queue.

use crate::engine::{AudioSource, Engine};
use crate::show::Project;
use crate::rekordbox::{Loaded, Lock};
use crate::shown::Shown;
use lumen_audio::player::{Player, Reader};
use lumen_audio::AudioFeed;
use lumen_core::tracklock::Fit;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

enum Say {
    GoTo(f64),
    Play(bool),
    Around(Option<(f64, f64)>),
    Volume(f32),
    On(String),
}

/// The player of the page. Gone with the page.
pub struct Listening {
    say: Sender<Say>,
    pub shown: Arc<Shown>,
}

impl Listening {
    /// Ready at this place in the track, not playing yet.
    pub fn new(track: &Loaded, show: Project, like: &Engine, output: String, volume: f32, at_s: f64) -> Option<Listening> {
        let file = track.file.clone()?;
        let (say, said) = std::sync::mpsc::channel();
        let shown = Arc::new(Shown::default());
        shown.master.store(like.comp.master.to_bits(), Ordering::Relaxed);
        let (sync, settings) = (like.sync, like.audio_settings);
        let (track, out) = (track.clone(), shown.clone());
        let work = move || {
            let made = crate::log::carry_on(|| Worker::new(track, file, show, sync, settings, output, volume, out.clone()).map(|mut w| w.run(at_s, said)));
            if let Some(Err(e)) = made {
                if let Ok(mut n) = out.now.lock() {
                    n.problem = Some(e);
                }
            } else if made.is_none() {
                if let Ok(mut n) = out.now.lock() {
                    (n.problem, n.playing) = (Some("The player stopped on an error. Open the track again.".into()), false);
                }
            }
        };
        std::thread::Builder::new().name("listen".into()).spawn(work).ok()?;
        Some(Listening { say, shown })
    }

    fn tell(&self, s: Say) {
        let _ = self.say.send(s);
    }

    pub fn play(&self, on: bool) {
        if on {
            self.shown.stop.store(false, Ordering::Relaxed);
        }
        self.tell(Say::Play(on));
    }

    pub fn go_to(&self, s: f64) {
        self.tell(Say::GoTo(s));
    }

    pub fn around(&self, ends: Option<(f64, f64)>) {
        self.tell(Say::Around(ends));
    }

    pub fn volume(&self, v: f32) {
        self.tell(Say::Volume(v));
    }

    pub fn on(&self, output: String) {
        self.tell(Say::On(output));
    }

    pub fn master(&self, m: f32) {
        self.shown.master.store(m.to_bits(), Ordering::Relaxed);
    }
}

/// Pictures of the lights a second, as long as the computer keeps up.
const PICTURES: f64 = 40.0;
/// How much of the track is gone through, unheard, to have the lights as they would be at a place gone to.
const RUN_UP_S: f64 = 1.5;
/// How many steps of it a second.
const RUN_UP_STEPS: f64 = 40.0;

struct Worker {
    track: Loaded,
    file: PathBuf,
    /// The file's own time less the beat grid's (seconds).
    offset_s: f64,
    output: String,
    volume: f32,
    around: Option<(f64, f64)>,
    player: Option<Player>,
    playing: bool,
    /// Where it stands while it doesn't play (by the file).
    place_s: f64,
    /// Reads what comes before a place gone to.
    ear: Reader,
    lights: Engine,
    feed: AudioFeed,
    shown: Arc<Shown>,
    ms: f32,
}

impl Worker {
    #[allow(clippy::too_many_arguments)]
    fn new(track: Loaded, file: PathBuf, show: Project, sync: crate::engine::SyncSettings, settings: lumen_audio::Settings, output: String, volume: f32, shown: Arc<Shown>) -> Result<Worker, String> {
        let ear = Reader::open(&file)?;
        // (Through its saved form: a show as it is when opened, nothing of what is playing now.)
        let show = serde_json::to_string(&show).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Project>(&t).map_err(|e| e.to_string()))?;
        let mut lights = Engine::new(show.composition, show.output);
        lights.rehearses = true;
        lights.sync = sync;
        lights.sync.link_enabled = false;
        lights.audio_settings = settings;
        lights.comp.director.on = true;
        lights.track.name = track.label.clone();
        lights.track.bpm = Some(track.bpm() as f64);
        let feed = AudioFeed::manual("the player", ear.rate, None);
        lights.set_audio(AudioSource::Live(feed.clone()));
        let offset_s = track.map.get().and_then(|m| m.as_ref().ok()).map_or(0.0, |m| m.offset_s as f64);
        Ok(Worker { track, file, offset_s, output, volume, around: None, player: None, playing: false, place_s: 0.0, ear, lights, feed, shown, ms: 0.0 })
    }

    fn run(&mut self, at_s: f64, said: Receiver<Say>) {
        self.go_to(at_s);
        let mut next = Instant::now();
        loop {
            let wait = next.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
            // (Nothing to do but wait while it doesn't play.)
            match said.recv_timeout(if self.playing { wait } else { Duration::from_millis(500) }) {
                Ok(s) => {
                    self.hear(s, &said);
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {}
            }
            if !self.playing {
                continue;
            }
            if self.shown.stop.load(Ordering::Relaxed) {
                self.pause();
                continue;
            }
            let t = Instant::now();
            self.tick(t);
            // (Slow: fewer pictures, never more than a third of a processor's time.)
            next = t + Duration::from_secs_f64((1.0 / PICTURES).max(t.elapsed().as_secs_f64() * 3.0)).min(Duration::from_millis(150));
        }
    }

    fn hear(&mut self, s: Say, said: &Receiver<Say>) {
        match s {
            Say::GoTo(mut at) => {
                // (Several at once: only the last is where to go.)
                let mut after = None;
                while let Ok(s) = said.try_recv() {
                    match s {
                        Say::GoTo(a) => at = a,
                        s => {
                            after = Some(s);
                            break;
                        }
                    }
                }
                self.go_to(at);
                if let Some(s) = after {
                    self.hear(s, said);
                }
            }
            Say::Play(true) => self.play(),
            Say::Play(false) => self.pause(),
            Say::Around(ends) => {
                self.around = ends.map(|(a, b)| (a + self.offset_s, b + self.offset_s));
                if let Some(p) = &mut self.player {
                    p.around(self.around);
                }
            }
            Say::Volume(v) => {
                self.volume = v;
                if let Some(p) = &self.player {
                    p.volume(v);
                }
            }
            Say::On(output) => {
                self.output = output;
                let was = self.playing;
                self.pause();
                self.player = None;
                if was {
                    self.play();
                }
            }
        }
    }

    fn problem(&mut self, e: Option<String>) {
        if let Ok(mut n) = self.shown.now.lock() {
            n.problem = e;
        }
    }

    fn play(&mut self) {
        if self.playing {
            return;
        }
        if self.player.is_none() {
            match Player::open(&self.file, &self.output) {
                Ok(p) => self.player = Some(p),
                Err(e) => return self.problem(Some(format!("Can't play it there. {e}"))),
            }
        }
        let (around, volume) = (self.around, self.volume);
        let Some(p) = &mut self.player else { return };
        // At the end of the track: from the start again.
        if self.place_s + 0.5 > self.track.sound_ends_s() as f64 + self.offset_s {
            self.place_s = around.map_or(0.0, |a| a.0);
        }
        p.volume(volume);
        p.around(around);
        if let Err(e) = p.go_to(self.place_s) {
            return self.problem(Some(e));
        }
        p.read_ahead();
        p.play(true);
        self.playing = true;
        self.problem(None);
        self.show(Instant::now());
    }

    fn pause(&mut self) {
        if let Some(p) = &self.player {
            if let Some((at, _)) = p.place(Instant::now()) {
                self.place_s = at.max(0.0);
            }
            p.play(false);
        }
        self.playing = false;
        self.show(Instant::now());
    }

    fn go_to(&mut self, grid_s: f64) {
        self.place_s = (grid_s + self.offset_s).max(0.0);
        if let Some(p) = &mut self.player {
            if let Err(e) = p.go_to(self.place_s) {
                self.playing = false;
                return self.problem(Some(e));
            }
            p.read_ahead();
        }
        self.run_up(self.place_s);
        self.show(Instant::now());
    }

    /// Go through what comes just before a place, so that the lights stand as they would there.
    fn run_up(&mut self, to_s: f64) {
        let from = (to_s - RUN_UP_S).max(0.0);
        if self.ear.seek(from).is_err() {
            return;
        }
        let mut sound: VecDeque<f32> = VecDeque::new();
        let mut buf = Vec::new();
        let steps = ((to_s - from) * RUN_UP_STEPS).ceil() as usize;
        let n = (self.ear.rate as f64 / RUN_UP_STEPS) as usize;
        // (On a clock of its own that comes out at now.)
        let now = Instant::now();
        for k in 1..=steps {
            while sound.len() < n && self.ear.next(&mut buf).is_some() {
                sound.extend(buf.iter().map(|f| (f[0] + f[1]) / 2.0));
            }
            let piece: Vec<f32> = sound.drain(..n.min(sound.len())).collect();
            self.push(&piece, self.ear.rate);
            let left = (steps - k) as f64 / RUN_UP_STEPS;
            self.step(1.0 / RUN_UP_STEPS, to_s - left, now.checked_sub(Duration::from_secs_f64(left)).unwrap_or(now));
        }
    }

    /// Let the lights hear this. (The output's sample rate may be another than the file's.)
    fn push(&mut self, sound: &[f32], rate: u32) {
        if self.feed.sample_rate != rate {
            self.feed = AudioFeed::manual("the player", rate, None);
            self.lights.set_audio(AudioSource::Live(self.feed.clone()));
        }
        self.feed.push(sound);
    }

    fn step(&mut self, dt: f64, file_s: f64, now: Instant) {
        self.lights.comp.master = f32::from_bits(self.shown.master.load(Ordering::Relaxed));
        self.lights.track.lock = Some(Lock {
            track: self.track.clone(),
            end_s: (file_s - self.offset_s) as f32,
            at: now,
            pitch: 1.0,
            fit: Fit { end_s: file_s as f32, score: 1.0, rival_beat: 0.0, rival_bar: 0.0, rival_place: 0.0 },
            bar_known: true,
            place_known: true,
            confirmed: now,
            by_sound: true,
            from_deck: true,
            kicks: Default::default(),
        });
        self.lights.step(dt, false, now);
    }

    fn tick(&mut self, now: Instant) {
        let Some(p) = &mut self.player else { return };
        if p.failed() {
            self.pause();
            self.player = None;
            return self.problem(Some("That output has gone. Pick another.".into()));
        }
        p.read_ahead();
        if p.ended() {
            self.place_s = self.track.sound_ends_s() as f64 + self.offset_s;
            self.playing = false;
            return self.show(now);
        }
        let Some((at, true)) = p.place(now) else { return };
        let (rate, sound) = (p.rate(), p.heard(now));
        if sound.is_empty() {
            return;
        }
        self.place_s = at.max(0.0);
        self.push(&sound, rate);
        self.step((sound.len() as f64 / rate as f64).min(0.25), self.place_s, now);
        self.ms += (now.elapsed().as_secs_f32() * 1000.0 - self.ms) * 0.05;
        self.show(now);
    }

    fn show(&mut self, now: Instant) {
        let follow = self.shown.follow.load(Ordering::Relaxed);
        let Ok(mut n) = self.shown.now.lock() else { return };
        n.place_s = (self.place_s - self.offset_s).max(0.0);
        n.playing = self.playing;
        n.section = self.track.parts.get().and_then(|p| p.at(n.place_s));
        n.lights.clone_from(&self.lights.lights);
        if follow {
            n.dmx.clone_from(&self.lights.dmx);
        }
        n.at = Some(now);
        n.level = self.lights.level_lately();
        n.ms = self.ms;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shown::{alike, SAME};
    use lumen_audio::{Analyzer, DemoBeat};
    use lumen_core::tracklock::RATE;

    /// The level over time of some beats played together, as Kickline hears it.
    fn level(beats: &[(f32, f32, f64)], seconds: f64, volume: f32) -> Vec<f32> {
        let mut a = Analyzer::new(48_000.0);
        let mut mix = vec![0f32; (seconds * 48_000.0) as usize];
        for (bpm, loud, late) in beats {
            let mut one = vec![0f32; mix.len() + 48_000];
            let mut b = DemoBeat::new(48_000.0, *bpm);
            b.arranged = true;
            b.fill(&mut one);
            let from = (late * 48_000.0) as usize;
            mix.iter_mut().zip(&one[from..]).for_each(|(m, o)| *m += o * loud * volume);
        }
        mix.chunks((48_000.0 / RATE) as usize).map(|c| { a.process(c); a.bands().raw[lumen_core::AudioBand::Level.index()] }).collect()
    }

    /// While the player is on the speakers Kickline listens to, it must not
    /// take it for a set, and a set that starts over it must be noticed.
    #[test]
    fn its_own_player_is_told_from_a_set_that_starts() {
        let now = Instant::now();
        let played = (level(&[(150.0, 0.5, 0.0)], 12.0, 1.0), now);
        for volume in [1.0, 0.5, 0.2] {
            // (Heard 120 ms later.)
            let mut h = level(&[(150.0, 0.5, 0.0)], 12.0, volume);
            h.truncate(h.len() - 6);
            let a = alike(&(h, now), &played).unwrap();
            println!("alone at {volume}: {a:.3}");
            assert!(a > SAME, "{a} at {volume}");
        }
        for (bpm, late) in [(150.0, 0.13), (140.0, 0.0), (174.0, 0.3), (152.0, 0.05)] {
            let a = alike(&(level(&[(150.0, 0.5, 0.0), (bpm, 0.7, late)], 12.0, 1.0), now), &played).unwrap();
            println!("with a set at {bpm}: {a:.3}");
            assert!(a < SAME, "{a} with {bpm}");
        }
        assert!(alike(&(vec![0.0; 600], now), &played).is_none(), "silence says nothing");
    }
}

