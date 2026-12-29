//! What rekordbox is playing, read from its own library.
//!
//! rekordbox keeps its library in an encrypted SQLite file (master.db). Every
//! track it plays is added to its history there, and its analysis of each
//! track (beat grid, phrases) sits in ANLZ files beside it. This module looks
//! at the newest history entries every couple of seconds, read-only, and
//! loads the analysis of the newest track.
//!
//! How to find and open the library follows unbox (erikrichardlarson/unbox)
//! and pyrekordbox (dylanljones/pyrekordbox, MIT): the path is in rekordbox's
//! options.json, and the key is the one every rekordbox 6 and 7 install
//! uses, kept here scrambled the same way pyrekordbox keeps it.

use lumen_core::anlz::{self, Analysis};
use lumen_audio::soundprint::{Listening, Print, Recognised};
use crate::ahead::Outline;
use lumen_audio::blend::Picture;
use lumen_core::tracklock::{self, Fit};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// One track of rekordbox's library or Mixxx's (`mixxx`).
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Played {
    pub content_id: String,
    pub title: String,
    pub artist: String,
    pub bpm: f32,
    pub length_s: u32,
    /// rekordbox's genre tag, if the track has one.
    pub genre: String,
    /// When rekordbox wrote it into its history, as it recorded it.
    pub added: String,
    /// That time as seconds since 1970, when it could be read.
    pub added_unix: Option<f64>,
    /// Where the library says the music file is (empty: it doesn't).
    #[serde(skip)]
    pub path: String,
    /// Its analysis file (ANLZ0000.DAT), if rekordbox analysed it.
    #[serde(skip)]
    pub anlz: Option<PathBuf>,
    /// Its beat grid, if it is one of Mixxx's and analysed there.
    #[serde(skip)]
    pub plain: Option<lumen_audio::plain::PlainGrid>,
    /// It was played in Mixxx, whichever library it is from.
    #[serde(skip)]
    pub in_mixxx: bool,
}

impl Played {
    /// The DJ app whose library it is from.
    pub fn app(&self) -> &'static str {
        if self.content_id.starts_with("mixxx") { "Mixxx" } else { "rekordbox" }
    }

    /// The DJ app that played it, for an entry of the history.
    pub fn played_in(&self) -> &'static str {
        if self.in_mixxx { "Mixxx" } else { self.app() }
    }

    pub fn label(&self) -> String {
        match (self.artist.is_empty(), self.title.is_empty()) {
            (false, false) => format!("{} – {}", self.artist, self.title),
            (true, false) => self.title.clone(),
            _ => "(untitled)".into(),
        }
    }
}

/// A new track at the top of the history, and when Kickline saw it.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Change {
    /// Seconds since 1970 when Kickline first saw it.
    pub seen_unix: f64,
    /// How long after rekordbox wrote it Kickline saw it (seconds), when known.
    pub after_s: Option<f64>,
    pub track: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    /// Not looked yet.
    #[default]
    Starting,
    /// No rekordbox library on this computer.
    NotFound,
    /// Reading it.
    Reading,
    /// Found but couldn't be read.
    Error(String),
}

/// What Kickline heard lately, handed over by the engine for matching.
#[derive(Clone, Debug)]
pub struct Heard {
    /// Onsets at `tracklock::RATE`, oldest first, ending at `at`.
    pub curve: Vec<f32>,
    /// The same for the bass (kick and bass line), to compare with rekordbox's low band.
    pub bass: Vec<f32>,
    /// The loudness and bass themselves (before taking the rises), for the report.
    pub level_env: Vec<f32>,
    pub bass_env: Vec<f32>,
    pub at: Instant,
    /// The beat tracker's own tempo, and whether it hears a clear beat (not
    /// a breakdown): a lock whose track plays another tempo has lost the music.
    pub tracker_tempo: f64,
    pub beat_clear: bool,
    /// The tempo the lights were on (the playing speed).
    pub tempo: f64,
    /// The last twenty seconds as sound-print rows, for recognising the track by its sound.
    pub sound: Listening,
    /// Seconds from the newest of those rows to `at`.
    pub sound_age_s: f32,
    /// More than the track followed is heard (set after a look for it).
    pub mixed: bool,
}

/// A track rekordbox analysed, ready to match against.
#[derive(Clone, Debug)]
pub struct Loaded {
    /// The tempo most of it is at.
    pub(crate) bpm: f32,
    pub content_id: String,
    pub label: String,
    pub analysis: Arc<Analysis>,
    pub curve: Arc<Vec<f32>>,
    /// The low band's onsets, when rekordbox made a 3-band waveform.
    pub bass: Option<Arc<Vec<f32>>>,
    /// Each bar's fullness, when rekordbox made a 3-band waveform: how a drop is seen coming.
    pub bars: Option<Arc<lumen_core::tracklock::BarLevels>>,
    /// Where the waveform shows drops are due, for landing them on time.
    pub cues: Option<Arc<lumen_core::impact::DropCues>>,
    /// How full the low end is beat by beat, when rekordbox made a 3-band
    /// waveform: what the place the lock claims is checked against.
    pub fullness: Option<Arc<lumen_core::trackparts::Fullness>>,
    /// The track's music file, as rekordbox's analysis names it.
    pub file: Option<PathBuf>,
    /// Kickline's own beat-by-beat measurements of that file, once the
    /// background thread has made them (or why it couldn't).
    pub map: Arc<std::sync::OnceLock<Result<Arc<lumen_audio::trackmap::TrackMap>, String>>>,
    /// The part playing in each bar, worked out from those measurements,
    /// with what its DJ has put right
    /// (never set when there was too little to go on).
    pub parts: Arc<crate::my_parts::Parts>,
    /// The fullness by those measurements, for a track without rekordbox's low band.
    pub own_fullness: Arc<std::sync::OnceLock<Arc<lumen_core::trackparts::Fullness>>>,
    /// The file's sound print, once the background thread has made it: what
    /// the track is recognised by.
    pub print: Arc<std::sync::OnceLock<Arc<Print>>>,
    /// The track's own waveform, for drawing what is still to come, once the
    /// background thread has it.
    pub outline: Arc<std::sync::OnceLock<Arc<crate::ahead::Outline>>>,
    /// Its picture, fine enough to take it out of what is heard (`Picture::fine`), likewise.
    pub fine: Arc<std::sync::OnceLock<Arc<Picture>>>,
}

/// The sample rate the music file is measured at.
const MEASURE_RATE: u32 = 22_050;

impl Loaded {
    pub fn new(content_id: String, label: String, a: Analysis) -> Self {
        let curve = Arc::new(tracklock::track_curve(&a.wave));
        let bass = (!a.low.is_empty()).then(|| Arc::new(tracklock::track_curve(&a.low)));
        let bars = lumen_core::tracklock::BarLevels::new(&a.grid, &a.wave, &a.low).map(Arc::new);
        // (Beats are counted from 1 in rekordbox's phrases, from 0 in the cues.)
        let drop_phrases: Vec<u64> = a.phrases.iter().flat_map(|p| &p.list).filter(|ph| ph.kind.section() == lumen_core::Section::Drop).filter_map(|ph| (ph.beat as u64).checked_sub(1)).collect();
        let cues = lumen_core::impact::DropCues::new(&a.grid, &a.wave, &a.low, &drop_phrases).map(Arc::new);
        let beats: Vec<f64> = a.grid.iter().map(|b| b.ms as f64 / 1000.0).collect();
        let fullness = lumen_core::trackparts::Fullness::from_waveform(&beats, &a.low, anlz::WAVE_RATE as f64).map(Arc::new);
        let bpm = usual_bpm(&a.grid);
        Loaded { bpm, content_id, label, analysis: Arc::new(a), curve, bass, bars, cues, fullness, file: None, map: Default::default(), parts: Default::default(), own_fullness: Default::default(), print: Default::default(), outline: Default::default(), fine: Default::default() }
    }

    /// How full the track's low end has been over the couple of seconds
    /// heard up to this place (`Fullness::before`): by rekordbox's low band,
    /// or without one by Kickline's own measurements of the file.
    pub fn full_before(&self, pos_s: f64, pitch: f64) -> Option<f32> {
        match &self.fullness {
            Some(f) => f.before(pos_s, pitch),
            None => self.own_fullness.get()?.before(pos_s, pitch),
        }
    }

    /// How full the track is over the `for_s` seconds up to this place.
    pub fn full_lately(&self, pos_s: f64, for_s: f64) -> Option<f32> {
        match &self.fullness {
            Some(f) => f.lately(pos_s, for_s),
            None => self.own_fullness.get()?.lately(pos_s, for_s),
        }
    }

    /// Where the track's sound stops (seconds): by its own waveform, else at rekordbox's last beat.
    pub fn sound_ends_s(&self) -> f32 {
        self.outline.get().map(|o| o.sound_ends_s() as f32).or_else(|| self.analysis.grid.last().map(|b| b.ms as f32 / 1000.0)).unwrap_or(0.0)
    }

    /// Start measuring the track's music file, in the background (a few
    /// seconds for a track). `file`: where rekordbox says it is. `picture`:
    /// where the library keeps its picture, when it has one ready.
    pub fn measuring(mut self, file: Result<PathBuf, String>, picture: Option<PathBuf>) -> Self {
        self.file = file.clone().ok();
        let (map, parts, own_fullness, analysis, print, outline, fine) = (self.map.clone(), self.parts.clone(), self.own_fullness.clone(), self.analysis.clone(), self.print.clone(), self.outline.clone(), self.fine.clone());
        let file = match file {
            Ok(f) => f,
            Err(e) => {
                let _ = map.set(Err(e));
                return self;
            }
        };
        self.parts.of_file(&file);
        let work = move || {
            // Its waveform first: that is only reading a small file, when the library has it.
            if let Some(p) = picture.and_then(|p| std::fs::read(p).ok()).and_then(|b| Picture::from_bytes(&b)) {
                let _ = outline.set(Arc::new(Outline::new(&p)));
            }
            let beats: Vec<f64> = analysis.grid.iter().map(|b| b.ms as f64 / 1000.0).collect();
            let sound = lumen_audio::trackfile::decode_mono(&file, MEASURE_RATE);
            let mark = || parts.of_sound(sound.as_ref().ok().and_then(|s| lumen_audio::mark::Mark::of(s, MEASURE_RATE as f32)));
            // (It takes a moment. Before its parts only where some are kept for a file of its name; else they come first.)
            let first = parts.needs_mark();
            if first {
                mark();
            }
            let made = sound.as_ref().map_err(String::clone).and_then(|s| lumen_audio::trackmap::measure(s, MEASURE_RATE as f32, &beats).ok_or_else(|| format!("{}: too short to measure", file.display())));
            // What the measurements say of the track, before they are handed over:
            // its parts bar by bar, and how full it is beat by beat.
            if let Ok(m) = &made {
                let grid: Vec<(f64, u16)> = analysis.grid.iter().map(|b| (b.ms as f64 / 1000.0, b.in_bar)).collect();
                if let Some(p) = lumen_core::trackparts::TrackParts::new(&grid, &m.levels()) {
                    let _ = parts.set(Arc::new(p));
                }
                if let Some(f) = lumen_core::trackparts::Fullness::new(&beats, &m.low()) {
                    let _ = own_fullness.set(Arc::new(f));
                }
            }
            let _ = map.set(made.map(Arc::new));
            if !first {
                mark();
            }
            drop(sound);
            if let Ok(s) = lumen_audio::trackfile::decode_mono(&file, lumen_audio::soundprint::FILE_RATE) {
                // Its fine picture, for hearing another track over it.
                let _ = fine.set(Arc::new(Picture::fine(&s, lumen_audio::soundprint::FILE_RATE as f32)));
                // And its sound print, for recognising it when it plays, and its
                // waveform (unless the library had them ready).
                if print.get().is_some() && outline.get().is_some() {
                    return;
                }
                let (pictures, first_s) = lumen_audio::soundprint::pictures_of(&s, lumen_audio::soundprint::FILE_RATE as f32);
                let _ = outline.set(Arc::new(Outline::new(&Picture::from_pictures(&pictures, first_s))));
                let p = Print::from_pictures(&pictures, first_s);
                if p.len() > lumen_audio::soundprint::window_rows() {
                    let _ = print.set(Arc::new(p));
                }
            }
        };
        if let Err(e) = std::thread::Builder::new().name("track-measure".into()).spawn(work) {
            let _ = self.map.set(Err(format!("couldn't start measuring: {e}")));
        }
        self
    }

    /// The track's parts as worked out from its file, each with when it
    /// starts ("none" when they weren't): for the report.
    pub fn parts_summary(&self) -> String {
        let Some(p) = self.parts.get() else { return "none".into() };
        let mut out: Vec<String> = Vec::new();
        let mut last = None;
        for &(t, part) in &p.bars {
            if last != Some(part) {
                out.push(format!("{} {}:{:02}", part.name(), (t / 60.0) as u32, (t % 60.0) as u32));
                last = Some(part);
            }
        }
        out.join(", ")
    }

    /// The same without the file's name or folders, for a set recording.
    pub fn map_status_unnamed(&self) -> String {
        let mut s = self.map_status();
        if let Some(f) = &self.file {
            s = s.replace(&f.display().to_string(), "the file");
            if let Some(n) = f.file_name() {
                s = s.replace(&*n.to_string_lossy(), "the file");
            }
        }
        s
    }

    /// Where the measuring of the music file stands, in words.
    pub fn map_status(&self) -> String {
        match self.map.get() {
            None => "measuring".into(),
            Some(Ok(m)) => format!("measured: {} beats", m.kick.len()),
            Some(Err(e)) => format!("not measured: {e}"),
        }
    }

    /// The track's own tempo: the one most of its beats are at.
    pub fn bpm(&self) -> f32 {
        self.bpm
    }

    /// Its tempo at a place in it (some tracks have more than one).
    pub fn bpm_at(&self, pos_s: f32) -> f32 {
        let grid = &self.analysis.grid;
        grid.get(grid.partition_point(|b| b.ms as f32 / 1000.0 <= pos_s).saturating_sub(1)).map_or(self.bpm, |b| b.bpm)
    }
}

/// Where in a track Kickline found the DJ.
#[derive(Clone, Debug)]
pub struct Lock {
    pub track: Loaded,
    /// The place in the track (seconds at its own speed) of what was heard at `at`.
    pub end_s: f32,
    pub at: Instant,
    /// Playing speed over the track's own.
    pub pitch: f32,
    pub fit: Fit,
    /// The "1" of the bar is known (from a match sure of it, carried since).
    pub bar_known: bool,
    /// The very place is known (from a match sure of it, carried since): phrases can be followed.
    pub place_known: bool,
    /// When a match last confirmed the beat.
    pub confirmed: Instant,
    /// The track and the place were recognised by the sound (`soundprint`),
    /// not by the beat alone.
    pub by_sound: bool,
    /// Mixxx says so itself (`decks`).
    pub from_deck: bool,
    pub kicks: Kicks,
}

/// How a lock has been going by the track's kicks (`tracklock::by_kicks`).
#[derive(Clone, Debug, Default)]
pub struct Kicks {
    /// Times the kicks set the place, and when they last did.
    pub times: u32,
    pub last: Option<Instant>,
    /// Where the sound had the track lately: how fast it plays.
    pub trail: tracklock::Trail,
    /// Another track plays over this one.
    pub mixed: bool,
    /// The sound was found elsewhere in the track at the last look, and fits no better there.
    pub stood: bool,
}

impl Lock {
    /// The place in the track being played at `now` (allowing for the audio input's delay).
    pub fn pos_s(&self, now: Instant, latency_s: f32) -> f32 {
        self.end_s + (now.saturating_duration_since(self.at).as_secs_f32() + latency_s) * self.pitch
    }

    /// How sure: "place", "bar" or "beat".
    pub fn level(&self) -> &'static str {
        if self.place_known {
            "place"
        } else if self.bar_known {
            "bar"
        } else {
            "beat"
        }
    }
}

impl Lock {
    /// How sure, and how it was found, for the window: "place, by its sound".
    pub fn words(&self) -> String {
        format!("{}{}", self.level(), if self.from_deck { ", from Mixxx" } else if self.by_sound { ", by its sound" } else { "" })
    }
}

impl Lock {
    /// Which track the lock is on, for the window: `recent` is rekordbox's history, newest first.
    pub fn on_which(&self, recent: &[Played]) -> String {
        let which = match recent.iter().position(|p| p.content_id == self.track.content_id) {
            Some(0) => "this track".to_string(),
            Some(_) => "the other deck".to_string(),
            None => format!("{}, which rekordbox hasn't logged yet", self.track.label),
        };
        format!("locked to {which} ({})", self.words())
    }
}

/// How long a lock carries on without a match confirming it (a breakdown with no kick).
pub const LOCK_CARRY_S: f32 = 30.0;
/// The score a match needs to start a lock. From a live report: real locks
/// scored 0.65-0.94, the wrong tracks (before rekordbox logged the new one)
/// 0.33-0.58.
pub const MIN_NEW_SCORE: f32 = 0.6;
/// The score that keeps confirming a lock already being followed.
pub const MIN_FOLLOW_SCORE: f32 = 0.4;
/// A lock not confirmed for this long while a clear beat plays has lost the music.
pub const WEAK_DROP_S: f32 = 8.0;

/// What's known now, shared with the screen.
#[derive(Debug, Default)]
pub struct Status {
    pub state: State,
    pub db: Option<PathBuf>,
    /// Newest first.
    pub recent: Vec<Played>,
    /// The analysis of the newest track (its content id with it).
    pub analysis: Option<(String, Analysis)>,
    pub analysis_error: Option<String>,
    /// What each analysis file of the newest track holds (for the report).
    pub files: Vec<FileInfo>,
    pub changes: Vec<Change>,
    pub polls: u64,
    /// What the engine heard lately (set by the screen).
    pub heard: Option<Heard>,
    /// The newest tracks' analyses, to match against.
    pub loaded: Vec<Loaded>,
    /// Where Kickline found the DJ, if it did.
    pub lock: Option<Lock>,
    /// The track the sound says is playing, and where (`soundprint::Recogniser`).
    pub sound: Option<Recognised>,
    /// The track found coming in under it, before it takes over.
    pub sound_next: Option<Recognised>,
    /// The same, its analysis loaded and its file being measured, so that the
    /// lights can go by it from the moment it takes over.
    pub next_lock: Option<Lock>,
    /// What Mixxx's decks say, when its add-on is there, and the tracks on them.
    pub decks: crate::decks::Say,
    pub deck_tracks: Vec<Loaded>,
    /// The other track heard in a mix on Mixxx's decks, and how much of it.
    pub deck_other: Option<crate::decks::Other>,
    /// Every track in rekordbox's library and how far reading them has got.
    pub library: Arc<Mutex<crate::library::Library>>,
    /// How long the last look for the playing track took (ms).
    pub sound_look_ms: f32,
    /// The last match tried, for the report.
    pub last_fit: Option<(String, Fit, f32)>,
    /// Both sides of the last comparison, for the report (to re-run it later).
    pub compared: Option<Compared>,
}

/// What the matcher compared last: what was heard and against which track.
#[derive(Clone, Debug)]
pub struct Compared {
    pub content_id: String,
    pub track: String,
    /// "bass" (the low band) or "loudness".
    pub band: &'static str,
    pub tempo: f64,
    pub at_unix: f64,
    pub level_env: Vec<f32>,
    pub bass_env: Vec<f32>,
}

/// The comparison record for heard audio against a track.
pub fn compared(h: &Heard, t: &Loaded) -> Compared {
    Compared {
        content_id: t.content_id.clone(),
        track: t.label.clone(),
        band: if t.bass.is_some() && h.bass.len() == h.curve.len() { "bass" } else { "loudness" },
        tempo: h.tempo,
        at_unix: unix_now() - h.at.elapsed().as_secs_f64(),
        level_env: h.level_env.clone(),
        bass_env: h.bass_env.clone(),
    }
}

/// The report's view of it: both sides in full (the track's waveforms come
/// from the loaded analysis), rounded to keep the file small.
pub fn compared_json(c: &Compared, loaded: &[Loaded]) -> serde_json::Value {
    let r = |v: &[f32]| v.iter().map(|x| (x * 10000.0).round() / 10000.0).collect::<Vec<f32>>();
    let t = loaded.iter().find(|l| l.content_id == c.content_id);
    serde_json::json!({
        "track": c.track,
        "content_id": c.content_id,
        "band": c.band,
        "tempo": c.tempo,
        "at_unix": c.at_unix,
        "rate": tracklock::RATE,
        "wave_rate": anlz::WAVE_RATE,
        "heard": { "level": r(&c.level_env), "bass": r(&c.bass_env) },
        "track_wave": t.map(|t| serde_json::json!({ "height": t.analysis.wave, "low": t.analysis.low })),
        "track_grid_ms": t.map(|t| t.analysis.grid.iter().map(|b| b.ms).collect::<Vec<_>>()),
        "track_bpm": t.map(|t| t.bpm()),
    })
}

impl Status {
    pub fn now(&self) -> Option<&Played> {
        self.recent.first()
    }
}

/// Start watching rekordbox's history in the background.
pub fn start() -> Arc<Mutex<Status>> {
    let status = Arc::new(Mutex::new(Status::default()));
    crate::decks::start(status.clone());
    let s = status.clone();
    let _ = std::thread::Builder::new().name("rekordbox".into()).spawn(move || run(s));
    if let Ok(s) = status.lock() {
        crate::library::start_scanning(s.library.clone());
    }
    status
}

fn run(status: Arc<Mutex<Status>>) {
    let mut last_top: Option<String> = None;
    let mut by_sound = crate::library::Finder::default();
    let mut mixxx = crate::mixxx::History::default();
    loop {
        // (What had been heard when this look began: more may have come while it searched.)
        let looked_at = pictures_heard(&status);
        let wait = match poll(&status, &mut last_top, &mut by_sound, &mut mixxx) {
            Ok(()) => {
                until_the_next_window(&status, looked_at, by_sound.every(), Duration::from_millis(2500));
                continue;
            }
            Err(None) => 15,
            Err(Some(_)) => 5,
        };
        std::thread::sleep(Duration::from_secs(wait));
    }
}

/// How many pictures of the sound the engine has handed over so far.
fn pictures_heard(status: &Mutex<Status>) -> u64 {
    status.lock().ok().and_then(|s| s.heard.as_ref().map(|h| h.sound.total())).unwrap_or(0)
}

/// Wait until `step` more pictures of sound (two seconds' as a rule, one
/// second's while another track may be coming in) make a new window to look
/// at, `most` at most (with no sound coming in). Looks used to be two seconds and their
/// own length apart, whenever windows were ready: a track was known up to
/// two seconds later than it could have been.
fn until_the_next_window(status: &Mutex<Status>, looked_at: u64, step: u64, most: Duration) {
    let from = Instant::now();
    // (Never sooner than half a second: rekordbox's library is read at every look.)
    std::thread::sleep(Duration::from_millis(500));
    let mut n = 0;
    while from.elapsed() < most && pictures_heard(status) / step <= looked_at / step {
        // (What was heard is handed over four times a second.)
        if n % 5 == 0 {
            keep_on_the_kicks(status);
        }
        n += 1;
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// One look. `Err(None)`: no library here; `Err(Some(e))`: couldn't read it.
fn poll(status: &Arc<Mutex<Status>>, last_top: &mut Option<String>, by_sound: &mut crate::library::Finder, mixxx: &mut crate::mixxx::History) -> Result<(), Option<String>> {
    let set = |f: &dyn Fn(&mut Status)| {
        if let Ok(mut s) = status.lock() {
            f(&mut s);
        }
    };
    let library = match status.lock() {
        Ok(s) => s.library.clone(),
        Err(_) => return Ok(()),
    };
    let (own, other) = (find_db(), crate::mixxx::find_db());
    let Some(db) = own.clone().or(other.clone()) else {
        set(&|s| s.state = State::NotFound);
        return Err(None);
    };
    let in_mixxx = other.map(|m| mixxx.newest(&m, 5).to_vec()).unwrap_or_default();
    let recent = match own.map_or(Ok(Vec::new()), |db| read_history(&db, 5)) {
        Ok(r) => r,
        // (Mixxx is enough to go on.)
        Err(_) if !in_mixxx.is_empty() => Vec::new(),
        Err(e) => {
            set(&|s| {
                s.state = State::Error(e.clone());
                s.db = Some(db.clone());
            });
            return Err(Some(e));
        }
    };
    let recent = newest_of_both(recent, in_mixxx, &library, 5);
    let top = recent.first().map(|p| p.content_id.clone());
    let mut analysis = None;
    let mut change = None;
    let mut files = None;
    if top.is_some() && top != *last_top {
        let p = &recent[0];
        analysis = Some(analysis_of(p).map(|a| (p.content_id.clone(), a)));
        files = Some(p.anlz.as_deref().map(inspect_files).unwrap_or_default());
        // The track already playing when Kickline started isn't a change: it
        // says nothing about how quickly rekordbox logs one.
        if last_top.is_some() {
            let seen = unix_now();
            change = Some(Change { seen_unix: seen, after_s: p.added_unix.map(|a| seen - a), track: p.label() });
        }
        *last_top = top;
    }
    set(&|s| {
        s.state = State::Reading;
        s.db = Some(db.clone());
        s.recent = recent.clone();
        s.polls += 1;
        if let Some(f) = &files {
            s.files = f.clone();
        }
        match &analysis {
            Some(Ok(a)) => {
                s.analysis = Some(a.clone());
                s.analysis_error = None;
            }
            Some(Err(e)) => {
                s.analysis = None;
                s.analysis_error = Some(e.clone());
            }
            None => {}
        }
        if let Some(c) = &change {
            s.changes.push(c.clone());
            if s.changes.len() > 40 {
                s.changes.remove(0);
            }
        }
    });
    // Keep the two newest tracks' analyses ready (both decks during a blend).
    let have: Vec<String> = status.lock().map(|s| s.loaded.iter().map(|l| l.content_id.clone()).collect()).unwrap_or_default();
    let mut loaded = Vec::new();
    for p in recent.iter().take(2) {
        if let Some(l) = status.lock().ok().and_then(|s| s.loaded.iter().find(|l| l.content_id == p.content_id).cloned()) {
            loaded.push(l);
        } else if !have.contains(&p.content_id) {
            // (Its sound print from the library, when that has read the track already.)
            loaded.extend(load_track(p, by_sound.print(&p.content_id, &library), &library));
        }
    }
    let (mut heard, prev) = match status.lock() {
        Ok(s) => (s.heard.clone(), s.lock.clone()),
        Err(_) => return Ok(()),
    };
    // Which track the sound says is playing, and where: one of those two, or any in the library.
    if let (Some(h), Some(p)) = (&heard, &prev) {
        tell_the_finder(by_sound, h, p);
    }
    by_sound.finer(status.lock().map(|s| s.loaded.iter().chain(s.next_lock.as_ref().map(|l| &l.track)).filter_map(|t| Some((t.content_id.clone(), t.fine.get()?.clone()))).collect()).unwrap_or_default());
    let sound = heard.as_ref().and_then(|h| by_sound.step(h, &loaded, &library));
    heard.iter_mut().for_each(|h| h.mixed = by_sound.under.busy());
    // A track recognised before rekordbox logged it is loaded like a logged
    // one (its analysis, its file measured), and kept while it is followed.
    if let Some(r) = sound.as_ref().filter(|r| !loaded.iter().any(|l| l.content_id == r.id)) {
        loaded.extend(track_ready(status, &r.id, by_sound, &library));
    }
    let (look_ms, next) = (by_sound.look_ms, by_sound.next().cloned());
    let next_lock = next.as_ref().zip(heard.as_ref()).and_then(|(r, h)| {
        let track = loaded.iter().find(|l| l.content_id == r.id).cloned().or_else(|| track_ready(status, &r.id, by_sound, &library))?;
        Some(said_lock(h, &track, r)).filter(|n| !prev.as_ref().is_some_and(|p| is_itself(p, n)))
    });
    let found = heard.as_ref().and_then(|h| match_heard(prev.as_ref(), h, &loaded, sound.as_ref()));
    set(&|s| {
        s.loaded = loaded.clone();
        s.sound = sound.clone();
        s.sound_look_ms = look_ms;
        s.sound_next = next.clone();
        // (While Mixxx says what plays, listening is only there to take over.)
        let led = s.decks.led;
        if !led {
            s.next_lock = next_lock.clone();
        }
        if let Some((lock, tried)) = &found {
            if !led {
                s.lock = lock.clone();
            }
            s.last_fit = tried.clone();
            if let (Some((label, ..)), Some(h)) = (tried, heard.as_ref()) {
                if let Some(t) = loaded.iter().find(|l| &l.label == label) {
                    s.compared = Some(compared(h, t));
                }
            }
        } else if s.lock.as_ref().is_some_and(|l| l.confirmed.elapsed().as_secs_f32() > LOCK_CARRY_S) {
            s.lock = None;
        }
    });
    Ok(())
}

/// A track of the library ready to lock onto: as it is kept already, playing
/// or coming in, else loaded now.
fn track_ready(status: &Mutex<Status>, id: &str, by_sound: &mut crate::library::Finder, library: &Mutex<crate::library::Library>) -> Option<Loaded> {
    let kept = status.lock().ok().and_then(|s| s.loaded.iter().chain(s.next_lock.as_ref().map(|l| &l.track)).chain(&s.deck_tracks).find(|l| l.content_id == id).cloned());
    let track = library.lock().ok().and_then(|l| l.tracks.get(id).cloned());
    kept.or_else(|| load_track(&track?, by_sound.print(id, library), library))
}

/// The same for a track on one of Mixxx's decks.
pub(crate) fn made_ready(status: &Mutex<Status>, p: &Played, library: &Mutex<crate::library::Library>) -> Option<Loaded> {
    let mut finder = crate::library::Finder::default();
    track_ready(status, &p.content_id, &mut finder, library).or_else(|| load_track(p, None, library))
}

/// The lock on track `t` just where its sound was found.
fn said_lock(h: &Heard, t: &Loaded, r: &Recognised) -> Lock {
    let since = h.sound.total().saturating_sub(r.mark) as f32 / lumen_audio::soundprint::RATE + h.sound_age_s;
    let end_s = r.found.end_s + since * r.found.speed;
    let fit = Fit { end_s, score: r.found.score, rival_beat: 0.0, rival_bar: 0.0, rival_place: r.found.rival };
    Lock { track: t.clone(), end_s, at: h.at, pitch: r.found.speed, fit, bar_known: true, place_known: true, confirmed: h.at, by_sound: true, from_deck: false, kicks: Kicks::default() }
}

/// A track of the library made ready to lock onto: its analysis loaded and
/// its music file being measured in the background. `print`: its sound
/// print, when the library already has it (`library` may have its picture
/// too). None when neither rekordbox nor Mixxx has analysed the track.
pub(crate) fn load_track(p: &Played, print: Option<Arc<Print>>, library: &Mutex<crate::library::Library>) -> Option<Loaded> {
    let a = analysis_of(p).ok().filter(|a| !a.grid.is_empty() && !a.wave.is_empty())?;
    let named = p.anlz.as_deref().and_then(|dat| std::fs::read(dat).ok()).and_then(|b| anlz::audio_path(&b));
    let track = Loaded::new(p.content_id.clone(), p.label(), a);
    if let Some(print) = print {
        let _ = track.print.set(print);
    }
    let picture = library.lock().ok().and_then(|l| l.pictures.get(&p.content_id).map(|k| k.file.clone()));
    Some(track.measuring(music_file(&p.path, named), picture))
}

/// The tempo to start a fresh search from: the beat tracker's own when it
/// hears a clear beat, not the lights' (which a wrong lock could have set).
pub(crate) fn search_tempo(h: &Heard) -> f64 {
    if h.beat_clear && h.tracker_tempo > 20.0 {
        h.tracker_tempo
    } else {
        h.tempo
    }
}

/// Whether a lock still holds: confirmed recently, or (in a breakdown, with
/// no clear beat) still within the carry time; and not on another tempo than
/// the beat tracker hears (a new track).
pub(crate) fn still_held(p: &Lock, h: &Heard) -> bool {
    let quiet_for = p.confirmed.elapsed().as_secs_f32();
    if quiet_for > LOCK_CARRY_S {
        return false;
    }
    if !h.beat_clear {
        return true;
    }
    if quiet_for > WEAK_DROP_S {
        return false;
    }
    let lock_tempo = p.track.bpm_at(p.pos_s(h.at, 0.0)) as f64 * p.pitch as f64;
    if lock_tempo > 20.0 && h.tracker_tempo > 20.0 {
        let mut r = h.tracker_tempo / lock_tempo;
        while r > 1.4 {
            r /= 2.0;
        }
        while r < 0.7 {
            r *= 2.0;
        }
        if (r - 1.0).abs() > 0.04 {
            return false;
        }
    }
    true
}

/// What a match makes of the lock on track `t` (None: no lock from it).
pub(crate) fn next_lock(tracking: Option<&Lock>, t: &Loaded, f: Fit, pitch: f32, h: &Heard) -> Option<Lock> {
    match tracking {
        // Following: a good match confirms (and can teach the bar and place).
        Some(p) if f.sure_of_beat() && f.score >= MIN_FOLLOW_SCORE => Some(Lock { end_s: f.end_s, at: h.at, pitch, fit: f, confirmed: h.at, place_known: p.place_known || f.sure_of_place(), bar_known: p.bar_known || f.sure_of_bar(), track: t.clone(), by_sound: false, from_deck: false, kicks: Default::default() }),
        // A weak one (a breakdown) just carries on counting, unconfirmed.
        Some(p) => Some(Lock { end_s: p.pos_s(h.at, 0.0), at: h.at, ..p.clone() }),
        None if f.sure_of_beat() && f.score >= MIN_NEW_SCORE => Some(Lock { end_s: f.end_s, at: h.at, pitch, fit: f, confirmed: h.at, place_known: f.sure_of_place(), bar_known: f.sure_of_bar() || f.sure_of_place(), track: t.clone(), by_sound: false, from_deck: false, kicks: Default::default() }),
        None => None,
    }
}

/// How far the lock's own speed may be from the one the sound is found at
/// (which goes in hundredths) before it is no longer believed.
const SPEEDS_AGREE: f32 = 0.012;

/// How far (seconds) from where its speed leads a track may be found for that
/// speed to stand: a picture is 0.04 long.
const WHERE_IT_LEADS_S: f32 = 0.06;

/// The lock on a track recognised by its sound, and how it fits. The sound
/// says where to within a picture (a 25th of a second) and names the beat;
/// where there are kicks, they then set the place on it to the hundredth.
pub(crate) fn sound_lock(prev: Option<&Lock>, h: &Heard, t: &Loaded, r: &Recognised) -> (Lock, Fit) {
    let there = said_lock(h, t, r);
    let said = there.end_s;
    if let Some(p) = prev.filter(|p| p.by_sound && p.track.content_id == t.content_id && (p.pos_s(h.at, 0.0) - said).abs() > 1.0) {
        let here = fits_at(t, h, p.pos_s(h.at, 0.0), p.pitch);
        if here >= PLACE_SCORE && here >= fits_at(t, h, said, r.found.speed) - 0.03 {
            let stay = on_its_kicks(p, h).unwrap_or_else(|| Lock { end_s: p.pos_s(h.at, 0.0), at: h.at, ..p.clone() });
            let fit = Fit { end_s: stay.end_s, ..there.fit };
            return (Lock { fit, confirmed: h.at, kicks: Kicks { mixed: h.mixed, stood: true, ..stay.kicks }, ..stay }, fit);
        }
    }
    let bpm = t.bpm_at(said);
    let beat_s = if bpm > 20.0 { 60.0 / bpm } else { 0.4 };
    // The lock before, if it is on this track and this beat: its speed is the finer one.
    let before = prev.filter(|p| p.track.content_id == t.content_id && (p.pos_s(h.at, 0.0) - said).abs() < 0.4 * beat_s);
    // (Long settled, it stays for as long as the track is found where that leads.)
    let settled = |p: &Lock| p.kicks.times >= tracklock::KICKS_YOUNG && (p.pos_s(h.at, 0.0) - said).abs() < WHERE_IT_LEADS_S;
    let speed = before.filter(|p| settled(p) || (p.pitch - r.found.speed).abs() < SPEEDS_AGREE).map_or(r.found.speed, |p| p.pitch);
    // Going by the kicks, that lock knows the place better than the sound does.
    let kept = before.filter(|p| p.by_sound && p.kicks.last.is_some_and(|t| h.at.saturating_duration_since(t) < KICKS_LAST));
    let (end_s, pitch, kicks) = kept.map_or((said, speed, Kicks { times: before.map_or(0, |p| p.kicks.times), ..Default::default() }), |p| (p.pos_s(h.at, 0.0), p.pitch, p.kicks.clone()));
    let lock = Lock { end_s, pitch, kicks: Kicks { mixed: h.mixed, stood: false, ..kicks }, ..there };
    let fit = Fit { end_s, ..lock.fit };
    let lock = on_its_kicks(&lock, h).unwrap_or(lock);
    let fit = Fit { end_s: lock.end_s, ..fit };
    (Lock { fit, ..lock }, fit)
}

/// How long a track lost in a mix is still followed while the next has no
/// name. (Lost for 4.2 and 3.9 s in two of seven mixes on 26 December, for 2
/// to 4 s in one the night before: meanwhile the lights went by ear, at 140 BPM in one.)
const PLAYS_OUT: Duration = Duration::from_secs(5);

/// Whether the "next" track is only the one of lock `p`, found again where it
/// plays on (as it can be once it was let go of).
fn is_itself(p: &Lock, next: &Lock) -> bool {
    p.track.content_id == next.track.content_id && (p.pos_s(next.at, 0.0) - next.end_s).abs() < 1.0
}

/// Whether the lights stay with the track of lock `p` though it is not made
/// out any more: another was already playing over it, and none has a name yet.
fn plays_out(p: &Lock, h: &Heard) -> bool {
    p.by_sound && p.kicks.mixed && h.at.saturating_duration_since(p.confirmed) <= PLAYS_OUT && p.pos_s(h.at, 0.0) < p.track.sound_ends_s()
}

/// How long the kicks' last word on the place is better than the sound's (a
/// breakdown has none, and a deck can change speed in it).
const KICKS_LAST: Duration = Duration::from_secs(3);
/// Rows of sound the place is found by for its speed (three seconds), and the
/// least alike they may be: over a mix, the track may be half of what is heard.
const PLACE_ROWS: usize = 75;
const PLACE_SCORE: f32 = 0.6;
/// How often the place is set by the kicks.
const KICKS_EVERY: Duration = Duration::from_millis(450);

/// The lock with its place and speed by the newest kicks heard up to `at`
/// (`curve`, `bass`: what was heard, as in `Heard`). None without any to go by.
pub(crate) fn on_its_kicks(lock: &Lock, h: &Heard) -> Option<Lock> {
    let (curve, bass, at) = (&h.curve[..], &h.bass[..], h.at);
    let t = &lock.track;
    let (heard, track) = match &t.bass {
        Some(b) if bass.len() == curve.len() => (bass, b.as_ref()),
        _ => (curve, t.curve.as_ref()),
    };
    let beat_s = Some(t.bpm_at(lock.pos_s(at, 0.0))).filter(|b| *b > 20.0).map(|b| 60.0 / b)?;
    let k = &lock.kicks;
    let by_kicks = tracklock::by_kicks(heard, track, lock.pos_s(at, 0.0), lock.pitch, beat_s, k.times, k.mixed);
    // How fast it plays, by where all of the sound was found in its file lately.
    let mut trail = k.trail.clone();
    let steady = t.fine.get().and_then(|file| {
        let mark = h.sound.total();
        let there = lumen_audio::soundprint::Found { end_s: lock.pos_s(at, 0.0) - h.sound_age_s * lock.pitch, speed: lock.pitch, score: 0.0, rival: 0.0 };
        let (place, _) = file.place(&h.sound.pictures(mark, PLACE_ROWS)?, there).filter(|p| p.1 >= PLACE_SCORE)?;
        // (Any moment before the first will do to count from.)
        static FROM: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        let from = *FROM.get_or_init(|| at.checked_sub(Duration::from_secs(60)).unwrap_or(at));
        trail.speed(at.saturating_duration_since(from).as_secs_f64() - h.sound_age_s as f64, place, k.times < tracklock::KICKS_YOUNG)
    });
    let kicks = Kicks { times: k.times + by_kicks.is_some() as u32, last: by_kicks.map(|_| at).or(k.last), trail, mixed: k.mixed, stood: k.stood };
    match by_kicks {
        Some((end_s, pitch, _)) => Some(Lock { end_s, at, pitch: steady.unwrap_or(pitch), kicks, ..lock.clone() }),
        // (Without kicks the place is the sound's to give; the speed is known all the same.)
        None => Some(Lock { end_s: lock.pos_s(at, 0.0), at, pitch: steady.unwrap_or(lock.pitch), kicks, ..lock.clone() }),
    }
}

/// How well the newest three seconds fit the track's file at `end_s` (0 without the file).
pub(crate) fn fits_at(t: &Loaded, h: &Heard, end_s: f32, speed: f32) -> f32 {
    let there = lumen_audio::soundprint::Found { end_s: end_s - h.sound_age_s * speed, speed, score: 0.0, rival: 0.0 };
    t.fine.get().zip(h.sound.pictures(h.sound.total(), PLACE_ROWS)).and_then(|(file, heard)| file.place(&heard, there)).map_or(0.0, |p| p.1)
}

/// What the kicks said of the place, for the next look by the sound.
pub(crate) fn tell_the_finder(finder: &mut crate::library::Finder, h: &Heard, lock: &Lock) {
    if lock.by_sound && (lock.kicks.stood || lock.kicks.last.is_some_and(|t| h.at.saturating_duration_since(t) < KICKS_LAST)) {
        let now = lock.pos_s(h.at, 0.0);
        let ago = |mark: u64| h.sound.total().saturating_sub(mark) as f32 / lumen_audio::soundprint::RATE + h.sound_age_s;
        finder.recogniser.correct(&lock.track.content_id, |mark| now - ago(mark) * lock.pitch, lock.pitch, lock.kicks.stood);
    }
}

/// Between two looks for the track: the place in the one that is known, by
/// what has been heard since.
fn keep_on_the_kicks(status: &Mutex<Status>) {
    let Some((lock, h)) = status.lock().ok().and_then(|s| {
        let (l, h) = (s.lock.as_ref()?, s.heard.as_ref()?);
        (l.by_sound && !s.decks.led && h.at.saturating_duration_since(l.at) >= KICKS_EVERY).then(|| (l.clone(), h.clone()))
    }) else {
        return;
    };
    if let Some(better) = on_its_kicks(&lock, &h) {
        if let Ok(mut s) = status.lock() {
            if !s.decks.led {
                s.lock = Some(better);
            }
        }
    }
}

/// Find the DJ's place: near where the last lock says (once known, it holds
/// the bar and phrase), else anywhere in either of the newest tracks.
/// Returns the lock to use (None: lost) and the best match tried.
///
/// A track recognised by its sound (`sound`) is the lock, at the place the
/// sound gives; and a track that has a sound print but isn't recognised by
/// it gets no lock at all (its beat alone is what locked onto the track
/// before while the new one played). The beat matcher decides for tracks
/// with no print: music files Kickline couldn't find or read.
#[allow(clippy::type_complexity)]
pub(crate) fn match_heard(prev: Option<&Lock>, h: &Heard, loaded: &[Loaded], sound: Option<&Recognised>) -> Option<(Option<Lock>, Option<(String, Fit, f32)>)> {
    if h.at.elapsed() > Duration::from_secs(4) {
        return None;
    }
    if let Some((r, t)) = sound.and_then(|r| Some((r, loaded.iter().find(|t| t.content_id == r.id)?))) {
        let (lock, fit) = sound_lock(prev, h, t, r);
        let tried = (t.label.clone(), fit, lock.pitch);
        return Some((Some(lock), Some(tried)));
    }
    if let Some(p) = prev.filter(|p| plays_out(p, h)) {
        return Some((Some(Lock { end_s: p.pos_s(h.at, 0.0), at: h.at, ..p.clone() }), None));
    }
    if h.tempo <= 20.0 {
        return None;
    }
    let by_beat = |t: &Loaded| t.print.get().is_none();
    let prev = prev.filter(|p| still_held(p, h) && by_beat(&p.track));
    let mut best: Option<Lock> = None;
    let mut tried: Option<(String, Fit, f32)> = None;
    for t in loaded.iter().filter(|t| by_beat(t)) {
        let bpm = t.bpm() as f64;
        if bpm <= 20.0 {
            continue;
        }
        let tracking = prev.filter(|p| p.track.content_id == t.content_id);
        // Playing speed: the tempo heard over the track's, folded for half or double grids.
        let mut pitch = (search_tempo(h) / bpm) as f32;
        while pitch > 1.4 {
            pitch /= 2.0;
        }
        while pitch < 0.7 {
            pitch *= 2.0;
        }
        if tracking.is_none() && !(0.86..=1.14).contains(&pitch) {
            continue;
        }
        let bar_s = 240.0 / bpm as f32;
        // Compare the bass with rekordbox's low band when it made one: on a
        // loud master the overall loudness hardly moves, but the kicks do.
        let (heard, track) = match &t.bass {
            Some(b) if h.bass.len() == h.curve.len() => (&h.bass, b.as_ref()),
            _ => (&h.curve, t.curve.as_ref()),
        };
        // The speed is only roughly known: search it, from the last lock's while following.
        let fit = match tracking {
            Some(p) => tracklock::fit_pitch(heard, track, p.pitch, bar_s, Some((p.pos_s(h.at, 0.0), 0.4 * bar_s / 4.0))),
            None => tracklock::fit_pitch(heard, track, pitch, bar_s, None),
        };
        let Some((f, pitch)) = fit else { continue };
        if tried.as_ref().is_none_or(|(_, b, _)| f.score > b.score) {
            tried = Some((t.label.clone(), f, pitch));
        }
        let Some(lock) = next_lock(tracking, t, f, pitch, h) else { continue };
        // A track being followed wins unless the other matches clearly better.
        let better = match &best {
            None => true,
            Some(b) => lock.fit.score > b.fit.score + if tracking.is_some() { -0.05 } else { 0.05 },
        };
        if better {
            best = Some(lock);
        }
    }
    let keep = best.or_else(|| prev.cloned());
    Some((keep, tried))
}

fn unix_now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

/// Where rekordbox keeps its settings (options.json) and, by default, its library.
fn options_path() -> PathBuf {
    if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default().join("Pioneer/rekordboxAgent/storage/options.json")
    } else {
        home().join("Library/Application Support/Pioneer/rekordboxAgent/storage/options.json")
    }
}

/// The library file: from options.json, else where rekordbox puts it by default.
pub fn find_db() -> Option<PathBuf> {
    if let Some(p) = std::fs::read_to_string(options_path()).ok().and_then(|t| db_path_from_options(&t)) {
        if p.exists() {
            return Some(p);
        }
    }
    let default = if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default().join("Pioneer/rekordbox/master.db")
    } else {
        home().join("Library/Pioneer/rekordbox/master.db")
    };
    default.exists().then_some(default)
}

/// `{"options": [["db-path", "/Users/…/master.db"], …]}`
fn db_path_from_options(text: &str) -> Option<PathBuf> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    v.get("options")?.as_array()?.iter().find_map(|kv| {
        let kv = kv.as_array()?;
        (kv.first()?.as_str()? == "db-path").then(|| kv.get(1)?.as_str().map(PathBuf::from)).flatten()
    })
}

/// The library key, scrambled as pyrekordbox keeps it (base85, XOR, zlib).
const BLOB: &[u8] = b"PN_Pq^*N>(JYe*u^8;Yg76HuZ<mR13S?=>)b9;DpoTXV(6ItkU`}8*m6tx_I{Solh_N#dfe{v=";
const BLOB_KEY: &[u8] = b"657f48f84c437cc1";

pub(crate) fn db_key() -> Option<String> {
    let data = b85decode(BLOB)?;
    let xored: Vec<u8> = data.iter().enumerate().map(|(i, b)| b ^ BLOB_KEY[i % BLOB_KEY.len()]).collect();
    let mut out = String::new();
    std::io::Read::read_to_string(&mut flate2::read::ZlibDecoder::new(&xored[..]), &mut out).ok()?;
    Some(out)
}

/// Python's `base64.b85decode` (the RFC 1924 alphabet).
fn b85decode(s: &[u8]) -> Option<Vec<u8>> {
    const ALPHA: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz!#$%&()*+-;<=>?@^_`{|}~";
    let pad = (5 - s.len() % 5) % 5;
    let mut out = Vec::with_capacity(s.len() / 5 * 4 + 4);
    let padded: Vec<u8> = s.iter().copied().chain(std::iter::repeat_n(b'~', pad)).collect();
    for chunk in padded.chunks(5) {
        let mut acc: u64 = 0;
        for &c in chunk {
            acc = acc * 85 + ALPHA.iter().position(|&a| a == c)? as u64;
        }
        if acc > u32::MAX as u64 {
            return None;
        }
        out.extend((acc as u32).to_be_bytes());
    }
    out.truncate(out.len() - pad);
    Some(out)
}

/// What rekordbox and Mixxx have played, as one list, the newest first. A
/// track of Mixxx's that is in rekordbox's library too is that one.
fn newest_of_both(rekordbox: Vec<Played>, mixxx: Vec<Played>, library: &Mutex<crate::library::Library>, n: usize) -> Vec<Played> {
    let mut all = rekordbox;
    let l = library.lock().ok();
    all.extend(mixxx.into_iter().map(|m| match l.as_ref().and_then(|l| l.tracks.get(l.same.get(&m.content_id)?)) {
        Some(r) => Played { added: m.added, added_unix: m.added_unix, in_mixxx: true, ..r.clone() },
        None => m,
    }));
    // (In the order each had them, where a time couldn't be read.)
    all.sort_by(|a, b| b.added_unix.unwrap_or(0.0).total_cmp(&a.added_unix.unwrap_or(0.0)));
    all.truncate(n);
    all
}

/// Open rekordbox's library to read from it (never to write).
fn open_library(db: &Path) -> Result<rusqlite::Connection, String> {
    use rusqlite::{Connection, OpenFlags};
    let key = db_key().ok_or("couldn't unscramble the library key")?;
    let conn = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(|e| format!("couldn't open {}: {e}", db.display()))?;
    conn.busy_timeout(Duration::from_millis(500)).ok();
    conn.execute_batch(&format!("PRAGMA key = '{key}'; PRAGMA query_only = 1;")).map_err(|e| e.to_string())?;
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0))
        .map_err(|e| format!("couldn't unlock the library (a rekordbox update may have changed it): {e}"))?;
    Ok(conn)
}

/// The newest `n` tracks in rekordbox's history, read-only.
fn read_history(db: &Path, n: usize) -> Result<Vec<Played>, String> {
    let conn = open_library(db)?;
    let share = db.parent().unwrap_or(Path::new("")).join("share");
    let mut st = conn
        .prepare(
            "SELECT c.ID, IFNULL(c.Title, ''), IFNULL(a.Name, ''), IFNULL(c.BPM, 0), IFNULL(c.Length, 0), \
             IFNULL(c.AnalysisDataPath, ''), CAST(h.created_at AS TEXT), IFNULL(g.Name, ''), IFNULL(c.FolderPath, '') \
             FROM djmdSongHistory AS h JOIN djmdContent AS c ON h.ContentID = c.ID \
             LEFT JOIN djmdArtist AS a ON c.ArtistID = a.ID \
             LEFT JOIN djmdGenre AS g ON c.GenreID = g.ID \
             ORDER BY h.created_at DESC LIMIT ?1",
        )
        .map_err(|e| e.to_string())?;
    let rows = st
        .query_map([n as i64], |r| {
            let anlz: String = r.get(5)?;
            let added: String = r.get(6)?;
            Ok(Played {
                content_id: r.get::<_, String>(0)?,
                title: r.get(1)?,
                artist: r.get(2)?,
                bpm: r.get::<_, i64>(3)? as f32 / 100.0,
                length_s: r.get::<_, i64>(4)?.max(0) as u32,
                genre: r.get(7)?,
                path: r.get(8)?,
                added_unix: parse_time(&added),
                added,
                anlz: (!anlz.is_empty()).then(|| share.join(anlz.trim_start_matches(['/', '\\']))),
                plain: None,
                in_mixxx: false,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

/// Not one of the sampler's loops and one-shots that come with rekordbox: they
/// are in its library too. (A bar of drums fits anything with drums: "House 3"
/// was the next track for six seconds of The Funkiness of You.)
const NOT_A_SAMPLE: &str = "lower(trim(IFNULL(a.Name, ''))) <> 'rekordbox' AND instr(lower(replace(IFNULL(c.FolderPath, ''), '\\', '/')), '/rekordbox/sampler/') = 0";

/// Every track in the library, the one added last first, `most` at most;
/// and how many there are in all.
pub(crate) fn read_library(db: &Path, most: usize) -> Result<(Vec<Played>, usize), String> {
    let conn = open_library(db)?;
    let share = db.parent().unwrap_or(Path::new("")).join("share");
    let total = conn.query_row(&format!("SELECT count(*) FROM djmdContent AS c LEFT JOIN djmdArtist AS a ON c.ArtistID = a.ID WHERE {NOT_A_SAMPLE}"), [], |r| r.get::<_, i64>(0)).map_err(|e| e.to_string())?.max(0) as usize;
    let mut st = conn
        .prepare(&format!(
            "SELECT c.ID, IFNULL(c.Title, ''), IFNULL(a.Name, ''), IFNULL(c.BPM, 0), IFNULL(c.Length, 0), \
             IFNULL(c.AnalysisDataPath, ''), IFNULL(g.Name, ''), IFNULL(c.FolderPath, '') \
             FROM djmdContent AS c \
             LEFT JOIN djmdArtist AS a ON c.ArtistID = a.ID \
             LEFT JOIN djmdGenre AS g ON c.GenreID = g.ID \
             WHERE {NOT_A_SAMPLE} \
             ORDER BY c.rowid DESC LIMIT ?1",
        ))
        .map_err(|e| e.to_string())?;
    let rows = st
        .query_map([most as i64], |r| {
            let anlz: String = r.get(5)?;
            Ok(Played {
                content_id: r.get::<_, String>(0)?,
                title: r.get(1)?,
                artist: r.get(2)?,
                bpm: r.get::<_, i64>(3)? as f32 / 100.0,
                length_s: r.get::<_, i64>(4)?.max(0) as u32,
                genre: r.get(6)?,
                path: r.get(7)?,
                added_unix: None,
                added: String::new(),
                anlz: (!anlz.is_empty()).then(|| share.join(anlz.trim_start_matches(['/', '\\']))),
                plain: None,
                in_mixxx: false,
            })
        })
        .map_err(|e| e.to_string())?;
    Ok((rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?, total))
}

/// The analysis files rekordbox keeps for a track: the grid in .DAT, the
/// phrases and waveform in .EXT, more in .2EX (newer versions).
const ANLZ_FILES: [&str; 3] = ["DAT", "EXT", "2EX"];

/// The beat grid, phrases and waveform of a track, from all its analysis files.
pub(crate) fn load_analysis(dat: &Path) -> Result<Analysis, String> {
    let mut a = anlz::parse(&std::fs::read(dat).map_err(|e| format!("{}: {e}", dat.display()))?)?;
    for ext in &ANLZ_FILES[1..] {
        if let Ok(data) = std::fs::read(dat.with_extension(ext)) {
            if let Ok(more) = anlz::parse(&data) {
                a.merge(more);
            }
        }
    }
    Ok(a.steadied())
}

/// The tempo most of a grid's beats are at (one tempo as a rule: the first beat's).
fn usual_bpm(grid: &[anlz::GridBeat]) -> f32 {
    let mut seconds: Vec<(f32, f32)> = Vec::new();
    for b in grid.iter().filter(|b| b.bpm > 0.0) {
        match seconds.iter_mut().find(|s| s.0 == b.bpm) {
            Some(s) => s.1 += 60.0 / b.bpm,
            None => seconds.push((b.bpm, 60.0 / b.bpm)),
        }
    }
    seconds.into_iter().reduce(|a, b| if b.1 > a.1 { b } else { a }).map_or(0.0, |s| s.0)
}

/// A track's analysis as its DJ app has it: rekordbox's, or what the library
/// has made of the music file with Mixxx's grid. In `dir`: what is kept of the music files.
pub(crate) fn own_analysis(p: &Played, dir: &Path) -> Result<Analysis, String> {
    match (&p.anlz, p.plain) {
        (Some(dat), _) => load_analysis(dat),
        (None, Some(grid)) => music_file(&p.path, None).ok().and_then(|f| crate::library::made_kept(&f, &p.content_id, grid, dir)).map(|m| m.analysis()).ok_or_else(|| "Kickline hasn't read this track yet".into()),
        _ => Err(format!("{} hasn't analysed this track", p.app())),
    }
}

/// The same, with the beats of its stretches at another tempo where
/// they are heard, if the library has gone through its music file for them.
fn analysis_of(p: &Played) -> Result<Analysis, String> {
    let dir = crate::paths::data_dir().join("prints");
    let a = own_analysis(p, &dir)?;
    let named = p.anlz.as_deref().and_then(|dat| std::fs::read(dat).ok()).and_then(|b| anlz::audio_path(&b));
    let kept = music_file(&p.path, named).ok().and_then(|file| crate::library::stretches_kept(&file, &p.content_id, &a.grid, &dir));
    Ok(a.with_stretches(&kept.unwrap_or_default()))
}

/// One analysis file, as the report shows it.
#[derive(Clone, Debug, serde::Serialize)]
pub struct FileInfo {
    pub file: String,
    pub bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<anlz::FileSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// What each of a track's analysis files holds.
fn inspect_files(dat: &Path) -> Vec<FileInfo> {
    ANLZ_FILES
        .iter()
        .map(|ext| {
            let p = dat.with_extension(ext);
            let file = p.file_name().map_or(String::new(), |f| f.to_string_lossy().into_owned());
            match std::fs::read(&p) {
                Ok(data) => match anlz::summarize(&data) {
                    Ok(s) => FileInfo { file, bytes: Some(data.len() as u64), summary: Some(s), error: None },
                    Err(e) => FileInfo { file, bytes: Some(data.len() as u64), summary: None, error: Some(e) },
                },
                Err(e) => FileInfo { file, bytes: None, summary: None, error: Some(e.kind().to_string()) },
            }
        })
        .collect()
}

/// The track's music file: where the library says it is. The analysis file
/// is no help on its own: on a computer's library it says only "?/Title.mp3"
/// (`named`), which completes a library entry that gives just the folder.
pub(crate) fn music_file(library: &str, named: Option<String>) -> Result<PathBuf, String> {
    let named = named.map(PathBuf::from);
    let p = PathBuf::from(library.strip_prefix("file://localhost").unwrap_or(library));
    if p.is_absolute() {
        return Ok(match named.as_deref().and_then(Path::file_name) {
            Some(n) if p.is_dir() => p.join(n),
            _ => p,
        });
    }
    match named.filter(|n| n.is_absolute()) {
        Some(n) => Ok(n),
        None if library.is_empty() => Err("the library doesn't say where the music file is".into()),
        None => Err("no music file on this computer (streamed?)".into()),
    }
}

/// "2026-12-14 07:41:03.123 +00:00" (rekordbox's own format) as seconds since 1970.
pub(crate) fn parse_time(s: &str) -> Option<f64> {
    let s = s.trim();
    let (date, rest) = s.split_once([' ', 'T'])?;
    let mut d = date.split('-').map(|x| x.parse::<i64>().ok());
    let (y, mo, da) = (d.next()??, d.next()??, d.next()??);
    let (time, tz) = match rest.find(['+', '-']) {
        Some(i) => (rest[..i].trim(), Some(rest[i..].trim())),
        None => (rest.trim(), None),
    };
    let mut t = time.split(':');
    let (h, mi) = (t.next()?.parse::<i64>().ok()?, t.next()?.parse::<i64>().ok()?);
    let sec = t.next().map_or(Some(0.0), |x| x.parse::<f64>().ok())?;
    let off = match tz {
        Some(z) => {
            let sign = if z.starts_with('-') { -1 } else { 1 };
            let z = &z[1..];
            let (zh, zm) = z.split_once(':').unwrap_or((z, "0"));
            sign * (zh.parse::<i64>().ok()? * 3600 + zm.parse::<i64>().ok()? * 60)
        }
        None => 0,
    };
    // Days since 1970 (Howard Hinnant's algorithm).
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (mo + if mo > 2 { -3 } else { 9 }) + 2) / 5 + da - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some((days * 86400 + h * 3600 + mi * 60 - off) as f64 + sec)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A loud master: overall loudness is flat, so only the bass shows where
    /// the kicks are (the live report's tracks never matched on loudness).
    /// Kicks alone give the beat; the place needs a change in the track (here
    /// a two-bar break in the kick at 64 s). It finds that place, but one
    /// break in 20 s of kicks isn't enough to be *sure* of it on onsets
    /// alone (other places score nearly as well), so it doesn't claim it.
    #[test]
    fn a_loud_master_matches_on_its_bass() {
        use lumen_core::anlz::{GridBeat, WAVE_RATE};
        let bpm = 175.0f32;
        let secs = 120.0f32;
        let n = (secs * WAVE_RATE) as usize;
        let beat_s = 60.0 / bpm;
        let brk = 64.0f32..64.0 + 8.0 * beat_s;
        let kick = |t: f32| if brk.contains(&t) { 0.0 } else { (-(t % beat_s) * 25.0).exp() };
        let low: Vec<u8> = (0..n).map(|k| (90.0 * kick(k as f32 / WAVE_RATE)) as u8).collect();
        let wave: Vec<u8> = (0..n).map(|k| 28 + (k % 3 == 0) as u8).collect();
        let grid: Vec<GridBeat> = (0..(secs / beat_s) as u32).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm, ms: (b as f32 * beat_s * 1000.0) as u32 }).collect();
        let track = Loaded::new("t1".into(), "Loud".into(), Analysis { grid, phrases: None, wave, low });
        assert!(track.bass.is_some());
        let rate = tracklock::RATE;
        let hear = |start: f32| {
            let level: Vec<f32> = (0..(20.0 * rate) as usize).map(|k| 0.9 + 0.01 * ((k * 7) % 5) as f32).collect();
            let bass: Vec<f32> = (0..(20.0 * rate) as usize).map(|k| 0.05 + kick(start + k as f32 / rate)).collect();
            Heard { curve: tracklock::onsets(&level), bass: tracklock::onsets(&bass), level_env: level, bass_env: bass, at: Instant::now(), tempo: bpm as f64, tracker_tempo: bpm as f64, beat_clear: true, sound: Default::default(), sound_age_s: 0.0, mixed: false }
        };
        // Steady kicks: the beat, but it doesn't claim to know the place.
        let start = 20.0;
        let (lock, tried) = match_heard(None, &hear(start), std::slice::from_ref(&track), None).unwrap();
        let lock = lock.unwrap_or_else(|| panic!("no lock: {tried:?}"));
        let beats_off = (lock.end_s - (start + 20.0 - 1.0 / rate)) / beat_s;
        assert!((beats_off - beats_off.round()).abs() * beat_s < 0.03, "on the beat: {beats_off} beats off");
        assert!(!lock.place_known, "claims a place it can't know: {:?}", lock.fit);
        // The break in the heard stretch: the very place is the best fit.
        let start = 55.0;
        let (lock, tried) = match_heard(None, &hear(start), std::slice::from_ref(&track), None).unwrap();
        let lock = lock.unwrap_or_else(|| panic!("no lock: {tried:?}"));
        let want = start + 20.0 - 1.0 / rate;
        assert!((lock.end_s - want).abs() < 0.06, "{} vs {want}: pitch {} {:?}", lock.end_s, lock.pitch, lock.fit);
        assert!(!lock.place_known || lock.fit.sure_of_place(), "{:?}", lock.fit);
    }

    /// The report carries both sides of the last comparison (what was heard,
    /// and the track's waveforms), so a match can be re-run away from the gig.
    #[test]
    fn the_report_holds_what_the_matcher_compared() {
        use lumen_core::anlz::GridBeat;
        let grid: Vec<GridBeat> = (0..400).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 175.0, ms: (b as f32 * 342.86) as u32 }).collect();
        let wave: Vec<u8> = (0..150 * 120).map(|k| ((k * 13) % 31) as u8).collect();
        let low: Vec<u8> = (0..150 * 120).map(|k| ((k * 7) % 90) as u8).collect();
        let track = Loaded::new("t9".into(), "Hard one".into(), Analysis { grid, phrases: None, wave, low });
        let level: Vec<f32> = (0..1000).map(|k| (k % 17) as f32 / 17.0).collect();
        let bass: Vec<f32> = (0..1000).map(|k| (k % 9) as f32 / 9.0).collect();
        let h = Heard { curve: tracklock::onsets(&level), bass: tracklock::onsets(&bass), level_env: level.clone(), bass_env: bass.clone(), at: Instant::now(), tempo: 175.0, tracker_tempo: 175.0, beat_clear: true, sound: Default::default(), sound_age_s: 0.0, mixed: false };
        let (_, _) = match_heard(None, &h, std::slice::from_ref(&track), None).unwrap();
        let c = compared(&h, &track);
        let j = compared_json(&c, std::slice::from_ref(&track));
        assert_eq!(j["track"], "Hard one");
        assert_eq!(j["band"], "bass");
        assert_eq!(j["heard"]["bass"].as_array().unwrap().len(), 1000);
        assert_eq!(j["heard"]["level"].as_array().unwrap().len(), 1000);
        assert_eq!(j["track_wave"]["low"].as_array().unwrap().len(), 150 * 120);
        assert_eq!(j["track_wave"]["height"].as_array().unwrap().len(), 150 * 120);
        assert_eq!(j["track_grid_ms"].as_array().unwrap().len(), 400);
        assert!(j["rate"].as_f64().unwrap() > 0.0 && j["tempo"].as_f64().unwrap() == 175.0);
    }

    /// A plain 165 BPM track for the lock rules below.
    fn track_165() -> Loaded {
        use lumen_core::anlz::GridBeat;
        let grid: Vec<GridBeat> = (0..800).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 165.0, ms: (b as f32 * 363.64) as u32 }).collect();
        Loaded::new("a".into(), "Atlantis_320k".into(), Analysis { grid, phrases: None, wave: vec![10; 150 * 300], low: Vec::new() })
    }

    fn heard_now(tracker_tempo: f64, beat_clear: bool) -> Heard {
        Heard { curve: vec![0.0; 1000], bass: vec![0.0; 1000], level_env: Vec::new(), bass_env: Vec::new(), at: Instant::now(), tempo: 165.0, tracker_tempo, beat_clear, sound: Default::default(), sound_age_s: 0.0, mixed: false }
    }

    fn fit(score: f32, rival: f32) -> Fit {
        Fit { end_s: 60.0, score, rival_beat: rival, rival_bar: rival, rival_place: rival }
    }

    /// From a live report: in the minute before rekordbox logged the new
    /// track, Kickline "locked" onto the old ones with scores of 0.33-0.58.
    /// Real locks scored 0.65-0.94. A weak match never starts a lock.
    #[test]
    fn a_weak_match_never_starts_a_lock() {
        let t = track_165();
        let h = heard_now(165.0, true);
        for weak in [0.33, 0.38, 0.47, 0.58] {
            assert!(next_lock(None, &t, fit(weak, 0.1), 1.0, &h).is_none(), "locked on {weak}");
        }
        assert!(next_lock(None, &t, fit(0.72, 0.2), 1.0, &h).is_some());
    }

    /// A lock that stops matching while a clear beat plays has lost the music
    /// (a new track): drop it so Kickline's own listening takes over. In a
    /// breakdown (no clear beat) it keeps counting, as before.
    #[test]
    fn a_followed_lock_lets_go_when_the_music_moves_on() {
        let t = track_165();
        let lock = |ago: f32| {
            let at = Instant::now() - Duration::from_secs_f32(ago);
            Lock { track: t.clone(), end_s: 60.0, at, pitch: 1.0, fit: fit(0.8, 0.2), bar_known: true, place_known: true, confirmed: at, by_sound: false, from_deck: false, kicks: Default::default() }
        };
        assert!(still_held(&lock(3.0), &heard_now(165.0, true)), "recently confirmed");
        assert!(!still_held(&lock(10.0), &heard_now(165.0, true)), "10 s of clear beat without a match");
        assert!(still_held(&lock(10.0), &heard_now(165.0, false)), "a breakdown keeps counting");
        assert!(!still_held(&lock(40.0), &heard_now(165.0, false)), "but not for ever");
        // The beat tracker hears another tempo: a new track, let go at once.
        assert!(!still_held(&lock(1.0), &heard_now(180.0, true)));
        assert!(still_held(&lock(1.0), &heard_now(166.0, true)), "within the pitch wobble");
        assert!(still_held(&lock(1.0), &heard_now(82.5, true)), "half time is the same beat");
        // Following: a weak match carries on counting but doesn't confirm.
        let l = next_lock(Some(&lock(3.0)), &t, fit(0.3, 0.05), 1.0, &heard_now(165.0, true)).unwrap();
        assert!(l.confirmed.elapsed().as_secs_f32() > 2.5, "confirmed by a weak match");
        let l = next_lock(Some(&lock(3.0)), &t, fit(0.7, 0.2), 1.0, &heard_now(165.0, true)).unwrap();
        assert!(l.confirmed.elapsed().as_secs_f32() < 0.5);
    }

    fn heard_sound(h: &mut Heard, pictures: u64) {
        for _ in 0..pictures {
            h.sound.push(&[0; lumen_audio::SPECTRUM_BANDS]);
        }
    }

    fn by_sound(id: &str, end_s: f32, speed: f32, mark: u64) -> Recognised {
        Recognised { id: id.into(), found: lumen_audio::soundprint::Found { end_s, speed, score: 0.7, rival: 0.2 }, mark, how: Default::default(), from: 0, borne_out: 0 }
    }

    /// The track and the place the sound gives are the lock, sure of the
    /// place, with no beat to go by at all (a breakdown).
    #[test]
    fn a_track_recognised_by_its_sound_is_the_lock_at_the_place_the_sound_gives() {
        let t = track_165();
        let mut h = heard_now(165.0, false);
        heard_sound(&mut h, 500);
        h.sound_age_s = 0.02;
        // Found at 100 s at picture 450: 50 pictures (2 s) and 0.02 s ago, played 2% fast.
        let r = by_sound("a", 100.0, 1.02, 450);
        let (lock, tried) = match_heard(None, &h, std::slice::from_ref(&t), Some(&r)).unwrap();
        let l = lock.expect("a lock");
        assert!((l.end_s - (100.0 + 2.02 * 1.02)).abs() < 0.01, "{}", l.end_s);
        assert!((l.pitch - 1.02).abs() < 1e-6);
        assert!(l.place_known && l.bar_known && l.by_sound);
        assert!(l.confirmed.elapsed().as_secs_f32() < 0.5);
        assert_eq!(tried.map(|t| t.0), Some("Atlantis_320k".to_string()));
    }

    /// From the set recorded at 9:37 on 25 December 2026: Bella Ciao came in
    /// at 0.95 of its speed, matched to the track before, and over ten seconds
    /// the deck slid back to its own 158 BPM. The sound was followed all the
    /// way, but the lights went on at 150 for nineteen seconds: the lock kept
    /// its first speed until there was a kick to measure it by.
    #[test]
    fn a_lock_does_not_keep_a_speed_the_sound_says_is_wrong() {
        let t = track_165();
        let mut h = heard_now(165.0, false);
        heard_sound(&mut h, 500);
        let now = Instant::now();
        let at = |pitch: f32| Lock { track: t.clone(), end_s: 100.0, at: now, pitch, fit: fit(0.8, 0.2), bar_known: true, place_known: true, confirmed: now, by_sound: true, from_deck: false, kicks: Default::default() };
        let next = |pitch: f32, says: f32| match_heard(Some(&at(pitch)), &h, std::slice::from_ref(&t), Some(&by_sound("a", 100.0, says, 500))).unwrap().0.unwrap().pitch;
        assert_eq!(next(0.95, 1.0), 1.0);
        // Within the hundredth the sound is good to, the lock's own is the finer.
        assert_eq!(next(1.004, 1.0), 1.004);
        assert_eq!(next(0.992, 1.0), 0.992);
    }

    /// From a mix of two of the DJ's tracks: in a stretch with no kick of its
    /// own, with the next one coming in over it, the sound was found at 1.02 and the
    /// lights went to 153 BPM. A track that has long settled at its own speed keeps
    /// it for as long as it is found where that leads.
    #[test]
    fn a_settled_track_keeps_its_own_speed_where_that_leads() {
        let t = track_165();
        let mut h = heard_now(165.0, false);
        heard_sound(&mut h, 500);
        let now = Instant::now();
        let next = |times: u32, says: f32, found_at: f32| {
            let kicks = Kicks { times, ..Default::default() };
            let l = Lock { track: t.clone(), end_s: 100.0, at: now, pitch: 1.0, fit: fit(0.8, 0.2), bar_known: true, place_known: true, confirmed: now, by_sound: true, from_deck: false, kicks };
            match_heard(Some(&l), &h, std::slice::from_ref(&t), Some(&by_sound("a", found_at, says, 500))).unwrap().0.unwrap().pitch
        };
        assert_eq!(next(60, 1.02, 100.04), 1.0, "where it should be");
        assert_eq!(next(60, 1.02, 100.09), 1.02, "it has moved on: the deck was sped up");
        assert_eq!(next(3, 1.02, 100.04), 1.02, "just come in, it may be on its way");
    }

    /// From a set on 25 December: for two seconds the lights were 13 s back in
    /// the track, eight bars exactly, and in another part: the same bars come
    /// twice in it. The sound fitted where the track had been all along just as
    /// well. A leap to a place that fits better (a hot cue) is followed at once.
    #[test]
    fn a_leap_to_the_same_bars_elsewhere_is_not_followed() {
        let row = |k: usize| -> [u8; lumen_audio::SPECTRUM_BANDS] { std::array::from_fn(|b| (((k * 7919 + b * 104_729) as u32).wrapping_mul(2_654_435_761) >> 24) as u8) };
        // Its bars from 100 s on are those from 87 s on, again.
        let file: Vec<_> = (0..4000).map(|k| row(if (2500..2825).contains(&k) { k - 325 } else { k })).collect();
        let t = track_165();
        let _ = t.fine.set(Arc::new(Picture::from_pictures(&file, 0.0)));
        let next = |playing_at: usize, said_s: f32| {
            let mut h = heard_now(165.0, false);
            (playing_at - 300..=playing_at).for_each(|k| h.sound.push(&file[k]));
            let l = Lock { track: t.clone(), end_s: 108.0, at: h.at, pitch: 1.0, fit: fit(0.8, 0.2), bar_known: true, place_known: true, confirmed: h.at, by_sound: true, from_deck: false, kicks: Default::default() };
            let (l, _) = match_heard(Some(&l), &h, std::slice::from_ref(&t), Some(&by_sound("a", said_s, 1.0, 301))).unwrap();
            l.unwrap()
        };
        let l = next(2700, 95.0);
        assert!((l.end_s - 108.0).abs() < 0.1 && l.kicks.stood, "it plays on: {}", l.end_s);
        let l = next(1250, 50.0);
        assert!((l.end_s - 50.0).abs() < 0.1 && !l.kicks.stood, "the DJ leapt: {}", l.end_s);
    }

    /// From a set on 26 December: L'amour Toujours was lost under I Like It
    /// Harder, and for four seconds there was no track and the lights went at
    /// 140 BPM by ear. It plays on until the next has a name: for five
    /// seconds, up to where its sound stops, and only out of a mix.
    #[test]
    fn a_track_lost_in_a_mix_plays_on_until_the_next_has_a_name() {
        let t = track_165();
        let ago = |s: f32| Instant::now().checked_sub(Duration::from_secs_f32(s)).unwrap();
        let after = |lost_for: f32, mixed: bool, end_s: f32| {
            let at = ago(lost_for);
            let kicks = Kicks { mixed, ..Default::default() };
            let l = Lock { track: t.clone(), end_s, at, pitch: 1.0, fit: fit(0.8, 0.2), bar_known: true, place_known: true, confirmed: at, by_sound: true, from_deck: false, kicks };
            let _ = t.print.set(Arc::new(Print::from_pictures(&[[0u8; lumen_audio::SPECTRUM_BANDS]; 200], 0.0)));
            match_heard(Some(&l), &heard_now(140.0, true), std::slice::from_ref(&t), None).and_then(|m| m.0)
        };
        let l = after(4.0, true, 50.0).expect("still that track");
        assert!((l.end_s - 54.0).abs() < 0.1 && l.pitch == 1.0, "{} at {}", l.end_s, l.pitch);
        assert!(after(6.0, true, 50.0).is_none(), "not for good");
        assert!(after(2.0, false, 50.0).is_none(), "a cut to another track: that one is looked for");
        assert!(after(2.0, true, t.sound_ends_s() - 1.0).is_none(), "it has run out");
        // Found again meanwhile, it isn't the next one.
        let next = |end_s: f32| Lock { end_s, ..l.clone() };
        assert!(is_itself(&l, &next(54.3)) && !is_itself(&l, &next(20.0)));
    }

    /// In one run of three through that mix the tempo still went to 153: three
    /// seconds without a kick, and the track counted as one just come in, its
    /// speed free to go anywhere. What it has settled to it keeps; another track starts afresh.
    #[test]
    fn a_stretch_without_kicks_does_not_unsettle_a_track() {
        let t = track_165();
        let mut h = heard_now(165.0, false);
        heard_sound(&mut h, 500);
        let now = Instant::now();
        let kicks = Kicks { times: 60, last: now.checked_sub(Duration::from_secs(5)), ..Default::default() };
        let l = Lock { track: t.clone(), end_s: 100.0, at: now, pitch: 1.0, fit: fit(0.8, 0.2), bar_known: true, place_known: true, confirmed: now, by_sound: true, from_deck: false, kicks };
        let next = |found_at: f32| match_heard(Some(&l), &h, std::slice::from_ref(&t), Some(&by_sound("a", found_at, 1.0, 500))).unwrap().0.unwrap();
        let on = next(100.03);
        assert_eq!((on.kicks.times, on.end_s), (60, 100.03), "settled still, at the place the sound gives");
        assert_eq!(next(130.0).kicks.times, 0, "somewhere else in it: afresh");
    }

    /// From a set on the rig: with the new track playing, the beat matcher
    /// kept going back to the track before it (149 s of fifteen minutes).
    /// The track the sound names is the lock, whatever the beat matcher was following.
    #[test]
    fn the_sound_names_the_track_whatever_the_beat_matcher_was_following() {
        let (a, mut b) = (track_165(), track_165());
        b.content_id = "b".into();
        b.label = "The one before".into();
        let mut h = heard_now(165.0, true);
        heard_sound(&mut h, 500);
        let now = Instant::now();
        let following = Lock { track: b.clone(), end_s: 60.0, at: now, pitch: 1.0, fit: fit(0.8, 0.2), bar_known: true, place_known: true, confirmed: now, by_sound: false, from_deck: false, kicks: Default::default() };
        let (lock, _) = match_heard(Some(&following), &h, &[b, a], Some(&by_sound("a", 100.0, 1.0, 500))).unwrap();
        let l = lock.expect("a lock");
        assert_eq!(l.track.content_id, "a");
        assert!((l.end_s - 100.0).abs() < 0.01 && l.by_sound);
    }

    /// What the window says of a lock: how sure, and that it was by the sound.
    #[test]
    fn a_lock_says_how_it_was_found() {
        let (track, hear, _) = kicked_track();
        let mut h = hear(30.0);
        let by_beat = match_heard(None, &h, std::slice::from_ref(&track), None).unwrap().0.unwrap();
        assert_eq!(by_beat.words(), by_beat.level());
        heard_sound(&mut h, 500);
        let l = match_heard(None, &h, std::slice::from_ref(&track), Some(&by_sound("t1", 49.98, 1.0, 500))).unwrap().0.unwrap();
        assert_eq!(l.words(), "place, by its sound");
    }

    /// A look is made as soon as a new window of sound is ready, not up to two
    /// seconds after; with no sound coming in, every two and a half seconds.
    #[test]
    fn a_look_waits_for_the_next_window_and_no_longer() {
        let status = Arc::new(Mutex::new(Status::default()));
        let with = |pictures: u64| {
            let mut h = heard_now(165.0, true);
            heard_sound(&mut h, pictures);
            status.lock().unwrap().heard = Some(h);
        };
        with(149);
        let (s, from) = (status.clone(), Instant::now());
        let waiting = std::thread::spawn(move || {
            until_the_next_window(&s, 149, 50, Duration::from_millis(5000));
            from.elapsed()
        });
        std::thread::sleep(Duration::from_millis(800));
        with(151);
        let waited = waiting.join().unwrap();
        assert!((Duration::from_millis(790)..Duration::from_millis(2500)).contains(&waited), "{waited:?}");
        // Nothing new: only so long.
        let from = Instant::now();
        until_the_next_window(&status, 151, 50, Duration::from_millis(700));
        assert!(from.elapsed() < Duration::from_millis(2000), "{:?}", from.elapsed());
    }

    /// Played from Mixxx after a set in rekordbox: the newest is what Mixxx
    /// shows. (Scrap Attack, from the day before, was "now playing" all through
    /// the Mixxx sets of 26 December.) A track in both libraries is rekordbox's.
    #[test]
    fn what_played_last_is_the_newest_of_rekordboxs_history_and_mixxxs() {
        let p = |id: &str, at: f64| Played { content_id: id.into(), title: id.into(), added_unix: Some(at), ..Default::default() };
        let mut l = crate::library::Library::default();
        l.tracks.insert("7".into(), Played { genre: "Hardstyle".into(), ..p("7", 0.0) });
        l.same.insert("mixxx1".into(), "7".into());
        let all = newest_of_both(vec![p("5", 100.0), p("4", 50.0)], vec![p("mixxx1", 300.0), p("mixxx2", 75.0)], &Mutex::new(l), 3);
        assert_eq!(all.iter().map(|t| (t.content_id.as_str(), t.played_in())).collect::<Vec<_>>(), [("7", "Mixxx"), ("5", "rekordbox"), ("mixxx2", "Mixxx")]);
        assert_eq!((all[0].genre.as_str(), all[0].added_unix), ("Hardstyle", Some(300.0)));
    }

    /// The window says which track the lock is on: the one rekordbox shows,
    /// the one before it, or one rekordbox hasn't logged yet.
    #[test]
    fn the_window_names_the_track_the_lock_is_on() {
        let played = |id: &str, title: &str| Played { content_id: id.into(), title: title.into(), ..Default::default() };
        let recent = [played("n", "Newest"), played("o", "The one before")];
        let lock = |id: &str, label: &str, by_sound: bool| {
            let mut t = track_165();
            t.content_id = id.into();
            t.label = label.into();
            let now = Instant::now();
            Lock { track: t, end_s: 60.0, at: now, pitch: 1.0, fit: fit(0.8, 0.2), bar_known: true, place_known: true, confirmed: now, by_sound, from_deck: false, kicks: Default::default() }
        };
        assert_eq!(lock("n", "Newest", true).on_which(&recent), "locked to this track (place, by its sound)");
        assert_eq!(lock("o", "The one before", false).on_which(&recent), "locked to the other deck (place)");
        assert_eq!(lock("x", "Coming in", true).on_which(&recent), "locked to Coming in, which rekordbox hasn't logged yet (place, by its sound)");
    }

    /// With a clear beat, the beat matcher sets the place to the beat: the
    /// sound says where to within a picture, the kicks to within a hundredth.
    #[test]
    fn the_beat_matcher_puts_the_sounds_place_on_the_beat() {
        let (track, hear, beat_s) = kicked_track();
        let start = 30.0;
        let mut h = hear(start);
        heard_sound(&mut h, 500);
        let truth = start + 20.0 - 1.0 / tracklock::RATE;
        // The sound is 0.05 s out; and a whole beat out stays a beat out (the sound names the beat).
        for (said, want) in [(truth + 0.05, truth), (truth + beat_s, truth + beat_s)] {
            let (lock, _) = match_heard(None, &h, std::slice::from_ref(&track), Some(&by_sound("t1", said, 1.0, 500))).unwrap();
            let l = lock.expect("a lock");
            assert!((l.end_s - want).abs() < 0.02, "{} for {want}", l.end_s);
            assert!(l.place_known && l.by_sound);
        }
    }

    /// A track with a sound print is locked by its sound or not at all: its
    /// beat alone is what locked onto the wrong track.
    #[test]
    fn a_track_with_a_sound_print_is_not_locked_by_its_beat_alone() {
        let (track, hear, _) = kicked_track();
        let h = hear(30.0);
        assert!(match_heard(None, &h, std::slice::from_ref(&track), None).unwrap().0.is_some(), "no print: the beat matcher as before");
        let _ = track.print.set(Arc::new(Print::default()));
        assert!(match_heard(None, &h, std::slice::from_ref(&track), None).unwrap().0.is_none(), "locked by the beat alone");
        // Nor is a lock already held carried on, once the print is there and the sound doesn't know the track.
        let now = Instant::now();
        let held = Lock { track: track.clone(), end_s: 49.98, at: now, pitch: 1.0, fit: fit(0.8, 0.2), bar_known: true, place_known: false, confirmed: now, by_sound: false, from_deck: false, kicks: Default::default() };
        assert!(match_heard(Some(&held), &h, std::slice::from_ref(&track), None).unwrap().0.is_none());
    }

    /// A 175 BPM track that is all kick, and what is heard of it from a place on (20 s).
    #[allow(clippy::type_complexity)]
    fn kicked_track() -> (Loaded, Box<dyn Fn(f32) -> Heard>, f32) {
        use lumen_core::anlz::{GridBeat, WAVE_RATE};
        let bpm = 175.0f32;
        let secs = 120.0f32;
        let n = (secs * WAVE_RATE) as usize;
        let beat_s = 60.0 / bpm;
        let kick = move |t: f32| (-(t % beat_s) * 25.0).exp();
        let low: Vec<u8> = (0..n).map(|k| (90.0 * kick(k as f32 / WAVE_RATE)) as u8).collect();
        let wave: Vec<u8> = (0..n).map(|k| 28 + (k % 3 == 0) as u8).collect();
        let grid: Vec<GridBeat> = (0..(secs / beat_s) as u32).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm, ms: (b as f32 * beat_s * 1000.0) as u32 }).collect();
        let track = Loaded::new("t1".into(), "Loud".into(), Analysis { grid, phrases: None, wave, low });
        let rate = tracklock::RATE;
        let hear = move |start: f32| {
            let level: Vec<f32> = (0..(20.0 * rate) as usize).map(|k| 0.9 + 0.01 * ((k * 7) % 5) as f32).collect();
            let bass: Vec<f32> = (0..(20.0 * rate) as usize).map(|k| 0.05 + kick(start + k as f32 / rate)).collect();
            Heard { curve: tracklock::onsets(&level), bass: tracklock::onsets(&bass), level_env: level, bass_env: bass, at: Instant::now(), tempo: bpm as f64, tracker_tempo: bpm as f64, beat_clear: true, sound: Default::default(), sound_age_s: 0.0, mixed: false }
        };
        (track, Box::new(hear), beat_s)
    }

    /// The speed to start searching from: the beat tracker's own tempo when
    /// it hears a clear beat, not the lights' (which a wrong lock could set).
    #[test]
    fn a_fresh_search_starts_from_the_tempo_heard() {
        let mut h = heard_now(180.0, true);
        h.tempo = 165.0;
        assert_eq!(search_tempo(&h), 180.0);
        h.beat_clear = false;
        assert_eq!(search_tempo(&h), 165.0);
    }

    #[test]
    fn the_library_key_unscrambles() {
        let k = db_key().unwrap();
        assert_eq!(k.len(), 64);
        assert!(k.starts_with("402fd"), "doesn't look like rekordbox's key");
        assert!(k.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn base85_matches_python() {
        // base64.b85encode(b"hello world") == b"Xk~0{Zy<MXa%^M"
        assert_eq!(b85decode(b"Xk~0{Zy<MXa%^M").unwrap(), b"hello world");
        assert_eq!(b85decode(b"").unwrap(), b"");
    }

    #[test]
    fn finds_the_library_path_in_options() {
        let t = r#"{"options": [["db-path", "/Users/a/Library/Pioneer/rekordbox/master.db"], ["dp", "x"]]}"#;
        assert_eq!(db_path_from_options(t), Some(PathBuf::from("/Users/a/Library/Pioneer/rekordbox/master.db")));
        let t = r#"{"options": [["dp", "x"], ["db-path", "C:\\rb\\master.db"]]}"#;
        assert_eq!(db_path_from_options(t), Some(PathBuf::from("C:\\rb\\master.db")));
        assert_eq!(db_path_from_options("{}"), None);
        assert_eq!(db_path_from_options("nonsense"), None);
    }

    #[test]
    fn reads_rekordboxs_time_stamps() {
        assert_eq!(parse_time("1970-01-01 00:00:00.000 +00:00"), Some(0.0));
        assert_eq!(parse_time("2026-12-14 07:41:03.500 +00:00"), Some(1797234063.5));
        // The same moment written in Sydney time.
        assert_eq!(parse_time("2026-12-14 18:41:03.500 +11:00"), Some(1797234063.5));
        assert_eq!(parse_time("2026-12-14 07:41:03"), Some(1797234063.0));
        assert_eq!(parse_time("yesterday"), None);
    }

    /// A library written with the key, read back the way Kickline reads rekordbox's.
    /// From a recorded set where no track's file was measured: a computer
    /// library's analysis files name the music only as "?/Title.mp3". Where
    /// it is comes from the library.
    #[test]
    fn the_music_file_comes_from_the_library_not_the_analysis() {
        let dir = std::env::temp_dir().join(format!("kickline-music-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let song = dir.join("Atlantis_320k.mp3");
        std::fs::write(&song, b"x").unwrap();
        let named = Some("?/Atlantis_320k.mp3".to_string());
        assert_eq!(music_file(song.to_str().unwrap(), named.clone()).unwrap(), song);
        assert_eq!(music_file(dir.to_str().unwrap(), named.clone()).unwrap(), song, "the folder alone, with the name from the analysis");
        assert!(music_file("", named).is_err(), "a name says nothing of where it is");
        assert_eq!(music_file("", Some(song.to_str().unwrap().into())).unwrap(), song, "a full path in the analysis will do");
        assert!(music_file("soundcloud:tracks:123", None).unwrap_err().contains("streamed"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_the_newest_history_from_an_encrypted_library() {
        let dir = std::env::temp_dir().join(format!("kickline-rb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("share/PIONEER/USBANLZ/abc")).unwrap();
        let db = dir.join("master.db");
        {
            let c = rusqlite::Connection::open(&db).unwrap();
            c.execute_batch(&format!(
                "PRAGMA key = '{}';
                 CREATE TABLE djmdContent (ID TEXT, Title TEXT, ArtistID TEXT, BPM INTEGER, Length INTEGER, AnalysisDataPath TEXT, GenreID TEXT, FolderPath TEXT);
                 CREATE TABLE djmdArtist (ID TEXT, Name TEXT);
                 CREATE TABLE djmdGenre (ID TEXT, Name TEXT);
                 INSERT INTO djmdGenre VALUES ('g1', 'Hardstyle');
                 CREATE TABLE djmdSongHistory (ID TEXT, ContentID TEXT, created_at DATETIME);
                 INSERT INTO djmdArtist VALUES ('a1', 'Sub Focus');
                 INSERT INTO djmdContent VALUES ('c1', 'Older', 'a1', 17400, 300, '', NULL, NULL);
                 INSERT INTO djmdContent VALUES ('c2', 'Newer', 'a1', 17450, 280, '/PIONEER/USBANLZ/abc/ANLZ0000.DAT', 'g1', '/Users/dj/Music/Hard/Newer.mp3');
                 INSERT INTO djmdSongHistory VALUES ('h1', 'c1', '2026-12-14 07:40:00.000 +00:00');
                 INSERT INTO djmdSongHistory VALUES ('h2', 'c2', '2026-12-14 07:44:10.000 +00:00');",
                db_key().unwrap()
            ))
            .unwrap();
        }
        let r = read_history(&db, 5).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].label(), "Sub Focus – Newer");
        assert_eq!(r[0].bpm, 174.5);
        assert_eq!((r[0].genre.as_str(), r[1].genre.as_str()), ("Hardstyle", ""));
        assert_eq!(r[0].anlz.as_deref(), Some(dir.join("share/PIONEER/USBANLZ/abc/ANLZ0000.DAT").as_path()));
        assert!(r[0].added_unix.is_some());
        assert_eq!((r[0].path.as_str(), r[1].path.as_str()), ("/Users/dj/Music/Hard/Newer.mp3", ""));
        assert_eq!(r[1].anlz, None);
        {
            // rekordbox's own samples are in its library too: they are left out of it here.
            let c = rusqlite::Connection::open(&db).unwrap();
            c.execute_batch(&format!(
                "PRAGMA key = '{}';
                 INSERT INTO djmdArtist VALUES ('a2', 'rekordbox');
                 INSERT INTO djmdContent VALUES ('s1', 'House 3', 'a2', 12800, 8, '', NULL, 'C:/Users/dj/Music/somewhere/HOUSE_3.wav');
                 INSERT INTO djmdContent VALUES ('s2', 'NOISE', NULL, 0, 3, '', NULL, 'C:\\Users\\dj\\Music\\rekordbox\\Sampler\\OSC_SAMPLER\\NOISE.wav');",
                db_key().unwrap()
            ))
            .unwrap();
        }
        // The whole library, the track added last first, and how many there are in all.
        let (all, total) = read_library(&db, 10).unwrap();
        assert_eq!(total, 2);
        assert_eq!(all.iter().map(|t| t.content_id.as_str()).collect::<Vec<_>>(), ["c2", "c1"]);
        assert_eq!((all[0].label(), all[0].bpm, all[0].path.as_str()), ("Sub Focus – Newer".to_string(), 174.5, "/Users/dj/Music/Hard/Newer.mp3"));
        assert_eq!(all[0].anlz.as_deref(), Some(dir.join("share/PIONEER/USBANLZ/abc/ANLZ0000.DAT").as_path()));
        let (some, total) = read_library(&db, 1).unwrap();
        assert_eq!((some.len(), some[0].content_id.as_str(), total), (1, "c2", 2));
        // Without the key it can't be read at all.
        let plain = rusqlite::Connection::open(&db).unwrap();
        assert!(plain.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0)).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
