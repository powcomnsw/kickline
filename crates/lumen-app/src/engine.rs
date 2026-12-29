//! The light engine runs on its own thread, independent of the window:
//! - it renders and sends DMX at a fixed rate (default 44 Hz), even when the
//!   window is hidden, minimised or busy;
//! - it wakes up the moment the audio analyser detects a kick, snare or hat
//!   and sends straight away instead of waiting for the next frame;
//! - with Ableton Link it takes the beat from the Link session, looking a
//!   little ahead so the lights land on the beat despite node/fixture delay.
//!
//! The UI locks the engine only while it builds its widgets.

use crate::diagnostics::Metrics;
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

/// Where the audio analysis comes from.
/// A track as far as its style goes: its name, tempo and genre tag.
#[derive(Clone, Debug, Default, PartialEq)]
struct Heard {
    label: String,
    bpm: Option<f64>,
    genre: String,
}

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

/// A session being recorded for Diagnostics (see lumen_core::recording).
pub struct Recorder {
    pub rec: lumen_core::recording::Recording,
    started: Instant,
    /// The section the DJ last marked (0 none, 1 to 5).
    pub mark: u8,
}

/// How often the whole sound is asked for its tempo and beat (it takes about half a millisecond).
const WHOLE_SOUND_EVERY_S: f64 = 0.5;

/// How long nothing must be heard for the beat to stop showing.
const QUIET_AFTER_S: f64 = 2.0;
/// How long the music must be silent before the lights idle (a real pause before a drop is a few seconds).
const IDLE_AFTER_S: f64 = 12.0;
/// The same where Mixxx says that no deck plays. (The end of a track's last
/// sound is let ring out: a second. Stopped in Mozart, the lights went on for
/// twelve seconds and even changed look.)
const STOPPED_AFTER_S: f64 = 1.0;
/// The oldest a hit's sound is ever taken to be when timing the beat grid.
const MAX_HIT_AGE_S: f64 = 0.25;

/// Nothing heard for this long: no set is playing. (A pause in a track is shorter.)
const SET_STOPS_S: f64 = 4.0;
/// Looks in a row, half a second apart, at which what is heard isn't what the player plays.
const UNLIKE_IS_A_SET: u32 = 4;

/// What Kickline listens to, put aside while only its own player is heard there.
struct Aside {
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

/// One change in what Auto was showing, kept so a night can be reviewed.
#[derive(Clone, Debug)]
pub struct SetEvent {
    /// Seconds since Kickline started.
    pub t: f64,
    pub section: lumen_core::Section,
    pub look: String,
    pub palette: String,
    /// The section just became a drop.
    pub drop: bool,
}

const SET_LOG_MAX: usize = 1500;

pub struct Engine {
    /// What Auto played, in order (the set overview).
    pub set_log: Vec<SetEvent>,
    /// The look last switched off with "Never use" (its card, its name, when), for Undo.
    pub switched_off: Option<(String, String, f64)>,
    pub comp: Composition,
    pub output: AdvancedOutput,
    pub frame: Frame,
    pub dmx: BTreeMap<(usize, u16), [u8; UNIVERSE_SIZE]>,
    sender: Option<Sender>,
    pub sender_stats: Option<SendStats>,
    /// Network port state per lumiverse (same order), while sending.
    pub routes: Vec<lumen_output::RouteState>,
    pub output_enabled: bool,
    pub status: String,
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
    pub player: Option<std::sync::Weak<crate::listen::Shown>>,
    /// What Kickline listens to, while it is only the player that is heard there.
    set_aside: Option<Aside>,
    /// One of Mixxx's decks plays.
    decks_play: bool,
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
    /// Fixture test in progress: everything else dark, this fixture cycles
    /// red, green, blue, white, then a dot running from its first pixel.
    pub test: Option<FixtureTest>,
    /// Is output actually working, right now? (for the status bar)
    pub health: OutputHealth,
    /// Universe sweep in progress (no fixtures needed).
    pub sweep: Option<Sweep>,
    /// Per drum (kick, snare, hi-hat): latest rise and the rise needed for a hit (dB).
    pub onset: [(f32, f32); 3],
    /// When each lumiverse last sent, for its refresh-rate cap.
    last_sent: std::collections::HashMap<usize, Instant>,
    /// Every light dark (the fixture test and sweep still work).
    pub blackout: bool,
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
    /// The track rekordbox's history says is newest (set by the screen).
    pub rekordbox_track: String,
    /// The DJ app that shows it.
    pub track_shown_by: &'static str,
    /// That track's own tempo from rekordbox's analysis: it guides the beat tracker when Link is off.
    pub track_bpm: Option<f64>,
    /// That track's genre tag in rekordbox (empty if none).
    pub track_genre: String,
    /// Style auto-detect: what's been heard of this track, and what was decided and why.
    style_ev: lumen_core::style::Evidence,
    /// The track the evidence is about, and the track the style was set for.
    style_listening: Option<String>,
    style_decided: Option<String>,
    /// The track last known by its sound, and the one rekordbox had logged then.
    heard_track: Option<(Heard, String)>,
    /// The track whose tempo the style has been held against.
    style_held_against: Option<String>,
    style_settled: lumen_core::style::Settled,
    style_seen: (f64, u64),
    pub style_why: Option<String>,
    /// Kickline watching itself: alerts, and the live status file (None: not written).
    pub monitor: crate::monitor::Monitor,
    pub status_path: Option<std::path::PathBuf>,
    /// rekordbox's watcher and the controller ports: the engine reads both
    /// itself, so they keep working when the window isn't being drawn.
    pub rekordbox: Option<std::sync::Arc<std::sync::Mutex<crate::rekordbox::Status>>>,
    rekordbox_synced: f64,
    pub controls_io: Option<std::sync::Arc<std::sync::Mutex<crate::control::Io>>>,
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
    /// Checks the place the track lock claims against how full the low end sounds.
    place_check: lumen_core::trackparts::PlaceCheck,
    /// Whether the place claimed in the playing track is believed.
    pub place_ok: bool,
    /// The part playing by the track's own parts, while they are followed.
    pub part_by_track: Option<lumen_core::Section>,
    /// The track followed last (its content id), and the part kept from it into the next.
    followed: Option<String>,
    mixing: Mixing,
    /// The track heard coming in under the one playing, and where it is.
    pub next_up: Option<crate::rekordbox::Lock>,
    /// The track ready on Mixxx's other deck, not to be heard yet.
    pub next_waits: Option<String>,
    /// The other track in a mix, by Mixxx's decks.
    pub other: Option<crate::decks::Other>,
    handover: lumen_core::trackparts::Handover,
    /// Seconds until the track's parts say another one starts.
    /// What the lights showed at the last tick (trails), and how long ago that was.
    glow: Glow,
    tick_s: f32,
    part_in_s: Option<f64>,
    /// Seconds until a drop, when that is the next part.
    drop_in_s: Option<f64>,
    /// Where in the playing track Kickline found the DJ (set by the screen from the rekordbox matcher).
    pub track_lock: Option<crate::rekordbox::Lock>,
    /// Which rule recognised the track by its sound, and whether it is sure yet: its id, for a recording's events.
    named_by: Option<(String, &'static str, bool)>,
    /// Loudness at `tracklock::RATE` for the last 20 s, for matching against the track.
    heard_env: std::collections::VecDeque<f32>,
    heard_bin: (f64, f32, u32),
    /// The bass alongside (sub + bass bands), slot for slot with `heard_env`.
    heard_bass: std::collections::VecDeque<f32>,
    heard_bass_sum: f32,
    heard_at: Option<Instant>,
    /// Samples ever added to `heard_env`.
    heard_total: usize,
    /// The last 20 s as sound-print rows, for recognising the track by its sound.
    heard_sound: lumen_audio::soundprint::Listening,
    /// Seconds since the newest of those rows.
    heard_sound_age: f64,
    /// When the whole sound was last asked for its beat.
    whole_sound_at: f64,
    /// How far back the newest kick or snare was timed when the beat tracker took it (ms).
    hit_timed_back_ms: f32,
    /// The tempo the user typed or tapped (the one the demo beat plays at).
    manual_bpm: f64,
    /// The tempo the clock last wrote, to tell a user edit from our own.
    wrote_bpm: f64,
    pub time_s: f64,
    seen_hits: [u64; 2],
    prev_section: Option<lumen_core::Section>,
    /// Seconds since the music last made a sound.
    quiet_s: f64,
    /// Mixxx is there, and none of its decks plays.
    decks_stopped: bool,
    /// How much of the bass Mixxx has up, while the lights go by its decks.
    decks_bass: Option<f32>,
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
            sender_stats: None,
            routes: Vec::new(),
            trace: crate::trace::Trace::default(),
            hit_timed_back_ms: 0.0,
            rekordbox_track: String::new(),
            track_shown_by: "rekordbox",
            track_bpm: None,
            track_genre: String::new(),
            style_ev: Default::default(),
            style_listening: None,
            style_decided: None,
            heard_track: None,
            style_held_against: None,
            style_settled: Default::default(),
            style_seen: (0.0, 0),
            style_why: None,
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
            place_check: Default::default(),
            place_ok: false,
            part_by_track: None,
            followed: None,
            mixing: Mixing::default(),
            next_up: None,
            next_waits: None,
            other: None,
            handover: Default::default(),
            glow: Vec::new(),
            tick_s: 0.0,
            part_in_s: None,
            drop_in_s: None,
            impacts: 0,
            track_lock: None,
            named_by: None,
            heard_env: std::collections::VecDeque::new(),
            heard_bin: (0.0, 0.0, 0),
            heard_bass: std::collections::VecDeque::new(),
            heard_bass_sum: 0.0,
            heard_at: None,
            heard_total: 0,
            heard_sound: Default::default(),
            heard_sound_age: 0.0,
            output_enabled: false,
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
            decks_play: false,
            missed_s: 0.0,
            held_up: Default::default(),
            window_held: Default::default(),
            last_send: Instant::now(),
            next_send: Instant::now(),
            heads: crate::heads::Heads::begin(),
            last_hit_seen: None,
            shutdown: false,
            test: None,
            onset: [(0.0, 0.0); 3],
            sweep: None,
            health: Default::default(),
            last_sent: Default::default(),
            blackout: false,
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
            switched_off: None,
            quiet_s: 0.0,
            decks_stopped: false,
            decks_bass: None,
            bass_cut: Default::default(),
            quiet_hits: 0,
            panics: 0,
            #[cfg(test)]
            panic_next: false,
        }
    }

    pub fn set_audio(&mut self, src: AudioSource) {
        log::info("audio", format!("source: {}", src.label()));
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

    /// Start recording what the analyser hears and what the clock says.
    pub fn start_recording(&mut self, created: &str) {
        let rec = lumen_core::recording::Recording::new(
            env!("CARGO_PKG_VERSION"),
            created,
            &self.audio.label(),
            self.link_status.as_ref().is_some_and(|l| l.peers > 0),
            self.comp.director.genre.name(),
        );
        log::info("recording", "started");
        self.recorder = Some(Recorder { rec, started: Instant::now(), mark: 0 });
    }

    /// Stop and hand back the recording.
    pub fn stop_recording(&mut self) -> Option<lumen_core::recording::Recording> {
        let r = self.recorder.take()?;
        log::info("recording", format!("stopped after {:.0} s", r.rec.seconds()));
        Some(r.rec)
    }

    /// Seconds the engine has been running.
    pub fn uptime_s(&self) -> f64 {
        self.time_s
    }

    /// Note a change of look or section while Auto is running.
    fn log_set(&mut self) {
        if !self.comp.director.on || self.comp.director_rt.look_name.is_empty() {
            return;
        }
        let section = self.comp.sections.current();
        let look = &self.comp.director_rt.look_name;
        if self.set_log.last().is_some_and(|l| l.section == section && l.look == *look) {
            return;
        }
        let drop = section == lumen_core::Section::Drop && self.set_log.last().is_none_or(|l| l.section != section);
        self.set_log.push(SetEvent { t: self.time_s, section, look: look.clone(), palette: self.comp.director_rt.palette_name.clone(), drop });
        if self.set_log.len() > SET_LOG_MAX {
            self.set_log.remove(0);
        }
    }

    /// Something the user pressed, for the set recording: what it was, what it
    /// was on (a scene, a look) if anything, and what was showing. Without it
    /// a burst of looks can't be told from the engine's own doing afterwards.
    pub fn pressed(&mut self, what: &str, on: &str) {
        let (section, look) = (self.comp.sections.current().name(), &self.comp.director_rt.look_name);
        if let Some(r) = &mut self.set_rec {
            r.event("press", "", serde_json::json!({ "what": what, "on": (!on.is_empty()).then_some(on), "section": section, "look": look }));
        }
    }

    /// Skip: another look for this part, now. (Not while the look is held.)
    pub fn skip_look(&mut self) {
        if self.comp.director.on && !self.comp.idle && !self.comp.director_rt.hold {
            self.pressed("skip", "");
            self.comp.director_rt.skip = true;
        }
    }

    /// Hold the look, or let it go.
    pub fn set_hold(&mut self, hold: bool) {
        self.pressed(if hold { "hold" } else { "hold released" }, "");
        self.comp.director_rt.hold = hold;
    }

    /// Auto on or off, by hand. Either way nothing is held.
    pub fn set_auto(&mut self, on: bool) {
        self.pressed(if on { "auto on" } else { "auto off" }, "");
        self.comp.director.on = on;
        self.comp.director_rt.hold = false;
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

    pub fn mark_section(&mut self, mark: u8) {
        if let Some(r) = &mut self.recorder {
            r.mark = mark;
        }
        if let Some(r) = &mut self.set_rec {
            r.mark = mark;
        }
    }

    /// Mark which part of the song is playing (0 none, 1-5 as `Section::ALL`).
    pub fn set_mark(&mut self, mark: u8) {
        self.mark_section(mark);
    }

    /// Start recording the whole set to `path`.
    pub fn start_set_recording(&mut self, path: std::path::PathBuf) -> Result<(), String> {
        let header = serde_json::json!({
            "app_version": env!("CARGO_PKG_VERSION"),
            // Which build made this recording: two installers of one version differ.
            "build": crate::BUILD,
            "created": crate::paths::timestamp().0,
            "source": self.audio.label(),
            "genre": self.comp.director.genre.name(),
            "rate": 1.0 / self.period().as_secs_f64().max(1e-3),
            "spectrum": {
                "bands": lumen_audio::SPECTRUM_BANDS,
                "edges_hz": lumen_audio::spectrum_edges(),
                "floor_db": lumen_audio::SPECTRUM_FLOOR_DB,
                "db_step": lumen_audio::SPECTRUM_DB_STEP,
                "window_samples": lumen_audio::SPECTRUM_WINDOW,
                "note": "each band: floor_db + value * db_step, dB below full scale, after the input gain, not levelled",
            },
            "project": { "composition": self.comp, "output": self.output },
            "settings": {
                "director": self.comp.director,
                "link_enabled": self.sync.link_enabled,
                "fire_early_ms": self.sync.lookahead_ms,
                "audio": { "gain": self.audio_settings.gain, "sensitivity": self.audio_settings.sensitivity, "kick_response": format!("{:?}", self.audio_settings.kick_response) },
            },
        });
        let r = crate::set_recording::SetRecorder::start(path, header)?;
        log::info("recording", format!("set recording started: {}", r.path.display()));
        self.set_rec = Some(r);
        Ok(())
    }

    /// Stop recording the set; where it was saved (None: wasn't recording).
    pub fn stop_set_recording(&mut self) -> Option<Result<std::path::PathBuf, String>> {
        let r = self.set_rec.take()?;
        let (secs, frames) = (r.seconds(), r.frames);
        let out = r.finish();
        match &out {
            Ok(p) => log::info("recording", format!("set recording saved after {:.0} s ({frames} frames): {}", secs, p.display())),
            Err(e) => log::error("recording", format!("set recording failed: {e}")),
        }
        Some(out)
    }

    /// This tick in the set recording: a frame, and anything that changed.
    fn record_set_tick(&mut self, now: Instant) {
        let Some(r) = &self.set_rec else { return };
        if r.full() {
            let _ = self.stop_set_recording();
            log::warn("recording", "set recording stopped at its 4 hour limit");
            return;
        }
        let c = &self.clock_out;
        let clock = match c.source {
            lumen_core::ClockSource::Manual => 0.0,
            lumen_core::ClockSource::Audio => 1.0,
            lumen_core::ClockSource::Link => 2.0,
            lumen_core::ClockSource::Track => 3.0,
        };
        let section = lumen_core::Section::ALL.iter().position(|s| *s == self.comp.sections.current()).map_or(-1.0, |i| i as f64 + 1.0);
        let lock = self.track_lock.as_ref();
        let lock_pos = lock.map_or(-1.0, |l| l.pos_s(now, self.metrics.input_latency_ms / 1000.0) as f64);
        let lock_level = lock.map_or(0.0, |l| match l.level() {
            "place" => 3.0,
            "bar" => 2.0,
            _ => 1.0,
        });
        let a = &self.comp.heard;
        let r = self.set_rec.as_mut().unwrap();
        let mut f = vec![
            r.seconds(),
            self.comp.beat,
            self.comp.bpm,
            clock,
            c.steady as u8 as f64,
            c.bar_pos.unwrap_or(-1.0),
            self.link_status.as_ref().map_or(0.0, |l| l.peers as f64),
            section,
            r.mark as f64,
            lock_pos,
            lock.map_or(0.0, |l| l.pitch as f64),
            lock_level,
        ];
        f.extend(a.values.iter().map(|v| *v as f64));
        f.extend(a.raw.iter().map(|v| *v as f64));
        f.extend(a.hits.iter().map(|v| *v as f64));
        f.push(self.place_ok as u8 as f64);
        f.push(self.part_by_track.and_then(|p| lumen_core::Section::ALL.iter().position(|s| *s == p)).map_or(0.0, |i| i as f64 + 1.0));
        r.frame(&f);
        // A picture of the whole spectrum with every other frame.
        if r.frames % 2 == 1 {
            if let (Some(p), Some(r)) = (self.spectrum_now(), self.set_rec.as_mut()) {
                r.spectrum(&p);
            }
        }
        let r = self.set_rec.as_mut().unwrap();
        let rt = &self.comp.director_rt;
        // (New colours for the look that is on already are written down too, as what they are.)
        let why = if r.looks_seen == rt.picked { "colours" } else { rt.why };
        if r.event("look", &format!("{}|{}|{}", rt.look_name, rt.palette_name, rt.turn()), serde_json::json!({ "section": self.comp.sections.current().name(), "look": rt.look_name, "palette": rt.palette_name, "why": why, "theme": rt.theme().map(|t| t.name()) })) {
            r.looks_seen = rt.picked;
        }
        r.event("track", &self.rekordbox_track, serde_json::json!({ "title": self.rekordbox_track, "bpm": self.track_bpm, "genre": self.track_genre }));
        let named = lock.filter(|l| l.by_sound).and_then(|l| self.named_by.as_ref().filter(|n| n.0 == l.track.content_id));
        let lock_key = lock.map(|l| format!("{} {} {:?}", l.words(), l.track.content_id, named)).unwrap_or_default();
        r.event("lock", &lock_key, serde_json::json!({ "level": lock.map(|l| l.level()), "track": lock.map(|l| l.track.label.clone()), "content_id": lock.map(|l| l.track.content_id.clone()), "score": lock.map(|l| l.fit.score), "pitch": lock.map(|l| l.pitch), "by_sound": lock.map(|l| l.by_sound), "how": named.map(|n| n.1), "sure": named.map(|n| n.2) }));
        // The look of the other track in a mix, and how much of the lights it has.
        let other = self.comp.beside.as_ref().map(|b| (b.director.look_name.clone(), b.share));
        let key = other.as_ref().map_or(String::new(), |(look, share)| format!("{look} {}", (share * 5.0) as u32));
        r.event("beside", &key, serde_json::json!({ "look": other.as_ref().map(|o| &o.0), "share": other.as_ref().map(|o| o.1), "drop": self.comp.drop_size }));
        if self.heads.any() {
            let m = self.heads.playing();
            r.event("heads", m.id(), serde_json::json!({ "move": m.name(), "by_hand": self.heads.picker.by_hand }));
        }
        r.event("before", &rt.waits_for_a_drop().to_string(), serde_json::json!({ "dark": rt.waits_for_a_drop() }));
        let d = &self.comp.director;
        r.event("style", &format!("{}|{}", d.genre.name(), d.auto_style), serde_json::json!({ "style": d.genre.name(), "auto_detect": d.auto_style, "why": self.style_why }));
    }

    pub fn start_demo_audio(&mut self) {
        let fs = 48000.0;
        let mut analyzer = Analyzer::new(fs);
        analyzer.wake = Some(self.wake.clone());
        let mut beat = DemoBeat::new(fs, self.comp.bpm as f32);
        beat.arranged = true;
        self.set_audio(AudioSource::Demo { beat, analyzer });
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
        self.output_enabled = true;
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

        // 1. Hear the music and feed the beat tracker.
        self.read_audio(dt);
        let audio_on = !matches!(self.audio, AudioSource::Off);
        if audio_on {
            let strength = self.bands.raw[1] + self.bands.raw[2];
            let (k, s) = (self.bands.hits[0], self.bands.hits[1]);
            // Time each hit by when it played, not when this tick noticed it:
            // a hit can be a whole frame old by now, which used to make the
            // beat grid sit late by up to a frame and wander with the frame rate.
            let back = self.hit_age_s();
            let played_at = self.time_s - back;
            if k > self.seen_hits[0] || s > self.seen_hits[1] {
                self.hit_timed_back_ms = (back * 1000.0) as f32;
            }
            if k > self.seen_hits[0] {
                self.tracker.onset(played_at, strength, false);
            }
            if s > self.seen_hits[1] {
                self.tracker.onset(played_at, strength, true);
            }
            self.seen_hits = [k, s];
        } else {
            self.seen_hits = [0; 2];
        }

        // 2. Link, if on and someone else is in the session.
        let mut link_clock = None;
        if self.sync.link_enabled {
            let bpm = self.comp.bpm;
            let link = self.link.get_or_insert_with(|| LinkSync::new(bpm));
            link.set_enabled(true);
            let st = link.clock(0);
            link_clock = Some(lumen_core::LinkClock { peers: st.peers, tempo: st.tempo, beat: st.beat });
            self.link_status = Some(st);
        } else {
            if let Some(l) = &mut self.link {
                l.set_enabled(false);
            }
            self.link_status = None;
        }

        // 3. Decide the clock: the audio first, Link and the typed BPM as helpers.
        // Link counts only while the clock is following it (an old Link tempo is ignored).
        self.tracker.hint_tempo(link_clock.filter(|l| l.peers > 0 && self.clock.following_link()).map(|l| l.tempo));
        // The playing track's own tempo keeps the tracker in its pitch range, Link or not
        // (so it can tell when Link holds an old tempo).
        self.tracker.guide(self.track_bpm.filter(|_| self.logged_track_may_be_playing()));
        if audio_on && self.time_s >= self.whole_sound_at + WHOLE_SOUND_EVERY_S {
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
        let audio_clock = (audio_on && self.sync.audio_clock).then_some(lumen_core::AudioClock {
            tempo: r.tempo,
            beat: r.beat,
            bar_pos: r.bar_pos,
            tempo_conf: r.tempo_conf,
            bar_conf: r.bar_conf,
            locked: r.locked,
            bar_len: self.tracker.beats_per_bar.clamp(2, 12) as f64,
        });
        // What was heard, for matching against rekordbox's waveform.
        self.listen_for_match(real, now);
        self.sync_rekordbox();
        // The place in the playing track, when rekordbox's waveform matched (Link still comes first).
        // Always handed over: Link still comes first, but the matched track's tempo
        // is how the clock tells an old Link tempo from a live one.
        let place = self.track_place(now);
        self.clock.set_track(place.map(|(t, _, _)| t));
        self.comp.sections.follow_phrase(place.and_then(|(_, phrase, _)| phrase));
        self.comp.sections.follow_track(place.and_then(|(_, _, bar)| bar));
        let part = self.part_by_the_track(dt, now);
        // (A style auto-detect guessed doesn't overrule the playing track's own parts.)
        self.comp.sections.follow_map_in_every_style(self.comp.director.auto_style);
        // Between two tracks the part stays until the next one is recognised.
        let playing = self.track_lock.as_ref().map(|l| &l.track.content_id);
        if part.is_some() && self.followed.as_ref() != playing {
            self.followed = playing.cloned();
        }
        let same_track = playing.is_some() && self.followed.as_ref() == playing;
        self.comp.sections.follow_map(self.handover.tick(dt, part, same_track));
        // The next track has taken over: the look goes over to one of its own. Until then it stays.
        let of = self.track_lock.as_ref().filter(|_| part.is_some());
        if self.mixing.tick(dt, of.map(|l| l.track.content_id.as_str())) {
            let beats = of.map_or(4.0, |l| beats_to_land(l, now));
            // (Beside the old one already, by Mixxx's faders: then the two only change places.)
            if !of.is_some_and(|l| self.comp.take_over(track_number(&l.track.content_id))) {
                self.comp.director_rt.new_track(beats);
            }
        }
        self.comp.director_rt.mixing(self.next_up.is_some());
        self.comp.track_id = self.track_lock.as_ref().filter(|_| part.is_some()).map(|l| track_number(&l.track.content_id));
        self.comp.other_track = self.other.as_ref().filter(|_| part.is_some()).and_then(|o| self.beside(o, now));
        // (Kept only where it is followed: not every style goes by the track's parts.)
        self.part_by_track = part.filter(|_| self.comp.sections.following_map());
        let lookahead = (self.sync.lookahead_ms / 1000.0) as f64;
        let out = self.clock.step(dt, audio_clock.as_ref(), link_clock.as_ref(), self.manual_bpm, lookahead);
        // How far off the next part is, in bars at the tempo playing.
        let bar_beats = self.comp.director.genre.profile().beats_per_bar.clamp(2, 12) as f64;
        self.comp.part_ahead = self.part_by_track.and(self.part_in_s).map(|s| (s * out.tempo / 60.0 / bar_beats) as f32);
        self.comp.drop_ahead = self.part_by_track.and(self.drop_in_s).map(|s| (s * out.tempo / 60.0) as f32);
        self.comp.sure_drop = self.place_ok && self.part_by_track == Some(lumen_core::Section::Drop);
        self.comp.set_clock_out(&out);
        self.wrote_bpm = self.comp.bpm;
        self.clock_out = out;
        self.watch_style();

        // A drop always lands on a "1".
        let section = self.comp.sections.current();
        if self.prev_section != Some(section) {
            if section == lumen_core::Section::Drop && self.prev_section.is_some() && !self.comp.sections.is_forced() {
                self.tracker.anchor_bar(self.time_s);
            }
            self.prev_section = Some(section);
        }

        // Auto mode gives each group its own motion: tell it the groups now and then.
        self.ticks = self.ticks.wrapping_add(1);
        if self.ticks % 20 == 1 {
            self.comp.stage_mid = stage_mid(&self.output);
        }
        if self.comp.director.on && self.ticks % 20 == 1 {
            let groups = self.output.group_names();
            if self.comp.auto_groups != groups {
                self.comp.auto_groups = groups;
            }
            if self.comp.auto_roles != self.output.roles {
                self.comp.auto_roles = self.output.roles.clone();
            }
            let shapes = group_shapes(&self.output);
            if self.comp.auto_shapes != shapes {
                self.comp.auto_shapes = shapes;
            }
        }
        self.update_audio(dt);
        let t = Instant::now();
        let mut drawn = lumen_core::Drawn::default();
        self.frame = self.comp.render_drawn(&|_| None, &mut drawn);
        self.log_set();
        self.heads.step(&self.output, &self.comp, &self.frame, dt as f32);
        Metrics::smooth(
            &mut self.metrics.render_ms,
            t.elapsed().as_secs_f32() * 1000.0,
        );
        self.send_dmx(&mut drawn);
        let sent_at = Instant::now();
        drawn.judge();
        self.metrics.output_tick(dt as f32 * 1000.0);
        self.last_send = sent_at;
        self.next_send = next_send(self.next_send, sent_at, self.period(), woke_by_hit);
        if self.trace.due(self.time_s) {
            self.record_trace(&r, link_clock.as_ref());
        }

        // Hit -> DMX latency: from the analyser detecting a hit to the packet leaving.
        let last_hit = match &self.audio {
            AudioSource::Demo { analyzer, .. } => analyzer.last_hit_at,
            AudioSource::Live(f) => f.analyzer.lock().ok().and_then(|a| a.last_hit_at),
            AudioSource::Off => None,
        };
        if let Some(h) = last_hit {
            if self.last_hit_seen != Some(h) {
                self.last_hit_seen = Some(h);
                self.metrics.note_hit_latency(
                    sent_at.duration_since(h).as_secs_f32() * 1000.0,
                    woke_by_hit,
                );
            }
        }
        self.listen_to_the_sound(real);
    }

    /// The track known by its sound just now, if any is, for the style to go by.
    fn heard_track(&mut self, known: Option<Heard>) {
        if let Some(k) = known {
            self.heard_track = Some((k, self.rekordbox_track.clone()));
        }
    }

    /// The track that is playing: the one last known by its sound, until
    /// rekordbox logs another with nothing recognised since. (It logs a track
    /// about a minute after it starts.)
    fn track_playing(&self) -> Heard {
        match &self.heard_track {
            Some((k, logged)) if *logged == self.rekordbox_track => k.clone(),
            _ => Heard { label: self.rekordbox_track.clone(), bpm: self.track_bpm, genre: self.track_genre.clone() },
        }
    }

    /// Style auto-detect: listen to each track's grooves and drops (and read
    /// its genre tag), and set the style once per track, when the clues have
    /// agreed on it for a while. With no track from rekordbox, look again
    /// every 64 bars.
    fn watch_style(&mut self) {
        use lumen_core::{style, Section};
        if !self.comp.director.auto_style {
            self.style_why = None;
            self.style_settled = Default::default();
            return;
        }
        let Heard { label: track, bpm: track_bpm, genre: track_genre } = self.track_playing();
        if self.style_listening.as_deref() != Some(track.as_str()) {
            self.style_ev = style::Evidence {
                tag: (!track_genre.is_empty()).then_some(track_genre),
                title: (!track.is_empty()).then(|| track.clone()),
                ..Default::default()
            };
            self.style_listening = Some(track.clone());
        }
        let (last_beat, last_kicks) = self.style_seen;
        let (beat, kicks) = (self.clock_out.analysis_beat, self.bands.hits[0]);
        self.style_seen = (beat, kicks);
        let step = beat - last_beat;
        // (A tempo that can't be the logged track's says nothing of its style: it is
        // the next track already, or a stretch where this one slows down.)
        let own = style::own_tempo(self.clock_out.tempo, track_bpm);
        if own && (0.0..1.0).contains(&step) && self.clock_out.steady && matches!(self.comp.sections.current(), Section::Groove | Section::Drop) {
            self.style_ev.beats += step as f32;
            let new_kicks = kicks.saturating_sub(last_kicks);
            self.style_ev.kicks += new_kicks as f32;
            if new_kicks > 0 {
                // Where in the beat the kick played (it was heard a moment ago).
                let at = beat - self.hit_age_s() * self.clock_out.tempo / 60.0;
                let frac = at.rem_euclid(1.0);
                let from_beat = frac.min(1.0 - frac);
                if from_beat < 0.2 {
                    self.style_ev.on_beat += 1.0;
                } else if (frac - 0.5).abs() < 0.2 {
                    self.style_ev.off_beat += 1.0;
                }
            }
        }
        self.style_ev.tempo = self.clock_out.tempo;
        // A track that has just started, and is never played in the style that is on.
        if own && track_bpm.is_some() && self.clock_out.steady && self.style_held_against.as_deref() != Some(track.as_str()) {
            self.style_held_against = Some(track.clone());
            if let Some((g, why)) = style::at_once(self.comp.director.genre, &self.style_ev) {
                log::info("auto", format!("style: {} ({why})", g.name()));
                self.comp.director.genre = g;
                self.style_why = Some(why);
                self.style_settled = Default::default();
            }
        }
        // Once per track; without a track from rekordbox, every 64 bars.
        let again = track.is_empty() && self.style_ev.beats >= 256.0;
        if self.style_decided.as_deref() == Some(track.as_str()) && !again {
            return;
        }
        // The DJ's own genre tag is taken at its word; anything worked out has to hold for a while.
        let tagged = self.style_ev.tag.as_deref().is_some_and(|t| style::from_tag(t).is_some());
        let Some((g, why)) = style::guess_from(self.comp.director.genre, &self.style_ev).filter(|_| own || tagged) else { return };
        let beats = if (0.0..1.0).contains(&step) && self.clock_out.steady { step as f32 } else { 0.0 };
        if !tagged && !self.style_settled.hear(self.comp.director.genre, g, beats) {
            return;
        }
        if self.comp.director.genre != g {
            log::info("auto", format!("style: {} ({why})", g.name()));
        }
        self.comp.director.genre = g;
        self.style_why = Some(why);
        self.style_decided = Some(track);
        self.style_settled = Default::default();
        if again {
            self.style_ev = style::Evidence::default();
        }
    }

    /// A picture of the whole spectrum of the newest sound (None with no sound coming in).
    fn spectrum_now(&self) -> Option<[u8; lumen_audio::SPECTRUM_BANDS]> {
        match &self.audio {
            AudioSource::Demo { analyzer, .. } => Some(analyzer.spectrum()),
            AudioSource::Live(feed) => feed.analyzer.lock().ok().map(|a| a.spectrum()),
            AudioSource::Off => None,
        }
    }

    /// Keep the sound itself for recognising the track by it: a picture of
    /// the spectrum at the sound print's pace. Called once the tick's output
    /// has gone, and worked out without holding up the audio thread, so a
    /// kick reaches the lights no later for it (measured: half a millisecond
    /// later when this was done before sending).
    fn listen_to_the_sound(&mut self, dt: f64) {
        let every = 1.0 / lumen_audio::soundprint::RATE as f64;
        self.heard_sound_age += dt;
        if self.heard_sound_age < every {
            return;
        }
        // One picture as a rule. After a freeze, all those of the time that
        // went by: the place in the track is counted in them.
        let due = (self.heard_sound_age / every) as usize;
        self.heard_sound_age -= due as f64 * every;
        let due = due.min(MOST_CAUGHT_UP);
        let back_s = (due - 1) as f64 * every;
        let kept = match &self.audio {
            AudioSource::Demo { analyzer, .. } => Some(analyzer.sound_since(back_s as f32)),
            AudioSource::Live(feed) => feed.analyzer.lock().ok().map(|a| a.sound_since(back_s as f32)),
            AudioSource::Off => None,
        };
        let Some((samples, fs)) = kept else { return };
        let one = lumen_audio::SPECTRUM_WINDOW;
        let mut last = (usize::MAX, [0; lumen_audio::SPECTRUM_BANDS]);
        for k in (0..due).rev() {
            // (Longer ago than is kept: the oldest there is stands in.)
            let end = samples.len().saturating_sub((k as f64 * every * fs as f64) as usize).max(one);
            if end != last.0 {
                last = (end, lumen_audio::spectrum::spectrum_of(&samples[end - one..end], fs));
            }
            self.heard_sound.push(&last.1);
        }
    }

    /// Keep the loudness at the matching rate for the last 20 s.
    fn listen_for_match(&mut self, dt: f64, now: Instant) {
        use lumen_core::AudioBand;
        let level = self.bands.raw[AudioBand::Level.index()];
        let bass = self.bands.raw[AudioBand::Sub.index()] + self.bands.raw[AudioBand::Bass.index()];
        let step = 1.0 / lumen_core::tracklock::RATE as f64;
        let (t, sum, n) = &mut self.heard_bin;
        // (Asleep for an hour, it need not be made up for.)
        *t += dt.min(30.0);
        *sum += level;
        self.heard_bass_sum += bass;
        *n += 1;
        while *t >= step {
            *t -= step;
            // No tick landed in this slot (ticks are 44 a second, slots 50):
            // repeat the last, since a silent slot reads as a fake kick.
            let (v, b) = if *n > 0 {
                (*sum / *n as f32, self.heard_bass_sum / *n as f32)
            } else {
                (self.heard_env.back().copied().unwrap_or(level), self.heard_bass.back().copied().unwrap_or(bass))
            };
            self.heard_env.push_back(v);
            self.heard_bass.push_back(b);
            self.heard_total += 1;
            (*sum, *n) = (0.0, 0);
            self.heard_bass_sum = 0.0;
        }
        let keep = (20.0 * lumen_core::tracklock::RATE) as usize;
        while self.heard_env.len() > keep {
            self.heard_env.pop_front();
        }
        while self.heard_bass.len() > keep {
            self.heard_bass.pop_front();
        }
        self.heard_at = Some(now);
    }

    #[cfg(test)]
    pub(crate) fn heard_total_for_test(&self) -> usize {
        self.heard_total
    }

    #[cfg(test)]
    pub(crate) fn heard_env_for_test(&self) -> Vec<f32> {
        self.heard_env.iter().copied().collect()
    }

    /// What was heard, as the matcher wants it (None until there's enough).
    pub fn heard(&self) -> Option<crate::rekordbox::Heard> {
        if self.heard_env.len() < (12.0 * lumen_core::tracklock::RATE) as usize {
            return None;
        }
        let env: Vec<f32> = self.heard_env.iter().copied().collect();
        let bass: Vec<f32> = self.heard_bass.iter().copied().collect();
        // (The newest slot is still filling: what is handed over ends where the last full one did.)
        let filling = self.heard_bin.0.clamp(0.0, 0.1);
        Some(crate::rekordbox::Heard {
            curve: lumen_core::tracklock::onsets(&env),
            bass: lumen_core::tracklock::onsets(&bass),
            level_env: env,
            bass_env: bass,
            at: self.heard_at?.checked_sub(Duration::from_secs_f64(filling))?,
            tempo: self.clock_out.tempo,
            tracker_tempo: self.tracker_seen.0,
            beat_clear: self.tracker_seen.1,
            sound: self.heard_sound.clone(),
            sound_age_s: (self.heard_sound_age - filling) as f32,
            mixed: false,
        })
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
        let now = rb.now().map(|p| p.label()).unwrap_or_default();
        if self.rekordbox_track != now {
            self.rekordbox_track = now;
        }
        self.track_shown_by = rb.now().map_or("rekordbox", |p| p.played_in());
        self.track_bpm = rb.now().map(|p| p.bpm as f64).filter(|b| *b > 20.0);
        let tag = rb.now().map(|p| p.genre.clone()).unwrap_or_default();
        if self.track_genre != tag {
            self.track_genre = tag;
        }
        self.track_lock = rb.lock.clone();
        self.next_up = rb.next_lock.clone();
        self.next_waits = rb.decks.waiting.clone();
        self.decks_stopped = rb.decks.there && !rb.decks.decks.iter().any(|(_, plays, _)| *plays);
        self.decks_play = rb.decks.there && rb.decks.decks.iter().any(|(_, plays, _)| *plays);
        self.decks_bass = rb.decks.led.then_some(rb.decks.bass);
        self.other = rb.deck_other.clone();
        let by_deck = rb.lock.as_ref().filter(|l| l.from_deck).map(|l| l.track.content_id.clone());
        let known = by_deck.clone().or_else(|| rb.sound.as_ref().filter(|r| r.sure()).map(|r| r.id.clone())).and_then(|id| {
            let of = |p: &crate::rekordbox::Played| Heard { label: p.label(), bpm: Some(p.bpm as f64).filter(|b| *b > 20.0), genre: p.genre.clone() };
            rb.recent.iter().find(|p| p.content_id == id).map(of).or_else(|| rb.library.lock().ok()?.tracks.get(&id).map(of))
        });
        self.heard_track(known);
        self.named_by = by_deck.map(|id| (id, "mixxx", true)).or_else(|| rb.sound.as_ref().map(|r| (r.id.clone(), r.how.name(), r.sure())));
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
        let msgs = io.lock().map(|mut io| io.poll(&map)).unwrap_or_default();
        self.apply_controls(msgs);
        if let Ok(mut g) = io.lock() {
            g.send_state(self);
        };
    }

    fn apply_controls(&mut self, msgs: Vec<lumen_core::controls::Message>) {
        let mut tap = false;
        for m in msgs {
            self.comp.knobs.heard(&m);
            for ev in self.comp.controls.handle(&m) {
                tap |= crate::control::apply(self, ev);
            }
        }
        if tap {
            self.tap(false);
        }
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

    /// The beat (and bar, and phrase, as far as they're known) at the matched place in the track.
    fn track_place(&self, now: Instant) -> Option<(lumen_core::TrackClock, Option<lumen_core::Section>, Option<lumen_core::TrackBar>)> {
        let l = self.track_lock.as_ref()?;
        if now.saturating_duration_since(l.confirmed).as_secs_f32() > crate::rekordbox::LOCK_CARRY_S {
            return None;
        }
        let pos_ms = l.pos_s(now, self.metrics.input_latency_ms / 1000.0) as f64 * 1000.0;
        let (beat, bar, bpm) = lumen_core::tracklock::grid_at(&l.track.analysis.grid, pos_ms)?;
        let clock = lumen_core::TrackClock { tempo: bpm as f64 * l.pitch as f64, beat, bar_pos: l.bar_known.then_some(bar) };
        let phrase = if l.place_known {
            l.track.analysis.phrases.as_ref().and_then(|p| p.at(beat.floor() as u16 + 1)).map(|(ph, _)| ph.kind.section())
        } else {
            None
        };
        // The bar of the track and what its waveform shows there (only with the very place known).
        let bar = if l.place_known { l.track.bars.as_ref().and_then(|b| b.at(pos_ms)) } else { None };
        Some((clock, phrase, bar))
    }

    /// The part playing by the track's own parts (worked out from its
    /// file), while the place the lock claims in it is believed: while what
    /// is heard is as full as the track is there (`PlaceCheck`). The lock
    /// matches the pattern of the hits, and has claimed places in a track
    /// that was no longer playing.
    fn part_by_the_track(&mut self, dt: f64, now: Instant) -> Option<lumen_core::Section> {
        use lumen_core::AudioBand as B;
        let latency = self.metrics.input_latency_ms / 1000.0;
        let claimed = self.track_lock.as_ref().filter(|l| l.place_known && now.saturating_duration_since(l.confirmed).as_secs_f32() <= crate::rekordbox::LOCK_CARRY_S).and_then(|l| {
            let (pos_s, pitch) = (l.pos_s(now, latency) as f64, l.pitch as f64);
            let claim = lumen_core::trackparts::Claim { track: track_number(&l.track.content_id), pos_s, full: l.track.full_before(pos_s, pitch)?, newest: l.by_sound || l.track.label == self.rekordbox_track, by_sound: l.by_sound };
            // The lights fire early to make up for the output's delay: the part is the one due by then.
            let fire_early_s = (self.sync.lookahead_ms.max(0.0) / 1000.0) as f64 * pitch;
            let parts = l.track.parts.get();
            let parts = parts.as_deref();
            let ahead = parts.and_then(|p| p.until_change(pos_s + fire_early_s)).map(|s| s / pitch.max(0.1));
            Some((claim, parts.and_then(|p| p.at(pos_s + fire_early_s)), ahead, parts.and_then(|p| p.drop_at(pos_s + fire_early_s)), parts.and_then(|p| p.until_drop(pos_s + fire_early_s)).map(|s| s / pitch.max(0.1))))
        });
        self.part_in_s = claimed.and_then(|c| c.2);
        self.comp.drop_size = claimed.and_then(|c| c.3);
        self.drop_in_s = claimed.and_then(|c| c.4);
        let low = (self.bands.raw[B::Sub.index()] + self.bands.raw[B::Bass.index()]) as f64;
        let playing = self.bands.raw[B::Level.index()] > MUSIC_LEVEL;
        self.place_ok = self.place_check.tick(dt, low, playing, claimed.map(|c| c.0));
        // (Mixxx knows where its own deck is.)
        self.place_ok |= claimed.is_some() && self.track_lock.as_ref().is_some_and(|l| l.from_deck);
        claimed.and_then(|c| c.1).filter(|_| self.place_ok)
    }

    /// Where the other track in a mix is, for its look: None until its parts are known.
    fn beside(&self, o: &crate::decks::Other, now: Instant) -> Option<lumen_core::OtherTrack> {
        let l = &o.lock;
        let fire_early_s = (self.sync.lookahead_ms.max(0.0) / 1000.0) as f64 * l.pitch as f64;
        let pos_s = l.pos_s(now, self.metrics.input_latency_ms / 1000.0) as f64 + fire_early_s;
        let (parts, grid) = (l.track.parts.get()?, &l.track.analysis.grid);
        let (beat, bar, bpm) = lumen_core::tracklock::grid_at(grid, pos_s * 1000.0)?;
        let bar_beats = self.comp.director.genre.profile().beats_per_bar.clamp(2, 12) as f64;
        let beats = |s: f64| s * bpm as f64 / 60.0;
        Some(lumen_core::OtherTrack {
            id: track_number(&l.track.content_id),
            leaving: o.leaving,
            share: o.share,
            beat,
            bar_pos: Some(bar),
            section: parts.at(pos_s)?,
            beats_in: beats(parts.since_change(pos_s)?) as u32,
            part_ahead: parts.until_change(pos_s).map(|s| (beats(s) / bar_beats) as f32),
            drop: parts.drop_at(pos_s),
            drop_ahead: parts.until_drop(pos_s).map(|s| beats(s) as f32),
        })
    }

    /// One second of the record kept for the diagnostics report.
    fn record_trace(&mut self, r: &lumen_audio::BeatReading, link: Option<&lumen_core::LinkClock>) {
        use crate::trace::{link_offset, Sample};
        let (packets, errors, last_error) = match &self.sender_stats {
            Some(s) => (s.packets, s.errors, s.last_error.clone()),
            None => (0, 0, None),
        };
        let ([kicks, snares], packets, errors) = self.trace.deltas([self.bands.hits[0], self.bands.hits[1]], packets, errors);
        let link = link.filter(|l| l.peers > 0);
        let d = &self.comp.director;
        let mine_playing = self.comp.layers.iter().any(|l| !l.bypass && l.active.is_some() && l.opacity > 0.0);
        let ports = self
            .output
            .lumiverses
            .iter()
            .enumerate()
            .map(|(i, l)| match (self.routes.get(i), &l.interface) {
                (Some(lumen_output::RouteState::Up(n)), _) => n.name.clone(),
                (Some(lumen_output::RouteState::Waiting(n)), _) => format!("{n} not connected"),
                (_, Some(n)) if !self.output_enabled => format!("{n} (output off)"),
                _ => "auto".to_string(),
            })
            .collect();
        #[cfg(test)]
        let ports = if self.force_port_down_for_test { vec!["en9 not connected".to_string()] } else { ports };
        let c = &self.clock_out;
        self.trace.push(Sample {
            t: self.time_s,
            clock: c.source.name(),
            link_beat: c.link_phase,
            steady: c.steady,
            tempo: c.tempo,
            audio_tempo: r.tempo,
            audio_conf: r.tempo_conf,
            locked: r.locked,
            link_peers: link.map_or(0, |l| l.peers),
            link_tempo: link.map_or(0.0, |l| l.tempo),
            link_offset_beats: link.and_then(|l| link_offset(r.tempo, r.beat, l.tempo, l.beat)),
            hit_age_ms: self.hit_timed_back_ms,
            input_ms: self.metrics.input_latency_ms,
            level: self.bands.raw[lumen_core::AudioBand::Level.index()],
            kicks,
            snares,
            section: self.comp.sections.current().name(),
            auto: d.on,
            look: self.comp.director_rt.look_name.clone(),
            mine_muted: d.on && d.mix == lumen_core::AutoMix::Alone && mine_playing,
            output_on: self.output_enabled,
            packets,
            errors,
            last_error: last_error.filter(|_| errors > 0),
            ports,
            note: c.note.clone(),
            track: self.rekordbox_track.clone(),
            search_bpm: self.tracker.range(),
            lock: self.track_lock.as_ref().map(|l| format!("{} {} @{:.1}s score {:.2}", l.level(), l.track.label, l.end_s, l.fit.score)).unwrap_or_default(),
        });
        self.watch_self();
    }

    /// Once a second: raise or clear alerts (saving the evidence when one
    /// starts) and write the live status file.
    fn watch_self(&mut self) {
        let recent = self.trace.recent(150);
        let flicker = self.set_log.iter().rev().take_while(|e| e.t > self.time_s - 10.0).count();
        for a in self.monitor.update(&recent, flicker) {
            if let Some(r) = &mut self.set_rec {
                r.event("alert", "", serde_json::json!({ "id": a.id, "message": a.message }));
            }
            let line = format!("{} — {}", a.message, a.hint);
            if a.level == "error" {
                log::error("monitor", line);
            } else {
                log::warn("monitor", line);
            }
            if let Some(dir) = &self.alerts_dir {
                let tail: Vec<_> = recent.iter().rev().take(60).rev().collect();
                let looks: Vec<_> = self.set_log.iter().rev().take(30).rev().map(|e| serde_json::json!({ "t": e.t, "section": e.section.name(), "look": e.look })).collect();
                let evidence = serde_json::json!({ "status": self.status_json(), "trace": tail, "looks": looks });
                let (dir, a) = (dir.clone(), a.clone());
                crate::monitor::write_later(move || {
                    if let Err(e) = crate::monitor::save_evidence(&dir, &a, &evidence, 30) {
                        log::warn("monitor", format!("couldn't save the alert's evidence: {e}"));
                    }
                });
            }
        }
        if let Some(p) = &self.status_path {
            // (Not here: this is the thread that sends to the lights, and the disk may take a second.)
            let (p, status) = (p.clone(), self.status_json());
            crate::monitor::write_later(move || {
                let _ = crate::monitor::write_atomic(&p, &status);
            });
        }
    }

    /// How loud the low end is when the music is full, as far as it has
    /// been heard (None: nothing yet). Worth keeping between launches.
    /// (Not from the demo song, which says nothing about the DJ's levels.)
    pub fn heard_full_level(&self) -> Option<f64> {
        if matches!(self.audio, AudioSource::Demo { .. }) {
            return None;
        }
        self.place_check.full_level()
    }

    /// Start from the full level kept last time, so tonight's first track
    /// isn't judged against nothing but itself: neither the place the lock
    /// claims in it, nor its parts by ear.
    pub fn remember_heard_full(&mut self, level: f64) {
        self.place_check.remember(level);
        self.comp.sections.remember_full(level as f32);
    }

    /// The track Kickline hears, and how far into it, for the line under
    /// the Play screen's waveform. With none recognised: the one the DJ app shows.
    pub fn now_playing(&self, now: Instant) -> Option<String> {
        let Some(l) = &self.track_lock else {
            return (!self.rekordbox_track.is_empty()).then(|| format!("{} shows {}: not heard yet", self.track_shown_by, self.rekordbox_track));
        };
        let at = l.place_known.then(|| l.pos_s(now, self.metrics.input_latency_ms / 1000.0).max(0.0) as u32);
        Some(format!("Now playing: {}{}", l.track.label, at.map_or(String::new(), |s| format!("  ·  {}:{:02}", s / 60, s % 60))))
    }

    /// What is known of the music still to come: the playing track from here
    /// on, while the lights follow its parts.
    pub fn sight(&self, now: Instant) -> crate::ahead::Sight {
        use crate::ahead::Sight;
        let Some(l) = self.track_lock.as_ref().filter(|l| l.place_known) else { return Sight::ByEar };
        match (self.part_by_track, l.track.parts.get()) {
            (Some(_), Some(parts)) => Sight::Track(self.ahead_of(l, parts, now)),
            _ => Sight::Checking,
        }
    }

    /// The track heard coming in under the one playing: its name, and what is to come of it.
    pub fn next_sight(&self, now: Instant) -> Option<(String, crate::ahead::Ahead)> {
        self.next_up.as_ref().map(|l| (l.track.label.clone(), self.ahead_of(l, l.track.parts.get().unwrap_or_default(), now)))
    }

    fn ahead_of(&self, l: &crate::rekordbox::Lock, parts: std::sync::Arc<lumen_core::trackparts::TrackParts>, now: Instant) -> crate::ahead::Ahead {
        crate::ahead::Ahead {
            pos_s: l.pos_s(now, self.metrics.input_latency_ms / 1000.0) as f64,
            pitch: l.pitch as f64,
            parts,
            outline: l.track.outline.get().cloned(),
            grid: l.track.analysis.clone(),
        }
    }

    /// Where the song's parts come from right now, in a few words, while the
    /// place in the playing track is known (None otherwise: from listening).
    pub fn parts_note(&self) -> Option<String> {
        let l = self.track_lock.as_ref().filter(|l| l.place_known)?;
        Some(match (l.track.map.get(), l.track.parts.get(), self.part_by_track) {
            (_, _, Some(part)) => format!("parts from the track: {}", part.name()),
            (None, ..) => "measuring the music file".into(),
            (Some(Err(_)), ..) => "music file not read".into(),
            (Some(Ok(_)), None, _) => "no parts found in the music file".into(),
            (Some(Ok(_)), Some(_), None) if self.place_ok => "place confirmed".into(),
            (Some(Ok(_)), Some(_), None) => "checking the place against the sound".into(),
        })
    }

    /// What Kickline is doing right now, for the live status file.
    pub fn status_json(&self) -> serde_json::Value {
        let c = &self.clock_out;
        let d = &self.comp.director;
        let last = self.trace.recent(1).pop();
        serde_json::json!({
            "kickline": env!("CARGO_PKG_VERSION"),
            "build": crate::BUILD,
            "updated_unix": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64()),
            "uptime_s": self.time_s,
            "tempo": (c.tempo * 100.0).round() / 100.0,
            "clock": c.source.name(),
            "steady": c.steady,
            "clock_note": c.note,
            "section": self.comp.sections.current().name(),
            "look": self.comp.director_rt.look_name,
            "palette": self.comp.director_rt.palette_name,
            "style": { "now": d.genre.name(), "auto_detect": d.auto_style, "why": self.style_why },
            "auto": { "on": d.on, "mix": d.mix.name(), "hold": self.comp.director_rt.hold, "energy": d.energy },
            "link": { "enabled": self.sync.link_enabled, "peers": self.link_status.as_ref().map_or(0, |l| l.peers), "following": self.clock.following_link() },
            "track": self.rekordbox_track,
            "lock": self.track_lock.as_ref().map(|l| serde_json::json!({ "level": l.level(), "track": l.track.label, "score": l.fit.score, "pitch": l.pitch, "by_sound": l.by_sound, "place_ok": self.place_ok, "part_by_track": self.part_by_track.map(|p| p.name()), "parts": self.parts_note() })),
            "output": {
                "on": self.output_enabled,
                "blackout": self.blackout,
                "errors_last_s": last.as_ref().map_or(0, |s| s.errors),
                "ports": last.as_ref().map(|s| s.ports.clone()).unwrap_or_default(),
            },
            "level": self.bands.raw[lumen_core::AudioBand::Level.index()],
            "alerts": self.monitor.active,
            "recording": self.set_rec.as_ref().map(|r| serde_json::json!({ "seconds": r.seconds().round(), "file": r.path.display().to_string(), "mark": r.mark })),
            "control": crate::control::describe(self.comp.controls.osc_in),
        })
    }

    /// How long ago the newest hit actually played: the time since the
    /// analyser saw it, how old it already was then, and (for a live feed)
    /// the driver's input latency. Capped so a stale hit can't drag the grid.
    fn hit_age_s(&self) -> f64 {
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
    fn pulse(&self) -> Option<(lumen_audio::pulse::Pulse, f64)> {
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

    /// Whether the track rekordbox logged last can be the one that's heard.
    /// While tracks are recognised by their sound and none is, it is not: it
    /// was logged for a set before, or another program is playing.
    fn logged_track_may_be_playing(&self) -> bool {
        !self.sync.recognise_library || self.track_lock.is_some()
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

    /// Read the analysis from the audio source (before the clock is decided).
    fn read_audio(&mut self, dt: f64) {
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

    /// With the place in the track known and a drop due by its waveform: the
    /// moment the bass is heard to land, the lights hit (see `lumen_core::impact`).
    /// For styles judged on the low end (hard dance), where it was worked out.
    fn watch_for_the_drop(&mut self, dt: f64) {
        use lumen_core::AudioBand as B;
        self.impact_t += dt;
        let latency = self.metrics.input_latency_ms / 1000.0;
        let now = self.tick_at;
        let place = self.track_lock.as_ref().filter(|l| l.place_known).and_then(|l| {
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
    fn watch_the_bass(&mut self, dt: f64) {
        use lumen_core::basscut::{Heard, ENDING_S, LOOK_S};
        use lumen_core::AudioBand as B;
        let latency = self.metrics.input_latency_ms / 1000.0;
        let now = self.tick_at;
        let place = self.track_lock.as_ref().filter(|l| l.place_known && self.place_ok).map(|l| (l, l.pos_s(now, latency) as f64));
        let due = place.and_then(|(l, pos)| Some((track_number(&l.track.content_id), l.track.full_lately(pos, LOOK_S * l.pitch.max(0.1) as f64)?)));
        let ending = place.is_some_and(|(l, pos)| (l.track.sound_ends_s() as f64 - pos) / (l.pitch.max(0.1) as f64) < ENDING_S);
        let raw = |b: B| self.bands.raw[b.index()] as f64;
        let heard = Heard { low: raw(B::Sub) + raw(B::Bass), rest: raw(B::LowMid) + raw(B::HighMid), due, ending, knob: self.decks_bass };
        let back = self.bass_cut.tick(dt, heard);
        let on = self.comp.director.bass_knob && !self.comp.idle;
        self.comp.bass_out = if on { self.bass_cut.out() } else { 0.0 };
        if back && on {
            self.comp.bass_back();
        }
        if let Some(r) = &mut self.set_rec {
            let out = self.bass_cut.out();
            r.event("bass", &format!("{back} {}", (out * 4.0).ceil() as u32), serde_json::json!({ "out": out, "back": back, "by": if self.decks_bass.is_some() { "knob" } else { "ear" } }));
        }
    }

    /// What the lights get instead of Auto's, while they follow the player on the parts page.
    fn follows_the_player(&self) -> Option<crate::listen::Now> {
        if self.blackout || self.test.is_some() || self.set_playing().is_some() {
            return None;
        }
        self.player.as_ref()?.upgrade()?.for_the_lights(Instant::now()).filter(|n| n.lights.len() == self.output.fixtures.len() && !n.dmx.is_empty())
    }

    /// Who plays a set now, if anyone does: the player may not be heard over it, nor take the lights.
    pub fn set_playing(&self) -> Option<&'static str> {
        if self.decks_play {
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
    fn mind_the_player(&mut self, dt: f64, now: Instant) {
        let shown = self.player.as_ref().and_then(|p| p.upgrade());
        if self.player.is_some() && shown.is_none() {
            self.player = None;
        }
        let here = shown.as_ref().filter(|s| s.heard_by_kickline.load(Ordering::Relaxed));
        let plays = here.is_some_and(|s| s.playing());
        if self.decks_play && plays {
            if let Some(s) = here {
                s.stop.store(true, Ordering::Relaxed);
            }
        }
        if self.set_aside.is_none() && plays && !self.decks_play {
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
        let mut set = self.decks_play;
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
                let like = s.level().and_then(|p| crate::listen::alike(&(a.level.iter().copied().collect(), now), &p));
                a.unlike = if like.is_some_and(|l| l < crate::listen::SAME) { a.unlike + 1 } else { 0 };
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
        let n = self.heard_env.len().min((6.0 * lumen_core::tracklock::RATE) as usize);
        Some((self.heard_env.iter().skip(self.heard_env.len() - n).copied().collect(), self.heard_at?))
    }

    /// Hand the analysis to the composition, now the clock is decided.
    fn update_audio(&mut self, dt: f64) {
        self.metrics.sample_audio(&self.audio);
        // Fail soft: a feed that has gone silent for a while is idle, not a pause.
        let hits: u64 = self.bands.hits.iter().sum();
        if self.bands.get(lumen_core::AudioBand::Level) > 0.03 || hits != self.quiet_hits {
            self.quiet_s = 0.0;
        } else {
            self.quiet_s += dt;
        }
        self.quiet_hits = hits;
        // (Once calm, calm until something is heard: Mixxx may be closed in between.)
        let after = if self.decks_stopped { STOPPED_AFTER_S } else { IDLE_AFTER_S };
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

    /// What every light would show with only this effect playing. Nothing is sent.
    pub fn lights_for(&self, p: &lumen_core::fx::Player) -> Vec<Vec<[u8; 3]>> {
        let mut picture = Frame::black(self.comp.width, self.comp.height);
        if !p.effect.is_strip() {
            p.draw(&mut picture);
        }
        let out = std::cell::RefCell::new(self.output.fixtures.iter().map(|f| vec![[0u8; 3]; self.output.types.get(f.type_id).map_or(0, |t| t.pixel_count())]).collect::<Vec<_>>());
        self.output.render_dmx_each(&|_| &picture, &|px, sampled| {
            let c = if p.effect.is_strip() {
                let flip = self.output.fixtures.get(px.fixture).is_some_and(|f| f.path_reverse);
                p.shade(if flip { StripPixel { x: 1.0 - px.x, ..px } } else { px })
            } else {
                sampled
            };
            let c = Rgba { r: c.r * c.a, g: c.g * c.a, b: c.b * c.a, a: 1.0 };
            if let Some(l) = out.borrow_mut().get_mut(px.fixture).and_then(|l| l.get_mut(px.index)) {
                *l = c.to_u8();
            }
            c
        });
        out.into_inner()
    }

    /// What every light would show if Auto played this look (by its id) or
    /// effect file ("fx:<id>") by itself in this part of a song: the same
    /// layers, groups and mapping as the real thing, at full brightness.
    /// `since` is the beat it started on. Nothing is sent, and nothing that is
    /// playing changes.
    pub fn lights_of(&self, what: &str, section: lumen_core::Section, since: f64) -> Vec<Vec<[u8; 3]>> {
        self.lights_with(section, &|s, input| lumen_core::Director::picture(s, what, input, since).unwrap_or_default())
    }

    /// The same for one of the stage's own looks, saved or still being made.
    pub fn lights_of_look(&self, look: &lumen_core::stage_look::StageLook, since: f64) -> Vec<Vec<[u8; 3]>> {
        self.lights_with(look.section, &|s, input| lumen_core::Director::picture_of(s, look, input, since))
    }

    fn lights_with(&self, section: lumen_core::Section, layers: &dyn Fn(&lumen_core::DirectorSettings, &lumen_core::director::Input) -> Vec<lumen_core::Layer>) -> Vec<Vec<[u8; 3]>> {
        let (groups, shapes) = (self.output.group_names(), group_shapes(&self.output));
        let input = lumen_core::director::Input {
            audio: &self.comp.audio,
            beat: self.comp.beat,
            section,
            // Half way through: a build-up is seen on its way up.
            beats_in: 16,
            groups: &groups,
            user_playing: false,
            phrase: Default::default(),
            steady: true,
            drops: self.comp.memory.drops,
            roles: &self.output.roles,
            idle: false,
            drop: None,
            part_ahead: None,
            drop_ahead: None,
            shapes: &shapes,
        };
        self.lights_of_layers(layers(&self.comp.director, &input), self.comp.palettes.clone(), 1.0)
    }

    /// What every light would show with this cue on. (Auto's part of it can't
    /// be known: a cue where only Auto plays is shown by its colours.)
    pub fn lights_of_cue(&self, cue: &lumen_core::cues::Cue) -> Vec<Vec<[u8; 3]>> {
        use lumen_core::{Clip, Generator, Layer};
        let mut palettes = self.comp.palettes.clone();
        if let Some(p) = palettes.list.iter().position(|p| p.name == cue.palette) {
            palettes.active = p;
        }
        palettes.settle();
        let mut layers = Vec::new();
        if cue.plays == lumen_core::cues::Plays::Auto {
            let mut wash = Layer::new("Colours", 1);
            wash.clips[0] = Some(Clip::new("Colours", Generator::PaletteWash { beats_per_cycle: 16.0 }));
            (wash.active, wash.opacity) = (Some(0), 0.7);
            layers.push(wash);
        } else {
            for l in &self.comp.layers {
                let Some(was) = cue.layers.iter().find(|x| x.layer == l.id && x.clip.is_some()) else { continue };
                let mut l = l.clone();
                l.active = l.clips.iter().position(|c| c.as_ref().map(|c| c.id) == was.clip);
                (l.opacity, l.bypass, l.solo, l.trigger_beat, l.released_at, l.ran) = (was.level, was.muted, false, 0.0, None, None);
                layers.push(l);
            }
        }
        // (At one in ten the picture would be black: it says what the cue is, not how bright.)
        self.lights_of_layers(layers, palettes, cue.master.max(0.35))
    }

    fn lights_of_layers(&self, layers: Vec<lumen_core::Layer>, palettes: lumen_core::Palettes, master: f32) -> Vec<Vec<[u8; 3]>> {
        let mut show = Composition::new(self.comp.width, self.comp.height, 1);
        show.auto = layers;
        show.stage_mid = stage_mid(&self.output);
        show.palettes = palettes;
        show.master = master;
        (show.knobs, show.last_hits) = (self.comp.knobs.clone(), self.comp.last_hits);
        show.audio = self.comp.audio;
        (show.beat, show.bpm) = (self.comp.beat, self.comp.bpm);
        // (A picture has no moment before it to leave trails: those are drawn first.)
        let (mut glow, (all, of)) = (Glow::new(), show.trails());
        let longest = of.iter().map(|t| t.1).fold(all, f32::max);
        let steps = if longest > 0.0 { 6 } else { 0 };
        let apart_s = longest * 0.13;
        let mut lights = Vec::new();
        for k in (0..=steps).rev() {
            show.beat = self.comp.beat - k as f64 * apart_s as f64 * self.comp.bpm / 60.0;
            // Not timed: a picture mustn't get an effect switched off as too slow.
            let mut drawn = lumen_core::Drawn::default();
            let main = show.render_drawn(&|_| None, &mut drawn);
            lights = onto_the_lights(&self.output, &show, &main, &show.strip_stage(), &mut drawn, &|_| None, Some((&mut glow, apart_s)), &Default::default()).1;
        }
        lights
    }

    fn send_dmx(&mut self, drawn: &mut lumen_core::Drawn) {
        self.output.aspect = self.comp.width as f32 / self.comp.height as f32;
        let t = Instant::now();
        // Strip clips are laid over the mapped canvas per pixel; the fixture
        // test overrides everything.
        let stage = self.comp.strip_stage();
        let count = |group: Option<&str>| {
            self.output.fixtures.iter().filter(|f| group.is_none_or(|g| f.groups.iter().any(|x| x == g))).map(|f| self.output.types.get(f.type_id).map_or(0, |t| t.pixel_count())).sum()
        };
        stage.time(&count, drawn);
        let test = self.test.filter(|t| t.fixture < self.output.fixtures.len()).map(|t| (t.fixture, t.step(), t.phase()));
        let blackout = self.blackout;
        if blackout {
            self.glow.clear();
        }
        let instead = |p: &StripPixel| match test {
            None => blackout.then_some(Rgba::BLACK),
            Some((fixture, step, k)) => {
                let (fi, i, n) = (p.fixture, p.index, p.count);
                Some(if fi != fixture {
                    Rgba::BLACK
                } else {
                    match step {
                        TestStep::Red => Rgba::rgb(1.0, 0.0, 0.0),
                        TestStep::Green => Rgba::rgb(0.0, 1.0, 0.0),
                        TestStep::Blue => Rgba::rgb(0.0, 0.0, 1.0),
                        TestStep::White => Rgba::rgb(1.0, 1.0, 1.0),
                        TestStep::Run => {
                            // A short white dot travelling in wiring order, first pixel stays red.
                            let pos = (k * n as f32) as usize;
                            if i == 0 {
                                Rgba::rgb(1.0, 0.0, 0.0)
                            } else if i.abs_diff(pos) <= (n / 40).max(1) {
                                Rgba::rgb(1.0, 1.0, 1.0)
                            } else {
                                Rgba::BLACK
                            }
                        }
                    }
                })
            }
        };
        (self.dmx, self.lights) = onto_the_lights(&self.output, &self.comp, &self.frame, &stage, drawn, &instead, Some((&mut self.glow, self.tick_s)), &self.heads.now);
        self.heads.seen(&self.lights);
        if let Some(n) = self.follows_the_player() {
            (self.dmx, self.lights) = (n.dmx, n.lights);
        }
        if let Some(sw) = &self.sweep {
            if let Some(l) = self.output.lumiverses.get(sw.lumiverse) {
                let base = l.universe;
                let on = sw.current();
                // Only the swept lumiverse: one universe lit, the rest dark.
                self.dmx.retain(|(lv, _), _| *lv != sw.lumiverse);
                for k in 0..sw.count {
                    let data = if k == on { sw.frame() } else { [0; UNIVERSE_SIZE] };
                    self.dmx.insert((sw.lumiverse, base + k), data);
                }
            }
        }
        Metrics::smooth(&mut self.metrics.dmx_ms, t.elapsed().as_secs_f32() * 1000.0);
        if !self.output_enabled {
            if self.sender.take().is_some() {
                log::info("dmx", "output off");
            }
            self.sender_stats = None;
            self.routes.clear();
            self.status = "DMX output off".into();
            return;
        }
        if self.sender.is_none() {
            match Sender::new() {
                Ok(s) => {
                    self.sender = Some(s);
                    log::info("dmx", "output on");
                }
                Err(e) => {
                    self.status = format!("Socket error: {e}");
                    log::error("dmx", format!("couldn't open UDP socket: {e}"));
                    self.output_enabled = false;
                    return;
                }
            }
        }
        let sender = self.sender.as_mut().unwrap();
        let mut sent = 0;
        let mut errors = Vec::new();
        let now = Instant::now();
        // Lumiverses with a refresh cap skip frames until their time comes.
        let due: Vec<bool> = self
            .output
            .lumiverses
            .iter()
            .enumerate()
            .map(|(i, l)| match l.max_hz.filter(|&hz| hz > 0) {
                Some(hz) => self.last_sent.get(&i).is_none_or(|t| now.duration_since(*t).as_secs_f32() >= 1.0 / hz as f32 - 0.002),
                None => true,
            })
            .collect();
        let mut sent_lv = std::collections::BTreeSet::new();
        for ((lv, uni), data) in &self.dmx {
            let Some(l) = self.output.lumiverses.get(*lv) else {
                continue;
            };
            if !l.enabled || !due.get(*lv).copied().unwrap_or(true) {
                continue;
            }
            let target = match l.target.trim().parse::<Ipv4Addr>() {
                Ok(ip) => ip,
                Err(_) if l.protocol == lumen_fixtures::Protocol::Sacn => Ipv4Addr::UNSPECIFIED,
                Err(_) => {
                    errors.push(format!("{}: bad IP \"{}\"", l.name, l.target));
                    continue;
                }
            };
            let proto = match l.protocol {
                lumen_fixtures::Protocol::ArtNet => lumen_output::Protocol::ArtNet,
                lumen_fixtures::Protocol::Sacn => lumen_output::Protocol::Sacn,
            };
            match sender.send_via(proto, target, *uni, data, l.interface.as_deref()) {
                Ok(()) => {
                    sent += 1;
                    sent_lv.insert(*lv);
                }
                Err(e) => errors.push(format!("{}: {e}", l.name)),
            }
        }
        // One ArtSync per network port after the whole frame, so every node
        // switches to the new frame at once. Not used with broadcast ArtDmx.
        let mut synced: Vec<(Option<String>, [u8; 3])> = Vec::new();
        for &lv in &sent_lv {
            self.last_sent.insert(lv, now);
            let l = &self.output.lumiverses[lv];
            if l.protocol != lumen_fixtures::Protocol::ArtNet || !l.sync {
                continue;
            }
            let Ok(ip) = l.target.trim().parse::<Ipv4Addr>() else { continue };
            if ip.octets()[3] == 255 {
                continue;
            }
            let o = ip.octets();
            let key = (l.interface.clone(), [o[0], o[1], o[2]]);
            if synced.contains(&key) {
                continue;
            }
            synced.push(key);
            if let Err(e) = sender.send_artsync(ip, l.interface.as_deref()) {
                errors.push(format!("{} (ArtSync): {e}", l.name));
            }
        }
        self.sender_stats = Some(sender.stats.clone());
        {
            let h = &mut self.health;
            if sent > 0 {
                h.last_ok = Some(now);
            }
            h.failing = errors.len();
            if let Some(e) = errors.first() {
                h.last_error = Some((now, e.clone()));
            }
            h.universes = self
                .dmx
                .keys()
                .filter(|(lv, _)| sent_lv.contains(lv))
                .map(|(lv, u)| (self.output.lumiverses.get(*lv).map(|l| l.protocol == lumen_fixtures::Protocol::Sacn).unwrap_or(false), *u))
                .collect();
        }
        self.routes = self.output.lumiverses.iter().map(|l| sender.route_state(l.interface.as_deref())).collect();
        for e in &errors {
            log::error("dmx", e.clone());
        }
        self.status = if errors.is_empty() {
            format!(
                "Sending {sent} universe(s) at {:.0} Hz",
                self.metrics.output_hz()
            )
        } else {
            format!("Sending {sent} universe(s) — {}", errors.join("; "))
        };
    }
}

/// What the status bar needs to say whether output is alive.
#[derive(Clone, Debug, Default)]
pub struct OutputHealth {
    pub last_ok: Option<Instant>,
    pub last_error: Option<(Instant, String)>,
    /// Sends that failed in the latest frame.
    pub failing: usize,
    /// (is sACN, universe) sent in the latest frame.
    pub universes: Vec<(bool, u16)>,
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

/// Lights each universe of a lumiverse in turn, so you can see the cable,
/// controller and lights work before adding any fixtures.
#[derive(Clone, Copy, Debug)]
pub struct Sweep {
    pub lumiverse: usize,
    /// How many universes, starting at the lumiverse's own.
    pub count: u16,
    /// Value sent on every channel of the lit universe.
    pub level: u8,
    pub started: Instant,
    /// Stay on this one (manual stepping) instead of moving on by itself.
    pub hold: Option<u16>,
    /// Hold every channel on (true) or run a short chase across them (false).
    pub all: bool,
}

impl Sweep {
    pub const STEP: f32 = 1.5;

    pub fn new(lumiverse: usize, count: u16) -> Self {
        Sweep { lumiverse, count: count.max(1), level: 128, started: Instant::now(), hold: None, all: false }
    }
    /// The bytes for the lit universe. Chase: three channels at a time race
    /// across the universe, so no channel is held at a value (some fixtures
    /// treat a held value on a control channel as "reset" or "lamp off").
    pub fn frame(&self) -> [u8; UNIVERSE_SIZE] {
        if self.all {
            return [self.level; UNIVERSE_SIZE];
        }
        let mut u = [0u8; UNIVERSE_SIZE];
        let pos = ((self.started.elapsed().as_secs_f32() / 0.75).fract() * (UNIVERSE_SIZE - 3) as f32) as usize;
        for b in &mut u[pos..pos + 3] {
            *b = 255;
        }
        u
    }

    /// Offset (0-based) of the universe that's lit right now.
    pub fn current(&self) -> u16 {
        match self.hold {
            Some(h) => h % self.count,
            None => ((self.started.elapsed().as_secs_f32() / Self::STEP) as u16) % self.count,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestStep {
    Red,
    Green,
    Blue,
    White,
    Run,
}

impl TestStep {
    pub const ALL: [TestStep; 5] = [TestStep::Red, TestStep::Green, TestStep::Blue, TestStep::White, TestStep::Run];

    /// What the user should see on the real light right now.
    pub fn expect(self) -> &'static str {
        match self {
            TestStep::Red => "all RED",
            TestStep::Green => "all GREEN",
            TestStep::Blue => "all BLUE",
            TestStep::White => "all WHITE",
            TestStep::Run => "a white dot running away from the RED first pixel",
        }
    }

    pub fn wrong(self) -> &'static str {
        match self {
            TestStep::Red | TestStep::Green | TestStep::Blue => "Wrong colour? Change the colour order (e.g. GRB) in the fixture type.",
            TestStep::White => "Pinkish or bluish? Check the colour order or the white mode.",
            TestStep::Run => "Dot runs the wrong way? Tick Reverse. Starts in the middle? Check the address.",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FixtureTest {
    pub fixture: usize,
    pub started: Instant,
}

impl FixtureTest {
    pub const STEP: f32 = 1.5;

    pub fn new(fixture: usize) -> Self {
        FixtureTest { fixture, started: Instant::now() }
    }
    fn t(&self) -> f32 {
        self.started.elapsed().as_secs_f32() / Self::STEP
    }
    pub fn step(&self) -> TestStep {
        // The running dot gets two steps' time.
        let i = (self.t() as usize) % 6;
        TestStep::ALL[i.min(4)]
    }
    /// 0..1 progress through the running-dot step.
    pub fn phase(&self) -> f32 {
        let t = self.t() % 6.0;
        ((t - 4.0) / 2.0).clamp(0.0, 1.0)
    }
}

/// Minimum gap between packets when a hit triggers an early send.
const MIN_GAP: Duration = Duration::from_millis(4);

/// Pictures of the sound made up for after a freeze, at most: half a minute's,
/// more than is ever compared with a track. (After an hour's sleep the place is gone anyway.)
const MOST_CAUGHT_UP: usize = 30 * lumen_audio::soundprint::RATE as usize;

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
            let Some(e) = take(&mut waited) else { return };
            if e.shutdown {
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
        e.apply_controls(msgs);
        if let Some(io) = &io {
            if let Ok(mut g) = io.lock() {
                g.send_state(&e);
            };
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
        h.universes = vec![(false, 0)];
        assert_eq!(h.state(true), OutputState::Live);
        h.last_error = Some((Instant::now(), "x".into()));
        assert_eq!(h.state(true), OutputState::Partial);
        h.last_ok = Some(Instant::now() - Duration::from_secs(2));
        assert_eq!(h.state(true), OutputState::Dead);
    }
}

/// Tells one track taking over from another.
#[derive(Debug, Default)]
struct Mixing {
    last: Option<String>,
    since_s: f64,
}

/// The most seconds between two tracks for the second to have followed on
/// from the first. (In the recorded sets the next one was known within 10 s
/// of the one before being let go, or it took minutes.)
const FOLLOWS_ON_S: f64 = 12.0;

impl Mixing {
    /// `playing`: the track whose parts are followed now. True when it has just taken over from another.
    fn tick(&mut self, dt: f64, playing: Option<&str>) -> bool {
        self.since_s += dt;
        let Some(id) = playing else { return false };
        let another = self.last.as_deref().is_some_and(|l| l != id) && self.since_s < FOLLOWS_ON_S;
        if self.last.as_deref() != Some(id) {
            self.last = Some(id.to_string());
        }
        self.since_s = 0.0;
        another
    }
}

/// Beats from now until a look coming in lands on the new track's own bar
/// line: the second one to come, so that it takes a bar at least and two at most.
fn beats_to_land(l: &crate::rekordbox::Lock, now: Instant) -> f32 {
    let pos = l.pos_s(now, 0.0) as f64;
    let bar = crate::ahead::beats(&l.track.analysis.grid, pos + 0.02, pos + 20.0).filter(|b| b.1).nth(1);
    let beats = bar.map_or(4.0, |(at, _)| (at - pos) * l.track.bpm_at(l.pos_s(now, 0.0)) as f64 / 60.0);
    beats.clamp(4.0, 8.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumen_audio::AudioFeed;

    /// Overloaded CI VMs (GitHub's macOS runners) can sleep 100 ms when asked
    /// for 20 ms. Rate assertions are meaningless there.
    fn timers_are_sloppy() -> bool {
        let t = Instant::now();
        for _ in 0..5 {
            std::thread::sleep(Duration::from_millis(10));
        }
        let ms = t.elapsed().as_secs_f32() * 1000.0;
        if ms > 80.0 {
            eprintln!("skipping rate checks: 5 x 10 ms sleeps took {ms:.0} ms on this machine");
            true
        } else {
            false
        }
    }

    /// The style auto-detect sets over recorded sets, change by change, from
    /// the tempo, the kicks, the parts and the logged tracks they hold.
    /// KICKLINE_SET: the recordings, comma-separated.
    #[test]
    #[ignore]
    fn replay_styles() {
        let Ok(paths) = std::env::var("KICKLINE_SET") else { return };
        let read = |p: &str| crate::set_recording::SetFile::read(std::path::Path::new(p.trim())).unwrap();
        let tempos: Vec<(String, f64)> = paths.split(',').flat_map(|p| read(p).events).filter(|e| e["e"] == "track").filter_map(|e| Some((e["title"].as_str()?.to_string(), e["bpm"].as_f64()?))).collect();
        for p in paths.split(',') {
            let s = read(p);
            println!("{p}");
            let show = crate::stage::example_show();
            let mut e = Engine::new(show.composition, show.output);
            e.comp.director.auto_style = true;
            e.comp.director.genre = lumen_core::Genre::HardDance;
            let mut events = s.events.iter().filter(|e| e["e"] == "track" || e["e"] == "sound").peekable();
            // (The recognised tracks' tempos, from those logged in any of the sets.)
            let bpm_of = |title: &str| tempos.iter().find(|(t, _)| t == title).map(|t| t.1);
            let mut said = None;
            for i in 0..s.frames.len() {
                let g = |k: &str| s.get(i, k).unwrap_or(0.0);
                while let Some(ev) = events.next_if(|ev| ev["t"].as_f64().unwrap_or(0.0) <= g("t")) {
                    if ev["e"] == "sound" {
                        let known = ev["track"].as_str().filter(|_| ev["sure"] == true);
                        e.heard_track(known.map(|t| Heard { label: t.into(), bpm: bpm_of(t), genre: String::new() }));
                        continue;
                    }
                    e.rekordbox_track = ev["title"].as_str().unwrap_or("").into();
                    e.track_genre = ev["genre"].as_str().unwrap_or("").into();
                    e.track_bpm = ev["bpm"].as_f64().filter(|b| *b > 20.0);
                }
                (e.clock_out.tempo, e.clock_out.steady, e.clock_out.analysis_beat) = (g("tempo"), g("steady") > 0.5, g("beat"));
                e.bands.hits[0] = g("hits_kick") as u64;
                if let Some(part) = lumen_core::recording::section_for_mark(g("section") as u8) {
                    e.comp.sections.force(part, 64);
                }
                e.watch_style();
                let now = (e.comp.director.genre, e.style_why.clone());
                if said.as_ref() != Some(&now) {
                    println!("  {:7.1} s at {:3.0} BPM: {} ({}) | {}", g("t"), g("tempo"), now.0.name(), now.1.as_deref().unwrap_or("nothing yet"), e.rekordbox_track);
                    said = Some(now);
                }
            }
        }
    }

    /// The large picture on the Looks page used to lay every effect across the
    /// stage, so a chase that runs along each strip looked like a bar moving
    /// over the face. It has to be what the lights would get: compared here,
    /// look by look, with the lights themselves while Auto plays it.
    #[test]
    fn the_large_picture_of_a_look_is_what_the_lights_get() {
        let p = crate::example_stages::face_show();
        let mut e = Engine::new(p.composition, p.output);
        e.comp.director.on = true;
        e.comp.director.palettes = false;
        e.start_demo_audio();
        let t0 = Instant::now();
        for _ in 0..30 {
            e.step(1.0 / 44.0, false, t0);
        }
        for id in ["groove-meteors", "groove-dashes", "groove-sweep", "melodic-breath", "drop-chase"] {
            let look = lumen_core::playbook::find(id).unwrap();
            e.comp.director_rt.preview = Some(id.into());
            // Long enough for the crossfade, not for the next look.
            for _ in 0..100 {
                e.step(1.0 / 44.0, false, t0);
            }
            assert_eq!(e.comp.director_rt.look_name, id);
            let since = e.comp.auto.iter().filter(|l| l.active.is_some()).map(|l| l.trigger_beat).fold(f64::MIN, f64::max);
            let was = e.lights.clone();
            let picture = e.lights_of(id, look.section, since);
            assert_eq!(e.lights, was);
            // The same pattern, whatever the brightness: 1 is alike in every light.
            let (mut ab, mut aa, mut bb) = (0.0f64, 0.0, 0.0);
            for (a, b) in was.iter().flatten().flatten().zip(picture.iter().flatten().flatten()) {
                let (a, b) = (*a as f64, *b as f64);
                ab += a * b;
                aa += a * a;
                bb += b * b;
            }
            let alike = ab / (aa * bb).sqrt().max(1.0);
            assert!(alike > 0.95, "{id}: {alike}");
            assert!(bb >= aa * 0.9, "{id}: and no dimmer");
        }
    }

    /// Auto mode inside the real engine: it finds the show's groups, gives
    /// each its own motion, and the lights really get lit by it.
    #[test]
    fn a_session_can_be_recorded_with_marks() {
        let mut e = Engine::new(Composition::new(32, 16, 6), AdvancedOutput::demo());
        e.start_demo_audio();
        e.start_recording("now");
        e.mark_section(5);
        for _ in 0..30 {
            e.tick(false);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let rec = e.stop_recording().expect("was recording");
        assert!(rec.frames.len() >= 30);
        assert!(rec.frames.iter().all(|f| f.mark == 5));
        assert!(rec.frames.windows(2).all(|w| w[1].t >= w[0].t));
        assert!(e.stop_recording().is_none());
    }

    #[test]
    fn the_clock_follows_the_music_not_the_typed_bpm() {
        // The demo drum machine plays at 132; the show says 120. After a few
        // bars the beat tracker should have taken over and the show follows 132.
        let mut comp = Composition::new(32, 16, 6);
        comp.bpm = 132.0;
        let mut e = Engine::new(comp, AdvancedOutput::demo());
        e.start_demo_audio();
        // Someone nudges the typed tempo: the demo keeps playing at its own.
        e.comp.bpm = 132.0;
        e.manual_bpm = 132.0;
        let t0 = Instant::now();
        for _ in 0..(44 * 25) {
            e.step(1.0 / 44.0, false, t0);
        }
        assert_eq!(e.clock_out.source, lumen_core::ClockSource::Audio, "{:?}", e.clock_out);
        assert!((e.comp.bpm / 132.0 - 1.0).abs() < 0.01, "tempo {}", e.comp.bpm);
        assert!(e.clock_out.steady);
        // And the beat lands on the kicks: when a kick is detected the beat is
        // close to a whole number.
        let mut offs: Vec<f64> = Vec::new();
        let mut seen = e.bands.hits[0];
        for _ in 0..(44 * 10) {
            e.step(1.0 / 44.0, false, t0);
            if e.bands.hits[0] > seen {
                seen = e.bands.hits[0];
                let b = e.clock_out.analysis_beat;
                offs.push((b - b.round()).abs() * 60.0 / 132.0);
            }
        }
        // (The build-up plays kicks on the off-beats too, so judge the median kick.)
        offs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let typical = offs[offs.len() / 2];
        assert!(typical < 0.03, "kick vs beat: typical {typical} s");
    }

    #[test]
    fn a_user_edit_of_the_bpm_is_kept_as_the_manual_tempo() {
        let mut e = Engine::new(Composition::new(32, 16, 6), AdvancedOutput::demo());
        let t0 = Instant::now();
        e.step(0.02, false, t0);
        e.comp.bpm = 140.0; // typed
        for _ in 0..50 {
            e.step(0.02, false, t0);
        }
        assert!((e.comp.bpm - 140.0).abs() < 1e-6, "free-runs on the typed tempo");
        assert_eq!(e.clock_out.source, lumen_core::ClockSource::Manual);
    }

    #[test]
    fn auto_mode_drives_the_lights_per_group() {
        let mut out = AdvancedOutput::demo();
        for (i, f) in out.fixtures.iter_mut().enumerate() {
            f.groups = vec![if i % 2 == 0 { "Even".to_string() } else { "Odd".to_string() }];
        }
        let mut comp = Composition::new(32, 16, 6);
        comp.director.on = true;
        let mut e = Engine::new(comp, out);
        e.start_demo_audio();
        for _ in 0..600 {
            std::thread::sleep(Duration::from_millis(2));
            e.tick(false);
        }
        assert_eq!(e.comp.auto_groups, vec!["Even".to_string(), "Odd".to_string()]);
        let names: Vec<String> = e.comp.auto.iter().filter_map(|l| l.target.clone()).collect();
        assert!(names.iter().any(|n| n == "Even") && names.iter().any(|n| n == "Odd"), "{names:?}");
        let lit = e.lights.iter().flatten().any(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 10);
        assert!(lit, "Auto lit nothing");
        // Switched off, its layers go away.
        e.comp.director.on = false;
        e.tick(false);
        assert!(e.comp.auto.is_empty());
    }

    /// The last seven sets went out at 41 to 43 frames a second, set to 44.
    #[test]
    fn frames_sent_a_moment_late_still_make_the_rate() {
        let (period, start) = (Duration::from_secs_f64(1.0 / 44.0), Instant::now());
        let mut due = start;
        let mut sent = start;
        for i in 0..440u64 {
            sent = due + Duration::from_micros(1000 + 400 * (i % 4));
            due = next_send(due, sent, period, false);
        }
        let took = (sent - start).as_secs_f64();
        assert!((9.9..10.05).contains(&took), "440 frames took {took:.2} s");
        // Held up for a second: no burst afterwards to catch up.
        let late = due + Duration::from_secs(1);
        assert!(next_send(due, late, period, false) - late >= period.mul_f64(0.7));
        // Sent early, on a kick: the next one a whole period later.
        let early = due - Duration::from_millis(9);
        assert_eq!(next_send(due, early, period, true), early + period);
    }

    #[test]
    fn engine_runs_at_rate_and_follows_demo_beat() {
        if timers_are_sloppy() {
            return;
        }
        let mut e = Engine::new(Composition::demo(), AdvancedOutput::demo());
        e.sync.send_rate_hz = 50.0;
        e.start_demo_audio();
        let eng = Arc::new(Mutex::new(e));
        let h = spawn(eng.clone());
        std::thread::sleep(Duration::from_millis(2100));
        {
            let mut e = eng.lock().unwrap();
            let hz = e.metrics.output_hz();
            // ~50 Hz plus extra sends on hits
            assert!(
                hz > 40.0,
                "output {hz} Hz (render {:.2} ms, mapping {:.2} ms per tick)",
                e.metrics.render_ms,
                e.metrics.dmx_ms
            );
            let kicks = e.bands.hits[0];
            assert!((3..=6).contains(&kicks), "kicks {kicks}");
            // early sends on hits happened and were quick
            let (avg, n) = e.metrics.hit_latency();
            assert!(n > 3, "hit sends {n}");
            assert!(avg < 15.0, "hit to DMX {avg} ms");
            assert!(!e.dmx.is_empty());
            e.shutdown = true;
        }
        e_wake(&eng);
        h.join().unwrap();
    }

    /// Live audio arriving on another thread: with "send on hit" the packet goes
    /// out within a few ms of detection instead of waiting for the next frame.
    #[test]
    fn instant_send_on_hit_from_live_audio() {
        fn run(send_on_hit: bool) -> f32 {
            let mut e = Engine::new(Composition::demo(), AdvancedOutput::demo());
            e.sync.send_rate_hz = 20.0; // slow refresh makes the difference obvious
            e.sync.send_on_hit = send_on_hit;
            let feed = AudioFeed::manual("test", 48000, Some(e.wake.clone()));
            e.set_audio(AudioSource::Live(feed.clone()));
            let eng = Arc::new(Mutex::new(e));
            let h = spawn(eng.clone());
            // Feed 3 s of demo beat in real time, 5 ms chunks.
            let mut beat = DemoBeat::new(48000.0, 120.0);
            let mut buf = vec![0.0; 240];
            let start = Instant::now();
            for i in 0..600u32 {
                beat.fill(&mut buf);
                feed.push(&buf);
                let due = start + Duration::from_millis(5 * (i as u64 + 1));
                std::thread::sleep(due.saturating_duration_since(Instant::now()));
            }
            let (avg, n) = eng.lock().unwrap().metrics.hit_latency();
            eng.lock().unwrap().shutdown = true;
            e_wake(&eng);
            h.join().unwrap();
            assert!(n >= 5, "only {n} hits measured");
            avg
        }
        let instant = run(true);
        let waiting = run(false);
        assert!(instant < 8.0, "instant send took {instant} ms");
        assert!(
            waiting > instant + 5.0,
            "instant {instant} ms vs waiting {waiting} ms"
        );
        eprintln!("hit -> DMX: instant {instant:.1} ms, waiting for frame {waiting:.1} ms");
    }

    /// Prints how accurately this machine wakes a thread after 20 ms, with
    /// and without the raised priority. Run with: cargo test timer_accuracy -- --ignored --nocapture
    #[test]
    #[ignore]
    fn timer_accuracy() {
        fn measure(label: &'static str, raise: bool) {
            std::thread::spawn(move || {
                if raise {
                    crate::priority::lights_first();
                }
                let w = Wake::default();
                let mut v: Vec<f32> = (0..50)
                    .map(|_| {
                        let t = Instant::now();
                        w.wait(Duration::from_millis(20));
                        t.elapsed().as_secs_f32() * 1000.0
                    })
                    .collect();
                v.sort_by(|a, b| a.total_cmp(b));
                let s: Vec<f32> = (0..50)
                    .map(|_| {
                        let t = Instant::now();
                        std::thread::sleep(Duration::from_millis(20));
                        t.elapsed().as_secs_f32() * 1000.0
                    })
                    .collect();
                let avg_s = s.iter().sum::<f32>() / s.len() as f32;
                eprintln!(
                    "TIMER {label}: condvar 20ms -> median {:.1} ms, p90 {:.1} ms, max {:.1} ms; sleep 20ms -> avg {avg_s:.1} ms",
                    v[25], v[45], v[49]
                );
            })
            .join()
            .unwrap();
        }
        measure("normal", false);
        measure("user-interactive", true);
    }

    fn e_wake(eng: &Arc<Mutex<Engine>>) {
        eng.lock().unwrap().wake.notify();
    }

    /// The light that goes to the dragon's fixtures in each drop look, for how
    /// big the drop is (mean and peak of all pixels, 0 to 255; and how many are lit).
    #[test]
    #[ignore]
    fn light_of_the_drops() {
        use lumen_core::{AudioBand as B, Section};
        let p = crate::example_stages::dragon_show();
        let looks: Vec<&str> = lumen_core::playbook::looks_for(Section::Drop).map(|l| l.id).collect();
        for id in &looks {
            let mut row = String::new();
            for size in [None, Some(0.4), Some(0.8), Some(1.0)] {
                let mut e = Engine::new(p.composition.clone(), p.output.clone());
                e.comp.director = lumen_core::DirectorSettings { on: true, energy: 0.75, flash_safe: false, genre: lumen_core::Genre::HardDance, change_bars: 32, off_looks: looks.iter().filter(|l| *l != id).map(|l| l.to_string()).collect(), ..e.comp.director.clone() };
                e.comp.director.stage_looks.clear();
                e.comp.auto_groups = e.output.group_names();
                e.comp.auto_roles = e.output.roles.clone();
                e.comp.auto_shapes = group_shapes(&e.output);
                e.comp.bpm = 150.0;
                let (mut mean, mut lit, mut n) = (0.0, 0.0, 0.0);
                for k in 0..(40 * 13) {
                    e.comp.time_s += 0.025;
                    e.comp.tick(0.025);
                    e.comp.steady = true;
                    e.comp.sections.follow_map_in_every_style(true);
                    e.comp.sections.follow_map(Some(Section::Drop));
                    e.comp.drop_size = size;
                    let mut a = AudioBands::default();
                    let since = (e.comp.beat.fract() * 0.4) as f32;
                    for (b, v) in [(B::Level, 0.8), (B::Sub, 0.7), (B::Bass, 0.8), (B::Kick, (-since / 0.12).exp())] {
                        a.set(b, v);
                    }
                    a.hits[0] = e.comp.beat as u64;
                    e.comp.set_audio(a);
                    let mut drawn = lumen_core::Drawn::default();
                    e.frame = e.comp.render_drawn(&|_| None, &mut drawn);
                    e.send_dmx(&mut drawn);
                    if k > 40 * 4 {
                        let px: Vec<f64> = e.lights.iter().flatten().map(|p| p.iter().map(|c| *c as f64).sum::<f64>() / 3.0).collect();
                        mean += px.iter().sum::<f64>() / px.len() as f64;
                        lit += px.iter().filter(|v| **v > 20.0).count() as f64 / px.len() as f64;
                        n += 1.0;
                    }
                }
                row += &format!("  {:5.1} {:3.0}%", mean / n, lit / n * 100.0);
            }
            println!("LIGHT {id:<22}{row}");
        }
    }

    /// With every player closed on Windows, Beat and Bar went on moving on the
    /// Music page, at "98% sure".
    #[test]
    fn the_beat_stops_showing_when_the_music_does() {
        let mut e = Engine::new(Composition::new(32, 16, 6), AdvancedOutput::demo());
        let now = Instant::now();
        let most = |e: &mut Engine, s: f64| (0..(44.0 * s) as usize).fold(0.0f32, |m, _| {
            e.step(1.0 / 44.0, false, now);
            m.max(e.bands.get(lumen_core::AudioBand::Beat))
        });
        assert!(most(&mut e, 5.0) > 0.8, "with no source, the typed tempo beats on");
        let mut heard = AudioBands::default();
        heard.set(lumen_core::AudioBand::Level, 0.7);
        e.set_audio(AudioSource::Live(AudioFeed::manual("loopback", 48_000, None)));
        e.bands_for_test = Some(heard);
        assert!(most(&mut e, 3.0) > 0.8);
        e.bands_for_test = Some(AudioBands::default());
        most(&mut e, 2.5);
        assert!(e.comp.quiet && most(&mut e, 3.0) == 0.0, "nothing is heard");
        e.bands_for_test = Some(heard);
        assert!(most(&mut e, 1.0) > 0.8, "and at once when it is back");
    }

    /// On 29 December the sound card chosen the time before wasn't plugged in.
    /// Kickline heard nothing at all, and Beat and Bar went on at 150 BPM.
    #[test]
    fn with_the_sound_card_missing_the_beat_waits_unless_you_tap_one() {
        let mut e = Engine::new(Composition::new(32, 16, 6), AdvancedOutput::demo());
        let now = Instant::now();
        let most = |e: &mut Engine, s: f64| (0..(44.0 * s) as usize).fold(0.0f32, |m, _| {
            e.step(1.0 / 44.0, false, now);
            m.max(e.bands.get(lumen_core::AudioBand::Beat))
        });
        e.lose_audio("USB speakers".into());
        assert_eq!(e.missing.as_deref(), Some("USB speakers"));
        most(&mut e, 2.5);
        assert!(most(&mut e, 3.0) == 0.0, "nothing is heard and nobody gave a tempo");
        e.tap(false);
        assert!(most(&mut e, 3.0) > 0.8, "a tapped beat runs the lights without sound");
        // Turned off by hand is not missing: the tempo beats on, as it always did.
        e.lose_audio("USB speakers".into());
        e.set_audio(AudioSource::Off);
        assert!(e.missing.is_none() && most(&mut e, 5.0) > 0.8);
    }

    #[test]
    fn a_silent_feed_idles_and_the_music_returning_ends_it() {
        let mut comp = Composition::new(32, 16, 6);
        comp.director.on = true;
        let mut e = Engine::new(comp, AdvancedOutput::demo());
        let t0 = Instant::now();
        for _ in 0..(44 * 8) {
            e.step(1.0 / 44.0, false, t0);
        }
        assert!(!e.comp.idle, "8 s of quiet is still just quiet");
        for _ in 0..(44 * 8) {
            e.step(1.0 / 44.0, false, t0);
        }
        assert!(e.comp.idle, "16 s of nothing is idle");
        e.start_demo_audio();
        for _ in 0..(44 * 3) {
            e.step(1.0 / 44.0, false, t0);
        }
        assert!(!e.comp.idle, "the music is back");
    }

    /// The bass knob in Mixxx, by its add-on's word; and the switch for it.
    /// What the parts page plays on the speakers Kickline listens to is no
    /// set: the lights stay calm. A set that starts over it stops the player,
    /// and is heard at once.
    #[test]
    fn the_player_on_the_parts_page_is_not_taken_for_a_set() {
        let mut e = Engine::new(Composition::demo(), AdvancedOutput::demo());
        let real = AudioFeed::manual("speakers", 48_000, None);
        e.set_audio(AudioSource::Live(real.clone()));
        let (shown, heard) = (Arc::new(crate::listen::Shown::default()), |bpm: f32, from: usize, n: usize| {
            let mut b = lumen_audio::DemoBeat::new(48_000.0, bpm);
            let mut out = vec![0.0; from + n];
            b.fill(&mut out);
            out.split_off(from)
        });
        shown.heard_by_kickline.store(true, Ordering::Relaxed);
        shown.comparable.store(true, Ordering::Relaxed);
        e.player = Some(Arc::downgrade(&shown));
        let (ours, set) = (heard(150.0, 0, 48_000 * 20), heard(137.0, 9_000, 48_000 * 20));
        let mut a = lumen_audio::Analyzer::new(48_000.0);
        let mut level: Vec<f32> = Vec::new();
        let (step, t0) = (960usize, Instant::now());
        let mut stopped = None;
        for k in 0..1000 {
            let now = t0 + Duration::from_millis(20 * k as u64);
            let (from, to) = (k * step, (k + 1) * step);
            a.process(&ours[from..to]);
            level.push(a.bands().raw[lumen_core::AudioBand::Level.index()]);
            shown.set_for_test(stopped.is_none(), Some((level[level.len().saturating_sub(300)..].to_vec(), now)));
            // From ten seconds in a set plays too.
            let mix: Vec<f32> = (from..to).map(|i| (if stopped.is_none() { ours[i] } else { 0.0 }) + if k >= 500 { set[i] } else { 0.0 }).collect();
            real.push(&mix);
            e.step(0.02, false, now);
            if k == 480 {
                assert!(e.bands.get(lumen_core::AudioBand::Level) < 0.01 && e.set_playing().is_none(), "it hears the player");
            }
            if stopped.is_none() && shown.stop.load(Ordering::Relaxed) {
                stopped = Some(k);
            }
        }
        let at = stopped.expect("the player went on over a set") as f64 * 0.02;
        assert!((10.5..14.0).contains(&at), "{at}");
        assert!(e.bands.get(lumen_core::AudioBand::Level) > 0.05, "the set is heard");
        // The page is left while it plays: Kickline listens again.
        shown.stop.store(false, Ordering::Relaxed);
        shown.set_for_test(true, None);
        e.step(0.02, false, t0);
        drop(shown);
        for _ in 0..60 {
            e.step(0.02, false, t0);
        }
        assert!(e.set_aside.is_none() && e.player.is_none());
    }

    /// The real lights do as the preview does only when asked to, never
    /// in a blackout or while a set plays, and not after it has stopped coming.
    #[test]
    fn the_lights_follow_the_player_only_when_told_to() {
        let mut e = Engine::new(Composition::demo(), AdvancedOutput::demo());
        let red: Vec<Vec<[u8; 3]>> = e.output.fixtures.iter().map(|_| vec![[200, 0, 0]; 4]).collect();
        let shown = Arc::new(crate::listen::Shown::default());
        e.player = Some(Arc::downgrade(&shown));
        shown.lights_for_test(crate::listen::Now { playing: true, lights: red.clone(), dmx: [((0, 0), [77; UNIVERSE_SIZE])].into(), at: Some(Instant::now()), ..Default::default() });
        let mut is = |f: &dyn Fn(&mut Engine)| {
            f(&mut e);
            e.step(0.02, false, Instant::now());
            e.lights == red && e.dmx.len() == 1
        };
        assert!(!is(&|_| {}), "not asked to");
        shown.follow.store(true, Ordering::Relaxed);
        assert!(is(&|_| {}));
        assert!(!is(&|e| e.blackout = true) && is(&|e| e.blackout = false));
        assert!(!is(&|e| e.decks_play = true), "a set plays");
        assert!(is(&|e| e.decks_play = false));
        shown.lights_for_test(crate::listen::Now { playing: true, lights: red.clone(), dmx: [((0, 0), [77; UNIVERSE_SIZE])].into(), at: Instant::now().checked_sub(Duration::from_secs(3)), ..Default::default() });
        assert!(!is(&|_| {}), "it stands still");
    }

    #[test]
    fn the_lights_follow_the_bass_knob() {
        let mut comp = Composition::new(32, 16, 6);
        comp.director.on = true;
        let mut e = Engine::new(comp, AdvancedOutput::demo());
        let t0 = Instant::now();
        let mut heard = AudioBands::default();
        heard.set(lumen_core::AudioBand::Level, 0.7);
        heard.set(lumen_core::AudioBand::Bass, 0.8);
        e.bands_for_test = Some(heard);
        e.set_audio(AudioSource::Live(AudioFeed::manual("loopback", 48_000, None)));
        let turn = |e: &mut Engine, bass: f32| {
            e.decks_bass = Some(bass);
            (0..44).for_each(|_| e.step(1.0 / 44.0, false, t0));
            e.comp.bass_out
        };
        assert_eq!(turn(&mut e, 1.0), 0.0);
        assert!(turn(&mut e, 0.0) > 0.95 && e.comp.audio.get(lumen_core::AudioBand::Bass) < 0.1);
        assert_eq!(turn(&mut e, 1.0), 0.0);
        e.comp.director.bass_knob = false;
        assert_eq!(turn(&mut e, 0.0), 0.0, "switched off");
    }

    /// Stopped in Mixxx in the middle of Mozart, the lights went on for twelve
    /// seconds, though the add-on had said at once that no deck was playing.
    #[test]
    fn the_lights_go_calm_as_soon_as_mixxx_has_stopped() {
        let mut comp = Composition::new(32, 16, 6);
        comp.director.on = true;
        let mut e = Engine::new(comp, AdvancedOutput::demo());
        let t0 = Instant::now();
        let play = |e: &mut Engine, level: f32, s: f64| {
            let mut heard = AudioBands::default();
            heard.set(lumen_core::AudioBand::Level, level);
            e.bands_for_test = Some(heard);
            (0..(44.0 * s) as usize).for_each(|_| e.step(1.0 / 44.0, false, t0));
        };
        e.set_audio(AudioSource::Live(AudioFeed::manual("loopback", 48_000, None)));
        e.decks_stopped = true;
        play(&mut e, 0.7, 5.0);
        assert!(!e.comp.idle, "something else is playing: rekordbox, beside Mixxx");
        play(&mut e, 0.0, 1.5);
        assert!(e.comp.idle, "nothing plays and nothing is heard");
        e.decks_stopped = false;
        play(&mut e, 0.0, 1.0);
        assert!(e.comp.idle, "Mixxx closed: still nothing is heard");
        play(&mut e, 0.7, 0.5);
        assert!(!e.comp.idle, "at once when it is back");
        play(&mut e, 0.0, 4.0);
        assert!(!e.comp.idle, "a pause in a track that plays on");
    }

    #[test]
    fn a_panicking_tick_is_logged_and_the_engine_carries_on() {
        let mut comp = Composition::new(32, 16, 6);
        comp.director.on = true;
        let mut e = Engine::new(comp, AdvancedOutput::demo());
        e.start_demo_audio();
        for _ in 0..50 {
            e.step(1.0 / 44.0, false, Instant::now());
        }
        e.panic_next = true;
        assert!(!e.tick_guarded(false));
        assert_eq!(e.panics, 1);
        // Next ticks are fine and Auto rebuilds itself.
        for _ in 0..50 {
            assert!(e.tick_guarded(false));
        }
        assert!(!e.comp.auto.is_empty());
    }

    #[test]
    fn show_mode_turns_output_and_auto_on_and_asks_for_the_music() {
        let mut e = Engine::new(Composition::new(32, 16, 6), AdvancedOutput::demo());
        assert!(!e.keep_show_going() && !e.output_enabled && !e.comp.director.on, "off means hands off");
        e.comp.director.show_mode = true;
        assert!(e.keep_show_going(), "no music source yet");
        assert!(e.output_enabled && e.comp.director.on);
        e.start_demo_audio();
        assert!(!e.keep_show_going(), "music is playing");
        // An old show file has no show mode.
        let old: lumen_core::DirectorSettings = serde_json::from_str("{\"on\":true}").unwrap();
        assert!(!old.show_mode);
    }

    /// Runs a show headless, faster than real time, and checks that nothing
    /// grows, goes bad or falls over. `minutes` of music at 44 ticks a second.
    fn soak(minutes: usize) -> (f64, usize) {
        soak_with(minutes, crate::stage::example_show())
    }

    fn soak_with(minutes: usize, p: crate::project::Project) -> (f64, usize) {
        let mut times: Vec<f64> = Vec::new();
        let mut e = Engine::new(p.composition, p.output);
        e.comp.director.on = true;
        e.start_demo_audio();
        let t0 = Instant::now();
        let (mut worst_ms, mut auto_len) = (0.0f64, 0usize);
        let mut shapes = std::collections::BTreeSet::new();
        for k in 0..(minutes * 60 * 44) {
            let t = Instant::now();
            e.step(1.0 / 44.0, false, t0);
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            if ms > 5.0 && std::env::var("SOAK_TRACE").is_ok() {
                eprintln!("slow tick {k}: {ms:.1} ms, section {:?}, look {}, idle {}", e.comp.sections.current(), e.comp.director_rt.look_name, e.comp.idle);
            }
            worst_ms = worst_ms.max(ms);
            times.push(ms);
            assert!(e.comp.bpm.is_finite() && e.comp.beat.is_finite() && e.comp.bpm > 20.0 && e.comp.bpm < 400.0, "tempo went bad at tick {k}: {} / {}", e.comp.bpm, e.comp.beat);
            assert!(e.comp.director_rt.energy.is_finite());
            if k % 441 == 0 {
                auto_len = e.comp.auto.len();
                shapes.insert(auto_len);
            }
            // Pretend the feed drops out now and then: the show must idle and recover.
            if k % (44 * 90) == 44 * 80 {
                e.audio = AudioSource::Off;
            }
            if k % (44 * 90) == 44 * 85 {
                e.start_demo_audio();
            }
        }
        assert_eq!(e.panics, 0);
        assert!(shapes.len() <= 2, "Auto's layers keep changing shape: {shapes:?}");
        // Judge the 99th percentile, not the worst tick: a shared CI machine stalls
        // for tens of milliseconds now and then whatever the engine does (a hosted
        // Mac showed a 12 ms 99.9th percentile and a 228 ms worst tick with a
        // 1 ms median). The slow tail is printed for a human to read.
        times.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let p99 = times[(times.len() as f64 * 0.99) as usize - 1];
        let p999 = times[(times.len() as f64 * 0.999) as usize - 1];
        eprintln!("soak: {} ticks, median {:.2} ms, 99% {:.2} ms, 99.9% {:.2} ms, worst {:.1} ms", times.len(), times[times.len() / 2], p99, p999, worst_ms);
        (p99, auto_len)
    }

    #[test]
    fn library_effects_keep_up_over_a_long_set() {
        let d = crate::fx_folder::testing::scratch();
        let mut p = crate::stage::example_show();
        p.composition.director.mix = lumen_core::AutoMix::Layered;
        for text in [include_str!("../../../effects/aurora.kickfx"), include_str!("../../../effects/fire.kickfx"), include_str!("../../../effects/strip-fire.kickfx")] {
            crate::fx_folder::testing::got(&d.0, text);
            let e = lumen_core::fx::EffectFile::read(text).unwrap();
            let mut l = lumen_core::Layer::new(e.name.clone(), p.composition.columns);
            l.clips[0] = Some(lumen_core::Clip::new(e.name.clone(), lumen_core::Generator::Library(lumen_core::fx::LibraryClip::new(&e))));
            l.active = Some(0);
            p.composition.layers.insert(0, l);
        }
        // Auto has them too, and some made in the effect maker.
        use lumen_core::fx::maker::{new_id, Details, Recipe};
        for (name, _, r) in Recipe::starts() {
            let id = new_id(name, 1, &|_| false);
            let text = r.file(&Details { id: id.clone(), name: name.into(), version: 1, suits: lumen_core::Section::ALL.to_vec(), strobe: false });
            std::fs::write(d.0.join(format!("{id}.kickfx")), text).unwrap();
        }
        let count = crate::fx_folder::testing::load_now(&d.0).count;
        assert!(count >= 10, "{count}");
        p.composition.director.library_effects = lumen_core::fx::registry::all().iter().map(|e| e.id.clone()).collect();
        let minutes = std::env::var("SOAK_MINUTES").ok().and_then(|m| m.parse().ok()).unwrap_or(1);
        let (p99, _) = soak_with(minutes, p);
        if !cfg!(debug_assertions) {
            assert!(p99 < 5.0, "99% of ticks should take under 5 ms, not {p99:.2} ms");
        }
        let off = lumen_core::fx::registry::switched_off();
        assert!(off.is_empty(), "none of them is slow enough to be switched off: {off:?}");
    }

    #[test]
    fn a_short_soak_stays_healthy() {
        soak(2);
    }

    /// Hours-long set, run in release by CI: `cargo test --release -p lumen-app soak_long -- --ignored`.
    #[test]
    #[ignore]
    fn soak_long() {
        let minutes = std::env::var("SOAK_MINUTES").ok().and_then(|m| m.parse().ok()).unwrap_or(180);
        let (worst, _) = soak(minutes);
        if !cfg!(debug_assertions) {
            assert!(worst < 5.0, "99% of ticks should take under 5 ms, but the 99th percentile is {worst:.2} ms");
        }
    }
}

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
    }, &|fi| heads.turns(fi));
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
mod hearing_tests {
    use super::*;

    /// A drop the track's waveform forecasts hits the moment its bass is
    /// heard, with the place in the track known. The forecast alone does
    /// nothing, and neither does the bass without the place.
    #[test]
    fn a_forecast_drop_hits_when_its_bass_lands() {
        use lumen_core::anlz::{Analysis, GridBeat};
        use lumen_core::AudioBand as B;
        let beat_s = 60.0 / 165.0;
        let bar_s = 4.0 * beat_s;
        let track = || {
            let grid: Vec<GridBeat> = (0..400).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 165.0, ms: (b as f64 * beat_s * 1000.0) as u32 }).collect();
            // Full for 8 bars, the bass held back for 8 (the build), full from bar 16.
            let col = |c: usize| c as f64 / 150.0 / bar_s;
            let low: Vec<u8> = (0..150 * 140).map(|c| if (8.0..16.0).contains(&col(c)) { 3 } else { 20 }).collect();
            crate::rekordbox::Loaded::new("77".into(), "Atlantis_320k".into(), Analysis { grid, phrases: None, wave: vec![20; 150 * 140], low })
        };
        let run = |bass_lands: bool, place_known: bool| {
            let p = crate::stage::example_show();
            let mut e = Engine::new(p.composition, p.output);
            e.comp.director.on = true;
            e.comp.director.genre = lumen_core::Genre::HardDance;
            e.comp.director.auto_style = false;
            let rb = std::sync::Arc::new(std::sync::Mutex::new(crate::rekordbox::Status::default()));
            e.rekordbox = Some(rb.clone());
            // (How loud full is, kept from before: else the build, the first thing heard, reads as full.)
            e.remember_heard_full(0.8 * 0.2);
            let t = track();
            assert!(t.cues.as_ref().is_some_and(|c| c.cues.iter().any(|c| (c.at - 16.0 * bar_s).abs() < 0.01)), "the waveform shows the drop at bar 16");
            let dt = 1.0 / 44.0;
            let mut part_at_drop = None;
            // From bar 11 to bar 18.
            for k in 0..(7.0 * bar_s / dt) as usize {
                let pos = 11.0 * bar_s + k as f64 * dt;
                let now = Instant::now();
                let fit = lumen_core::tracklock::Fit { end_s: pos as f32, score: 0.9, rival_beat: 0.1, rival_bar: 0.1, rival_place: 0.1 };
                let lock = crate::rekordbox::Lock { track: t.clone(), end_s: pos as f32, at: now, pitch: 1.0, fit, bar_known: true, place_known, confirmed: now, by_sound: false, from_deck: false, kicks: Default::default() };
                rb.lock().unwrap().lock = Some(lock.clone());
                e.track_lock = Some(lock);
                let dropped = bass_lands && pos >= 16.0 * bar_s;
                let mut a = AudioBands::default();
                let (sub, bass, level) = if dropped { (0.1, 0.1, 0.15) } else { (0.01, 0.01, 0.1) };
                a.raw[B::Sub.index()] = sub;
                a.raw[B::Bass.index()] = bass;
                a.raw[B::Level.index()] = level;
                a.values[B::Level.index()] = 0.8;
                a.values[B::Sub.index()] = if dropped { 0.8 } else { 0.25 };
                a.values[B::Bass.index()] = 0.6;
                a.values[B::High.index()] = 0.75;
                e.bands_for_test = Some(a);
                if part_at_drop.is_none() && pos >= 16.0 * bar_s - 2.0 * dt {
                    part_at_drop = Some((e.comp.sections.current(), e.impacts));
                }
                e.step(dt, false, now);
            }
            (part_at_drop.unwrap(), e.impacts, e.comp.sections.current())
        };
        let ((before, hits_before), hits, after) = run(true, true);
        assert_eq!((before, hits_before), (lumen_core::Section::Melodic, 0), "the low end out (by ear a build-up is a breakdown), and nothing yet, going into the drop");
        assert_eq!((hits, after), (1, lumen_core::Section::Drop), "one hit as the bass lands");
        assert_eq!(run(false, true).1, 0, "the forecast alone never fires");
        assert_eq!(run(true, false).1, 0, "nor the bass without the place in the track");
    }

    /// With the place in the playing track known, and believed (what is
    /// heard is as full as the track is there), the lights follow the
    /// track's own parts, worked out ahead of time from its file: the
    /// build-up shows as the build-up, and the drop lands on its bar.
    #[test]
    fn the_lights_follow_the_tracks_own_parts_while_the_place_is_believed() {
        use lumen_core::anlz::{Analysis, GridBeat};
        use lumen_core::trackparts::{BeatLevels, TrackParts};
        use lumen_core::{AudioBand as B, Section};
        let beat_s = 60.0 / 165.0;
        let bar_s = 4.0 * beat_s;
        // The track: full for 8 bars, the bass held back for 8 (the build), full from bar 16.
        let held_back = |bar: f64| (8.0..16.0).contains(&bar);
        let track = |measured: bool| {
            let grid: Vec<GridBeat> = (0..400).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 165.0, ms: (b as f64 * beat_s * 1000.0) as u32 }).collect();
            let low: Vec<u8> = (0..150 * 140).map(|c| if held_back(c as f64 / 150.0 / bar_s) { 3 } else { 20 }).collect();
            let beats: Vec<(f64, u16)> = grid.iter().map(|b| (b.ms as f64 / 1000.0, b.in_bar)).collect();
            let t = crate::rekordbox::Loaded::new("77".into(), "Atlantis_320k".into(), Analysis { grid, phrases: None, wave: vec![20; 150 * 140], low });
            if measured {
                let levels: Vec<BeatLevels> = (0..400).map(|b| if held_back(b as f64 / 4.0) { BeatLevels { kick: 0.3, bass: 0.1, mid: 0.6, high: 0.7, level: 0.4 } } else { BeatLevels { kick: 0.9, bass: 0.9, mid: 0.6, high: 0.7, level: 0.9 } }).collect();
                let parts = TrackParts::new(&beats, &levels).expect("parts");
                assert_eq!((parts.at(7.5 * bar_s), parts.at(8.5 * bar_s), parts.at(15.5 * bar_s), parts.at(16.5 * bar_s)), (Some(Section::Drop), Some(Section::BuildUp), Some(Section::BuildUp), Some(Section::Drop)));
                let _ = t.parts.set(std::sync::Arc::new(parts));
            }
            t
        };
        // Bars 1 to 19 of it. `heard_is_the_track`: the low end heard goes with the
        // track's (else a drop is heard all the way). Returns, at bar 4, whether the
        // place is believed; at bar 14, the part shown and whether the place is
        // believed; and the place in the track where the part turned to the drop last.
        let run_early = |measured: bool, heard_is_the_track: bool, rekordbox_now: &str, fire_early_ms: f32| {
            let p = crate::stage::example_show();
            let mut e = Engine::new(p.composition, p.output);
            e.sync.lookahead_ms = fire_early_ms;
            e.comp.director.on = true;
            e.comp.director.genre = lumen_core::Genre::HardDance;
            e.comp.director.auto_style = false;
            let rb = std::sync::Arc::new(std::sync::Mutex::new(crate::rekordbox::Status::default()));
            rb.lock().unwrap().recent.push(crate::rekordbox::Played { content_id: "77".into(), title: rekordbox_now.into(), bpm: 165.0, ..Default::default() });
            e.rekordbox = Some(rb.clone());
            let t = track(measured);
            let dt = 1.0 / 44.0;
            let (mut early, mut in_build, mut dropped_at, mut was) = (None, None, None, None);
            for k in 0..(18.0 * bar_s / dt) as usize {
                let pos = bar_s + k as f64 * dt;
                let now = Instant::now();
                let fit = lumen_core::tracklock::Fit { end_s: pos as f32, score: 0.9, rival_beat: 0.1, rival_bar: 0.1, rival_place: 0.1 };
                let lock = crate::rekordbox::Lock { track: t.clone(), end_s: pos as f32, at: now, pitch: 1.0, fit, bar_known: true, place_known: true, confirmed: now, by_sound: false, from_deck: false, kicks: Default::default() };
                rb.lock().unwrap().lock = Some(lock.clone());
                e.track_lock = Some(lock);
                let full = !heard_is_the_track || !held_back(pos / bar_s);
                let mut a = AudioBands::default();
                a.raw[B::Sub.index()] = if full { 0.1 } else { 0.012 };
                a.raw[B::Bass.index()] = if full { 0.1 } else { 0.012 };
                a.raw[B::Level.index()] = 0.15;
                // (Levelled, it all looks full.)
                a.values[B::Level.index()] = 0.8;
                a.values[B::Sub.index()] = 0.8;
                a.values[B::Bass.index()] = 0.6;
                a.values[B::High.index()] = 0.75;
                e.bands_for_test = Some(a);
                e.step(dt, false, now);
                let part = e.comp.sections.current();
                if early.is_none() && pos >= 4.0 * bar_s {
                    early = Some(e.place_ok);
                }
                if in_build.is_none() && pos >= 14.0 * bar_s {
                    in_build = Some((part, e.place_ok));
                }
                if part == Section::Drop && was != Some(Section::Drop) {
                    dropped_at = Some(pos / bar_s);
                }
                was = Some(part);
            }
            (early.unwrap(), in_build.unwrap(), dropped_at.unwrap())
        };
        let run = |measured: bool, heard_is_the_track: bool, rekordbox_now: &str| run_early(measured, heard_is_the_track, rekordbox_now, 0.0);
        let (early, in_build, dropped_at) = run(true, true, "Atlantis_320k");
        assert!(early, "believed a couple of seconds in");
        assert_eq!(in_build, (Section::BuildUp, true), "the track's build-up, whatever the levelled sound says");
        assert!((16.0..16.02).contains(&dropped_at), "the drop lands on its bar: bar {dropped_at:.3}");
        // The lights fire early to make up for the output's delay: the move to the drop with them.
        let (.., dropped_at) = run_early(true, true, "Atlantis_320k", 60.0);
        let early_s = (16.0 - dropped_at) * bar_s;
        assert!((0.035..0.0605).contains(&early_s), "60 ms early (to within a frame): {early_s:.4} s");
        // The file not measured (yet, or not found): the live rules, as before.
        let (early, in_build, _) = run(false, true, "Atlantis_320k");
        assert!(early, "the place is believed all the same");
        assert_eq!(in_build.0, Section::BuildUp, "the track's waveform showed the bass going out with the rest still loud, and by ear the low end is out");
        // A drop heard all through the track's build: the place can't be right, and isn't followed.
        let (early, in_build, _) = run(true, false, "Atlantis_320k");
        assert!(early);
        assert_eq!(in_build, (Section::Drop, false), "not believed: the live rules again");
        // The place claimed is in the track before the newest rekordbox has logged: slower to be believed.
        let (early, ..) = run(true, true, "Another track");
        assert!(!early, "a claim on the older track has to agree for longer");
    }

    /// How loud "full" is outlasts a pause between tracks, and can be kept
    /// from one launch to the next: a track that opens quietly is followed
    /// from its first bars, where it used to be judged against nothing but
    /// itself until its first drop had been heard.
    #[test]
    fn how_loud_full_is_outlasts_a_pause_and_a_restart() {
        use lumen_core::anlz::{Analysis, GridBeat};
        use lumen_core::trackparts::{BeatLevels, TrackParts};
        use lumen_core::{AudioBand as B, Section};
        let beat_s = 60.0 / 165.0;
        let bar_s = 4.0 * beat_s;
        // The track: full for 8 bars, the bass held back for 8 (the build), full from bar 16.
        let held_back = |bar: f64| (8.0..16.0).contains(&bar);
        let grid: Vec<GridBeat> = (0..400).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 165.0, ms: (b as f64 * beat_s * 1000.0) as u32 }).collect();
        let low: Vec<u8> = (0..150 * 140).map(|c| if held_back(c as f64 / 150.0 / bar_s) { 3 } else { 20 }).collect();
        let beats: Vec<(f64, u16)> = grid.iter().map(|b| (b.ms as f64 / 1000.0, b.in_bar)).collect();
        let t = crate::rekordbox::Loaded::new("77".into(), "Atlantis_320k".into(), Analysis { grid, phrases: None, wave: vec![20; 150 * 140], low });
        let levels: Vec<BeatLevels> = (0..400).map(|b| if held_back(b as f64 / 4.0) { BeatLevels { kick: 0.3, bass: 0.1, mid: 0.6, high: 0.7, level: 0.4 } } else { BeatLevels { kick: 0.9, bass: 0.9, mid: 0.6, high: 0.7, level: 0.9 } }).collect();
        let _ = t.parts.set(std::sync::Arc::new(TrackParts::new(&beats, &levels).expect("parts")));
        let engine = || {
            let p = crate::stage::example_show();
            let mut e = Engine::new(p.composition, p.output);
            e.sync.lookahead_ms = 0.0;
            e.comp.director.on = true;
            e.comp.director.genre = lumen_core::Genre::HardDance;
            e.comp.director.auto_style = false;
            let rb = std::sync::Arc::new(std::sync::Mutex::new(crate::rekordbox::Status::default()));
            rb.lock().unwrap().recent.push(crate::rekordbox::Played { content_id: "77".into(), title: "Atlantis_320k".into(), bpm: 165.0, ..Default::default() });
            e.rekordbox = Some(rb);
            e
        };
        // The track from one bar to another, heard as it is. Returns whether the
        // place was believed, and the part shown, three bars in and at the end.
        let play = |e: &mut Engine, from_bar: f64, to_bar: f64| {
            let dt = 1.0 / 44.0;
            let mut three_in = None;
            for k in 0..((to_bar - from_bar) * bar_s / dt) as usize {
                let pos = from_bar * bar_s + k as f64 * dt;
                let now = Instant::now();
                let fit = lumen_core::tracklock::Fit { end_s: pos as f32, score: 0.9, rival_beat: 0.1, rival_bar: 0.1, rival_place: 0.1 };
                let lock = crate::rekordbox::Lock { track: t.clone(), end_s: pos as f32, at: now, pitch: 1.0, fit, bar_known: true, place_known: true, confirmed: now, by_sound: false, from_deck: false, kicks: Default::default() };
                e.rekordbox.as_ref().unwrap().lock().unwrap().lock = Some(lock.clone());
                e.track_lock = Some(lock);
                let full = !held_back(pos / bar_s);
                let mut a = AudioBands::default();
                a.raw[B::Sub.index()] = if full { 0.1 } else { 0.012 };
                a.raw[B::Bass.index()] = if full { 0.1 } else { 0.012 };
                a.raw[B::Level.index()] = 0.15;
                a.values[B::Level.index()] = 0.8;
                a.values[B::Sub.index()] = 0.8;
                a.values[B::Bass.index()] = 0.6;
                a.values[B::High.index()] = 0.75;
                e.bands_for_test = Some(a);
                e.step(dt, false, now);
                if three_in.is_none() && pos >= (from_bar + 3.0) * bar_s {
                    three_in = Some((e.place_ok, e.comp.sections.current()));
                }
            }
            (three_in.unwrap(), (e.place_ok, e.comp.sections.current()))
        };
        // Just opened, and the track is in its quiet build-up: nothing to judge the place by.
        let mut cold = engine();
        assert_eq!(cold.heard_full_level(), None);
        let (three_in, at_end) = play(&mut cold, 9.0, 15.9);
        assert!(!three_in.0 && !at_end.0, "not believed, all through the build-up");
        cold.start_demo_audio();
        cold.bands_for_test = None;
        for _ in 0..88 {
            cold.step(1.0 / 44.0, false, Instant::now());
        }
        assert_eq!(cold.heard_full_level(), None, "the demo song's level is not the DJ's");
        // Last night it heard the track's drop. Tonight it starts from that.
        let mut last_night = engine();
        play(&mut last_night, 1.0, 7.9);
        let kept = last_night.heard_full_level().expect("a level");
        assert!((kept - 0.8 * 0.2).abs() < 0.01, "{kept}");
        let mut tonight = engine();
        tonight.remember_heard_full(kept);
        let (three_in, at_end) = play(&mut tonight, 9.0, 15.9);
        assert_eq!((three_in, at_end), ((true, Section::BuildUp), (true, Section::BuildUp)), "the build-up is the track's own from three bars in");
        // The music stopped for five minutes between two tracks: the same.
        let mut e = engine();
        play(&mut e, 1.0, 7.9);
        e.track_lock = None;
        e.rekordbox.as_ref().unwrap().lock().unwrap().lock = None;
        for _ in 0..1500 {
            e.bands_for_test = Some(AudioBands::default());
            e.step(0.2, false, Instant::now());
        }
        assert!((e.heard_full_level().unwrap() - kept).abs() < 0.01, "silence doesn't run it down");
        let (three_in, _) = play(&mut e, 9.0, 15.9);
        assert_eq!(three_in, (true, Section::BuildUp));
    }

    /// The full level kept from last time also judges the first track by
    /// ear, before rekordbox has said what it is: its opening at a fifth of
    /// what full was is not a drop. Just opened with nothing kept, the first
    /// music heard is all there is to go by, and reads as full.
    #[test]
    fn the_full_level_kept_from_last_time_judges_the_first_track_by_ear() {
        use lumen_core::{AudioBand as B, AudioBands, Section};
        let opening = |kept: Option<f64>| {
            let p = crate::stage::example_show();
            let mut e = Engine::new(p.composition, p.output);
            e.comp.director.on = true;
            e.comp.director.genre = lumen_core::Genre::HardDance;
            e.comp.director.auto_style = false;
            if let Some(level) = kept {
                e.remember_heard_full(level);
            }
            let mut a = AudioBands::default();
            a.raw[B::Sub.index()] = 0.02;
            a.raw[B::Bass.index()] = 0.02;
            a.raw[B::High.index()] = 0.05;
            a.raw[B::Level.index()] = 0.1;
            a.values[B::Level.index()] = 0.8;
            // Eight seconds: sixteen beats at the clock's 120 BPM.
            for _ in 0..(8 * 44) {
                e.bands_for_test = Some(a);
                e.step(1.0 / 44.0, false, Instant::now());
            }
            e.comp.sections.current()
        };
        assert_eq!(opening(None), Section::Drop);
        assert_ne!(opening(Some(0.8 * 0.2)), Section::Drop);
    }

    /// A place in the track rekordbox shows is believed after two seconds
    /// of agreeing with the sound, and in any other track after ten: the
    /// beat matcher used to claim places in the track before. A track
    /// recognised by its sound is as good as the newest, logged or not.
    #[test]
    fn a_place_found_by_sound_is_believed_as_soon_as_the_newest_tracks() {
        use lumen_core::anlz::{Analysis, GridBeat};
        use lumen_core::AudioBand as B;
        let believed_after = |by_sound: bool, seconds: f64| {
            let grid: Vec<GridBeat> = (0..400).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 165.0, ms: (b as f64 * 363.64) as u32 }).collect();
            let track = crate::rekordbox::Loaded::new("77".into(), "Coming in".into(), Analysis { grid, phrases: None, wave: vec![20; 150 * 140], low: vec![20; 150 * 140] });
            let p = crate::stage::example_show();
            let mut e = Engine::new(p.composition, p.output);
            let rb = std::sync::Arc::new(std::sync::Mutex::new(crate::rekordbox::Status::default()));
            rb.lock().unwrap().recent.push(crate::rekordbox::Played { content_id: "1".into(), title: "The one rekordbox shows".into(), ..Default::default() });
            e.rekordbox = Some(rb.clone());
            let dt = 1.0 / 44.0;
            for k in 0..(seconds / dt) as usize {
                let pos = 20.0 + k as f64 * dt;
                let now = Instant::now();
                let fit = lumen_core::tracklock::Fit { end_s: pos as f32, score: 0.9, rival_beat: 0.1, rival_bar: 0.1, rival_place: 0.1 };
                let lock = crate::rekordbox::Lock { track: track.clone(), end_s: pos as f32, at: now, pitch: 1.0, fit, bar_known: true, place_known: true, confirmed: now, by_sound, from_deck: false, kicks: Default::default() };
                rb.lock().unwrap().lock = Some(lock.clone());
                e.track_lock = Some(lock);
                let mut a = lumen_core::AudioBands::default();
                a.raw[B::Sub.index()] = 0.1;
                a.raw[B::Bass.index()] = 0.1;
                a.raw[B::Level.index()] = 0.15;
                e.bands_for_test = Some(a);
                e.step(dt, false, now);
            }
            e.place_ok
        };
        assert!(!believed_after(false, 5.0), "the beat matcher's place in a track rekordbox doesn't show: not in five seconds");
        assert!(believed_after(true, 5.0), "the sound's place");
        assert!(believed_after(true, 0.1), "the sound's place needs no proving");
    }

    /// From a set on 25 December: between a track's end and the next one being
    /// recognised, four parts in four seconds. Whatever is heard in between,
    /// the lights stay with the part they were in, for as long as a mix takes.
    #[test]
    fn the_lights_keep_the_part_between_two_tracks() {
        use lumen_core::anlz::{Analysis, GridBeat};
        use lumen_core::{AudioBand as B, Section};
        let grid: Vec<GridBeat> = (0..400).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 165.0, ms: (b as f64 * 363.64) as u32 }).collect();
        let track = crate::rekordbox::Loaded::new("77".into(), "Going out".into(), Analysis { grid, phrases: None, wave: vec![20; 150 * 140], low: vec![20; 150 * 140] });
        track.parts.set(std::sync::Arc::new(lumen_core::trackparts::TrackParts { bars: (0..100).map(|b| (b as f64 * 1.4546, Section::Melodic)).collect(), end_s: 145.0, ..Default::default() })).unwrap();
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        let rb = std::sync::Arc::new(std::sync::Mutex::new(crate::rekordbox::Status::default()));
        e.rekordbox = Some(rb.clone());
        e.comp.director.genre = lumen_core::Genre::HardDance;
        let dt = 1.0 / 44.0;
        let step = |e: &mut Engine, pos: Option<f64>, loud: f32| {
            let now = Instant::now();
            rb.lock().unwrap().lock = pos.map(|pos| {
                let fit = lumen_core::tracklock::Fit { end_s: pos as f32, score: 0.9, rival_beat: 0.1, rival_bar: 0.1, rival_place: 0.1 };
                crate::rekordbox::Lock { track: track.clone(), end_s: pos as f32, at: now, pitch: 1.0, fit, bar_known: true, place_known: true, confirmed: now, by_sound: true, from_deck: false, kicks: Default::default() }
            });
            let mut a = lumen_core::AudioBands::default();
            a.raw[B::Sub.index()] = loud;
            a.raw[B::Bass.index()] = loud;
            a.raw[B::Level.index()] = loud * 1.5;
            e.bands_for_test = Some(a);
            e.step(dt, false, now);
            e.comp.sections.current()
        };
        for k in 0..(12.0 / dt) as usize {
            step(&mut e, Some(20.0 + k as f64 * dt), 0.1);
        }
        assert!(e.part_by_track.is_some() && e.comp.sections.current() == Section::Melodic, "followed first");
        // The track goes; a gap, then something full comes in.
        for k in 0..(6.0 / dt) as usize {
            let part = step(&mut e, None, if (k as f64 * dt) < 2.0 { 0.002 } else { 0.2 });
            assert_eq!(part, Section::Melodic, "{:.1} s into the mix", k as f64 * dt);
        }
        assert!(e.part_by_track.is_none(), "and nothing says a track is followed");
        for _ in 0..(3.0 / dt) as usize {
            step(&mut e, None, 0.2);
        }
        assert!(!e.comp.sections.following_map(), "then listening decides again");
    }

    /// A track that plays one part all through, at 150 BPM, and the lock on it at a place.
    fn one_part_track(id: &str, part: lumen_core::Section) -> crate::rekordbox::Loaded {
        use lumen_core::anlz::{Analysis, GridBeat};
        let grid: Vec<GridBeat> = (0..400).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 150.0, ms: b * 400 }).collect();
        let track = crate::rekordbox::Loaded::new(id.into(), format!("Track {id}"), Analysis { grid, phrases: None, wave: vec![20; 150 * 160], low: vec![20; 150 * 160] });
        track.parts.set(std::sync::Arc::new(lumen_core::trackparts::TrackParts { bars: (0..100).map(|b| (b as f64 * 1.6, part)).collect(), end_s: 160.0, ..Default::default() })).unwrap();
        track
    }

    fn lock_at(track: &crate::rekordbox::Loaded, pos: f64, now: Instant) -> crate::rekordbox::Lock {
        let fit = lumen_core::tracklock::Fit { end_s: pos as f32, score: 0.9, rival_beat: 0.1, rival_bar: 0.1, rival_place: 0.1 };
        crate::rekordbox::Lock { track: track.clone(), end_s: pos as f32, at: now, pitch: 1.0, fit, bar_known: true, place_known: true, confirmed: now, by_sound: true, from_deck: false, kicks: Default::default() }
    }

    /// The next track takes over in the same part as the one before: it gets
    /// a look of its own all the same, landing on a bar line of its own; and
    /// while it is only heard coming in, the look stays.
    #[test]
    fn a_track_that_takes_over_brings_a_look_of_its_own() {
        let (a, b) = (one_part_track("1", lumen_core::Section::Groove), one_part_track("2", lumen_core::Section::Groove));
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        let rb = std::sync::Arc::new(std::sync::Mutex::new(crate::rekordbox::Status::default()));
        e.rekordbox = Some(rb.clone());
        e.comp.director.genre = lumen_core::Genre::HardDance;
        e.comp.director.on = true;
        let dt = 1.0 / 44.0;
        // `next_from`: how long before the takeover the next one is heard; `gap`: seconds with neither.
        let mut run = |track: &crate::rekordbox::Loaded, from: f64, seconds: f64, next: Option<(&crate::rekordbox::Loaded, f64)>| {
            let mut looks: Vec<(f64, String, String)> = Vec::new();
            for k in 0..(seconds / dt) as usize {
                let (now, t) = (Instant::now(), k as f64 * dt);
                {
                    let mut s = rb.lock().unwrap();
                    s.lock = Some(lock_at(track, from + t, now));
                    s.next_lock = next.filter(|(_, at)| t >= *at).map(|(n, at)| lock_at(n, t - at, now));
                }
                let mut bands = lumen_core::AudioBands::default();
                (bands.raw[lumen_core::AudioBand::Sub.index()], bands.raw[lumen_core::AudioBand::Bass.index()], bands.raw[lumen_core::AudioBand::Level.index()]) = (0.12, 0.12, 0.2);
                // (A kick on every beat: this is music.)
                bands.hits[0] = ((from + t) / 0.4) as _;
                e.bands_for_test = Some(bands);
                e.step(dt, false, now);
                let (look, why) = (e.comp.director_rt.look_name.clone(), e.comp.director_rt.why);
                if looks.last().is_none_or(|l| l.1 != look) {
                    looks.push((t, look, why.to_string()));
                }
            }
            looks
        };
        run(&a, 40.0, 30.0, None);
        // Heard under the first one for the 40 s its look would have been up in.
        let during = run(&a, 70.0, 40.0, Some((&b, 0.5)));
        assert!(during.len() <= 2 && during.iter().skip(1).all(|l| l.0 < 1.0), "the look waits for the mix: {during:?}");
        let after = run(&b, 39.5, 6.0, None);
        assert_eq!(after.len(), 2, "one new look, for the new track: {after:?}");
        assert!(after[1].0 < 1.0 && after[1].2.contains("the next track"), "{after:?}");
    }

    /// The face, with a known track of 150 BPM on it from the first bar: 8
    /// bars of groove, 8 of breakdown, 8 of build-up, 24 of drop, 8 of
    /// breakdown, 8 of build-up and 24 of the biggest drop. `each` gets the
    /// engine and the place in the track, 44 times a second.
    fn a_track_on_the_face(settings: impl Fn(&mut lumen_core::DirectorSettings), each: impl FnMut(&Engine, f64)) {
        a_track_on(crate::example_stages::face_show(), settings, each);
    }

    /// The same on another stage.
    fn a_track_on(p: crate::project::Project, settings: impl Fn(&mut lumen_core::DirectorSettings), mut each: impl FnMut(&Engine, f64)) {
        use lumen_core::anlz::{Analysis, GridBeat};
        use lumen_core::trackparts::{DropSize, TrackParts};
        use lumen_core::{AudioBand as B, Section as S};
        let bars: Vec<S> = [(S::Groove, 8), (S::Melodic, 8), (S::BuildUp, 8), (S::Drop, 24), (S::Melodic, 8), (S::BuildUp, 8), (S::Drop, 24)].into_iter().flat_map(|(p, n)| vec![p; n]).collect();
        let grid: Vec<GridBeat> = (0..bars.len() as u32 * 4 + 8).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 150.0, ms: b * 400 }).collect();
        let track = crate::rekordbox::Loaded::new("9".into(), "A track".into(), Analysis { grid, phrases: None, wave: vec![20; 150 * 160], low: vec![20; 150 * 160] });
        let drops = [(24, 48, 0.8), (64, 88, 1.0)].map(|(a, b, size)| DropSize { from_s: a as f64 * 1.6, to_s: b as f64 * 1.6, size }).to_vec();
        track.parts.set(std::sync::Arc::new(TrackParts { bars: bars.iter().enumerate().map(|(i, p)| (i as f64 * 1.6, *p)).collect(), end_s: bars.len() as f64 * 1.6, drops, ..Default::default() })).unwrap();
        let mut e = Engine::new(p.composition, p.output);
        let rb = std::sync::Arc::new(std::sync::Mutex::new(crate::rekordbox::Status::default()));
        e.rekordbox = Some(rb.clone());
        e.sync.lookahead_ms = 0.0;
        e.comp.director_rt.seed(3);
        let d = &mut e.comp.director;
        (d.on, d.genre, d.auto_style) = (true, lumen_core::Genre::HardDance, false);
        settings(d);
        let dt = 1.0 / 44.0;
        let start = Instant::now();
        for k in 0..(bars.len() as f64 * 1.6 / dt) as usize {
            let (pos, now) = (k as f64 * dt, start + std::time::Duration::from_secs_f64(k as f64 * dt));
            rb.lock().unwrap().lock = Some(lock_at(&track, pos, now));
            let (beat, part) = (pos / 0.4, bars[(pos / 1.6) as usize]);
            let kick = matches!(part, S::Groove | S::Drop);
            let since = beat.fract() as f32 * 0.4;
            let mut a = AudioBands::default();
            let on = |x: f32, k: bool| if k { x } else { 0.0 };
            a.set(B::Kick, on((-since / 0.18).exp(), kick));
            a.set(B::Snare, on((-since / 0.15).exp(), beat as u64 % 2 == 1));
            a.set(B::HiHat, (-((beat * 2.0).fract() as f32 * 0.2) / 0.07).exp());
            a.set(B::Bass, on(0.25 + 0.7 * (-((beat + 0.5).fract() as f32 * 0.4) / 0.25).exp(), kick));
            a.set(B::Sub, on(0.3 + 0.6 * (-since / 0.2).exp(), kick));
            (a.values[B::LowMid.index()], a.values[B::HighMid.index()], a.values[B::High.index()]) = (0.5, 0.5, 0.4);
            a.set(B::Level, if kick { 0.9 } else { 0.5 });
            for b in [B::Sub, B::Bass] {
                a.raw[b.index()] = if kick { 0.15 } else { 0.02 };
            }
            a.raw[B::Level.index()] = 0.2;
            a.hits = [beat as u64, beat as u64 / 2, (beat * 2.0) as u64, beat as u64, beat as u64 / 4].map(|x| x as _);
            e.bands_for_test = Some(a);
            e.step(dt, false, now);
            each(&e, pos);
        }
    }

    /// Behind These Hazel Eyes, 27 December: the first half of a long drop is a
    /// groove to its DJ. Said while the track plays, the lights go by it: a
    /// groove, the dark moment, and the drop where he hears it.
    #[test]
    fn a_part_put_right_moves_the_drop() {
        use lumen_core::{trackparts::Mine, Section as S};
        let (mut seen, mut gap, mut after) = (Vec::new(), 0u32, 0u32);
        a_track_on_the_face(|d| d.before_drop = lumen_core::choreography::BeforeDrop::Dark, |e, pos| {
            let l = e.track_lock.as_ref();
            if (20.0..20.02).contains(&pos) {
                let parts = &l.expect("locked").track.parts;
                parts.of_file(std::path::Path::new("Put right while it plays.mp3"));
                parts.keep("A track", vec![Mine { from_s: 38.4, to_s: 57.6, part: S::Groove }]).unwrap();
            }
            let light = || e.lights.iter().flatten().map(|p| p.iter().map(|c| *c as u32).sum::<u32>()).sum::<u32>();
            match pos {
                40.0..56.0 | 58.0..76.0 => seen.push((pos < 57.0, e.comp.sections.current())),
                57.05..57.5 => gap += light(),
                57.7..58.2 => after += light(),
                _ => {}
            }
        });
        assert!(seen.iter().all(|(first, s)| *s == if *first { S::Groove } else { S::Drop }));
        assert!(gap == 0 && after > 0, "dark before the drop, then the drop: {gap} {after}");
    }

    /// All of it, through the engine to the lights: only the eyes in the two
    /// beats before each drop, everything at once on it, the drop's look the
    /// other way round after eight bars and in other colours after sixteen,
    /// and the drop's colours back in the second one.
    #[test]
    fn a_known_track_is_lit_as_one_piece() {
        let light = |e: &Engine, eyes: bool| e.output.fixtures.iter().zip(&e.lights).filter(|(f, _)| f.name.starts_with("Eye") == eyes).flat_map(|(_, l)| l).map(|p| p.iter().map(|c| *c as f64).sum::<f64>()).sum::<f64>();
        let (mut before, mut gap, mut after, mut turns, mut colours) = (vec![], vec![], vec![], vec![], vec![]);
        a_track_on_the_face(|_| {}, |e, pos| {
            for drop in [24.0 * 1.6, 64.0 * 1.6] {
                match pos - drop {
                    x if (-1.6..-0.9).contains(&x) => before.push(light(e, false)),
                    x if (-0.6..-0.05).contains(&x) => gap.push((light(e, false), light(e, true))),
                    x if (0.1..0.9).contains(&x) => after.push(light(e, false)),
                    x if x > 1.0 && x < 38.0 => {
                        let now = (drop as i64, e.comp.director_rt.look_name.clone(), e.comp.director_rt.turn());
                        if turns.last() != Some(&now) {
                            turns.push(now);
                        }
                        if x < 2.0 && colours.len() < 2 && !colours.iter().any(|c: &(i64, String)| c.0 == drop as i64) {
                            colours.push((drop as i64, e.comp.director_rt.palette_name.clone()));
                        }
                    }
                    _ => {}
                }
            }
        });
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        assert!(gap.iter().all(|g| g.0 == 0.0 && g.1 > 0.0), "only the eyes: {gap:?}");
        assert!(mean(&before) > 0.0 && mean(&after) > mean(&before), "{} before, {} after", mean(&before), mean(&after));
        let [first, second] = [38, 102].map(|d| turns.iter().filter(|t| t.0 == d).map(|t| (t.1.as_str(), t.2)).collect::<Vec<_>>());
        for drop in [&first, &second] {
            let own = drop[0].0.starts_with("stage:");
            assert!(drop.len() >= if own { 2 } else { 3 } && drop[1] == (drop[0].0, 1), "{drop:?}");
        }
        assert_ne!(first[0].0, second[0].0);
        assert_eq!(colours[0].1, colours[1].1, "the drops share their colours");
    }

    /// Only this look in drops, and nothing else that changes it.
    fn only(d: &mut lumen_core::DirectorSettings, look: &str, m: lumen_core::Modifiers) {
        d.off_looks = lumen_core::playbook::looks_for(lumen_core::Section::Drop).filter(|l| l.id != look).map(|l| l.id.to_string()).collect();
        d.look_modifiers.insert(look.into(), m);
        d.stage_looks.clear();
        (d.drops_develop, d.track_theme, d.palettes) = (false, false, false);
    }

    /// Each modifier through the engine to the lights: it is seen, and what is
    /// dark for a drop or blacked out is dark at once, trails or not.
    #[test]
    fn modifiers_reach_the_lights() {
        use lumen_core::{Mirror, Modifiers};
        let none = Modifiers::default();
        // Every light over a second of the first drop, and the light in the gap before the second.
        let play = |m: Modifiers| {
            let (mut seen, mut gap) = (Vec::new(), 0u32);
            a_track_on_the_face(|d| {
                only(d, "drop-bounce", m);
                d.before_drop = lumen_core::choreography::BeforeDrop::Dark;
            }, |e, pos| {
                if (44.0..45.0).contains(&pos) {
                    seen.extend(e.lights.iter().flatten().flat_map(|p| p.map(|c| c as f32)));
                } else if (102.4 - 0.6..102.4 - 0.05).contains(&pos) {
                    gap += e.lights.iter().flatten().map(|p| p.iter().map(|c| *c as u32).sum::<u32>()).sum::<u32>();
                }
            });
            (seen, gap)
        };
        let plain = play(none).0;
        let light = |v: &[f32]| v.iter().sum::<f32>();
        for (what, m) in [
            ("mirrored", Modifiers { mirror: Mirror::Sides, ..none }),
            ("a quarter turn", Modifiers { rotate: 1, ..none }),
            ("the other way", Modifiers { reverse: true, ..none }),
            ("three times", Modifiers { repeat: 3, ..none }),
            ("larger", Modifiers { zoom: 2.0, ..none }),
            ("larger on the kick", Modifiers { pump: 1.0, ..none }),
            ("trails", Modifiers { trails: 0.6, ..none }),
            ("chopped", Modifiers { chop: 1, ..none }),
        ] {
            let (seen, gap) = play(m);
            let off = seen.iter().zip(&plain).map(|(a, b)| (a - b).abs()).sum::<f32>() / light(&plain);
            assert!(off > 0.03, "{what}: no different ({off})");
            assert_eq!(gap, 0, "{what}: dark before the drop");
            match what {
                "trails" => assert!(light(&seen) > 1.02 * light(&plain), "more is lit"),
                "chopped" => assert!((0.3..0.7).contains(&(light(&seen) / light(&plain))), "half the time: {}", light(&seen) / light(&plain)),
                _ => {}
            }
        }
    }

    /// Every modifier on a look that shows it, for a video. KICKLINE_FILM is the folder to write in.
    #[test]
    #[ignore]
    fn film_the_modifiers() {
        use lumen_core::{Mirror, Modifiers};
        use std::io::Write;
        let Ok(dir) = std::env::var("KICKLINE_FILM") else { return };
        use lumen_core::stage_look::StageLook;
        let none = Modifiers::default();
        // (Looks made for the dragon: what each group does, and what is put on top.)
        let wings = |e: &'static str| [("Wing left", e, 0, 1.0), ("Wing right", e, 0, 1.0)];
        let list: Vec<(&str, Vec<(&str, &str, u8, f32)>, Modifiers)> = vec![
            ("mirror", [&wings("Chase")[..], &[("Head", "Chase", 1, 1.0), ("Belly", "Chase", 2, 1.0), ("Spine", "Meteor", 3, 1.0)]].concat(), Modifiers { mirror: Mirror::Sides, ..none }),
            ("rotate", [&wings("Chase")[..], &[("Head", "Chase", 1, 1.0), ("Belly", "Chase", 2, 1.0), ("Spine", "Meteor", 3, 1.0)]].concat(), Modifiers { rotate: 3, ..none }),
            ("reverse", [&wings("Wipe")[..], &[("Head", "Wipe", 1, 1.0), ("Belly", "Wipe", 2, 1.0), ("Spine", "Meteor", 3, 1.0)]].concat(), Modifiers { reverse: true, ..none }),
            ("repeat", [&wings("Left \u{2194} right")[..], &[("Head", "Bass bloom", 1, 1.0), ("Belly", "Left \u{2194} right", 2, 1.0), ("Spine", "Meteor", 3, 1.0)]].concat(), Modifiers { repeat: 3, ..none }),
            ("zoom", [&wings("Bass bloom")[..], &[("Head", "Bass bloom", 1, 1.0), ("Belly", "Bass bloom", 2, 1.0), ("Spine", "Meteor", 3, 0.6)]].concat(), Modifiers { zoom: 1.3, pump: 1.0, ..none }),
            ("trails", [&wings("Meteor bounce")[..], &[("Head", "Chase", 1, 1.0), ("Belly", "Chase", 2, 1.0), ("Spine", "Meteor bounce", 3, 1.0)]].concat(), Modifiers { trails: 0.6, ..none }),
            ("chop", [&wings("Plasma")[..], &[("Head", "Solid", 1, 1.0), ("Belly", "Plasma", 2, 1.0), ("Spine", "Solid", 3, 1.0)]].concat(), Modifiers { chop: 1, ..none }),
            ("two", [&wings("Chase")[..], &[("Head", "Chase", 1, 1.0), ("Belly", "Chase", 2, 1.0), ("Spine", "Meteor bounce", 3, 1.0)]].concat(), Modifiers { mirror: Mirror::Sides, trails: 0.6, ..none }),
        ];
        for (name, pieces, m) in &list {
            for (which, m) in [("plain", none), ("with", *m)] {
                let mut out = std::io::BufWriter::new(std::fs::File::create(format!("{dir}/dragon-{name}-{which}.rgb")).unwrap());
                let mut last = -1i64;
                let set = |d: &mut lumen_core::DirectorSettings| {
                    only(d, "", none);
                    let mut look = StageLook::new("x", "X", lumen_core::Section::Drop, pieces);
                    look.pieces.iter_mut().for_each(|p| p.modifiers = m);
                    d.stage_looks = vec![look];
                };
                a_track_on(crate::example_stages::dragon_show(), set, |e, pos| {
                    if last < 0 {
                        let shape: Vec<_> = e.output.fixtures.iter().enumerate().map(|(i, f)| serde_json::json!({ "fixture": f, "pixels": e.lights.get(i).map_or(0, |l| l.len()), "places": e.output.types.get(f.type_id).map(|t| f.pixel_positions(e.output.aspect, t)) })).collect();
                        std::fs::write(format!("{dir}/dragon.json"), serde_json::json!({ "aspect": e.output.aspect, "fixtures": shape }).to_string()).unwrap();
                    }
                    let frame = (pos * 30.0) as i64;
                    if (44.8..51.2).contains(&pos) && frame != last {
                        e.lights.iter().flatten().for_each(|p| out.write_all(p).unwrap());
                    }
                    last = frame;
                });
            }
        }
    }

    /// The same track as a film: a row a frame of every light, for a video of
    /// how it is with and without. KICKLINE_FILM is the folder to write in.
    #[test]
    #[ignore]
    fn film_a_track() {
        use std::io::Write;
        let Ok(dir) = std::env::var("KICKLINE_FILM") else { return };
        for (name, on, dark) in [("before", false, false), ("eyes", true, false), ("dark", true, true)] {
            let mut out = std::io::BufWriter::new(std::fs::File::create(format!("{dir}/{name}.rgb")).unwrap());
            let mut notes = std::io::BufWriter::new(std::fs::File::create(format!("{dir}/{name}.tsv")).unwrap());
            let mut last = -1i64;
            a_track_on_the_face(
                |d| {
                    use lumen_core::choreography::BeforeDrop as Before;
                    d.before_drop = if !on { Before::Nothing } else if dark { Before::Dark } else { Before::Eyes };
                    (d.drops_develop, d.track_theme) = (on, on);
                },
                |e, pos| {
                    if last < 0 {
                        let shape: Vec<_> = e.output.fixtures.iter().enumerate().map(|(i, f)| serde_json::json!({ "fixture": f, "pixels": e.lights.get(i).map_or(0, |l| l.len()), "places": e.output.types.get(f.type_id).map(|t| f.pixel_positions(e.output.aspect, t)) })).collect();
                        std::fs::write(format!("{dir}/stage.json"), serde_json::json!({ "aspect": e.output.aspect, "fixtures": shape }).to_string()).unwrap();
                    }
                    if (pos * 30.0) as i64 == last {
                        return;
                    }
                    last = (pos * 30.0) as i64;
                    for p in e.lights.iter().flatten() {
                        out.write_all(p).unwrap();
                    }
                    let d = &e.comp.director_rt;
                    writeln!(notes, "{pos:.3}\t{}\t{}\t{}\t{}\t{}\t{}", e.comp.sections.current().name(), d.look_name, d.turn(), d.palette_name, d.theme().map_or("", |t| t.name()), d.why).unwrap();
                },
            );
        }
    }

    /// The first track of a night, and one found after minutes by ear, change nothing by themselves.
    #[test]
    fn only_a_track_that_follows_another_is_a_mix() {
        let track = one_part_track("1", lumen_core::Section::Groove);
        let now = Instant::now();
        assert!((beats_to_land(&lock_at(&track, 0.0, now), now) - 8.0).abs() < 0.01, "two bars from a bar line");
        let b = beats_to_land(&lock_at(&track, 1.0, now), now);
        assert!((b - 5.5).abs() < 0.05, "a beat and a half to the next one, and a bar more: {b}");
        let mut m = Mixing::default();
        assert!(!m.tick(0.1, Some("1")), "the first one");
        assert!(!m.tick(0.1, Some("1")));
        for _ in 0..50 {
            assert!(!m.tick(0.1, None), "nothing followed for five seconds");
        }
        assert!(m.tick(0.1, Some("2")), "the next one");
        for _ in 0..50 {
            m.tick(0.1, None);
        }
        assert!(!m.tick(0.1, Some("2")), "the same one again");
        for _ in 0..200 {
            m.tick(0.1, None);
        }
        assert!(!m.tick(0.1, Some("3")), "twenty seconds by ear: the lights have been with it for long");
    }

    /// The matcher is handed the sound as well as the beat: a sound-print
    /// row 25 times a second, whatever the engine's own pace.
    #[test]
    fn the_sound_heard_is_kept_for_recognising_the_track() {
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        e.start_demo_audio();
        for _ in 0..(14 * 44) {
            e.step(1.0 / 44.0, false, Instant::now());
        }
        let h = e.heard().expect("heard enough to match");
        assert!((h.sound.total() as i64 - 14 * 25).abs() <= 1, "{} pictures in 14 s", h.sound.total());
        assert!(h.sound.window(h.sound.total()).is_some_and(|w| w.iter().any(|v| *v > 0.0)), "the demo beat leaves a picture");
        assert!((-0.02..0.04).contains(&h.sound_age_s), "{}", h.sound_age_s);
    }

    /// The Play screen names the track Kickline hears, and how far into it,
    /// under the waveform: the DJ can see at a glance it has the right one.
    #[test]
    fn the_track_kickline_hears_is_named_with_the_place_in_it() {
        use lumen_core::anlz::{Analysis, GridBeat};
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        let now = Instant::now();
        assert_eq!(e.now_playing(now), None, "nothing recognised, nothing from rekordbox");
        // rekordbox shows a track Kickline hasn't found in the sound yet.
        e.rekordbox_track = "Bella Ciao (Hardstyle)".into();
        assert_eq!(e.now_playing(now).as_deref(), Some("rekordbox shows Bella Ciao (Hardstyle): not heard yet"));
        // The track it hears, with the place once that is known.
        let grid: Vec<GridBeat> = (0..400).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 165.0, ms: b * 364 }).collect();
        let t = crate::rekordbox::Loaded::new("77".into(), "Ran-D - Zombie".into(), Analysis { grid, phrases: None, wave: vec![20; 150 * 140], low: vec![20; 150 * 140] });
        let fit = lumen_core::tracklock::Fit { end_s: 83.0, score: 0.9, rival_beat: 0.1, rival_bar: 0.1, rival_place: 0.1 };
        e.track_lock = Some(crate::rekordbox::Lock { track: t, end_s: 83.0, at: now, pitch: 1.0, fit, bar_known: true, place_known: false, confirmed: now, by_sound: true, from_deck: false, kicks: Default::default() });
        assert_eq!(e.now_playing(now).as_deref(), Some("Now playing: Ran-D - Zombie"));
        e.track_lock.as_mut().unwrap().place_known = true;
        assert_eq!(e.now_playing(now).as_deref(), Some("Now playing: Ran-D - Zombie  ·  1:23"));
    }

    /// What the window says about where the song's parts come from, in a
    /// few words, so it can be seen on the night which is deciding.
    #[test]
    fn the_status_says_where_the_parts_come_from() {
        use lumen_core::anlz::{Analysis, GridBeat};
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        assert_eq!(e.parts_note(), None, "no track lock: nothing to say");
        let grid: Vec<GridBeat> = (0..400).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 165.0, ms: b * 364 }).collect();
        let t = crate::rekordbox::Loaded::new("77".into(), "Atlantis_320k".into(), Analysis { grid, phrases: None, wave: vec![20; 150 * 140], low: vec![20; 150 * 140] });
        let now = Instant::now();
        let fit = lumen_core::tracklock::Fit { end_s: 30.0, score: 0.9, rival_beat: 0.1, rival_bar: 0.1, rival_place: 0.1 };
        e.track_lock = Some(crate::rekordbox::Lock { track: t.clone(), end_s: 30.0, at: now, pitch: 1.0, fit, bar_known: true, place_known: false, confirmed: now, by_sound: false, from_deck: false, kicks: Default::default() });
        assert_eq!(e.parts_note(), None, "only the beat or the bar known: the parts come from listening, as ever");
        assert!(matches!(e.sight(now), crate::ahead::Sight::ByEar));
        e.track_lock.as_mut().unwrap().place_known = true;
        assert_eq!(e.parts_note().as_deref(), Some("measuring the music file"));
        let _ = t.map.set(Err("/Music/a.mp3: No such file or directory".into()));
        assert_eq!(e.parts_note().as_deref(), Some("music file not read"));
        let t = crate::rekordbox::Loaded { map: Default::default(), ..t };
        let _ = t.map.set(Ok(std::sync::Arc::new(Default::default())));
        e.track_lock.as_mut().unwrap().track = t.clone();
        assert_eq!(e.parts_note().as_deref(), Some("no parts found in the music file"));
        let _ = t.parts.set(std::sync::Arc::new(Default::default()));
        assert_eq!(e.parts_note().as_deref(), Some("checking the place against the sound"));
        e.place_ok = true;
        assert_eq!(e.parts_note().as_deref(), Some("place confirmed"), "confirmed, but this style's parts come from listening");
        assert!(matches!(e.sight(now), crate::ahead::Sight::Checking), "nothing is drawn ahead until the lights follow it");
        e.part_by_track = Some(lumen_core::Section::BuildUp);
        assert_eq!(e.parts_note().as_deref(), Some("parts from the track: Build-up"));
        // From then on the track is seen from the very place it is at, waveform or not yet.
        let crate::ahead::Sight::Track(a) = e.sight(now + Duration::from_secs(2)) else { panic!("followed") };
        assert!((a.pos_s - 32.0).abs() < 0.2 && a.outline.is_none(), "{}", a.pos_s);
        // The track heard coming in under it is seen the same way, with its name.
        assert!(e.next_sight(now).is_none());
        let next = one_part_track("2", lumen_core::Section::Groove);
        e.next_up = Some(lock_at(&next, 6.0, now));
        let (name, a) = e.next_sight(now + Duration::from_secs(2)).expect("the next one");
        assert_eq!((name.as_str(), a.parts.bars.len()), ("Track 2", 100));
        assert!((a.pos_s - 8.0).abs() < 0.2, "{}", a.pos_s);
        // And the live status file carries the same.
        let st = e.status_json();
        assert_eq!((st["lock"]["place_ok"].as_bool(), st["lock"]["part_by_track"].as_str()), (Some(true), Some("Build-up")));
    }


    /// From a live report: with rekordbox in front, macOS stopped drawing
    /// Kickline's window, and rekordbox's news only reached the lights when it
    /// did (a track change 200 s late, one never). The engine fetches it itself.
    #[test]
    fn rekordbox_news_reaches_the_lights_without_the_window() {
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        let rb = std::sync::Arc::new(std::sync::Mutex::new(crate::rekordbox::Status::default()));
        rb.lock().unwrap().recent.push(crate::rekordbox::Played { content_id: "9".into(), title: "Atlantis_320k".into(), bpm: 165.0, genre: "Hard Techno".into(), ..Default::default() });
        e.rekordbox = Some(rb.clone());
        e.start_demo_audio();
        let t0 = Instant::now();
        for _ in 0..(44 * 14) {
            e.step(1.0 / 44.0, false, t0);
        }
        assert_eq!(e.rekordbox_track, "Atlantis_320k");
        assert_eq!(e.track_bpm, Some(165.0));
        assert_eq!(e.track_genre, "Hard Techno");
        assert!(rb.lock().unwrap().heard.is_some(), "what was heard went to the matcher");
    }

    /// From a set played in Mixxx on 25 December: JUDAS, 177 BPM and not in
    /// the library, was read as 132. The search was kept within 12% of Scrap
    /// Attack's 150 BPM, the last track rekordbox had logged, hours before.
    #[test]
    fn a_track_logged_for_another_set_does_not_bound_the_tempo() {
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        e.track_bpm = Some(150.0);
        assert!(!e.logged_track_may_be_playing(), "nothing is recognised: it is another track");
        // With recognising switched off, what rekordbox logged is all there is to go by.
        e.sync.recognise_library = false;
        assert!(e.logged_track_may_be_playing());
    }

    /// By ear, a track at 190 BPM: over what single kicks were looked for at.
    #[test]
    fn a_track_at_190_bpm_is_followed_by_ear() {
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        e.comp.director.auto_style = true;
        (e.comp.bpm, e.manual_bpm) = (190.0, 190.0);
        e.start_demo_audio();
        let t0 = Instant::now();
        for _ in 0..(44 * 20) {
            e.step(1.0 / 44.0, false, t0);
        }
        assert_eq!(e.clock_out.source, lumen_core::ClockSource::Audio);
        assert!((e.comp.bpm / 190.0 - 1.0).abs() < 0.01 && e.tracker_seen.1, "{} BPM", e.comp.bpm);
    }

    /// Controllers and OSC too: they used to be read only while the window was drawn.
    #[test]
    fn controller_input_is_read_by_the_engine() {
        use lumen_core::controls::Message;
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        let io = std::sync::Arc::new(std::sync::Mutex::new(crate::control::Io::default()));
        e.controls_io = Some(io.clone());
        e.sync.link_enabled = true;
        io.lock().unwrap().inject(Message::Osc { address: "/kickline/link".into(), value: 0.0 });
        e.read_controls();
        assert!(!e.sync.link_enabled);
        // Tap tempo lives in the engine now.
        let t = Instant::now();
        for k in 0..4 {
            e.tap_at(false, t + std::time::Duration::from_millis(400 * k));
        }
        assert!((e.comp.bpm - 150.0).abs() < 0.2, "{}", e.comp.bpm);
    }

    /// From the set of 25 December: rekordbox logs a track about a minute
    /// after it starts, and the style went by the logged one. TNT - 2005 was
    /// playing, known by its sound, and its 160 BPM were held against the 136
    /// of the track before and thrown out: it stayed on Trance to the end.
    #[test]
    fn the_style_goes_by_the_track_that_is_heard_not_the_one_rekordbox_logged() {
        use lumen_core::{Genre, Section};
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        e.comp.director.auto_style = true;
        e.comp.director.genre = Genre::Trance;
        e.comp.sections.force(Section::Melodic, 64);
        (e.rekordbox_track, e.track_bpm) = ("Chaah - The Funkiness of You".into(), Some(136.0));
        let mut beat = 0.0;
        let mut listen = |e: &mut Engine, tempo: f64, beats: f64| {
            let to = beat + beats;
            while beat < to {
                beat += 0.05;
                (e.clock_out.tempo, e.clock_out.steady, e.clock_out.analysis_beat) = (tempo, true, beat);
                e.watch_style();
            }
        };
        listen(&mut e, 136.0, 8.0);
        assert_eq!(e.comp.director.genre, Genre::Trance);
        // The next one is recognised; rekordbox still names the last.
        e.heard_track(Some(Heard { label: "TNT - 2005 (Official Hardstyle Video)".into(), bpm: Some(160.0), genre: String::new() }));
        listen(&mut e, 160.0, 4.0);
        assert_eq!(e.comp.director.genre, Genre::HardDance);
        // Its place lost for a moment (a jump, a blend): still that track.
        e.heard_track(None);
        listen(&mut e, 160.0, 8.0);
        assert_eq!(e.comp.director.genre, Genre::HardDance);
        // A stretch where it slows down is no other style.
        listen(&mut e, 111.0, 100.0);
        assert_eq!(e.comp.director.genre, Genre::HardDance);
        // Nothing recognised any more, and rekordbox logs another: that one.
        (e.rekordbox_track, e.track_bpm) = ("Sunny Side".into(), Some(122.0));
        listen(&mut e, 122.0, 4.0);
        assert_eq!(e.comp.director.genre, Genre::House);
    }

    /// The live status file, for anything else on the computer to read.
    #[test]
    fn writes_a_live_status_file_with_any_alerts() {
        let dir = std::env::temp_dir().join(format!("kickline-status-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        e.status_path = Some(dir.join("status.json"));
        e.alerts_dir = Some(dir.join("alerts"));
        e.rekordbox_track = "Some track".into();
        e.start_demo_audio();
        let t0 = Instant::now();
        for _ in 0..(44 * 3) {
            e.step(1.0 / 44.0, false, t0);
        }
        let read = || -> serde_json::Value {
            crate::monitor::finish_writing();
            serde_json::from_slice(&std::fs::read(dir.join("status.json")).unwrap()).unwrap()
        };
        let st = read();
        assert_eq!(st["kickline"], env!("CARGO_PKG_VERSION"));
        // Two installers of one version are told apart by the build: here, the commit at least.
        let build = st["build"].as_str().unwrap();
        assert!(build != "unknown" && build.split(" · ").last().is_some_and(|c| c.len() == 7 && c.chars().all(|c| c.is_ascii_hexdigit())), "{build}");
        assert!(st["tempo"].as_f64().unwrap() > 0.0);
        for key in ["clock", "steady", "section", "look", "style", "auto", "link", "track", "lock", "output", "level", "alerts", "control"] {
            assert!(st.get(key).is_some(), "status lacks {key}: {st}");
        }
        assert_eq!(st["track"], "Some track");
        // Unplug the lights adapter (as the report's first minutes): an alert, its evidence saved.
        e.output_enabled = true;
        e.force_port_down_for_test = true;
        for _ in 0..(44 * 3) {
            e.step(1.0 / 44.0, false, t0);
        }
        let st = read();
        let alerts = st["alerts"].as_array().unwrap();
        assert!(alerts.iter().any(|a| a["id"] == "output_port"), "{st}");
        let saved: Vec<_> = std::fs::read_dir(dir.join("alerts")).unwrap().collect();
        assert_eq!(saved.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// From two recorded sets (25 December 2026): Kickline stood still for 1.3 s
    /// during Timeless and 1.0 s during Her Voice while the music played on.
    /// Only one picture of the sound was kept for all that time, so the place
    /// in the track, which counts them, fell behind by as much, and the next
    /// drop came a bar late on the lights. The sound itself had been heard:
    /// it is caught up with.
    #[test]
    fn after_a_freeze_what_was_heard_is_as_long_as_the_music_that_played() {
        // Twelve seconds of notes that change every 100 ms, so any slip shows.
        let fs = 48_000.0f32;
        let sound: Vec<f32> = (0..(12.0 * fs) as usize)
            .map(|i| {
                let t = i as f32 / fs;
                let note = ((t * 10.0) as u32).wrapping_mul(2_654_435_761) >> 27;
                0.4 * (2.0 * std::f32::consts::PI * (120.0 * 1.2f32.powi(note as i32)) * t).sin()
            })
            .collect();
        let heard = |freeze: Option<(f64, f64)>| {
            let mut e = Engine::new(lumen_core::Composition::demo(), lumen_fixtures::AdvancedOutput::demo());
            let feed = lumen_audio::AudioFeed::manual("test", fs as u32, None);
            e.set_audio(AudioSource::Live(feed.clone()));
            let tick = 1.0 / 44.0;
            let (mut t, mut fed) = (0.0f64, 0usize);
            let now = Instant::now();
            while t < 11.9 {
                let real = match freeze {
                    Some((at, long)) if t <= at && at < t + tick => long,
                    _ => tick,
                };
                t += real;
                // (The sound card doesn't wait: its thread goes on hearing.)
                let to = ((t * fs as f64) as usize).min(sound.len());
                for part in sound[fed..to].chunks(480) {
                    feed.push(part);
                }
                fed = to;
                let dt = real.min(LONGEST_TICK_S);
                e.missed_s = real - dt;
                e.step(dt, false, now);
            }
            (e.heard_sound.clone(), e.heard_total)
        };
        let (steady, steady_slots) = heard(None);
        for long in [0.3, 1.33] {
            let (frozen, slots) = heard(Some((6.0, long)));
            assert!(frozen.total().abs_diff(steady.total()) <= 1, "a {long} s freeze: {} pictures of the sound, not {}", frozen.total(), steady.total());
            assert!(slots.abs_diff(steady_slots) <= 2, "a {long} s freeze: {slots} levels kept, not {steady_slots}");
            // And they are of what played meanwhile, not of one moment.
            let newest = steady.total().min(frozen.total());
            let (a, b) = (steady.window(newest).unwrap(), frozen.window(newest).unwrap());
            let dot = |x: &[f32], y: &[f32]| x.iter().zip(y).map(|(p, q)| p * q).sum::<f32>();
            let alike = dot(&a, &b) / (dot(&a, &a) * dot(&b, &b)).sqrt();
            assert!(alike > 0.8, "a {long} s freeze: only {alike:.2} like the music that played");
        }
        // Asleep for an hour: no hour of pictures to make up.
        let mut e = Engine::new(lumen_core::Composition::demo(), lumen_fixtures::AdvancedOutput::demo());
        e.set_audio(AudioSource::Live(lumen_audio::AudioFeed::manual("test", fs as u32, None)));
        e.missed_s = 3600.0;
        let t0 = Instant::now();
        e.step(LONGEST_TICK_S, false, t0);
        assert!(t0.elapsed().as_secs_f32() < 2.0, "{:?}", t0.elapsed());
    }

    /// What froze it could not be told from the recordings: they show the gap
    /// and nothing of who was holding things up.
    #[test]
    fn a_freeze_is_written_down_with_what_held_the_lights_up() {
        assert_eq!(what_froze(1.3, 1.25, 0.0, 0.01), "the window");
        assert_eq!(what_froze(1.3, 0.0, 1.28, 0.01), "the controllers");
        assert_eq!(what_froze(1.3, 0.0, 0.0, 1.2), "the lights' own work");
        assert_eq!(what_froze(1.3, 0.02, 0.0, 0.03), "the computer", "nothing of ours was running");
    }

    /// From a review of a live report: the engine ticks at 44 Hz but keeps
    /// what it hears at 50 a second; the spare slots went in as silence,
    /// which reads as six fake kicks a second and spoilt every match.
    #[test]
    fn what_is_heard_for_matching_has_no_silent_gaps() {
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        e.bands.raw[lumen_core::AudioBand::Level.index()] = 0.5;
        let now = Instant::now();
        for _ in 0..(44 * 5) {
            e.listen_for_match(1.0 / 44.0, now);
        }
        assert!(e.heard_env.len() >= 245, "{}", e.heard_env.len());
        let gaps = e.heard_env.iter().filter(|v| **v == 0.0).count();
        assert_eq!(gaps, 0, "{gaps} silent slots in a steady sound");
    }
}
