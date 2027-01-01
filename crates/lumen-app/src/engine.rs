//! The light engine runs on its own thread, independent of the window:
//! - it renders and sends DMX at a fixed rate (default 44 Hz), even when the
//!   window is hidden, minimised or busy;
//! - it wakes up the moment the audio analyser detects a kick, snare or hat
//!   and sends straight away instead of waiting for the next frame;
//! - with Ableton Link it takes the beat from the Link session, looking a
//!   little ahead so the lights land on the beat despite node/fixture delay.
//!
//! The UI locks the engine only while it builds its widgets.

use crate::metrics::Metrics;
use crate::link::{LinkStatus, LinkSync};
use crate::log;
use lumen_audio::{Analyzer, AudioFeed, DemoBeat, Settings, Wake};
use lumen_core::{AudioBands, Composition, Frame, Rgba, StripPixel};
use lumen_fixtures::{AdvancedOutput, UNIVERSE_SIZE};
use lumen_output::{SendStats, Sender};
use std::collections::BTreeMap;
use std::net::Ipv4Addr;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod by_hand;
mod heard;
mod lights;
mod listening;
mod mix;
mod night;
mod pictures;
mod recording;
mod sending;
mod style;
mod track;
pub use by_hand::ByHand;
pub use listening::Hears;
use listening::Aside;
#[cfg(test)]
pub use recording::describe_control;
pub use recording::Recorder;
pub use lights::{FixtureTest, Sweep, TestStep, Who};
pub use night::SetEvent;
pub use sending::{heard_on, what_is_sent, OtherDesks};
use mix::{beats_to_land, Mix};
use style::StyleWatch;
use track::Track;

/// Where the audio analysis comes from.
pub enum AudioSource {
    Off,
    /// Built-in drum machine, for trying things out without music.
    Demo {
        beat: DemoBeat,
        analyzer: Analyzer,
    },
    /// A device or an app (the stream itself is kept alive by the UI).
    Live(AudioFeed),
}

impl AudioSource {
    pub fn label(&self) -> String {
        match self {
            AudioSource::Off => "Off".into(),
            AudioSource::Demo { .. } => "Demo beat".into(),
            AudioSource::Live(f) => f.label(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SyncSettings {
    /// Follow tempo and beat from an Ableton Link session (rekordbox LINK).
    pub link_enabled: bool,
    /// With Link: fire this many ms early to cancel node/fixture delay.
    pub lookahead_ms: f32,
    /// Regular DMX refresh rate.
    pub send_rate_hz: f32,
    /// Send immediately when a kick/snare/hat is detected.
    pub send_on_hit: bool,
    /// Find the beat from the music itself (Link and the typed BPM help).
    pub audio_clock: bool,
    /// Recognise tracks from the whole rekordbox library by their sound,
    /// before rekordbox logs them (`library`).
    pub recognise_library: bool,
}

impl Default for SyncSettings {
    fn default() -> Self {
        SyncSettings {
            link_enabled: false,
            lookahead_ms: 20.0,
            send_rate_hz: 44.0,
            send_on_hit: true,
            audio_clock: true,
            recognise_library: true,
        }
    }
}

/// How often the whole sound is asked for its tempo and beat (it takes about half a millisecond).
const WHOLE_SOUND_EVERY_S: f64 = 0.5;

/// How long the music must be silent before the lights idle (a real pause before a drop is a few seconds).
const IDLE_AFTER_S: f64 = 12.0;
/// What the DJ turns and presses, on a controller or over OSC (`control`).
pub trait Controls: Send {
    /// What came in since the last time. (May take a moment: not while the lights wait.)
    fn poll(&mut self, map: &lumen_core::controls::ControlMap) -> Vec<lumen_core::controls::Message>;
    /// Do it, and tell the controllers how things stand.
    fn act(&mut self, e: &mut Engine, msgs: Vec<lumen_core::controls::Message>);
}

pub struct Engine {
    /// What Auto played, in order (the set overview).
    pub set_log: Vec<SetEvent>,
    noted: night::Noted,
    /// The look last switched off with "Never use" (its card, its name, when), for Undo.
    pub switched_off: Option<(String, String, f64)>,
    pub comp: Composition,
    pub output: AdvancedOutput,
    pub frame: Frame,
    pub dmx: BTreeMap<(usize, u16), [u8; UNIVERSE_SIZE]>,
    sender: Option<Sender>,
    /// Other desks on our universes, for the outputs that merge them in.
    pub ears: lumen_output::hear::Ears,
    pub sender_stats: Option<SendStats>,
    /// Network port state per lumiverse (same order), while sending.
    pub routes: Vec<lumen_output::RouteState>,
    /// Blackout, sending, a light test, a sweep.
    pub hand: ByHand,
    status: String,
    pub audio: AudioSource,
    pub audio_settings: Settings,
    pub bands: AudioBands,
    pub sync: SyncSettings,
    link: Option<LinkSync>,
    pub link_status: Option<LinkStatus>,
    pub metrics: Metrics,
    pub wake: Arc<Wake>,
    last_tick: Instant,
    /// The moment this tick is for.
    tick_at: Instant,
    /// The player of the page where a track's parts are put right, while that is open (`listen`).
    pub player: Option<std::sync::Weak<crate::shown::Shown>>,
    /// What Kickline listens to, while it is only the player that is heard there.
    set_aside: Option<Aside>,
    /// Time that went by before this tick beyond the longest a tick may be: a freeze.
    missed_s: f64,
    /// Seconds since the last tick spent waiting for the window to let go of
    /// the engine and on the controllers, and how long that tick took.
    held_up: (f64, f64, f64),
    /// The slowest the window was with the engine since then, and what it was showing.
    pub window_held: (f64, String),
    last_send: Instant,
    /// When the next frame is to go out.
    next_send: Instant,
    /// The moving heads.
    pub heads: crate::heads::Heads,
    last_hit_seen: Option<Instant>,
    pub shutdown: bool,
    /// Is output actually working, right now? (for the status bar)
    pub health: OutputHealth,
    /// Per drum (kick, snare, hi-hat): latest rise and the rise needed for a hit (dB).
    pub onset: [(f32, f32); 3],
    /// When each lumiverse last sent, for its refresh-rate cap.
    last_sent: std::collections::HashMap<usize, Instant>,
    /// Who had the lights in the last frame.
    with: Who,
    /// The colour each fixture's pixels were sent, in wiring order (for the
    /// preview: exactly what the lights get).
    pub lights: Vec<Vec<[u8; 3]>>,
    ticks: u32,
    /// Session recording in progress.
    pub recorder: Option<Recorder>,
    /// A whole set being recorded (see set_recording).
    pub set_rec: Option<crate::set_recording::SetRecorder>,
    /// Finds tempo and beat from the audio.
    pub tracker: lumen_audio::BeatTracker,
    pub(crate) clock: lumen_core::Clock,
    /// What the clock decided on the last tick.
    pub clock_out: lumen_core::ClockOut,
    /// Once a second: the clock, the music, Auto and the output (for the report).
    pub trace: crate::trace::Trace,
    /// The track that is playing, and the change to the next.
    pub track: Track,
    pub mix: Mix,
    /// The music style found by itself.
    pub style: StyleWatch,
    /// Kickline watching itself: alerts, and the live status file (None: not written).
    pub monitor: crate::monitor::Monitor,
    pub status_path: Option<std::path::PathBuf>,
    /// rekordbox's watcher and the controller ports: the engine reads both
    /// itself, so they keep working when the window isn't being drawn.
    pub rekordbox: Option<std::sync::Arc<std::sync::Mutex<crate::rekordbox::Status>>>,
    rekordbox_synced: f64,
    pub controls_io: Option<Arc<Mutex<dyn Controls>>>,
    /// The music source that should be playing and isn't there, by name (see `lose_audio`).
    pub missing: Option<String>,
    /// The tempo was tapped or typed since the music source last changed.
    pub tempo_by_hand: bool,
    /// Recent taps of the TAP button.
    taps: Vec<Instant>,
    /// The beat tracker's last tempo, and whether it hears a clear beat.
    tracker_seen: (f64, bool),
    pub alerts_dir: Option<std::path::PathBuf>,
    #[cfg(test)]
    pub(crate) force_port_down_for_test: bool,
    /// Tests: the analysis to use instead of the audio source's.
    #[cfg(test)]
    pub(crate) bands_for_test: Option<AudioBands>,
    /// Watches for a drop the playing track's waveform forecast being confirmed by the sound.
    impact: lumen_core::impact::ImpactWatch,
    /// The watch's clock (seconds of engine time).
    impact_t: f64,
    /// Drops landed this way since the engine started.
    pub impacts: u32,
    /// What the lights showed at the last tick (trails), and how long ago that was.
    glow: Glow,
    tick_s: f32,
    /// What was heard lately, for telling which track plays and where in it.
    lately: heard::Lately,
    /// When the whole sound was last asked for its beat.
    whole_sound_at: f64,
    /// How far back the newest kick or snare was timed when the beat tracker took it (ms).
    hit_timed_back_ms: f32,
    /// The tempo the user typed or tapped (the one the demo beat plays at).
    manual_bpm: f64,
    /// The tempo the clock last wrote, to tell a user edit from our own.
    wrote_bpm: f64,
    pub time_s: f64,
    /// Not the set's lights but a try beside them (the player on the parts
    /// page): what it does isn't written in the night's log.
    pub rehearses: bool,
    seen_hits: [u64; 2],
    prev_section: Option<lumen_core::Section>,
    /// Seconds since the music last made a sound.
    quiet_s: f64,
    /// The DJ's bass knob, by what is heard or by Mixxx's word.
    bass_cut: lumen_core::basscut::BassCut,
    quiet_hits: u64,
    /// Times a tick panicked and the engine carried on.
    pub panics: u32,
    #[cfg(test)]
    panic_next: bool,
}

impl Engine {
    pub fn new(comp: Composition, output: AdvancedOutput) -> Self {
        let frame = comp.render();
        Engine {
            comp,
            output,
            frame,
            dmx: BTreeMap::new(),
            sender: None,
            ears: Default::default(),
            sender_stats: None,
            routes: Vec::new(),
            trace: crate::trace::Trace::default(),
            hit_timed_back_ms: 0.0,
            track: Track::default(),
            mix: Mix::default(),
            style: StyleWatch::default(),
            monitor: Default::default(),
            status_path: None,
            set_rec: None,
            rekordbox: None,
            rekordbox_synced: f64::NEG_INFINITY,
            controls_io: None,
            missing: None,
            tempo_by_hand: false,
            taps: Vec::new(),
            tracker_seen: (0.0, false),
            whole_sound_at: 0.0,
            alerts_dir: None,
            #[cfg(test)]
            force_port_down_for_test: false,
            #[cfg(test)]
            bands_for_test: None,
            impact: Default::default(),
            impact_t: 0.0,
            glow: Vec::new(),
            tick_s: 0.0,
            impacts: 0,
            lately: Default::default(),
            hand: ByHand::default(),
            status: "DMX output off".into(),
            audio: AudioSource::Off,
            audio_settings: Settings::default(),
            bands: AudioBands::default(),
            sync: SyncSettings::default(),
            link: None,
            link_status: None,
            metrics: Metrics::default(),
            wake: Arc::new(Wake::default()),
            last_tick: Instant::now(),
            tick_at: Instant::now(),
            player: None,
            set_aside: None,
            missed_s: 0.0,
            held_up: Default::default(),
            window_held: Default::default(),
            last_send: Instant::now(),
            next_send: Instant::now(),
            heads: crate::heads::Heads::begin(),
            last_hit_seen: None,
            shutdown: false,
            onset: [(0.0, 0.0); 3],
            health: Default::default(),
            last_sent: Default::default(),
            with: Who::default(),
            lights: Vec::new(),
            ticks: 0,
            recorder: None,
            tracker: Default::default(),
            clock: Default::default(),
            clock_out: Default::default(),
            manual_bpm: 120.0,
            wrote_bpm: 0.0,
            time_s: 0.0,
            seen_hits: [0; 2],
            prev_section: None,
            set_log: Vec::new(),
            noted: Default::default(),
            switched_off: None,
            rehearses: false,
            quiet_s: 0.0,
            bass_cut: Default::default(),
            quiet_hits: 0,
            panics: 0,
            #[cfg(test)]
            panic_next: false,
        }
    }

    /// Seconds the engine has been running.
    pub fn uptime_s(&self) -> f64 {
        self.time_s
    }

    /// Skip: another look for this part, now. (Not while the look is held.)
    pub fn skip_look(&mut self) {
        if self.comp.director.on && !self.comp.idle && !self.comp.director_rt.held() {
            self.pressed("skip", "");
            self.comp.director_rt.skip = true;
        }
    }

    /// The colours after these.
    pub fn next_colours(&mut self) {
        self.pick_colours((self.comp.palettes.active + 1) % self.comp.palettes.list.len().max(1));
    }

    /// These colours, if there are that many.
    pub fn pick_colours(&mut self, i: usize) {
        if let Some(p) = self.comp.palettes.list.get(i) {
            let name = p.name.clone();
            self.pressed("colours", &name);
            self.comp.palettes.select(i, self.comp.beat);
        }
    }

    pub fn set_flash_safe(&mut self, on: bool) {
        self.pressed("flash-safe", if on { "on" } else { "off" });
        self.comp.director.flash_safe = on;
    }

    /// Hold to build, and let go to drop.
    pub fn hold_to_build(&mut self, down: bool) {
        self.pressed(if down { "hold to build" } else { "let go to drop" }, "");
        if down {
            self.comp.sections.force(lumen_core::Section::BuildUp, 64);
        } else {
            self.comp.sections.force(lumen_core::Section::Drop, 16);
        }
    }

    /// Auto keeps to the colours that were picked, or doesn't.
    pub fn lock_colours(&mut self, lock: bool) {
        self.pressed("lock colours", if lock { "on" } else { "off" });
        self.comp.director.palettes = !lock;
    }

    /// Hold the look, or let it go. (With Auto off there is none to hold.)
    pub fn set_hold(&mut self, hold: bool) {
        if hold && !self.comp.director.on {
            return;
        }
        self.pressed(if hold { "hold" } else { "hold released" }, "");
        self.comp.director_rt.hold(hold);
    }

    /// Auto on or off, by hand. Either way nothing is held.
    pub fn set_auto(&mut self, on: bool) {
        self.pressed(if on { "auto on" } else { "auto off" }, "");
        self.comp.director.on = on;
        self.comp.director_rt.hold(false);
    }

    /// Go to a cue.
    pub fn go_to_cue(&mut self, i: usize) {
        if let Some(name) = self.comp.cues.get(i).map(|c| c.name.clone()) {
            self.pressed("cue", &name);
            self.comp.go_to_cue(i);
        }
    }

    /// Go: the cue after the last.
    pub fn next_cue(&mut self) {
        if let Some(i) = self.comp.next_cue() {
            self.go_to_cue(i);
        }
    }

    /// Play this look (by its id) or effect file ("fx:<id>") now.
    pub fn play_scene(&mut self, id: &str) {
        self.pressed("scene", id);
        self.comp.director_rt.preview = Some(id.to_string());
    }

    fn period(&self) -> Duration {
        Duration::from_secs_f32(1.0 / self.sync.send_rate_hz.clamp(10.0, 120.0))
    }

    /// Advance the clock, read audio, render, map and send.
    pub fn tick(&mut self, woke_by_hit: bool) {
        let now = Instant::now();
        let real = now.duration_since(self.last_tick).as_secs_f64();
        let dt = real.min(LONGEST_TICK_S);
        self.missed_s = real - dt;
        self.last_tick = now;
        let (window, controllers, tick) = std::mem::take(&mut self.held_up);
        let showing = std::mem::take(&mut self.window_held);
        if real >= FREEZE_S {
            self.note_freeze(real, what_froze(real, window, controllers, tick), showing);
        }
        self.step(dt, woke_by_hit, now);
        self.held_up.2 = now.elapsed().as_secs_f64();
    }

    /// The lights stood still for `gap` seconds: into the log and the set
    /// recording, with what held them up and how much sound came in meanwhile
    /// (none: the whole computer stood still).
    fn note_freeze(&mut self, gap: f64, what: &str, showing: (f64, String)) {
        log::warn("engine", format!("The lights stood still for {gap:.2} s, held up by {what}{}", if showing.0 > 0.1 { format!(" (the window: {:.2} s on {})", showing.0, showing.1) } else { String::new() }));
        if let Some(r) = &mut self.set_rec {
            let window = (showing.0 > 0.1).then(|| serde_json::json!({ "s": (showing.0 * 1000.0).round() / 1000.0, "showing": showing.1 }));
            r.event("freeze", "", serde_json::json!({ "s": (gap * 1000.0).round() / 1000.0, "held_up_by": what, "window": window }));
        }
    }

    /// Show mode: keep the night going. Output and Auto stay on, and it says
    /// whether the music source needs reopening. Does nothing when show mode is off.
    pub fn keep_show_going(&mut self) -> bool {
        if !self.comp.director.show_mode {
            return false;
        }
        self.hand.send(true);
        self.comp.director.on = true;
        matches!(self.audio, AudioSource::Off)
    }

    /// A tick that survives a panic: the engine logs it, clears what Auto was
    /// doing and carries on next tick, so one bad frame never ends the night.
    /// Returns false if it panicked.
    pub fn tick_guarded(&mut self, woke_by_hit: bool) -> bool {
        let ok = log::carry_on(|| {
            #[cfg(test)]
            if std::mem::take(&mut self.panic_next) {
                panic!("test panic");
            }
            self.tick(woke_by_hit)
        })
        .is_some();
        if !ok {
            self.panics += 1;
            log::error("engine", format!("The engine hit an error and restarted its show state ({} so far); the lights carry on.", self.panics));
            self.comp.director_rt = Default::default();
            self.comp.auto.clear();
            self.last_tick = Instant::now();
            self.last_send = Instant::now();
            self.next_send = self.last_send + self.period();
        }
        ok
    }

    /// One tick of `dt` seconds (the real one, or a made-up one in tests).
    pub(crate) fn step(&mut self, dt: f64, woke_by_hit: bool, now: Instant) {
        // (What is heard is kept by the clock on the wall, freeze or not.)
        let real = dt + std::mem::take(&mut self.missed_s);
        self.time_s += dt;
        self.tick_s = dt as f32;
        self.tick_at = now;
        self.mind_the_player(dt, now);
        self.comp.time_s = self.time_s;
        // The tempo the user set by hand: anything that isn't what we wrote last tick.
        if (self.comp.bpm - self.wrote_bpm).abs() > 1e-9 {
            self.manual_bpm = self.comp.bpm;
        }

        // What is heard, and the beat in it.
        self.read_audio(dt);
        self.time_the_hits();
        let link = self.read_link();
        let beat = self.find_the_beat(link.as_ref());
        // Which track it is, and where in it we are.
        self.lately.loudness(&self.bands.raw, real, now);
        self.sync_rekordbox();
        let part = self.follow_the_track(dt, now);
        self.change_tracks(dt, part, now);
        // The clock all the lights go by, and the style.
        self.set_the_clock(dt, &beat, link.as_ref());
        self.watch_style();
        self.drop_on_the_one();
        // And the lights.
        self.ticks = self.ticks.wrapping_add(1);
        self.show_auto_the_stage();
        self.update_audio(dt);
        let sent_at = self.draw_and_send(dt, woke_by_hit);
        if self.trace.due(self.time_s) {
            self.record_trace(&beat, link.as_ref());
        }
        self.note_hit_latency(sent_at, woke_by_hit);
        self.listen_to_the_sound(real);
    }

    /// A word on what was just done, until the next is sent.
    pub fn say(&mut self, what: String) {
        self.status = what;
    }

    pub fn status(&self) -> &str {
        &self.status
    }

    pub fn sound_is_on(&self) -> bool {
        !matches!(self.audio, AudioSource::Off)
    }

    /// The input's delay (s).
    fn latency_s(&self) -> f32 {
        self.metrics.input_latency_ms / 1000.0
    }

    /// The lights fire this much before they are seen, to make up for the output's delay (s).
    fn fire_early_s(&self) -> f64 {
        (self.sync.lookahead_ms.max(0.0) / 1000.0) as f64
    }

    /// Time each hit by when it played, not when this tick noticed it: a hit
    /// can be a whole frame old by now, which used to make the beat grid sit
    /// late by up to a frame and wander with the frame rate.
    fn time_the_hits(&mut self) {
        if !self.sound_is_on() {
            self.seen_hits = [0; 2];
            return;
        }
        let strength = self.bands.raw[1] + self.bands.raw[2];
        let hits = [self.bands.hits[0], self.bands.hits[1]];
        let back = self.hit_age_s();
        for (k, snare) in [(0, false), (1, true)] {
            if hits[k] > self.seen_hits[k] {
                self.hit_timed_back_ms = (back * 1000.0) as f32;
                self.tracker.onset(self.time_s - back, strength, snare);
            }
        }
        self.seen_hits = hits;
    }

    /// Link, if it is on.
    fn read_link(&mut self) -> Option<lumen_core::LinkClock> {
        if !self.sync.link_enabled {
            if let Some(l) = &mut self.link {
                l.set_enabled(false);
            }
            self.link_status = None;
            return None;
        }
        let bpm = self.comp.bpm;
        let link = self.link.get_or_insert_with(|| LinkSync::new(bpm));
        link.set_enabled(true);
        let st = link.clock(0);
        let clock = lumen_core::LinkClock { peers: st.peers, tempo: st.tempo, beat: st.beat };
        self.link_status = Some(st);
        Some(clock)
    }

    /// The beat in what is heard, with Link and the track's own tempo as helpers.
    fn find_the_beat(&mut self, link: Option<&lumen_core::LinkClock>) -> lumen_audio::BeatReading {
        // Link counts only while the clock is following it (an old Link tempo is ignored).
        self.tracker.hint_tempo(link.filter(|l| l.peers > 0 && self.clock.following_link()).map(|l| l.tempo));
        // The playing track's own tempo keeps the tracker in its pitch range, Link or not
        // (so it can tell when Link holds an old tempo).
        self.tracker.guide(self.track.bpm.filter(|_| self.logged_track_may_be_playing()));
        if self.sound_is_on() && self.time_s >= self.whole_sound_at + WHOLE_SOUND_EVERY_S {
            self.whole_sound_at = self.time_s;
            if let Some((pulse, age_s)) = self.pulse() {
                let tempo = pulse.tempo(self.usual_tempos());
                self.tracker.whole_sound(self.time_s - age_s, tempo, tempo.and_then(|t| pulse.beat(t.bpm)));
            }
        }
        if self.ticks.is_multiple_of(88) {
            self.tracker.resolve_bar();
        }
        let r = self.tracker.update(self.time_s);
        self.tracker_seen = (r.tempo, r.locked && r.tempo_conf > 0.5);
        r
    }

    /// The place in the playing track, when its waveform or its sound matched,
    /// and the part of the song its own parts say it is.
    fn follow_the_track(&mut self, dt: f64, now: Instant) -> Option<lumen_core::Section> {
        use lumen_core::AudioBand as B;
        let raw = |b: B| self.bands.raw[b.index()];
        let now = track::Now { at: now, dt, latency_s: self.latency_s(), fire_early_s: self.fire_early_s(), low: (raw(B::Sub) + raw(B::Bass)) as f64, music: raw(B::Level) > MUSIC_LEVEL };
        // Always handed over: Link still comes first, but the matched track's tempo
        // is how the clock tells an old Link tempo from a live one.
        let place = self.track.place(&now);
        self.clock.set_track(place.map(|(t, _, _)| t));
        self.comp.sections.follow_phrase(place.and_then(|(_, phrase, _)| phrase));
        self.comp.sections.follow_track(place.and_then(|(_, _, bar)| bar));
        // (A style auto-detect guessed doesn't overrule the playing track's own parts.)
        self.comp.sections.follow_map_in_every_style(self.comp.director.auto_style);
        let part = self.track.follow(&now);
        self.comp.drop_size = self.track.next.drop_size;
        part
    }

    /// From one track to the next: the part stays until the next one is
    /// recognised, and so does the look until that one takes over.
    fn change_tracks(&mut self, dt: f64, part: Option<lumen_core::Section>, now: Instant) {
        self.comp.sections.follow_map(self.mix.part(dt, self.track.lock.as_ref(), part));
        let followed = self.track.lock.as_ref().filter(|_| part.is_some());
        let id = followed.map(|l| track_number(&l.track.content_id));
        if self.mix.takes_over(dt, followed) {
            // (Beside the old one already, by Mixxx's faders: then the two only change places.)
            if !id.is_some_and(|id| self.comp.take_over(id)) {
                self.comp.director_rt.new_track(followed.map_or(4.0, |l| beats_to_land(l, now)));
            }
        }
        self.comp.director_rt.mixing(self.mix.next_up.is_some());
        self.comp.track_id = id;
        self.comp.other_track = part.and_then(|_| self.mix.other_track(now, self.latency_s(), self.fire_early_s(), self.bar_beats()));
        // (Kept only where it is followed: not every style goes by the track's parts.)
        self.track.part = part.filter(|_| self.comp.sections.following_map());
    }

    fn bar_beats(&self) -> f64 {
        self.comp.director.genre.profile().beats_per_bar.clamp(2, 12) as f64
    }

    /// Decide the clock: the audio first, Link and the typed BPM as helpers.
    /// And how far off the next part is by it.
    fn set_the_clock(&mut self, dt: f64, r: &lumen_audio::BeatReading, link: Option<&lumen_core::LinkClock>) {
        let heard = (self.sound_is_on() && self.sync.audio_clock).then_some(lumen_core::AudioClock {
            tempo: r.tempo,
            beat: r.beat,
            bar_pos: r.bar_pos,
            tempo_conf: r.tempo_conf,
            bar_conf: r.bar_conf,
            locked: r.locked,
            bar_len: self.tracker.beats_per_bar.clamp(2, 12) as f64,
        });
        let lookahead = (self.sync.lookahead_ms / 1000.0) as f64;
        let out = self.clock.step(dt, heard.as_ref(), link, self.manual_bpm, lookahead);
        let (part, next, beats) = (self.track.part, self.track.next, |s: f64| s * out.tempo / 60.0);
        self.comp.part_ahead = part.and(next.part_in_s).map(|s| (beats(s) / self.bar_beats()) as f32);
        self.comp.drop_ahead = part.and(next.drop_in_s).map(|s| beats(s) as f32);
        self.comp.sure_drop = self.track.place_ok && part == Some(lumen_core::Section::Drop);
        self.comp.set_clock_out(&out);
        self.wrote_bpm = self.comp.bpm;
        self.clock_out = out;
    }

    /// A drop always lands on a "1".
    fn drop_on_the_one(&mut self) {
        let section = self.comp.sections.current();
        let was = self.prev_section.replace(section);
        if section == lumen_core::Section::Drop && was.is_some_and(|w| w != section) && !self.comp.sections.is_forced() {
            self.tracker.anchor_bar(self.time_s);
        }
    }

    /// Auto gives each group its own motion: tell it the groups now and then.
    fn show_auto_the_stage(&mut self) {
        if self.ticks % 20 != 1 {
            return;
        }
        self.comp.stage_mid = stage_mid(&self.output);
        if self.comp.director.on {
            self.comp.auto_groups = self.output.group_names();
            self.comp.auto_roles = self.output.roles.clone();
            self.comp.auto_shapes = group_shapes(&self.output);
        }
    }

    /// The frame, from the picture to the packets. When it was sent.
    fn draw_and_send(&mut self, dt: f64, woke_by_hit: bool) -> Instant {
        let t = Instant::now();
        let mut drawn = lumen_core::Drawn::default();
        self.frame = self.comp.render_drawn(&|_| None, &mut drawn);
        self.note_the_night();
        self.heads.step(&self.output, &self.comp, &self.frame, dt as f32);
        Metrics::smooth(&mut self.metrics.render_ms, t.elapsed().as_secs_f32() * 1000.0);
        self.send_dmx(&mut drawn);
        let sent_at = Instant::now();
        drawn.judge();
        self.metrics.output_tick(dt as f32 * 1000.0);
        self.last_send = sent_at;
        self.next_send = next_send(self.next_send, sent_at, self.period(), woke_by_hit);
        sent_at
    }

    /// Hit -> DMX latency: from the analyser detecting a hit to the packet leaving.
    fn note_hit_latency(&mut self, sent_at: Instant, woke_by_hit: bool) {
        let last_hit = match &self.audio {
            AudioSource::Demo { analyzer, .. } => analyzer.last_hit_at,
            AudioSource::Live(f) => f.analyzer.lock().ok().and_then(|a| a.last_hit_at),
            AudioSource::Off => None,
        };
        if let Some(h) = last_hit.filter(|h| self.last_hit_seen != Some(*h)) {
            self.last_hit_seen = Some(h);
            self.metrics.note_hit_latency(sent_at.duration_since(h).as_secs_f32() * 1000.0, woke_by_hit);
        }
    }

    /// The style found by itself, where the DJ wants that.
    fn watch_style(&mut self) {
        if !self.comp.director.auto_style {
            return self.style.rest();
        }
        let track = self.track.playing();
        let mut style = std::mem::take(&mut self.style);
        let now = style::Now { clock: &self.clock_out, part: self.comp.sections.current(), kicks: self.bands.hits[0], kick_age_s: &|| self.hit_age_s() };
        let to = style.watch(self.comp.director.genre, track, &now);
        self.style = style;
        if let Some(genre) = to {
            let was = std::mem::replace(&mut self.comp.director.genre, genre);
            if genre != was && !self.rehearses {
                log::info("auto", format!("style: {} ({})", genre.name(), self.style.why.as_deref().unwrap_or("")));
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn heard_total_for_test(&self) -> usize {
        self.lately.total
    }

    #[cfg(test)]
    pub(crate) fn heard_env_for_test(&self) -> Vec<f32> {
        self.lately.levels_for_test()
    }

    /// What was heard, as the matcher wants it (None until there's enough).
    pub fn heard(&self) -> Option<crate::rekordbox::Heard> {
        self.lately.for_the_matcher(self.clock_out.tempo, self.tracker_seen)
    }

    /// Four times a second: hand what was heard to rekordbox's matcher and
    /// take back the playing track and the lock.
    fn sync_rekordbox(&mut self) {
        if self.time_s - self.rekordbox_synced < 0.25 {
            return;
        }
        self.rekordbox_synced = self.time_s;
        let Some(rb) = self.rekordbox.clone() else { return };
        let heard = self.heard();
        let Ok(mut rb) = rb.lock() else { return };
        if let Some(h) = heard {
            rb.heard = Some(h);
        }
        if let Ok(mut l) = rb.library.lock() {
            l.on = self.sync.recognise_library;
        }
        self.track.read(&rb);
        self.mix.read(&rb);
        if let Some(r) = &mut self.set_rec {
            // What the sound says is playing (to check later against what rekordbox logged), and the library.
            let title = |id: &str| rb.loaded.iter().find(|l| l.content_id == id).map(|l| l.label.clone()).or_else(|| rb.library.lock().ok()?.tracks.get(id).map(|t| t.label()));
            let sound = rb.sound.as_ref().map(|s| (s.id.clone(), title(&s.id), rb.recent.iter().any(|p| p.content_id == s.id)));
            r.event("sound", &rb.sound.as_ref().map_or("-".into(), |s| format!("{} {}", s.id, s.sure())), serde_json::json!({ "content_id": sound.as_ref().map(|s| &s.0), "track": sound.as_ref().and_then(|s| s.1.clone()), "logged": sound.as_ref().map(|s| s.2), "score": rb.sound.as_ref().map(|s| s.found.score), "end_s": rb.sound.as_ref().map(|s| s.found.end_s), "how": rb.sound.as_ref().map(|s| s.how.name()), "sure": rb.sound.as_ref().map(|s| s.sure()) }));
            // And the one it hears coming in under that, before it takes over.
            r.event("next", rb.sound_next.as_ref().map_or("-", |n| n.id.as_str()), serde_json::json!({ "content_id": rb.sound_next.as_ref().map(|n| &n.id), "track": rb.sound_next.as_ref().and_then(|n| title(&n.id)), "score": rb.sound_next.as_ref().map(|n| n.found.score), "end_s": rb.sound_next.as_ref().map(|n| n.found.end_s) }));
            if let Ok(l) = rb.library.lock() {
                r.event("library", &l.status(), serde_json::json!({ "on": l.on, "status": l.status(), "look_ms": rb.sound_look_ms }));
            }
            // What Mixxx says of its decks: when it changes, and every ten seconds.
            let d = &rb.decks;
            let decks: Vec<_> = d.decks.iter().map(|(track, plays, loud)| serde_json::json!({ "track": track, "playing": plays, "loud": loud })).collect();
            let key = format!("{} {} {:?} {:?} {:?} {}", d.there, d.led, d.lead, d.waiting, d.decks.iter().map(|x| (&x.0, x.1)).collect::<Vec<_>>(), if d.there { r.seconds() as u64 / 10 } else { 0 });
            r.event("mixxx", &key, serde_json::json!({ "there": d.there, "led": d.led, "another": d.another, "lead": d.lead, "waiting": d.waiting, "decks": decks, "off_ms": d.off_ms, "delay_ms": d.delay_ms, "problem": d.problem }));
            for l in rb.loaded.iter().chain(&rb.deck_tracks) {
                r.track(&l.content_id, &l.label, &l.analysis);
                if l.map.get().is_some() {
                    r.measured(&l.content_id, &l.map_status_unnamed());
                }
                if let Some(Ok(m)) = l.map.get() {
                    r.trackmap(&l.content_id, m);
                    r.put_right(&l.content_id, l.parts.mine());
                }
                if l.print.get().is_some() {
                    r.printed(&l.content_id);
                }
            }
        }
    }

    /// Read the controllers and OSC and act on them (here, not in the window).
    pub fn read_controls(&mut self) {
        let Some(io) = self.controls_io.clone() else { return };
        let map = self.comp.controls.clone();
        if let Ok(mut io) = io.lock() {
            let msgs = io.poll(&map);
            io.act(self, msgs);
        };
    }

    /// Tap tempo: the tempo from the last few taps, and the beat lined up with this one.
    pub fn tap(&mut self, shift: bool) {
        self.tap_at(shift, Instant::now());
    }

    pub(crate) fn tap_at(&mut self, shift: bool, now: Instant) {
        self.tempo_by_hand = true;
        let taps = &mut self.taps;
        if taps.last().is_some_and(|l| now.saturating_duration_since(*l).as_secs_f64() > 2.0) {
            taps.clear();
        }
        taps.push(now);
        if taps.len() > 8 {
            taps.remove(0);
        }
        if taps.len() >= 2 {
            let n = taps.len() - 1;
            let span = taps[n].saturating_duration_since(taps[0]).as_secs_f64();
            let bpm = 60.0 * n as f64 / span.max(1e-3);
            if (20.0..=300.0).contains(&bpm) {
                self.comp.bpm = (bpm * 10.0).round() / 10.0;
            }
        }
        let b = self.comp.beat;
        self.comp.beat = if shift { (b / 4.0).round() * 4.0 } else { b.round() };
    }

    /// How loud the low end is when the music is full, as far as it has
    /// been heard (None: nothing yet). Worth keeping between launches.
    /// (Not from the demo song, which says nothing about the DJ's levels.)
    pub fn heard_full_level(&self) -> Option<f64> {
        if matches!(self.audio, AudioSource::Demo { .. }) {
            return None;
        }
        self.track.full_level()
    }

    /// Start from the full level kept last time, so tonight's first track
    /// isn't judged against nothing but itself: neither the place the lock
    /// claims in it, nor its parts by ear.
    pub fn remember_heard_full(&mut self, level: f64) {
        self.track.remember_full(level);
        self.comp.sections.remember_full(level as f32);
    }

    /// The track Kickline hears, and how far into it, for the line under
    /// the Play screen's waveform. With none recognised: the one the DJ app shows.
    pub fn now_playing(&self, now: Instant) -> Option<String> {
        self.track.words(now, self.latency_s())
    }

    /// What is known of the music still to come: the playing track from here
    /// on, while the lights follow its parts.
    pub fn sight(&self, now: Instant) -> crate::ahead::Sight {
        self.track.sight(now, self.latency_s())
    }

    /// The track heard coming in under the one playing: its name, and what is to come of it.
    pub fn next_sight(&self, now: Instant) -> Option<(String, crate::ahead::Ahead)> {
        self.mix.next_up.as_ref().map(|l| (l.track.label.clone(), track::ahead_of(l, l.track.parts.get().unwrap_or_default(), now, self.latency_s())))
    }

    /// Where the song's parts come from right now, in a few words, while the
    /// place in the playing track is known (None otherwise: from listening).
    pub fn parts_note(&self) -> Option<String> {
        self.track.parts_note()
    }

    /// Whether the track rekordbox logged last can be the one that's heard.
    /// While tracks are recognised by their sound and none is, it is not: it
    /// was logged for a set before, or another program is playing.
    fn logged_track_may_be_playing(&self) -> bool {
        !self.sync.recognise_library || self.track.lock.is_some()
    }

    /// The tempos music of this style has: they pick between a tempo and its double, or three to two.
    fn usual_tempos(&self) -> (f64, f64) {
        use lumen_core::Genre as G;
        if self.comp.director.auto_style {
            // (The style is itself guessed from the tempo.)
            return (120.0, 205.0);
        }
        match self.comp.director.genre {
            G::HardDance => (135.0, 205.0),
            G::DrumAndBass => (160.0, 185.0),
            G::Techno | G::Trance => (122.0, 155.0),
            G::House | G::Edm => (112.0, 140.0),
            G::HipHop => (90.0, 115.0),
        }
    }

}

/// What the status bar needs to say whether output is alive.
#[derive(Clone, Debug, Default)]
pub struct OutputHealth {
    pub last_ok: Option<Instant>,
    pub last_error: Option<(Instant, String)>,
    /// Sends that failed in the latest frame.
    pub failing: usize,
    /// What was sent in the latest frame: the universes, and of DDP and USB
    /// (which have none) one for each output.
    pub universes: Vec<(lumen_fixtures::Protocol, u16)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputState {
    Off,
    /// Packets are leaving, no errors.
    Live,
    /// Some universes fail.
    Partial,
    /// Output is on but nothing has gone out for a moment.
    Dead,
    /// On, but nothing to send (no fixtures).
    Idle,
}

impl OutputHealth {
    pub fn state(&self, enabled: bool) -> OutputState {
        if !enabled {
            return OutputState::Off;
        }
        let ok_recent = self.last_ok.is_some_and(|t| t.elapsed() < Duration::from_millis(600));
        let err_recent = self.last_error.as_ref().is_some_and(|(t, _)| t.elapsed() < Duration::from_millis(600));
        match (ok_recent, err_recent) {
            (true, false) => OutputState::Live,
            (true, true) => OutputState::Partial,
            (false, true) => OutputState::Dead,
            (false, false) if self.universes.is_empty() && self.last_error.is_none() => OutputState::Idle,
            (false, false) => OutputState::Dead,
        }
    }
}

/// "0–3, 10, 12–13": universes as short ranges.
pub fn universe_ranges(mut u: Vec<u16>) -> String {
    u.sort_unstable();
    u.dedup();
    let mut out = Vec::new();
    let mut i = 0;
    while i < u.len() {
        let start = u[i];
        let mut end = start;
        while i + 1 < u.len() && u[i + 1] == end + 1 {
            i += 1;
            end = u[i];
        }
        out.push(if start == end { start.to_string() } else { format!("{start}–{end}") });
        i += 1;
    }
    out.join(", ")
}

/// Minimum gap between packets when a hit triggers an early send.
const MIN_GAP: Duration = Duration::from_millis(4);

/// The longest step the show takes at once: after a freeze it goes on from
/// where it was, rather than jump.
const LONGEST_TICK_S: f64 = 0.2;
/// A gap between two ticks that is written down as a freeze.
const FREEZE_S: f64 = 0.25;

/// What held the lights up for `gap` seconds, of which this many went on
/// waiting for the window to let go of the engine, on the controllers, and in
/// the tick before.
fn what_froze(gap: f64, window: f64, controllers: f64, tick: f64) -> &'static str {
    let most = window.max(controllers).max(tick);
    match most {
        m if m < gap * 0.5 => "the computer",
        m if m == window => "the window",
        m if m == controllers => "the controllers",
        _ => "the lights' own work",
    }
}

/// Run the engine until `shutdown` is set.
pub fn spawn(engine: Arc<Mutex<Engine>>) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("lumen-engine".into())
        .spawn(move || {
            crate::priority::lights_first();
            run(engine)
        })
        .expect("spawn engine thread")
}

/// When the frame after this one is to go out: a period after this one was
/// due, not after it went, or the moment each is late by adds up. (44 a second
/// came out as 41 to 43 in the sets recorded up to 27 December 2026.) One sent
/// early, on a hit, starts the count again. After a hold-up the next ones
/// follow a little closer, never in a burst.
fn next_send(due: Instant, sent: Instant, period: Duration, early: bool) -> Instant {
    if early {
        return sent + period;
    }
    (due + period).max(sent + period.mul_f64(0.75))
}

fn run(engine: Arc<Mutex<Engine>>) {
    // The engine, and how long the window kept it.
    let mut waited = 0.0f64;
    let take = |waited: &mut f64| {
        let t = Instant::now();
        let e = engine.lock().ok()?;
        *waited += t.elapsed().as_secs_f64();
        Some(e)
    };
    loop {
        let (wake, timeout, send_on_hit) = {
            let Some(mut e) = take(&mut waited) else { return };
            if e.shutdown {
                // (It says goodbye to the lights on sACN.)
                e.sender = None;
                return;
            }
            let due = e.next_send;
            (
                e.wake.clone(),
                due.saturating_duration_since(Instant::now()),
                e.sync.send_on_hit,
            )
        };
        let mut woke = !timeout.is_zero() && wake.wait(timeout);
        if woke && !send_on_hit {
            // Not sending early: wait out the rest of the period.
            woke = false;
            let left = {
                let Some(e) = take(&mut waited) else { return };
                e.next_send.saturating_duration_since(Instant::now())
            };
            std::thread::sleep(left);
        }
        // Controllers and OSC: poll the ports without holding the engine (a
        // MIDI rescan can take a moment), then act on what came in.
        let Some((io, map)) = take(&mut waited).map(|e| (e.controls_io.clone(), e.comp.controls.clone())) else { return };
        let polled = Instant::now();
        let msgs = io.as_ref().and_then(|io| io.lock().ok().map(|mut io| io.poll(&map))).unwrap_or_default();
        let polled = polled.elapsed().as_secs_f64();
        let Some(mut e) = take(&mut waited) else { return };
        if let Some(Ok(mut io)) = io.as_ref().map(|io| io.lock()) {
            io.act(&mut e, msgs);
        }
        if woke {
            let since = e.last_send.elapsed();
            if since < MIN_GAP {
                drop(e);
                std::thread::sleep(MIN_GAP - since);
                let Some(e2) = take(&mut waited) else { return };
                e = e2;
            }
        }
        (e.held_up.0, e.held_up.1) = (std::mem::take(&mut waited), polled);
        e.tick_guarded(woke);
    }
}

#[cfg(test)]
mod health_tests {
    use super::*;

    #[test]
    fn sweep_chase_never_holds_more_than_three_channels() {
        let sw = Sweep::new(0, 4);
        let f = sw.frame();
        assert_eq!(f.iter().filter(|&&b| b > 0).count(), 3);
        let all = Sweep { all: true, ..sw };
        assert!(all.frame().iter().all(|&b| b == 128));
    }

    #[test]
    fn ranges() {
        assert_eq!(universe_ranges(vec![3, 0, 1, 2, 10, 12, 13]), "0–3, 10, 12–13");
        assert_eq!(universe_ranges(vec![5]), "5");
    }

    #[test]
    fn states() {
        let mut h = OutputHealth::default();
        assert_eq!(h.state(false), OutputState::Off);
        assert_eq!(h.state(true), OutputState::Idle);
        h.last_ok = Some(Instant::now());
        h.universes = vec![(lumen_fixtures::Protocol::ArtNet, 0)];
        assert_eq!(h.state(true), OutputState::Live);
        h.last_error = Some((Instant::now(), "x".into()));
        assert_eq!(h.state(true), OutputState::Partial);
        h.last_ok = Some(Instant::now() - Duration::from_secs(2));
        assert_eq!(h.state(true), OutputState::Dead);
    }
}

#[cfg(test)]
mod tests;

type Dmx = BTreeMap<(usize, u16), [u8; UNIVERSE_SIZE]>;

/// What each light of each fixture showed a moment ago, for the trails.
type Glow = Vec<Vec<[f32; 3]>>;

/// Lay a show over the lights: `main` is its picture for fixtures outside
/// every group and `stage` its strip clips. `instead` can give a light another
/// colour altogether (the fixture test, blackout). Returns the DMX, and what
/// each light of each fixture shows.
fn onto_the_lights(output: &AdvancedOutput, comp: &Composition, main: &Frame, stage: &lumen_core::composition::StripStage, drawn: &mut lumen_core::Drawn, instead: &dyn Fn(&StripPixel) -> Option<Rgba>, glow: Option<(&mut Glow, f32)>, heads: &crate::heads::Now) -> (Dmx, Vec<Vec<[u8; 3]>>) {
    let fixtures = &output.fixtures;
    // Layers aimed at groups: every distinct set of targeted groups a
    // fixture is in gets its own picture.
    let targeted = comp.targeted_groups();
    let mut frames: Vec<Frame> = Vec::new();
    let mut frame_of = vec![usize::MAX; fixtures.len()];
    let mut members: std::collections::HashMap<String, Vec<usize>> = Default::default();
    if !targeted.is_empty() {
        let areas: Vec<Option<[f32; 4]>> = targeted.iter().map(|g| output.group_area(g)).collect();
        for g in &targeted {
            members.insert(g.clone(), output.group_members(g));
        }
        let mut keys: Vec<Vec<usize>> = Vec::new();
        for (fi, fx) in fixtures.iter().enumerate() {
            let key: Vec<usize> = (0..targeted.len()).filter(|&k| fx.groups.contains(&targeted[k])).collect();
            if key.is_empty() {
                continue;
            }
            let idx = match keys.iter().position(|k| *k == key) {
                Some(i) => i,
                None => {
                    let frame = comp.render_drawn(&|g| targeted.iter().position(|t| t == g).filter(|k| key.contains(k)).and_then(|k| areas[k]), drawn);
                    keys.push(key);
                    frames.push(frame);
                    keys.len() - 1
                }
            };
            frame_of[fi] = idx;
        }
    }
    let lights = std::cell::RefCell::new(fixtures.iter().map(|f| vec![[0u8; 3]; output.types.get(f.type_id).map_or(0, |t| t.pixel_count())]).collect::<Vec<_>>());
    // Left, centre and right faders, per fixture, from the roles of its groups.
    let role_gain: Vec<f32> = fixtures.iter().map(|f| comp.gains.for_roles(f.groups.iter().filter_map(|g| output.roles.get(g)))).collect();
    // Trails: how much of what a light showed is left by now, fixture by fixture.
    let (all, of) = comp.trails();
    let trailing = glow.and_then(|(was, dt)| {
        if all <= 0.0 && of.is_empty() {
            was.clear();
            return None;
        }
        let left: Vec<f32> = fixtures.iter().map(|f| lumen_core::modifiers::left_of(of.iter().filter(|t| f.groups.iter().any(|g| g == t.0)).map(|t| t.1).fold(all, f32::max), dt)).collect();
        was.resize(fixtures.len(), Vec::new());
        Some((std::cell::RefCell::new(was), left))
    });
    // What the strip clips are on each fixture, where its group has rules.
    let on: Vec<_> = fixtures.iter().map(|f| stage.on_fixture(&f.groups)).collect();
    let dmx = output.render_dmx_pointed(&|fi| frames.get(frame_of[fi]).unwrap_or(main), &|p, sampled| {
        let c = instead(&p).unwrap_or_else(|| {
            let c = if stage.is_empty() {
                sampled
            } else {
                let groups = &fixtures[p.fixture].groups;
                // A fixture that runs backwards along its path sees the effect flipped.
                let p = if fixtures[p.fixture].path_reverse { StripPixel { x: 1.0 - p.x, ..p } } else { p };
                stage.shade_in(sampled, p, &on[p.fixture], &|g| {
                    if !groups.iter().any(|x| x == g) {
                        return None;
                    }
                    let m = members.get(g)?;
                    Some((m.iter().position(|&i| i == p.fixture)?, m.len()))
                })
            };
            let c = match &trailing {
                Some((was, left)) => {
                    let mut was = was.borrow_mut();
                    let was = &mut was[p.fixture];
                    if was.len() <= p.index {
                        was.resize(p.count.max(p.index + 1), [0.0; 3]);
                    }
                    let (w, k) = (&mut was[p.index], left[p.fixture]);
                    *w = [c.r.max(w[0] * k), c.g.max(w[1] * k), c.b.max(w[2] * k)];
                    Rgba { r: w[0], g: w[1], b: w[2], a: c.a }
                }
                None => c,
            };
            let c = heads.colour(p.fixture, c);
            match role_gain.get(p.fixture) {
                Some(&g) if g < 1.0 => Rgba { r: c.r * g, g: c.g * g, b: c.b * g, a: c.a },
                _ => c,
            }
        });
        if let Some(px) = lights.borrow_mut().get_mut(p.fixture).and_then(|l| l.get_mut(p.index)) {
            *px = c.to_u8();
        }
        c
    }, &|fi| heads.told(fi));
    (dmx, lights.into_inner())
}

/// The middle of the rig on the canvas.
fn stage_mid(o: &AdvancedOutput) -> (f32, f32) {
    let corners = || o.fixtures.iter().flat_map(|f| f.corners(o.aspect));
    let middle = |of: &dyn Fn((f32, f32)) -> f32| {
        let (lo, hi) = corners().map(of).fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(x), h.max(x)));
        if lo > hi { 0.5 } else { (lo + hi) / 2.0 }
    };
    (middle(&|c| c.0), middle(&|c| c.1))
}

/// The shape each group makes on the stage, from where its fixtures sit.
pub fn group_shapes(o: &lumen_fixtures::AdvancedOutput) -> Vec<(String, lumen_core::shape::Shape)> {
    use lumen_core::shape::{classify, Piece};
    let aspect = o.aspect.max(0.1);
    o.group_names()
        .into_iter()
        .map(|g| {
            let pieces: Vec<Piece> = o
                .fixtures
                .iter()
                .filter(|f| f.groups.contains(&g))
                .filter_map(|f| {
                    let t = o.types.get(f.type_id)?;
                    let c = f.corners(aspect);
                    // Stage space: the same units across and down.
                    let at = |p: (f32, f32), q: (f32, f32)| ((p.0 + q.0) / 2.0 * aspect, (p.1 + q.1) / 2.0);
                    Some(Piece { a: at(c[0], c[3]), b: at(c[1], c[2]), rows: t.rows.max(1), pixels: t.columns.max(1) * t.rows.max(1) })
                })
                .collect();
            (g, classify(&pieces))
        })
        .collect()
}
/// The un-levelled loudness above which something is playing.
pub const MUSIC_LEVEL: f32 = lumen_core::MUSIC_LEVEL;

/// A number that differs between tracks, from rekordbox's id for one.
fn track_number(content_id: &str) -> u64 {
    content_id.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

#[cfg(test)]
mod hearing_tests;
