//! What is heard: the music source and what comes of it before the lights are
//! drawn. And the player on the parts page, which must not be taken for a set.

use super::*;

/// Nothing heard for this long: no set is playing. (A pause in a track is shorter.)
const SET_STOPS_S: f64 = 4.0;

/// Looks in a row, half a second apart, at which what is heard isn't what the player plays.
const UNLIKE_IS_A_SET: u32 = 4;

/// The oldest a hit's sound is ever taken to be when timing the beat grid.
const MAX_HIT_AGE_S: f64 = 0.25;

/// How long nothing must be heard for the beat to stop showing.
const QUIET_AFTER_S: f64 = 2.0;

/// The same where Mixxx says that no deck plays. (The end of a track's last
/// sound is let ring out: a second. Stopped in Mozart, the lights went on for
/// twelve seconds and even changed look.)
const STOPPED_AFTER_S: f64 = 1.0;

/// What Kickline listens to, put aside while only its own player is heard there.
pub(super) struct Aside {
    audio: AudioSource,
    /// How loud it is over time, to compare with what the player plays.
    level: std::collections::VecDeque<f32>,
    bin: f64,
    look: f64,
    unlike: u32,
    /// Seconds since the player stopped.
    over: f64,
}

/// Whether an output is heard by Kickline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hears {
    Nothing,
    /// Through a microphone, say.
    Perhaps,
    /// Just what is played there.
    All,
}

impl Engine {
    pub fn set_audio(&mut self, src: AudioSource) {
        if !self.rehearses {
            log::info("audio", format!("source: {}", src.label()));
        }
        self.audio = src;
        self.missing = None;
        self.tempo_by_hand = false;
        self.set_aside = None;
        self.metrics.audio_started = Some(Instant::now());
        self.metrics.hits_at_start = [0; 3];
        self.metrics.reset_audio();
    }

    /// The music source isn't there: a sound card pulled out, or not plugged
    /// in yet. Not the same as Off, where you mean to run without sound.
    pub fn lose_audio(&mut self, name: String) {
        self.set_audio(AudioSource::Off);
        log::warn("audio", format!("{name} isn't connected; looking for it"));
        self.missing = Some(name);
    }

    pub fn start_demo_audio(&mut self) {
        let fs = 48000.0;
        let mut analyzer = Analyzer::new(fs);
        analyzer.wake = Some(self.wake.clone());
        let mut beat = DemoBeat::new(fs, self.comp.bpm as f32);
        beat.arranged = true;
        self.set_audio(AudioSource::Demo { beat, analyzer });
    }

    /// Read the analysis from the audio source (before the clock is decided).
    pub(super) fn read_audio(&mut self, dt: f64) {
        let settings = self.audio_settings;
        self.bands = match &mut self.audio {
            AudioSource::Off => AudioBands::default(),
            AudioSource::Demo { beat, analyzer } => {
                analyzer.settings = settings;
                beat.bpm = self.manual_bpm as f32;
                let n = (analyzer.sample_rate() as f64 * dt) as usize;
                let mut buf = vec![0.0; n];
                beat.fill(&mut buf);
                analyzer.process(&buf);
                self.onset = analyzer.onset_meter();
                analyzer.bands()
            }
            AudioSource::Live(feed) => {
                feed.fill_silence();
                if let Ok(mut a) = feed.analyzer.lock() {
                    a.settings = settings;
                    self.onset = a.onset_meter();
                }
                feed.bands()
            }
        };
        #[cfg(test)]
        if let Some(b) = self.bands_for_test {
            self.bands = b;
        }
    }

    /// Hand the analysis to the composition, now the clock is decided.
    pub(super) fn update_audio(&mut self, dt: f64) {
        self.metrics.sample_audio(if let AudioSource::Live(f) = &self.audio { Some(f) } else { None });
        // Fail soft: a feed that has gone silent for a while is idle, not a pause.
        let hits: u64 = self.bands.hits.iter().sum();
        if self.bands.get(lumen_core::AudioBand::Level) > 0.03 || hits != self.quiet_hits {
            self.quiet_s = 0.0;
        } else {
            self.quiet_s += dt;
        }
        self.quiet_hits = hits;
        // (Once calm, calm until something is heard: Mixxx may be closed in between.)
        let after = if self.mix.decks_stopped { STOPPED_AFTER_S } else { IDLE_AFTER_S };
        self.comp.idle = self.quiet_s > after || self.comp.idle && self.quiet_s > 0.0;
        // (With no source, the beat is the one typed or tapped, or Link's. With the source missing, only if there is one.)
        let given = self.tempo_by_hand || self.clock_out.source != lumen_core::ClockSource::Manual;
        let without_sound = matches!(self.audio, AudioSource::Off) && (self.missing.is_none() || given);
        self.comp.quiet = self.quiet_s > QUIET_AFTER_S && !without_sound;
        self.watch_the_bass(dt);
        self.watch_for_the_drop(dt);
        self.comp.set_audio(self.bands);
        self.bands = self.comp.heard; // includes Beat/Bar from the clock
        self.record_set_tick(Instant::now());
        if let Some(r) = &mut self.recorder {
            r.rec.push(lumen_core::recording::Frame {
                t: r.started.elapsed().as_secs_f64(),
                beat: self.comp.beat,
                tempo: self.comp.bpm,
                peers: self.link_status.as_ref().map_or(0, |l| l.peers as u32),
                bands: self.comp.heard,
                mark: r.mark,
                track: None,
                map: None,
            });
        }
    }

    /// How long ago the newest hit actually played: the time since the
    /// analyser saw it, how old it already was then, and (for a live feed)
    /// the driver's input latency. Capped so a stale hit can't drag the grid.
    pub(super) fn hit_age_s(&self) -> f64 {
        let (at, age, input_s) = match &self.audio {
            AudioSource::Off => return 0.0,
            AudioSource::Demo { analyzer, .. } => (analyzer.last_hit_at, analyzer.last_hit_age, 0.0),
            AudioSource::Live(f) => {
                // The driver gives the age of a buffer's first sample when it
                // arrives; the hit's place in the buffer is counted separately.
                let input_us = f.health.input_latency_us.load(std::sync::atomic::Ordering::Relaxed);
                match f.analyzer.lock() {
                    Ok(a) => (a.last_hit_at, a.last_hit_age, (input_us as f64 / 1e6 - a.last_buf.as_secs_f64()).max(0.0)),
                    Err(_) => return 0.0,
                }
            }
        };
        let Some(at) = at else { return 0.0 };
        let s = at.elapsed().as_secs_f64() + age.as_secs_f64() + input_s;
        s.clamp(0.0, MAX_HIT_AGE_S)
    }

    /// What the beat of the whole sound is worked out from, and how long ago the newest of it played.
    pub(super) fn pulse(&self) -> Option<(lumen_audio::pulse::Pulse, f64)> {
        match &self.audio {
            AudioSource::Off => None,
            // (Made up as it goes, tick by tick.)
            AudioSource::Demo { analyzer, .. } => Some((analyzer.pulse().0, 0.0)),
            AudioSource::Live(f) => {
                let input_us = f.health.input_latency_us.load(std::sync::atomic::Ordering::Relaxed);
                let a = f.analyzer.lock().ok()?;
                let (pulse, age_s) = a.pulse();
                Some((pulse, (age_s + (input_us as f64 / 1e6 - a.last_buf.as_secs_f64()).max(0.0)).clamp(0.0, MAX_HIT_AGE_S)))
            }
        }
    }

    /// A picture of the whole spectrum of the newest sound (None with no sound coming in).
    pub(super) fn spectrum_now(&self) -> Option<[u8; lumen_audio::SPECTRUM_BANDS]> {
        match &self.audio {
            AudioSource::Demo { analyzer, .. } => Some(analyzer.spectrum()),
            AudioSource::Live(feed) => feed.analyzer.lock().ok().map(|a| a.spectrum()),
            AudioSource::Off => None,
        }
    }

    /// Keep the sound itself (`Lately::sound`), once the tick's output has gone.
    pub(super) fn listen_to_the_sound(&mut self, dt: f64) {
        self.lately.sound(dt, |back_s| match &self.audio {
            AudioSource::Demo { analyzer, .. } => Some(analyzer.sound_since(back_s)),
            AudioSource::Live(feed) => feed.analyzer.lock().ok().map(|a| a.sound_since(back_s)),
            AudioSource::Off => None,
        });
    }

    /// With the place in the track known and a drop due by its waveform: the
    /// moment the bass is heard to land, the lights hit (see `lumen_core::impact`).
    /// For styles judged on the low end (hard dance), where it was worked out.
    pub(super) fn watch_for_the_drop(&mut self, dt: f64) {
        use lumen_core::AudioBand as B;
        self.impact_t += dt;
        let latency = self.metrics.input_latency_ms / 1000.0;
        let now = self.tick_at;
        let place = self.track.lock.as_ref().filter(|l| l.place_known).and_then(|l| {
            let pos = l.pos_s(now, latency) as f64;
            Some(lumen_core::impact::Place { track: track_number(&l.track.content_id), pos, pitch: l.pitch as f64, cues: l.track.cues.as_deref()?, in_bars: l.track.bars.as_ref().is_some_and(|b| b.at(pos * 1000.0).is_some()) })
        });
        let raw = self.bands.raw;
        let paused = self.comp.sections.current() == lumen_core::Section::Pause;
        let landed = self.impact.tick(self.impact_t, self.comp.bpm, raw[B::Sub.index()] as f64, raw[B::Bass.index()] as f64, raw[B::Level.index()] as f64, place, paused);
        if landed && self.comp.director.genre.profile().full_low > 0.0 {
            self.impacts += 1;
            self.comp.drop_landed();
            if let Some(r) = &mut self.set_rec {
                r.event("impact", "", serde_json::json!({}));
            }
        }
    }

    /// The DJ takes the bass out, and slams it back in (see `lumen_core::basscut`).
    pub(super) fn watch_the_bass(&mut self, dt: f64) {
        use lumen_core::basscut::{Heard, ENDING_S, LOOK_S};
        use lumen_core::AudioBand as B;
        let latency = self.metrics.input_latency_ms / 1000.0;
        let now = self.tick_at;
        let place = self.track.lock.as_ref().filter(|l| l.place_known && self.track.place_ok).map(|l| (l, l.pos_s(now, latency) as f64));
        let due = place.and_then(|(l, pos)| Some((track_number(&l.track.content_id), l.track.full_lately(pos, LOOK_S * l.pitch.max(0.1) as f64)?)));
        let ending = place.is_some_and(|(l, pos)| (l.track.sound_ends_s() as f64 - pos) / (l.pitch.max(0.1) as f64) < ENDING_S);
        let raw = |b: B| self.bands.raw[b.index()] as f64;
        let heard = Heard { low: raw(B::Sub) + raw(B::Bass), rest: raw(B::LowMid) + raw(B::HighMid), due, ending, knob: self.mix.decks_bass };
        let back = self.bass_cut.tick(dt, heard);
        let on = self.comp.director.bass_knob && !self.comp.idle;
        self.comp.bass_out = if on { self.bass_cut.out() } else { 0.0 };
        if back && on {
            self.comp.bass_back();
        }
        if let Some(r) = &mut self.set_rec {
            let out = self.bass_cut.out();
            r.event("bass", &format!("{back} {}", (out * 4.0).ceil() as u32), serde_json::json!({ "out": out, "back": back, "by": if self.mix.decks_bass.is_some() { "knob" } else { "ear" } }));
        }
    }

    /// Who plays a set now, if anyone does: the player may not be heard over it, nor take the lights.
    pub fn set_playing(&self) -> Option<&'static str> {
        if self.mix.decks_play {
            return Some("Mixxx");
        }
        let heard = matches!(self.audio, AudioSource::Live(_)) && self.set_aside.is_none() && self.quiet_s < SET_STOPS_S && self.metrics.audio_started.is_some_and(|t| t.elapsed().as_secs_f64() > 1.0);
        heard.then_some("Music")
    }

    /// Whether what is played on this output is what Kickline listens to.
    pub fn listens_to(&self, o: &lumen_audio::player::Output) -> Hears {
        let audio = self.set_aside.as_ref().map_or(&self.audio, |a| &a.audio);
        match audio {
            AudioSource::Live(f) => match f.kind {
                lumen_audio::FeedKind::Loopback if f.name == o.name => Hears::All,
                // (A microphone hears the speakers; an interface may well not.)
                lumen_audio::FeedKind::Device if o.usual => Hears::Perhaps,
                _ => Hears::Nothing,
            },
            _ => Hears::Nothing,
        }
    }

    /// While the parts page plays a track where Kickline listens, Kickline
    /// must not take that for a set: it hears silence meanwhile. Should
    /// a set begin after all, the player stops and the set is heard at once.
    pub(super) fn mind_the_player(&mut self, dt: f64, now: Instant) {
        let shown = self.player.as_ref().and_then(|p| p.upgrade());
        if self.player.is_some() && shown.is_none() {
            self.player = None;
        }
        let here = shown.as_ref().filter(|s| s.heard_by_kickline.load(Ordering::Relaxed));
        let plays = here.is_some_and(|s| s.playing());
        if self.mix.decks_play && plays {
            if let Some(s) = here {
                s.stop.store(true, Ordering::Relaxed);
            }
        }
        if self.set_aside.is_none() && plays && !self.mix.decks_play {
            if let AudioSource::Live(f) = &self.audio {
                let silence = AudioFeed::manual(&f.name, f.sample_rate, None);
                silence.push(&[0.0; 64]);
                let audio = std::mem::replace(&mut self.audio, AudioSource::Live(silence));
                self.set_aside = Some(Aside { audio, level: Default::default(), bin: 0.0, look: 0.0, unlike: 0, over: 0.0 });
            }
        }
        let Some(a) = &mut self.set_aside else { return };
        // (What it played last is still on its way for a moment.)
        a.over = if plays { 0.0 } else { a.over + dt };
        let mut set = self.mix.decks_play;
        if let AudioSource::Live(f) = &a.audio {
            f.fill_silence();
            let level = f.bands().raw[lumen_core::AudioBand::Level.index()];
            a.bin += dt * lumen_core::tracklock::RATE as f64;
            while a.bin >= 1.0 {
                a.bin -= 1.0;
                a.level.push_back(level);
            }
            while a.level.len() > (6.0 * lumen_core::tracklock::RATE) as usize {
                a.level.pop_front();
            }
        }
        a.look += dt;
        if a.look >= 0.5 && plays {
            a.look = 0.0;
            if let Some(s) = here.filter(|s| s.comparable.load(Ordering::Relaxed)) {
                let like = s.level().and_then(|p| crate::shown::alike(&(a.level.iter().copied().collect(), now), &p));
                a.unlike = if like.is_some_and(|l| l < crate::shown::SAME) { a.unlike + 1 } else { 0 };
                // (A second and a half of it: a jump to another place takes a moment to be heard.)
                set |= a.unlike >= UNLIKE_IS_A_SET;
            }
        }
        if set {
            if let Some(s) = here {
                s.stop.store(true, Ordering::Relaxed);
            }
            log::info("audio", "a set began: the player on the parts page has stopped".to_string());
        }
        if set || a.over > 1.0 {
            if let Some(a) = self.set_aside.take() {
                self.audio = a.audio;
            }
        }
    }

    /// How loud it was lately, `tracklock::RATE` a second, and up to when.
    pub fn level_lately(&self) -> Option<(Vec<f32>, Instant)> {
        self.lately.level_lately()
    }
}
