//! Recording a whole set, so it can be replayed and tuned away from the gig.
//!
//! Everything the lights decided from, tick by tick: what the analyser heard
//! (bands, hits), the clock, the song part Kickline chose and your marks of
//! the real one (keys 1 to 5), the track lock's place, whether that place was
//! believed, and the part the track's own parts gave there. Alongside: the
//! tracks rekordbox played (beat grid, phrases, waveforms), every look, track
//! and lock change, and a copy of the stage so the lights can be redrawn.
//! The music itself is not saved.
//!
//! The file is gzipped JSON lines, written as it goes by a thread of its own
//! (a long set doesn't fill memory, and a crash leaves what was written):
//!
//! - the first line is the header (`kickline_set`, the frame field names,
//!   the project and settings);
//! - `{"f":[...]}` a frame, in the header's field order;
//! - `{"e":"track"|"look"|"lock"|"style"|"alert", "t":…, …}` an event (a look
//!   says `why` it came: `Director::why`, or "colours" when only those changed);
//! - `{"e":"press", "what":"skip"|"hold"|"hold released"|"scene"|"never use"|…}`
//!   what the user pressed, what it was `on`, and the look showing at the time;
//! - `{"e":"freeze", "s":1.33, "held_up_by":"the window"|"the controllers"|"the lights' own work"|"the computer"}`
//!   the lights stood still that long, and why;
//! - `{"track":{…}}` a track's analysis, the first time it's loaded;
//! - `{"trackmap":{…}}` Kickline's own measurements of a track's music file, per beat of its grid;
//! - `{"s":"…","t":…}` a picture of the whole spectrum at that time, every
//!   other frame: two hex digits a band (the header's "spectrum" says how to read them).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::time::Instant;

pub const FORMAT: u32 = 2;

/// The frame fields, in order. `-1` stands for "not known".
pub const FIELDS: &[&str] = &[
    "t", "beat", "tempo", "clock", "steady", "bar_pos", "link_peers", "section", "mark", "lock_pos_s", "lock_pitch", "lock_level",
    // values: Level Sub Bass LowMid HighMid High Kick Snare HiHat Beat Bar
    "v_level", "v_sub", "v_bass", "v_lowmid", "v_highmid", "v_high", "v_kick", "v_snare", "v_hihat", "v_beat", "v_bar",
    // raw loudness before auto-levelling
    "raw_level", "raw_sub", "raw_bass", "raw_lowmid", "raw_highmid", "raw_high",
    // running hit counters
    "hits_kick", "hits_snare", "hits_hihat", "hits_beat", "hits_bar",
    // whether the place the lock claims was believed (1) or not (0), and the
    // part the track's own parts gave while they were followed (0 none, 1 to 5 as "section")
    "place_ok", "part_by_track",
];

/// Longest set kept: 4 hours.
pub const MAX_S: f64 = 4.0 * 3600.0;

/// Things that happen, written every time. The rest are how things stand,
/// and are written when they change. (Mixxx's decks were taken for the first
/// kind, and written down four times a second for a whole set.)
const ALWAYS: [&str; 6] = ["press", "freeze", "alert", "impact", "measure", "print"];

/// A recording in progress.
pub struct SetRecorder {
    tx: Sender<Line>,
    writer: Option<std::thread::JoinHandle<Result<(), String>>>,
    pub path: PathBuf,
    pub started: Instant,
    /// The DJ's mark of the part playing now (0 none, 1-5 as `Section::ALL`).
    pub mark: u8,
    pub frames: u64,
    /// What was last written of each kind of event, so each change is written once.
    last: std::collections::HashMap<String, String>,
    /// `Director::picked` at the last look written.
    pub looks_seen: u32,
    tracks_written: Vec<String>,
    maps_written: Vec<String>,
    measured_written: Vec<String>,
    printed_written: Vec<String>,
    /// What the DJ has said of each track's parts, as last written.
    put_right: std::collections::HashMap<String, Vec<lumen_core::trackparts::Mine>>,
}

enum Line {
    Text(String),
    End,
}

impl SetRecorder {
    /// Start writing to `path`. `header` is the project and settings to keep.
    pub fn start(path: PathBuf, header: serde_json::Value) -> Result<Self, String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let file = std::fs::File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let (tx, rx) = channel::<Line>();
        let writer = std::thread::Builder::new()
            .name("kickline-set-recorder".into())
            .spawn(move || -> Result<(), String> {
                let mut gz = flate2::write::GzEncoder::new(std::io::BufWriter::new(file), flate2::Compression::fast());
                let mut flushed = Instant::now();
                for line in rx {
                    match line {
                        Line::Text(s) => {
                            gz.write_all(s.as_bytes()).map_err(|e| e.to_string())?;
                            gz.write_all(b"\n").map_err(|e| e.to_string())?;
                            // Now and then make what's written readable (a crash keeps it).
                            if flushed.elapsed().as_secs() >= 5 {
                                gz.flush().map_err(|e| e.to_string())?;
                                flushed = Instant::now();
                            }
                        }
                        Line::End => break,
                    }
                }
                gz.finish().and_then(|mut w| w.flush()).map_err(|e| e.to_string())
            })
            .map_err(|e| e.to_string())?;
        let mut head = header;
        head["kickline_set"] = FORMAT.into();
        head["fields"] = serde_json::json!(FIELDS);
        let _ = tx.send(Line::Text(head.to_string()));
        Ok(SetRecorder {
            tx,
            writer: Some(writer),
            path,
            started: Instant::now(),
            mark: 0,
            frames: 0,
            last: Default::default(),
            looks_seen: u32::MAX,
            tracks_written: Vec::new(),
            maps_written: Vec::new(),
            measured_written: Vec::new(),
            printed_written: Vec::new(), put_right: Default::default(),
        })
    }

    pub fn seconds(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    pub fn full(&self) -> bool {
        self.seconds() > MAX_S
    }

    fn send(&self, v: serde_json::Value) {
        let _ = self.tx.send(Line::Text(v.to_string()));
    }

    /// One frame, in `FIELDS` order.
    pub fn frame(&mut self, values: &[f64]) {
        debug_assert_eq!(values.len(), FIELDS.len());
        let nums: Vec<serde_json::Value> = values.iter().map(|v| round(*v)).collect();
        self.send(serde_json::json!({ "f": nums }));
        self.frames += 1;
    }

    /// A picture of the spectrum (a value per band) at the time of the frame just written.
    pub fn spectrum(&mut self, bands: &[u8]) {
        let hex: String = bands.iter().map(|b| format!("{b:02x}")).collect();
        self.send(serde_json::json!({ "s": hex, "t": round(self.seconds()) }));
    }

    /// An event, if it changed since the last one of its kind (`key` decides
    /// "changed"). Whether it was written.
    pub fn event(&mut self, kind: &str, key: &str, mut data: serde_json::Value) -> bool {
        let t = self.seconds();
        if ALWAYS.contains(&kind) {
            data["e"] = kind.into();
            data["t"] = round(t);
            self.send(data);
            return true;
        }
        let last = self.last.entry(kind.to_string()).or_default();
        if last == key {
            return false;
        }
        *last = key.to_string();
        data["e"] = kind.into();
        data["t"] = round(t);
        self.send(data);
        true
    }

    /// A track's analysis, once per track.
    /// Kickline's own beat-by-beat measurements of a track's music file, once
    /// they are ready (written once a track). Not where the file is.
    pub fn trackmap(&mut self, content_id: &str, m: &lumen_audio::trackmap::TrackMap) {
        if self.maps_written.iter().any(|c| c == content_id) {
            return;
        }
        self.maps_written.push(content_id.to_string());
        let nums = |v: &[f32]| v.iter().map(|x| round(*x as f64)).collect::<Vec<_>>();
        let low_q: Vec<f32> = m.low_q.iter().flatten().copied().collect();
        self.send(serde_json::json!({ "trackmap": {
            "content_id": content_id, "offset_s": round(m.offset_s as f64),
            "kick": nums(&m.kick), "bass": nums(&m.bass), "low_q": nums(&low_q), "mid": nums(&m.mid), "high": nums(&m.high), "level": nums(&m.level),
        }}));
    }

    /// How measuring a track's music file came out, once a track.
    pub fn measured(&mut self, content_id: &str, status: &str) {
        if self.measured_written.iter().any(|c| c == content_id) {
            return;
        }
        self.measured_written.push(content_id.to_string());
        self.event("measure", "", serde_json::json!({ "content_id": content_id, "status": status }));
    }

    /// What the DJ has said of a track's parts (`my_parts`), each time it changes.
    pub fn put_right(&mut self, content_id: &str, mine: Vec<lumen_core::trackparts::Mine>) {
        let before = self.put_right.get(content_id);
        if before == Some(&mine) || before.is_none() && mine.is_empty() {
            return;
        }
        self.event("put_right", "", serde_json::json!({ "content_id": content_id, "parts": mine }));
        self.put_right.insert(content_id.to_string(), mine);
    }

    /// That a track's sound print was made (what it is recognised by), once a track.
    pub fn printed(&mut self, content_id: &str) {
        if self.printed_written.iter().any(|c| c == content_id) {
            return;
        }
        self.printed_written.push(content_id.to_string());
        self.event("print", "", serde_json::json!({ "content_id": content_id }));
    }

    pub fn track(&mut self, content_id: &str, title: &str, a: &lumen_core::anlz::Analysis) {
        if self.tracks_written.iter().any(|c| c == content_id) {
            return;
        }
        self.tracks_written.push(content_id.to_string());
        let grid: Vec<_> = a.grid.iter().map(|b| serde_json::json!([b.ms, b.in_bar, b.bpm])).collect();
        let phrases = a.phrases.as_ref().map(|p| {
            serde_json::json!({
                "mood": format!("{:?}", p.mood),
                "end_beat": p.end_beat,
                "list": p.list.iter().map(|ph| serde_json::json!([ph.beat, format!("{:?}", ph.kind), ph.kind.section().name(), ph.fill_from])).collect::<Vec<_>>(),
            })
        });
        self.send(serde_json::json!({ "track": {
            "content_id": content_id, "title": title, "wave_rate": lumen_core::anlz::WAVE_RATE,
            "grid": grid, "phrases": phrases, "wave": a.wave, "low": a.low,
        }}));
    }

    /// Stop: write the last lines and close the file. Returns where it is.
    pub fn finish(mut self) -> Result<PathBuf, String> {
        let _ = self.tx.send(Line::End);
        match self.writer.take().map(|w| w.join()) {
            Some(Ok(r)) => r.map(|_| self.path.clone()),
            Some(Err(_)) => Err("the recorder stopped unexpectedly".into()),
            None => Ok(self.path.clone()),
        }
    }
}

impl Drop for SetRecorder {
    fn drop(&mut self) {
        let _ = self.tx.send(Line::End);
        if let Some(w) = self.writer.take() {
            let _ = w.join();
        }
    }
}

/// Fewer digits keep the file small: 4 decimals is plenty for everything here.
fn round(v: f64) -> serde_json::Value {
    if !v.is_finite() {
        return serde_json::Value::from(-1);
    }
    let r = (v * 10000.0).round() / 10000.0;
    if r == r.trunc() && r.abs() < 1e15 {
        serde_json::Value::from(r as i64)
    } else {
        serde_json::Value::from(r)
    }
}

/// A recorded set read back (by the tests here, and when tuning from a set).
#[allow(dead_code)]
/// The shortest mark that counts as the DJ naming a part.
const MIN_MARK_S: f64 = 1.5;

#[derive(Debug, Default)]
pub struct SetFile {
    pub header: serde_json::Value,
    pub fields: Vec<String>,
    pub frames: Vec<Vec<f64>>,
    pub events: Vec<serde_json::Value>,
    pub tracks: Vec<serde_json::Value>,
    /// The spectrum pictures: when, and a value per band.
    pub spectra: Vec<(f64, Vec<u8>)>,
    /// For each frame, the track (an index into `tracks`) whose place was
    /// known when it was written, going by the order of the file's lines.
    pub active_track: Vec<Option<usize>>,
    /// Kickline's own measurements of the tracks' music files (see `SetRecorder::trackmap`).
    pub trackmaps: Vec<serde_json::Value>,
}

#[allow(dead_code)]
impl SetFile {
    /// Read a recording, also one cut short by a crash (up to its last whole line).
    pub fn read(path: &Path) -> Result<Self, String> {
        use std::io::BufRead;
        let f = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let r = std::io::BufReader::new(flate2::read::MultiGzDecoder::new(f));
        let mut out = SetFile::default();
        let mut placed = None;
        for (i, line) in r.lines().enumerate() {
            let Ok(line) = line else { break };
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { break };
            if i == 0 {
                if v["kickline_set"].as_u64().is_none_or(|n| n == 0 || n > FORMAT as u64) {
                    return Err("not a Kickline set recording this version can read".into());
                }
                out.fields = v["fields"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                out.header = v;
            } else if let Some(f) = v.get("f").and_then(|f| f.as_array()) {
                out.active_track.push(placed);
                out.frames.push(f.iter().map(|x| x.as_f64().unwrap_or(-1.0)).collect());
            } else if let Some(h) = v.get("s").and_then(|h| h.as_str()) {
                let bands = (0..h.len() / 2).filter_map(|i| u8::from_str_radix(h.get(2 * i..2 * i + 2)?, 16).ok()).collect();
                out.spectra.push((v["t"].as_f64().unwrap_or(-1.0), bands));
            } else if v.get("e").is_some() {
                // (Before tracks: a lock event names its track under "track" too.)
                if v["e"] == "lock" {
                    placed = v["content_id"].as_str().filter(|_| v["level"] == "place").and_then(|id| out.tracks.iter().position(|t| t["content_id"] == id));
                }
                out.events.push(v);
            } else if let Some(t) = v.get("track") {
                out.tracks.push(t.clone());
            } else if let Some(m) = v.get("trackmap") {
                out.trackmaps.push(m.clone());
            }
        }
        Ok(out)
    }

    /// The value of `field` in frame `i`.
    pub fn get(&self, i: usize, field: &str) -> Option<f64> {
        let k = self.fields.iter().position(|f| f == field)?;
        self.frames.get(i)?.get(k).copied()
    }

    /// As the older recording format, for the section detector's replay tests.
    pub fn to_recording(&self) -> lumen_core::recording::Recording {
        let mut r = lumen_core::recording::Recording::new(
            self.header["app_version"].as_str().unwrap_or(""),
            self.header["created"].as_str().unwrap_or(""),
            self.header["source"].as_str().unwrap_or(""),
            false,
            self.header["genre"].as_str().unwrap_or(""),
        );
        let col = |name: &str| self.fields.iter().position(|f| f == name);
        let (Some(t), Some(beat), Some(tempo), Some(mark), Some(v0), Some(r0), Some(h0)) = (col("t"), col("beat"), col("tempo"), col("mark"), col("v_level"), col("raw_level"), col("hits_kick")) else {
            return r;
        };
        // Each track's bars, and which track was locked when, to give the
        // replay the track's bar as the engine had it live.
        let nums = |v: &serde_json::Value| -> Vec<u8> { v.as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as u8).collect()).unwrap_or_default() };
        let bars: Vec<(String, lumen_core::tracklock::BarLevels)> = self
            .tracks
            .iter()
            .filter_map(|t| {
                let grid: Vec<lumen_core::anlz::GridBeat> = t["grid"].as_array()?.iter().filter_map(|b| Some(lumen_core::anlz::GridBeat { ms: b[0].as_u64()? as u32, in_bar: b[1].as_u64()? as u16, bpm: b[2].as_f64()? as f32 })).collect();
                let id = t["content_id"].as_str().map(str::to_string).or_else(|| t["content_id"].as_u64().map(|n| n.to_string()))?;
                Some((id, lumen_core::tracklock::BarLevels::new(&grid, &nums(&t["wave"]), &nums(&t["low"]))?))
            })
            .collect();
        let mut locks: Vec<(f64, String)> = self.events.iter().filter(|e| e["e"] == "lock").filter_map(|e| Some((e["t"].as_f64()?, e["content_id"].as_str()?.to_string()))).collect();
        locks.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (lock_pos, lock_level) = (col("lock_pos_s"), col("lock_level"));
        // (Recordings from before the track's own parts were followed have no such column.)
        let part_by_track = col("part_by_track");
        for f in &self.frames {
            let track = match (lock_pos, lock_level) {
                (Some(p), Some(l)) if f[l] >= 3.0 => {
                    // (An event is stamped a moment after the frame of its own tick.)
                    let i = locks.partition_point(|(lt, _)| *lt <= f[t] + 0.05);
                    i.checked_sub(1).and_then(|i| bars.iter().find(|(id, _)| *id == locks[i].1)).and_then(|(_, b)| b.at(f[p] * 1000.0))
                }
                _ => None,
            };
            let mut bands = lumen_core::AudioBands::default();
            for k in 0..11 {
                bands.values[k] = f[v0 + k] as f32;
            }
            for k in 0..6 {
                bands.raw[k] = f[r0 + k] as f32;
            }
            for k in 0..5 {
                bands.hits[k] = f[h0 + k].max(0.0) as u64;
            }
            r.frames.push(lumen_core::recording::Frame { t: f[t], beat: f[beat], tempo: f[tempo], peers: 0, bands, mark: f[mark] as u8, track, map: part_by_track.and_then(|k| lumen_core::recording::section_for_mark(f[k].max(0.0) as u8)) });
        }
        // A mark that stood for under a second and a half is a slip or two
        // keys at once, not a part of the song: not judged.
        let mut i = 0;
        while i < r.frames.len() {
            let j = (i..r.frames.len()).find(|&j| r.frames[j].mark != r.frames[i].mark).unwrap_or(r.frames.len());
            if r.frames[i].mark != 0 && j < r.frames.len() && r.frames[j].t - r.frames[i].t < MIN_MARK_S {
                r.frames[i..j].iter_mut().for_each(|f| f.mark = 0);
            }
            i = j;
        }
        r
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::engine::Engine;


    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kickline-set-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d.join("set.json.gz")
    }

    /// A short set through the real engine: everything needed to replay it
    /// and redraw the lights comes back out of the file.
    #[test]
    fn a_recorded_set_holds_everything_to_replay_it() {
        use lumen_core::anlz::{Analysis, GridBeat, Mood, Phrase, PhraseKind, Phrases};
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        // A track rekordbox is playing, with phrases.
        let grid: Vec<GridBeat> = (0..400).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 165.0, ms: (b as f32 * 363.6) as u32 }).collect();
        let phrases = Phrases { mood: Mood::High, end_beat: 400, list: vec![Phrase { beat: 1, kind: PhraseKind::Intro, fill_from: None }, Phrase { beat: 65, kind: PhraseKind::Up, fill_from: None }, Phrase { beat: 129, kind: PhraseKind::Chorus, fill_from: None }] };
        let a = Analysis { grid, phrases: Some(phrases), wave: vec![12; 150 * 60], low: vec![40; 150 * 60] };
        let rb = std::sync::Arc::new(std::sync::Mutex::new(crate::rekordbox::Status::default()));
        {
            let mut s = rb.lock().unwrap();
            s.recent.push(crate::rekordbox::Played { content_id: "77".into(), title: "Atlantis_320k".into(), bpm: 165.0, ..Default::default() });
            s.loaded.push(crate::rekordbox::Loaded::new("77".into(), "Atlantis_320k".into(), a));
        }
        e.rekordbox = Some(rb);
        e.comp.director.on = true;
        e.start_demo_audio();
        let path = temp("full");
        e.start_set_recording(path.clone()).unwrap();
        let t0 = Instant::now();
        for k in 0..(44 * 6) {
            if k == 44 * 3 {
                e.set_mark(5);
            }
            e.step(1.0 / 44.0, false, t0);
        }
        let saved = e.stop_set_recording().unwrap().unwrap();
        assert_eq!(saved, path);
        let s = SetFile::read(&path).unwrap();
        // The header: the stage and settings, and the frame layout.
        assert_eq!(s.header["kickline_set"], FORMAT);
        assert!(s.header["project"]["composition"].is_object(), "the stage, to redraw the lights");
        assert!(s.header["settings"].is_object());
        assert_eq!(s.fields.len(), FIELDS.len());
        // A frame a tick, with the clock, song part and marks.
        assert!((260..=270).contains(&s.frames.len()), "{}", s.frames.len());
        assert!(s.get(200, "tempo").unwrap() > 0.0);
        assert!(s.get(10, "mark") == Some(0.0) && s.get(200, "mark") == Some(5.0));
        assert!(s.get(200, "hits_kick").unwrap() > 0.0, "kicks were heard");
        // The track and its analysis (grid, phrases, waveforms), once.
        assert_eq!(s.tracks.len(), 1);
        let t = &s.tracks[0];
        assert_eq!(t["title"], "Atlantis_320k");
        assert_eq!(t["grid"].as_array().unwrap().len(), 400);
        assert_eq!(t["phrases"]["list"][1][1], "Up");
        assert_eq!(t["low"].as_array().unwrap().len(), 150 * 60);
        // Events: the track, and the look Auto chose.
        assert!(s.events.iter().any(|e| e["e"] == "track" && e["title"] == "Atlantis_320k"));
        assert!(s.events.iter().any(|e| e["e"] == "look" && e["look"].as_str().is_some_and(|l| !l.is_empty())));
        // It replays through the section detector like the older recordings.
        let r = s.to_recording();
        assert_eq!(r.frames.len(), s.frames.len());
        let parts = r.replay(lumen_core::Genre::HardDance.profile());
        assert_eq!(parts.len(), r.frames.len());
    }

    /// From the set of 24 December: five looks in a second and a half, and no
    /// telling whether the DJ was on Skip. What is pressed is written down,
    /// and so is what each look came from.
    #[test]
    fn what_was_pressed_is_in_the_recording_and_so_is_why_each_look_came() {
        use crate::control::apply;
        use lumen_core::controls::{Event, Target};
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        e.comp.director.on = true;
        e.start_demo_audio();
        let path = temp("presses");
        e.start_set_recording(path.clone()).unwrap();
        let t0 = Instant::now();
        let run = |e: &mut Engine, secs: f64| (0..(44.0 * secs) as usize).for_each(|_| e.step(1.0 / 44.0, false, t0));
        run(&mut e, 3.0);
        e.skip_look();
        run(&mut e, 0.2);
        e.set_hold(true);
        e.set_hold(false);
        let look = lumen_core::playbook::looks_for(e.comp.sections.current()).find(|l| l.id != e.comp.director_rt.look_name && !l.strobe()).unwrap().id;
        e.play_scene(look);
        run(&mut e, 0.2);
        // From a controller too.
        apply(&mut e, Event::Press(Target::Hold));
        apply(&mut e, Event::Press(Target::Auto));
        apply(&mut e, Event::Press(Target::Auto));
        e.pressed("never use", "look:groove-bloom");
        e.stop_set_recording().unwrap().unwrap();
        let s = SetFile::read(&path).unwrap();
        let presses: Vec<(&str, &str)> = s.events.iter().filter(|e| e["e"] == "press").map(|e| (e["what"].as_str().unwrap(), e["on"].as_str().unwrap_or(""))).collect();
        assert_eq!(presses, [("skip", ""), ("hold", ""), ("hold released", ""), ("scene", look), ("hold", ""), ("auto off", ""), ("auto on", ""), ("never use", "look:groove-bloom")]);
        // Each says what was showing when it was pressed.
        assert!(s.events.iter().filter(|e| e["e"] == "press").all(|e| e["look"].as_str().is_some_and(|l| !l.is_empty()) && e["section"].is_string() && e["t"].is_number()));
        let looks: Vec<_> = s.events.iter().filter(|e| e["e"] == "look" && e["look"] != "").collect();
        assert!(looks.iter().all(|e| e["why"].as_str().is_some_and(|w| !w.is_empty())), "{looks:?}");
        assert!(looks.iter().any(|e| e["why"] == "skip"), "{looks:?}");
        assert!(looks.iter().any(|e| e["why"] == "asked for by hand" && e["look"] == look), "{looks:?}");
        // The colours changed under the same look: not a look of its own.
        let mut last = "";
        for e in &looks {
            let now = e["look"].as_str().unwrap();
            assert_eq!(e["why"] == "colours", now == last, "{looks:?}");
            last = now;
        }
    }

    /// With the place in a track known, the engine tells the song-part
    /// detector which bar of the track is playing and what its waveform shows
    /// there, and a recording replays with the same.
    #[test]
    fn the_tracks_bar_reaches_the_detector_live_and_on_replay() {
        use lumen_core::anlz::{Analysis, GridBeat};
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        let beat_ms = 60_000.0 / 165.0;
        let grid: Vec<GridBeat> = (0..800).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 165.0, ms: (b as f64 * beat_ms) as u32 }).collect();
        // Quiet low band up to bar 16, full from there.
        let full_from = (16.0 * 4.0 * beat_ms / 1000.0 * 150.0) as usize;
        let low: Vec<u8> = (0..150 * 280).map(|c| if c >= full_from { 20 } else { 4 }).collect();
        let a = Analysis { grid, phrases: None, wave: vec![12; 150 * 280], low };
        let track = crate::rekordbox::Loaded::new("77".into(), "Atlantis_320k".into(), a);
        let rb = std::sync::Arc::new(std::sync::Mutex::new(crate::rekordbox::Status::default()));
        rb.lock().unwrap().loaded.push(track.clone());
        e.rekordbox = Some(rb.clone());
        // (The engine takes the lock from rekordbox's status every quarter second; set both.)
        let set_place = |e: &mut Engine, known: bool| {
            if let Some(l) = &mut rb.lock().unwrap().lock {
                l.place_known = known;
            }
            e.track.lock.as_mut().unwrap().place_known = known;
        };
        let path = temp("bars");
        e.start_set_recording(path.clone()).unwrap();
        let t0 = Instant::now();
        // The DJ is found a little into bar 16 (each bar is 1.4545 s).
        let end_s = (16.0 * 4.0 * beat_ms / 1000.0) as f32 + 0.2;
        let fit = lumen_core::tracklock::Fit { end_s, score: 0.9, rival_beat: 0.1, rival_bar: 0.1, rival_place: 0.1 };
        let lock = crate::rekordbox::Lock { track, end_s, at: t0, pitch: 1.0, fit, bar_known: true, place_known: true, confirmed: t0, by_sound: false, from_deck: false, kicks: Default::default() };
        rb.lock().unwrap().lock = Some(lock.clone());
        e.track.lock = Some(lock);
        e.step(1.0 / 44.0, false, t0);
        let bar = e.comp.sections.track().expect("the detector knows the bar");
        assert_eq!(bar.bar, 16);
        let ahead = bar.ahead.expect("two bars each side");
        assert!(ahead.before < 0.3 && ahead.after > 0.9, "the bass comes in at this bar: {ahead:?}");
        // Without the very place (only the beat or the bar), no bar is handed over.
        set_place(&mut e, false);
        e.step(1.0 / 44.0, false, t0);
        assert_eq!(e.comp.sections.track(), None);
        set_place(&mut e, true);
        e.step(1.0 / 44.0, false, t0);
        e.stop_set_recording().unwrap().unwrap();
        let r = SetFile::read(&path).unwrap().to_recording();
        assert_eq!(r.frames.len(), 3);
        assert_eq!(r.frames[0].track.map(|t| t.bar), Some(16), "the replay sees the same bar");
        assert_eq!(r.frames[0].track.and_then(|t| t.ahead), Some(ahead));
        assert_eq!(r.frames[1].track, None);
        assert_eq!(r.frames[2].track.map(|t| t.bar), Some(16));
    }

    /// A recording says which track the sound named, and how far reading
    /// the library had got, once each time they change: afterwards the
    /// first can be checked against what rekordbox logged.
    #[test]
    fn a_recorded_set_says_what_the_sound_recognised() {
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        let rb = std::sync::Arc::new(std::sync::Mutex::new(crate::rekordbox::Status::default()));
        e.rekordbox = Some(rb.clone());
        let path = temp("sound");
        e.start_set_recording(path.clone()).unwrap();
        let run = |e: &mut Engine| {
            for _ in 0..44 {
                e.step(1.0 / 44.0, false, Instant::now());
            }
        };
        run(&mut e);
        let found = lumen_audio::soundprint::Found { end_s: 61.5, speed: 1.0, score: 0.84, rival: 0.3 };
        rb.lock().unwrap().sound = Some(lumen_audio::soundprint::Recognised { id: "c9".into(), found, mark: 500, how: lumen_audio::soundprint::How::OneWindow, from: 350, borne_out: 0 });
        rb.lock().unwrap().sound_next = Some(lumen_audio::soundprint::Recognised { id: "c9".into(), found, mark: 500, how: lumen_audio::soundprint::How::Blend, from: 500, borne_out: 1 });
        rb.lock().unwrap().library.lock().unwrap().tracks.insert("c9".into(), crate::rekordbox::Played { content_id: "c9".into(), title: "Coming in".into(), ..Default::default() });
        run(&mut e);
        e.stop_set_recording().unwrap().unwrap();
        let s = SetFile::read(&path).unwrap();
        let sound: Vec<_> = s.events.iter().filter(|e| e["e"] == "sound").collect();
        assert_eq!(sound.len(), 2, "nothing, then the track: {sound:?}");
        assert!(sound[0]["content_id"].is_null());
        assert_eq!((sound[1]["content_id"].as_str(), sound[1]["track"].as_str(), sound[1]["logged"].as_bool()), (Some("c9"), Some("Coming in"), Some(false)));
        assert!((sound[1]["score"].as_f64().unwrap() - 0.84).abs() < 0.01);
        assert_eq!((sound[1]["how"].as_str(), sound[1]["sure"].as_bool()), (Some("one window"), Some(false)), "which rule named it, and that it was provisional");
        let next: Vec<_> = s.events.iter().filter(|e| e["e"] == "next").collect();
        assert_eq!((next.len(), next[1]["track"].as_str()), (2, Some("Coming in")), "the track heard under the one playing: {next:?}");
        let library: Vec<_> = s.events.iter().filter(|e| e["e"] == "library").collect();
        assert_eq!(library.len(), 2, "{library:?}");
        assert_eq!((library[0]["status"].as_str(), library[1]["status"].as_str()), (Some("no tracks yet"), Some("0 of 1 tracks ready")));
    }

    /// A set recorded while the lights followed a track's own parts says, tick
    /// by tick, whether the place was believed and which part the track gave,
    /// and replays with the same. An older recording replays as it always did.
    #[test]
    fn a_recorded_set_keeps_whether_the_place_was_believed_and_the_part_followed() {
        use lumen_core::anlz::{Analysis, GridBeat};
        use lumen_core::trackparts::{BeatLevels, TrackParts};
        use lumen_core::{AudioBand as B, Section};
        let beat_s = 60.0 / 165.0;
        let bar_s = 4.0 * beat_s;
        // Full for 8 bars, the bass held back for 8 (the build), full from bar 16.
        let held_back = |bar: f64| (8.0..16.0).contains(&bar);
        let grid: Vec<GridBeat> = (0..400).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 165.0, ms: (b as f64 * beat_s * 1000.0) as u32 }).collect();
        let low: Vec<u8> = (0..150 * 140).map(|c| if held_back(c as f64 / 150.0 / bar_s) { 3 } else { 20 }).collect();
        let beats: Vec<(f64, u16)> = grid.iter().map(|b| (b.ms as f64 / 1000.0, b.in_bar)).collect();
        let track = crate::rekordbox::Loaded::new("77".into(), "Atlantis_320k".into(), Analysis { grid, phrases: None, wave: vec![20; 150 * 140], low });
        let levels: Vec<BeatLevels> = (0..400).map(|b| if held_back(b as f64 / 4.0) { BeatLevels { kick: 0.3, bass: 0.1, mid: 0.6, high: 0.7, level: 0.4 } } else { BeatLevels { kick: 0.9, bass: 0.9, mid: 0.6, high: 0.7, level: 0.9 } }).collect();
        let _ = track.parts.set(std::sync::Arc::new(TrackParts::new(&beats, &levels).unwrap()));
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        e.comp.director.on = true;
        e.comp.director.genre = lumen_core::Genre::HardDance;
        e.comp.director.auto_style = false;
        let rb = std::sync::Arc::new(std::sync::Mutex::new(crate::rekordbox::Status::default()));
        rb.lock().unwrap().recent.push(crate::rekordbox::Played { content_id: "77".into(), title: "Atlantis_320k".into(), bpm: 165.0, ..Default::default() });
        e.rekordbox = Some(rb.clone());
        let path = temp("parts");
        e.start_set_recording(path.clone()).unwrap();
        let dt = 1.0 / 44.0;
        let mut live = Vec::new();
        // Bars 1 to 19.
        for k in 0..(18.0 * bar_s / dt) as usize {
            let pos = bar_s + k as f64 * dt;
            let now = Instant::now();
            let fit = lumen_core::tracklock::Fit { end_s: pos as f32, score: 0.9, rival_beat: 0.1, rival_bar: 0.1, rival_place: 0.1 };
            let lock = crate::rekordbox::Lock { track: track.clone(), end_s: pos as f32, at: now, pitch: 1.0, fit, bar_known: true, place_known: true, confirmed: now, by_sound: false, from_deck: false, kicks: Default::default() };
            rb.lock().unwrap().lock = Some(lock.clone());
            e.track.lock = Some(lock);
            let full = !held_back(pos / bar_s);
            let mut a = lumen_core::AudioBands::default();
            a.raw[B::Sub.index()] = if full { 0.1 } else { 0.012 };
            a.raw[B::Bass.index()] = if full { 0.1 } else { 0.012 };
            a.raw[B::Level.index()] = 0.15;
            a.values[B::Level.index()] = 0.8;
            a.values[B::Sub.index()] = 0.8;
            a.values[B::Bass.index()] = 0.6;
            a.values[B::High.index()] = 0.75;
            e.bands_for_test = Some(a);
            e.step(dt, false, now);
            live.push((pos / bar_s, e.comp.sections.current()));
        }
        e.stop_set_recording().unwrap().unwrap();
        let s = SetFile::read(&path).unwrap();
        assert_eq!(s.frames.len(), live.len());
        let at = |bar: f64| live.iter().position(|l| l.0 >= bar).unwrap();
        // Not believed in the first second; believed from a few seconds in, to the end.
        assert_eq!((s.get(at(1.2), "place_ok"), s.get(at(1.2), "part_by_track")), (Some(0.0), Some(0.0)));
        assert_eq!((s.get(at(6.0), "place_ok"), s.get(at(14.0), "place_ok"), s.get(at(18.0), "place_ok")), (Some(1.0), Some(1.0), Some(1.0)));
        // The part the track gave: its drop, its build-up (3), its drop (5).
        assert_eq!((s.get(at(6.0), "part_by_track"), s.get(at(14.0), "part_by_track"), s.get(at(18.0), "part_by_track")), (Some(5.0), Some(3.0), Some(5.0)));
        // The replay follows the same parts and shows what the lights showed.
        let r = s.to_recording();
        assert_eq!((r.frames[at(1.2)].map, r.frames[at(14.0)].map, r.frames[at(18.0)].map), (None, Some(Section::BuildUp), Some(Section::Drop)));
        let replayed = r.replay(lumen_core::Genre::HardDance.profile());
        for bar in [6.0, 10.0, 14.0, 15.9, 16.1, 18.0] {
            assert_eq!(replayed[at(bar)], live[at(bar)].1, "at bar {bar}");
        }
        assert_eq!((replayed[at(14.0)], replayed[at(16.1)]), (Section::BuildUp, Section::Drop));
        // A recording from before these were kept: nothing to follow.
        let mut old = SetFile { fields: FIELDS.iter().filter(|f| !["place_ok", "part_by_track"].contains(f)).map(|f| f.to_string()).collect(), ..Default::default() };
        old.frames.push(vec![0.0; old.fields.len()]);
        assert_eq!(old.to_recording().frames[0].map, None);
    }

    /// From a recorded set: for four seconds the mark flipped between two
    /// parts ten times a second (two keys at once). Marks that brief say
    /// nothing about the music, so they aren't judged.
    #[test]
    fn marks_that_flicker_are_not_judged() {
        let mut s = SetFile { fields: FIELDS.iter().map(|f| f.to_string()).collect(), ..Default::default() };
        let mark_col = FIELDS.iter().position(|f| *f == "mark").unwrap();
        let push = |s: &mut SetFile, t: f64, mark: u8| {
            let mut f = vec![0.0; FIELDS.len()];
            f[0] = t;
            f[mark_col] = mark as f64;
            s.frames.push(f);
        };
        // 4 s of drop, 2 s flipping between build-up and melodic every 0.1 s, 4 s of build-up.
        for k in 0..440 {
            let t = k as f64 / 44.0;
            let mark = if t < 4.0 { 5 } else if t < 6.0 { if (((t - 4.0) * 10.0) as u32).is_multiple_of(2) { 3 } else { 2 } } else { 3 };
            push(&mut s, t, mark);
        }
        let r = s.to_recording();
        let at = |t: f64| r.frames[(t * 44.0) as usize].mark;
        assert_eq!((at(2.0), at(8.0)), (5, 3), "marks that were held stay");
        assert!((41..=58).all(|k| at(k as f64 / 10.0) == 0), "the flicker isn't a mark");
    }

    /// Six loudness bands couldn't tell the DJ's grooves from their drops, so
    /// a recording also keeps a picture of the whole spectrum, about 22 times
    /// a second, with what is needed to read it.
    #[test]
    fn a_recorded_set_keeps_a_picture_of_the_sound() {
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        e.start_demo_audio();
        let path = temp("spectrum");
        e.start_set_recording(path.clone()).unwrap();
        let t0 = Instant::now();
        for _ in 0..(44 * 4) {
            e.step(1.0 / 44.0, false, t0);
        }
        e.stop_set_recording().unwrap().unwrap();
        let s = SetFile::read(&path).unwrap();
        let sp = &s.header["spectrum"];
        assert_eq!(sp["bands"], lumen_audio::SPECTRUM_BANDS);
        assert_eq!(sp["edges_hz"].as_array().unwrap().len(), lumen_audio::SPECTRUM_BANDS + 1);
        assert!(sp["db_step"].as_f64().unwrap() > 0.0 && sp["floor_db"].as_f64().unwrap() < 0.0);
        assert!((80..=92).contains(&s.spectra.len()), "every other frame: {} for {} frames", s.spectra.len(), s.frames.len());
        assert!(s.spectra.iter().all(|(_, v)| v.len() == lumen_audio::SPECTRUM_BANDS));
        assert!(s.spectra.windows(2).all(|w| w[1].0 > w[0].0), "each with its time");
        let last_frame_t = s.get(s.frames.len() - 1, "t").unwrap();
        assert!(s.spectra.last().unwrap().0 <= last_frame_t + 0.05);
        // The demo's kick drum shows in the bass bands.
        let bass = s.spectra.iter().map(|(_, v)| *v[4..16].iter().max().unwrap()).max().unwrap();
        assert!(bass > 120, "bass was heard: {bass}");
    }

    /// A WAV file of 40 beats at 120 BPM: a kick on every beat, and a bassline
    /// between the kicks from beat 20 on.
    pub(crate) fn write_song(path: &Path) {
        let rate = 22_050u32;
        let n = rate * 21;
        let mut f = Vec::new();
        f.extend(b"RIFF");
        f.extend((36 + n * 2).to_le_bytes());
        f.extend(b"WAVEfmt ");
        f.extend(16u32.to_le_bytes());
        f.extend(1u16.to_le_bytes());
        f.extend(1u16.to_le_bytes());
        f.extend(rate.to_le_bytes());
        f.extend((rate * 2).to_le_bytes());
        f.extend(2u16.to_le_bytes());
        f.extend(16u16.to_le_bytes());
        f.extend(b"data");
        f.extend((n * 2).to_le_bytes());
        for i in 0..n {
            let t = i as f32 / rate as f32;
            let (beat, into) = ((t / 0.5).floor(), t % 0.5);
            let kick = 0.8 * (-into / 0.05).exp() * (std::f32::consts::TAU * 55.0 * into).sin();
            let bass = if beat >= 20.0 && into > 0.2 { 0.4 * (std::f32::consts::TAU * 80.0 * t).sin() } else { 0.0 };
            f.extend((((kick + bass).clamp(-1.0, 1.0) * 32000.0) as i16).to_le_bytes());
        }
        std::fs::write(path, f).unwrap();
    }

    /// Kickline reads the music file of a track rekordbox is playing and
    /// measures it beat by beat in the background; a recording carries the
    /// measurements, so the song-part rules can be worked out from them
    /// without the music leaving the DJ's computer.
    #[test]
    fn a_recorded_set_carries_kicklines_own_measurements_of_each_track() {
        use lumen_core::anlz::{Analysis, GridBeat};
        let dir = temp("trackmap-song").parent().unwrap().to_path_buf();
        std::fs::create_dir_all(&dir).unwrap();
        let song = dir.join("song.wav");
        write_song(&song);
        let analysis = || Analysis { grid: (0..40).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 120.0, ms: b * 500 }).collect(), phrases: None, wave: vec![12; 150 * 21], low: vec![] };
        let good = crate::rekordbox::Loaded::new("77".into(), "Song".into(), analysis()).measuring(Ok(song.clone()), None);
        let gone = crate::rekordbox::Loaded::new("78".into(), "Gone".into(), analysis()).measuring(Ok(dir.join("moved-away.mp3")), None);
        let unnamed = crate::rekordbox::Loaded::new("79".into(), "Unnamed".into(), analysis()).measuring(Err("nowhere".into()), None);
        // Measured in the background: wait for it (a few seconds at most).
        let t0 = Instant::now();
        while (good.map.get().is_none() || gone.map.get().is_none() || good.print.get().is_none()) && t0.elapsed().as_secs() < 20 {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let m = good.map.get().expect("measured").as_ref().expect("a map");
        assert_eq!(m.kick.len(), 40);
        assert!(m.bass[30] > 4.0 * m.bass[10], "the bassline comes in at beat 20: {} vs {}", m.bass[10], m.bass[30]);
        // The waveform to draw ahead comes with it, though no library had a picture of this one.
        assert!(good.outline.get().is_some_and(|o| o.between(5.0, 6.0).count() == 25));
        assert!(gone.map.get().unwrap().as_ref().unwrap_err().contains("moved-away.mp3"));
        assert!(unnamed.map.get().unwrap().is_err());
        assert_eq!(good.map_status(), "measured: 40 beats");
        assert!(gone.map_status().starts_with("not measured: "), "{}", gone.map_status());
        // What the measurements say of the track comes with them: its parts
        // bar by bar (five bars of kick lead into five with the bassline)...
        use lumen_core::Section::{BuildUp, Drop};
        let parts = good.parts.get().expect("parts");
        assert_eq!((parts.at(1.0), parts.at(9.0), parts.at(11.0), parts.at(19.0)), (Some(BuildUp), Some(BuildUp), Some(Drop), Some(Drop)));
        assert_eq!(good.parts_summary(), "Build-up 0:00, Drop 0:10");
        assert_eq!((gone.parts.get(), gone.parts_summary().as_str()), (None, "none"));
        // ...and how full it is beat by beat, for checking the place claimed
        // in it (rekordbox made no low band for this one).
        assert!(good.fullness.is_none());
        let (kick_alone, full) = (good.full_before(8.0, 1.0).unwrap(), good.full_before(18.0, 1.0).unwrap());
        assert!(full > 0.9 && kick_alone < 0.6 * full, "{kick_alone} {full}");
        assert_eq!(gone.full_before(8.0, 1.0), None);

        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        let rb = std::sync::Arc::new(std::sync::Mutex::new(crate::rekordbox::Status::default()));
        rb.lock().unwrap().loaded.extend([good, gone, unnamed]);
        e.rekordbox = Some(rb);
        let path = temp("trackmap");
        e.start_set_recording(path.clone()).unwrap();
        for _ in 0..44 {
            e.step(1.0 / 44.0, false, Instant::now());
        }
        e.stop_set_recording().unwrap().unwrap();
        let s = SetFile::read(&path).unwrap();
        assert_eq!(s.tracks.len(), 3);
        assert_eq!(s.trackmaps.len(), 1, "one line, once, for the track that could be measured");
        // And why the others couldn't be, once each, without naming the file.
        let why: Vec<_> = s.events.iter().filter(|e| e["e"] == "measure").map(|e| (e["content_id"].as_str().unwrap(), e["status"].as_str().unwrap())).collect();
        assert_eq!(why.len(), 3, "{why:?}");
        assert_eq!((why[0], why[2]), (("77", "measured: 40 beats"), ("79", "not measured: nowhere")));
        assert!(why[1].1.starts_with("not measured: the file: "), "{why:?}");
        // And which tracks got a sound print (what they are recognised by), once each.
        let printed: Vec<_> = s.events.iter().filter(|e| e["e"] == "print").map(|e| e["content_id"].as_str().unwrap()).collect();
        assert_eq!(printed, ["77"]);
        let tm = &s.trackmaps[0];
        assert_eq!(tm["content_id"], "77");
        for k in ["kick", "bass", "mid", "high", "level"] {
            assert_eq!(tm[k].as_array().unwrap().len(), 40, "{k}");
        }
        assert_eq!(tm["low_q"].as_array().unwrap().len(), 160, "four a beat");
        assert!(tm["bass"][30].as_f64().unwrap() > 4.0 * tm["bass"][10].as_f64().unwrap());
        assert!(tm["offset_s"].as_f64().is_some());
        // Where the file is stays out of the recording (it can name the DJ and their folders).
        assert!(!std::fs::read(&path).map(|b| { let mut t = String::new(); std::io::Read::read_to_string(&mut flate2::read::MultiGzDecoder::new(&b[..]), &mut t).unwrap(); t }).unwrap().contains("song.wav"));
    }

    /// A crash mid-set still leaves what was written up to the last flush.
    #[test]
    fn a_set_cut_short_can_still_be_read() {
        let path = temp("cut");
        let mut r = SetRecorder::start(path.clone(), serde_json::json!({ "project": {}, "settings": {} })).unwrap();
        let zero = vec![0.0; FIELDS.len()];
        for _ in 0..100 {
            r.frame(&zero);
        }
        // Not finished properly: the thread is told to stop but the file is read as it is.
        drop(r);
        let s = SetFile::read(&path).unwrap();
        assert_eq!(s.frames.len(), 100);
    }

    // Same time weighting for long and short frame intervals. No transition
    // grace here: a late call matters even if the section is brief.
    fn report_marked_time(r: &lumen_core::recording::Recording) {
        let parts = r.replay(lumen_core::Genre::HardDance.profile());
        let mut matrix = [[0.0_f64; 5]; 5];
        for (pair, part) in r.frames.windows(2).zip(&parts) {
            if let Some(mark) = lumen_core::recording::section_for_mark(pair[0].mark) {
                matrix[mark.index()][part.index()] += (pair[1].t - pair[0].t).max(0.0);
            }
        }
        // Count actual entries, not a Drop that was already on for the whole build.
        // Use seconds because the deck clock may jump at a mix or seek.
        let drop = lumen_core::Section::Drop;
        let mut targets = Vec::new();
        let mut triggers = Vec::new();
        let mut false_calls = 0;
        for i in 1..parts.len() {
            let f = &r.frames[i];
            let mark = lumen_core::recording::section_for_mark(f.mark);
            if mark == Some(drop) && f.tempo > 0.0 && f.mark != r.frames[i - 1].mark {
                targets.push((f.t, 60.0 / f.tempo));
            }
            if parts[i] == drop && parts[i - 1] != drop {
                triggers.push(f.t);
                if mark.is_some() && mark != Some(drop) {
                    false_calls += 1;
                }
            }
        }
        let mut timely = 0;
        let mut missed = 0;
        for (t, beat) in &targets {
            if triggers.iter().any(|at| (at - t).abs() <= *beat) {
                timely += 1;
            } else if !triggers.iter().any(|at| (at - t).abs() <= 4.0 * beat) {
                missed += 1;
            }
        }
        println!("Drop entries within ±1 beat: {timely}/{}; none within ±4 beats: {missed}; entries during other marks: {false_calls}", targets.len());
        let total: f64 = matrix.iter().flatten().sum();
        let correct: f64 = (0..5).map(|i| matrix[i][i]).sum();
        if total > 0.0 {
            println!("{}: {:.2}% over {:.1}s marked, rows marked / columns heard in seconds", r.created, 100.0 * correct / total, total);
            for section in lumen_core::Section::ALL {
                println!("{:10} {:.2?}", section.name(), matrix[section.index()]);
            }
        } else {
            println!("{}: no marks to score", r.created);
        }
    }

    /// A recorded track's drop cues and bars, as the engine works them out live.
    fn cues_of(t: &serde_json::Value) -> Option<(lumen_core::impact::DropCues, lumen_core::tracklock::BarLevels)> {
        let grid: Vec<lumen_core::anlz::GridBeat> = t["grid"].as_array()?.iter().filter_map(|b| Some(lumen_core::anlz::GridBeat { ms: b[0].as_u64()? as u32, in_bar: b[1].as_u64()? as u16, bpm: b[2].as_f64()? as f32 })).collect();
        let wave: Vec<u8> = serde_json::from_value(t["wave"].clone()).ok()?;
        let low: Vec<u8> = serde_json::from_value(t["low"].clone()).ok()?;
        let drops: Vec<u64> = t["phrases"]["list"].as_array().into_iter().flatten().filter(|v| v[2] == "Drop").filter_map(|v| v[0].as_u64()?.checked_sub(1)).collect();
        Some((lumen_core::impact::DropCues::new(&grid, &wave, &low, &drops)?, lumen_core::tracklock::BarLevels::new(&grid, &wave, &low)?))
    }

    /// A recorded set through the drop watch and the song-part rules, the way
    /// the engine runs them: when the watch fires, when an impact starts (a
    /// drop entered, or a hit with none running), and the part shown each frame.
    /// `kept`: how loud full was, from the set before (None: a first launch).
    /// Also returns that level as this set leaves it.
    #[allow(clippy::type_complexity)]
    fn impacts(s: &SetFile, with_parts: bool, kept: Option<f64>) -> (Vec<f64>, Vec<f64>, Vec<lumen_core::Section>, Option<f64>) {
        let cues: Vec<_> = s.tracks.iter().map(cues_of).collect();
        let ahead: Vec<_> = s.tracks.iter().map(|t| parts_of(s, t)).collect();
        let full: Vec<_> = s.tracks.iter().map(fullness_from_waveform).collect();
        let titles: Vec<(f64, &str)> = s.events.iter().filter(|e| e["e"] == "track").filter_map(|e| Some((e["t"].as_f64()?, e["title"].as_str()?))).collect();
        let by_sound_at: Vec<(f64, bool)> = s.events.iter().filter(|e| e["e"] == "lock").filter_map(|e| Some((e["t"].as_f64()?, e["by_sound"].as_bool().unwrap_or(false)))).collect();
        let by_sound = |t: f64| by_sound_at.iter().rev().find(|e| e.0 <= t).is_some_and(|e| e.1);
        let r = s.to_recording();
        let mut d = lumen_core::SectionDetector::default();
        d.set_profile(lumen_core::Genre::HardDance.profile());
        let mut watch = lumen_core::impact::ImpactWatch::default();
        let mut check = lumen_core::trackparts::PlaceCheck::default();
        if let Some(l) = kept {
            check.remember(l);
        }
        let (mut hits, mut starts, mut parts) = (Vec::new(), Vec::new(), Vec::new());
        let (mut busy_until, mut last_t) = (0.0, 0.0);
        for (i, f) in r.frames.iter().enumerate() {
            let (pos, pitch) = (s.get(i, "lock_pos_s").unwrap_or(-1.0), s.get(i, "lock_pitch").unwrap_or(-1.0));
            let placed = s.active_track[i].filter(|_| s.get(i, "lock_level") == Some(3.0) && pos >= 0.0 && pitch > 0.0);
            let locked = placed.and_then(|id| Some((id, cues.get(id)?.as_ref()?)));
            let place = locked.map(|(id, c)| lumen_core::impact::Place { track: id as u64, pos, pitch, cues: &c.0, in_bars: c.1.at(pos * 1000.0).is_some() });
            let raw = |b: lumen_core::AudioBand| f.bands.raw[b.index()] as f64;
            let was = d.current();
            let hit = watch.tick(f.t, f.tempo, raw(lumen_core::AudioBand::Sub), raw(lumen_core::AudioBand::Bass), raw(lumen_core::AudioBand::Level), place, was == lumen_core::Section::Pause);
            d.follow_track(locked.and_then(|(_, c)| c.1.at(pos * 1000.0)));
            // The track's own parts, while its place is believed (as `Engine::part_by_the_track`).
            let newest = titles.iter().rev().find(|e| e.0 <= f.t).map(|e| e.1);
            let claim = placed.and_then(|id| Some(lumen_core::trackparts::Claim { track: id as u64, pos_s: pos, full: full.get(id)?.as_ref()?.before(pos, pitch)?, newest: s.tracks[id]["title"].as_str() == newest, by_sound: by_sound(f.t) }));
            let believed = check.tick((f.t - last_t).clamp(0.0, 0.2), raw(lumen_core::AudioBand::Sub) + raw(lumen_core::AudioBand::Bass), raw(lumen_core::AudioBand::Level) > crate::engine::MUSIC_LEVEL as f64, claim);
            last_t = f.t;
            d.follow_map(placed.filter(|_| with_parts && believed).and_then(|id| ahead.get(id)?.as_ref()?.at(pos)));
            d.update(&f.bands, f.beat);
            if hit {
                hits.push(f.t);
                d.confirm_drop();
            }
            let entered = d.current() == lumen_core::Section::Drop && was != lumen_core::Section::Drop;
            if f.tempo > 0.0 && (entered || (hit && f.t >= busy_until && d.current() != lumen_core::Section::Pause)) {
                if f.t >= busy_until {
                    starts.push(f.t);
                }
                busy_until = f.t + 240.0 / f.tempo;
            }
            parts.push(d.current());
        }
        (hits, starts, parts, check.full_level())
    }

    /// The drop watch on recorded sets: how many of the DJ's drops an impact
    /// lands within a beat of, with and without it, and what it does to the
    /// parts shown. KICKLINE_SET as below.
    #[test]
    #[ignore]
    fn replay_impacts() {
        let Ok(paths) = std::env::var("KICKLINE_SET") else { return };
        let mut kept = None;
        for p in paths.split(',') {
            let s = SetFile::read(Path::new(p.trim())).unwrap();
            let (_, starts, parts, _) = impacts(&s, false, None);
            let (_, starts_ahead, parts_ahead, _) = impacts(&s, true, None);
            // The sets in the order given, each starting from the full level the last one left.
            let (_, starts_kept, parts_kept, level) = impacts(&s, true, kept);
            println!("full level: {} at the start, {} at the end", kept.map_or("unknown".into(), |l| format!("{l:.3}")), level.map_or("unknown".into(), |l| format!("{l:.3}")));
            kept = level;
            let r = s.to_recording();
            let before = r.replay(lumen_core::Genre::HardDance.profile());
            let entries: Vec<f64> = (1..before.len()).filter(|&i| before[i] == lumen_core::Section::Drop && before[i - 1] != lumen_core::Section::Drop).map(|i| r.frames[i].t).collect();
            let targets: Vec<(f64, f64)> = r.frames.windows(2).filter(|w| w[0].mark != 5 && w[1].mark == 5 && w[1].tempo > 0.0).map(|w| (w[1].t, 60.0 / w[1].tempo)).collect();
            // Each impact can answer one mark only.
            let within = |events: &[f64], beats: f64| {
                let (mut next, mut n) = (0, 0);
                for &(t, beat) in &targets {
                    while next < events.len() && events[next] < t - beat * beats {
                        next += 1;
                    }
                    if next < events.len() && events[next] <= t + beat * beats {
                        n += 1;
                        next += 1;
                    }
                }
                n
            };
            let far = |events: &[f64]| events.iter().filter(|&&e| !targets.iter().any(|&(t, beat)| (e - t).abs() <= 4.0 * beat)).count();
            let right = |parts: &[lumen_core::Section]| {
                let (mut ok, mut all) = (0.0, 0.0);
                for (w, part) in r.frames.windows(2).zip(parts) {
                    if let Some(m) = lumen_core::recording::section_for_mark(w[0].mark) {
                        let dt = (w[1].t - w[0].t).max(0.0);
                        all += dt;
                        if m == *part {
                            ok += dt;
                        }
                    }
                }
                100.0 * ok / f64::max(all, 1e-9)
            };
            println!("{}: {} marked drops", r.created, targets.len());
            // Groove and breakdown as one (rekordbox's waveform, standing in for the file, can't tell them apart).
            let calm = |p: lumen_core::Section| if p == lumen_core::Section::Melodic { lumen_core::Section::Groove } else { p };
            let right_calm = |parts: &[lumen_core::Section]| {
                let (mut ok, mut all) = (0.0, 0.0);
                for (w, part) in r.frames.windows(2).zip(parts) {
                    if let Some(m) = lumen_core::recording::section_for_mark(w[0].mark) {
                        let dt = (w[1].t - w[0].t).max(0.0);
                        all += dt;
                        ok += if calm(m) == calm(*part) { dt } else { 0.0 };
                    }
                }
                100.0 * ok / f64::max(all, 1e-9)
            };
            for (name, at, shown) in [("listening only", &entries, &before), ("with the drop watch", &starts, &parts), ("following the track's parts", &starts_ahead, &parts_ahead), ("...with the level kept", &starts_kept, &parts_kept)] {
                // How long each part shown lasted.
                let mut lengths = Vec::new();
                let mut from = 0;
                for i in 1..=shown.len() {
                    if i == shown.len() || shown[i] != shown[from] {
                        lengths.push(r.frames[i.min(shown.len() - 1)].t - r.frames[from].t);
                        from = i;
                    }
                }
                let short = |s: f64| lengths.iter().filter(|l| **l < s).count();
                // There and back: a part left and returned to within 6 s.
                let mut kinds = Vec::new();
                let mut from = 0;
                for i in 1..=shown.len() {
                    if i == shown.len() || shown[i] != shown[from] {
                        kinds.push(shown[from]);
                        from = i;
                    }
                }
                let back = (1..kinds.len().saturating_sub(1)).filter(|&k| kinds[k - 1] == kinds[k + 1] && lengths[k] < 6.0).count();
                print!("  [{back} there-and-back]");
                println!("  {name:28} {:3} impacts, {:2} within a beat, {:2} within four, {:2} nowhere near a marked drop; parts right {:.1}% ({:.1}% with groove and breakdown as one); {} parts, {} under 3 s, {} under 6 s", at.len(), within(at, 1.0), within(at, 4.0), far(at), right(shown), right_calm(shown), lengths.len(), short(3.0), short(6.0));
            }
            // Each marked drop: how far (in beats, + is late) the nearest move to
            // the drop was, each way. "-" where none came within eight beats.
            let moves = |shown: &[lumen_core::Section]| -> Vec<f64> { (1..shown.len()).filter(|&i| shown[i] == lumen_core::Section::Drop && shown[i - 1] != lumen_core::Section::Drop).map(|i| r.frames[i].t).collect() };
            let nearest = |events: &[f64], t: f64, beat: f64| events.iter().map(|e| (e - t) / beat).filter(|d| d.abs() <= 8.0).min_by(|a, b| a.abs().total_cmp(&b.abs())).map_or("    -".to_string(), |d| format!("{d:+5.1}"));
            let (m_watch, m_parts) = (moves(&parts), moves(&parts_ahead));
            for &(t, beat) in &targets {
                println!("    drop marked at {t:6.1} s: the part turned to the drop {} beats off with the drop watch, {} following the track's parts; an impact {} / {}", nearest(&m_watch, t, beat), nearest(&m_parts, t, beat), nearest(&starts, t, beat), nearest(&starts_ahead, t, beat));
            }
            // By part: the seconds you marked each, and the seconds of them shown as the same.
            for (name, shown) in [("with the drop watch", &parts), ("following the track's parts", &parts_ahead), ("...with the level kept", &parts_kept)] {
                let mut by = [[0.0f64; 2]; 5];
                for (w, part) in r.frames.windows(2).zip(shown.iter()) {
                    if let Some(m) = lumen_core::recording::section_for_mark(w[0].mark) {
                        let dt = (w[1].t - w[0].t).max(0.0);
                        by[m.index()][0] += dt;
                        by[m.index()][1] += if m == *part { dt } else { 0.0 };
                    }
                }
                println!("  {name:28} {}", lumen_core::Section::ALL.iter().map(|p| format!("{} {:.0}/{:.0} s", p.name(), by[p.index()][1], by[p.index()][0])).collect::<Vec<_>>().join(", "));
            }
        }
    }

    /// A recorded track's parts: from Kickline's own measurements of its file
    /// where the recording has them, else from rekordbox's waveform.
    pub(crate) fn parts_of(s: &SetFile, t: &serde_json::Value) -> Option<lumen_core::trackparts::TrackParts> {
        let nums = |v: &serde_json::Value| -> Vec<f32> { v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect()).unwrap_or_default() };
        let measured = s.trackmaps.iter().find(|m| m["content_id"] == t["content_id"]).and_then(|m| {
            let grid: Vec<(f64, u16)> = t["grid"].as_array()?.iter().filter_map(|b| Some((b[0].as_f64()? / 1000.0, b[1].as_u64()? as u16))).collect();
            let (kick, bass, mid, high, level) = (nums(&m["kick"]), nums(&m["bass"]), nums(&m["mid"]), nums(&m["high"]), nums(&m["level"]));
            let levels: Vec<lumen_core::trackparts::BeatLevels> = (0..kick.len().min(bass.len()).min(mid.len()).min(high.len()).min(level.len())).map(|i| lumen_core::trackparts::BeatLevels { kick: kick[i], bass: bass[i], mid: mid[i], high: high[i], level: level[i] }).collect();
            lumen_core::trackparts::TrackParts::new(&grid, &levels)
        });
        measured.or_else(|| parts_from_waveform(t))
    }

    /// The looks Auto would pick over a recorded set, with nobody pressing
    /// anything: how many, and every one that came less than four bars after
    /// the last within one part. What the recording has there too was the
    /// engine's doing; what only the recording has was asked for by hand.
    /// KICKLINE_SET as below.
    #[test]
    #[ignore]
    fn replay_looks() {
        let Ok(paths) = std::env::var("KICKLINE_SET") else { return };
        for p in paths.split(',') {
            let s = SetFile::read(Path::new(p.trim())).unwrap();
            let settings: lumen_core::DirectorSettings = serde_json::from_value(s.header["settings"]["director"].clone()).unwrap();
            let early = s.header["settings"]["fire_early_ms"].as_f64().unwrap_or(0.0) / 1000.0;
            let (mut d, mut auto, mut pal, mut phrase) = (lumen_core::Director::default(), Vec::new(), lumen_core::Palettes::default(), lumen_core::Phrase::default());
            let (roles, audio) = (Default::default(), lumen_core::AudioBands::default());
            let (mut part, mut began, mut look, mut at, mut in_part, mut bars) = (None, 0.0, String::new(), 0.0, 0, 0);
            let (mut looks, mut quick) = (0, Vec::new());
            for i in 0..s.frames.len() {
                let g = |k: &str| s.get(i, k).unwrap_or(-1.0);
                let Some(section) = lumen_core::recording::section_for_mark(g("section").max(0.0) as u8) else { continue };
                let beat = g("beat") - early * g("tempo") / 60.0;
                phrase.update(beat, Some(g("bar_pos")).filter(|b| *b >= 0.0), 4);
                bars += phrase.new_bar as u32;
                if part != Some(section) {
                    if section == lumen_core::Section::Drop {
                        phrase.anchor();
                    }
                    (part, began, in_part) = (Some(section), beat, 0);
                }
                let inp = lumen_core::director::Input { audio: &audio, beat: g("beat"), section, beats_in: (beat - began).max(0.0) as u32, groups: &[], user_playing: false, phrase, steady: g("steady") > 0.5, drops: 0, roles: &roles, idle: false, part_ahead: None, drop_ahead: None, drop: None, shapes: &[] };
                d.step(&settings, &inp, &mut auto, &mut pal);
                if d.look_name != look {
                    let t = g("t");
                    if in_part > 0 && (t - at) * g("tempo") / 60.0 < 15.5 {
                        quick.push(format!("{t:.1}"));
                    }
                    (look, at) = (d.look_name.clone(), t);
                    (looks, in_part) = (looks + 1, in_part + 1);
                }
            }
            println!("{p}: {looks} looks, {bars} bars counted, {} within four bars of the last in the same part: {}", quick.len(), quick.join(" "));
        }
    }

    /// The lights gone before each drop of the recorded sets, had they been:
    /// for how long, and whether the drop came. Those with no drop after them,
    /// and the drops that came without, are listed. KICKLINE_SET as below.
    #[test]
    #[ignore]
    fn list_dark_before_drops() {
        use lumen_core::Section;
        let Ok(paths) = std::env::var("KICKLINE_SET") else { return };
        for p in paths.split(',') {
            let s = SetFile::read(Path::new(p.trim())).unwrap();
            let parts: Vec<_> = s.tracks.iter().map(|t| parts_of(&s, t)).collect();
            let settings = lumen_core::DirectorSettings { on: true, genre: lumen_core::Genre::HardDance, ..Default::default() };
            let early = s.header["settings"]["fire_early_ms"].as_f64().unwrap_or(0.0) / 1000.0;
            let mixes: Vec<(f64, bool)> = s.events.iter().filter(|e| e["e"] == "next").filter_map(|e| Some((e["t"].as_f64()?, !e["content_id"].is_null()))).collect();
            let (mut d, mut auto, mut pal, mut phrase) = (lumen_core::Director::default(), Vec::new(), lumen_core::Palettes::default(), lumen_core::Phrase::default());
            let (roles, audio) = (Default::default(), lumen_core::AudioBands::default());
            let (mut part, mut began, mut track) = (None, 0.0, None);
            // (when it went dark, beats of it so far)
            let mut dark: Option<(f64, f64)> = None;
            let (mut good, mut false_ones, mut without, mut drops, mut looks) = (Vec::new(), Vec::new(), Vec::new(), 0, Vec::new());
            let mut last_beat = 0.0;
            for i in 0..s.frames.len() {
                let g = |k: &str| s.get(i, k).unwrap_or(-1.0);
                let Some(section) = lumen_core::recording::section_for_mark(g("section").max(0.0) as u8) else { continue };
                let (t, beat, tempo, pitch) = (g("t"), g("beat"), g("tempo"), g("lock_pitch"));
                phrase.update(beat, Some(g("bar_pos")).filter(|b| *b >= 0.0), 4);
                let id = s.active_track[i].filter(|_| g("part_by_track") > 0.0 && g("lock_level") == 3.0 && pitch > 0.0);
                if id.is_some() && track != id {
                    if track.is_some() {
                        d.new_track(4.0);
                    }
                    track = id;
                }
                let pos = g("lock_pos_s") + early * pitch;
                let known = id.and_then(|id| parts[id].as_ref());
                let bars = |x: f64| (x / pitch * tempo / 60.0) as f32;
                if part != Some(section) {
                    if section == Section::Drop {
                        phrase.anchor();
                        drops += known.is_some() as u32;
                        match dark.take() {
                            Some((_, beats)) => good.push(beats),
                            None if known.is_some() => without.push(format!("{t:.1}")),
                            None => {}
                        }
                    }
                    (part, began) = (Some(section), beat);
                }
                d.mixing(mixes.iter().rev().find(|m| m.0 <= t).is_some_and(|m| m.1));
                let inp = lumen_core::director::Input { audio: &audio, beat, section, beats_in: (beat - began).max(0.0) as u32, groups: &[], user_playing: false, phrase, steady: g("steady") > 0.5, drops: 0, roles: &roles, idle: false, part_ahead: known.and_then(|p| p.until_change(pos)).map(|x| bars(x) / 4.0), drop_ahead: known.and_then(|p| p.until_drop(pos)).map(bars), drop: known.and_then(|p| p.drop_at(pos)), shapes: &[] };
                d.step(&settings, &inp, &mut auto, &mut pal);
                looks.push((d.look_name.clone(), d.turn(), d.theme().map(|t| t.name())));
                looks.dedup();
                dark = match (d.waits_for_a_drop(), dark) {
                    (true, None) => Some((t, 0.0)),
                    (true, Some((at, b))) => Some((at, b + (beat - last_beat).clamp(0.0, 1.0))),
                    (false, Some((at, b))) => {
                        false_ones.push(format!("{at:.1} ({b:.1} beats)"));
                        None
                    }
                    _ => None,
                };
                last_beat = beat;
            }
            good.sort_by(f64::total_cmp);
            println!("{}: {} min, {drops} drops of known tracks, {} dark first (beats {:.1} to {:.1}, middle {:.1}); no drop after: {:?}; drops without: {:?}; {} looks, {} turned, {} recoloured", p.rsplit('/').next().unwrap_or(p), (s.get(s.frames.len() - 1, "t").unwrap_or(0.0) / 60.0) as u32, good.len(), good.first().unwrap_or(&0.0), good.last().unwrap_or(&0.0), good.get(good.len() / 2).unwrap_or(&0.0), false_ones, without, looks.iter().filter(|l| l.1 == 0).count(), looks.iter().filter(|l| l.1 == 1).count(), looks.iter().filter(|l| l.1 == 2).count());
        }
    }

    /// Every frame of the recordings as a row, for working out rules away from
    /// the code: what was heard, what the lights showed, what listening alone
    /// would show now, and (where the lock claimed a place) the part and the
    /// fullness the track itself gives there. KICKLINE_SET as below;
    /// KICKLINE_STUDY: the file to write.
    #[test]
    #[ignore]
    fn dump_for_study() {
        use std::io::Write;
        let (Ok(paths), Ok(out)) = (std::env::var("KICKLINE_SET"), std::env::var("KICKLINE_STUDY")) else { return };
        let mut out = std::io::BufWriter::new(std::fs::File::create(out).unwrap());
        writeln!(out, "set\tt\tbeat\ttempo\tsteady\tmark\tlock\tpos\tpitch\ttrack\tnewest\tlabel\tsrc\ttrack_full\theard_full\tbelieved\traw_level\traw_sub\traw_bass\traw_lowmid\traw_highmid\traw_high\tv_level\tv_sub\tv_bass\tv_lowmid\tv_highmid\tv_high\tkicks\tsnares\thats\tear\tshown\thit\ttitle").unwrap();
        for (si, p) in paths.split(',').enumerate() {
            let s = SetFile::read(Path::new(p.trim())).unwrap();
            let parts: Vec<_> = s.tracks.iter().map(|t| parts_of(&s, t)).collect();
            let measured: Vec<bool> = s.tracks.iter().map(|t| s.trackmaps.iter().any(|m| m["content_id"] == t["content_id"])).collect();
            let full: Vec<_> = s.tracks.iter().map(fullness_from_waveform).collect();
            let titles: Vec<(f64, &str)> = s.events.iter().filter(|e| e["e"] == "track").filter_map(|e| Some((e["t"].as_f64()?, e["title"].as_str()?))).collect();
            let by_sound_at: Vec<(f64, bool)> = s.events.iter().filter(|e| e["e"] == "lock").filter_map(|e| Some((e["t"].as_f64()?, e["by_sound"].as_bool().unwrap_or(false)))).collect();
            let by_sound = |t: f64| by_sound_at.iter().rev().find(|e| e.0 <= t).is_some_and(|e| e.1);
            let r = s.to_recording();
            // Listening alone: nothing of the track, its bars or its parts.
            // And the hits the listening lands between beats.
            let mut d = lumen_core::SectionDetector::default();
            d.set_profile(lumen_core::Genre::HardDance.profile());
            let (ear, hits): (Vec<_>, Vec<bool>) = r
                .frames
                .iter()
                .map(|f| {
                    d.update(&f.bands, f.beat);
                    (d.current(), d.take_landed())
                })
                .unzip();
            let mut check = lumen_core::trackparts::PlaceCheck::default();
            let mut last_t = 0.0;
            for (i, f) in r.frames.iter().enumerate() {
                let g = |k: &str| s.get(i, k).unwrap_or(-1.0);
                let (pos, pitch) = (g("lock_pos_s"), g("lock_pitch"));
                let id = s.active_track[i].filter(|_| g("lock_level") == 3.0 && pos >= 0.0 && pitch > 0.0);
                let newest_title = titles.iter().rev().find(|e| e.0 <= f.t).map(|e| e.1);
                let title = id.and_then(|id| s.tracks[id]["title"].as_str());
                let newest = title.is_some() && title == newest_title;
                let track_full = id.and_then(|id| full.get(id)?.as_ref()?.before(pos, pitch));
                let raw = |b: lumen_core::AudioBand| f.bands.raw[b.index()] as f64;
                let claim = id.and_then(|id| Some(lumen_core::trackparts::Claim { track: id as u64, pos_s: pos, full: track_full?, newest, by_sound: by_sound(f.t) }));
                let believed = check.tick((f.t - last_t).clamp(0.0, 0.2), raw(lumen_core::AudioBand::Sub) + raw(lumen_core::AudioBand::Bass), raw(lumen_core::AudioBand::Level) > crate::engine::MUSIC_LEVEL as f64, claim);
                last_t = f.t;
                let label = id.and_then(|id| parts.get(id)?.as_ref()?.at(pos));
                let shown = lumen_core::recording::section_for_mark(g("section").max(0.0) as u8);
                let b = &f.bands;
                writeln!(
                    out,
                    "{si}\t{:.3}\t{:.3}\t{:.2}\t{}\t{}\t{}\t{:.2}\t{:.4}\t{}\t{}\t{}\t{}\t{:.3}\t{:.3}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    f.t, f.beat, f.tempo, g("steady"), f.mark, g("lock_level"), pos, pitch,
                    id.map_or(-1, |i| i as i64), newest as u8,
                    label.map_or("-", |l| l.name()),
                    id.map_or("-", |id| if measured[id] { "file" } else { "wave" }),
                    track_full.unwrap_or(-1.0), check.reading.map_or(-1.0, |x| x.0), believed as u8,
                    b.raw.iter().take(6).map(|x| format!("{x:.5}")).collect::<Vec<_>>().join("\t"),
                    b.values.iter().take(6).map(|x| format!("{x:.3}")).collect::<Vec<_>>().join("\t"),
                    b.hits.iter().take(3).map(|x| x.to_string()).collect::<Vec<_>>().join("\t"),
                    ear[i].name(), shown.map_or("-", |x| x.name()), hits[i] as u8, title.unwrap_or(""),
                )
                .unwrap();
            }
        }
    }

    /// A recorded set heard again by the sound-print recogniser, against
    /// music files: which track it says is playing, and where, beside what
    /// the lock said at the time. KICKLINE_SET: one recording; KICKLINE_FILES:
    /// the music files, comma-separated; KICKLINE_OUT: a file for the lines
    /// (one every two seconds: time, the file recognised, place, speed, score,
    /// then the lock's track, level, place, and whether the place was believed).
    #[test]
    #[ignore]
    fn recognise_by_sound() {
        use lumen_audio::soundprint::{Listening, Print, Recogniser, FILE_RATE, RATE};
        let (Ok(set), Ok(files)) = (std::env::var("KICKLINE_SET"), std::env::var("KICKLINE_FILES")) else { return };
        let s = SetFile::read(Path::new(set.trim())).unwrap();
        let prints: Vec<(String, Print)> = std::thread::scope(|sc| {
            let jobs: Vec<_> = files
                .split(',')
                .map(|f| {
                    sc.spawn(move || {
                        let path = Path::new(f.trim());
                        let sound = lumen_audio::trackfile::decode_mono(path, FILE_RATE).unwrap();
                        (path.file_name().unwrap().to_string_lossy().chars().take(40).collect::<String>(), Print::from_samples(&sound, FILE_RATE as f32))
                    })
                })
                .collect();
            jobs.into_iter().map(|j| j.join().unwrap()).collect()
        });
        // KICKLINE_LOGGED: offer only the two tracks rekordbox logged last, as the app does.
        let only_logged = std::env::var("KICKLINE_LOGGED").is_ok();
        let plain = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).take(8).collect::<String>();
        let logged: Vec<(f64, String)> = s.events.iter().filter(|e| e["e"] == "track").filter_map(|e| Some((e["t"].as_f64()?, plain(e["title"].as_str()?)))).collect();
        let (mut heard, mut rec) = (Listening::default(), Recogniser::default());
        let end = s.spectra.last().map_or(0.0, |x| x.0);
        let (mut j, mut fi) = (0usize, 0usize);
        let mut out = String::new();
        let started = std::time::Instant::now();
        let mut n = 0u64;
        while (n as f64) / (RATE as f64) < end {
            let t = n as f64 / RATE as f64;
            while j + 1 < s.spectra.len() && s.spectra[j + 1].0 <= t {
                j += 1;
            }
            let mut p = [0u8; lumen_audio::SPECTRUM_BANDS];
            p.copy_from_slice(&s.spectra[j].1);
            heard.push(&p);
            n += 1;
            if n.is_multiple_of(50) {
                let newest: Vec<&String> = logged.iter().filter(|l| l.0 <= t).map(|l| &l.1).rev().take(2).collect();
                // (The files' names start with an upload id of eight letters and a dash.)
                let offered: Vec<(&str, &Print)> = prints.iter().filter(|(n, _)| !only_logged || newest.contains(&&plain(n.get(9..).unwrap_or(n)))).map(|(n, p)| (n.as_str(), p)).collect();
                let got = rec.step(&heard, &offered).cloned();
                while fi + 1 < s.frames.len() && s.get(fi + 1, "t").unwrap_or(0.0) <= t {
                    fi += 1;
                }
                let lock = s.active_track[fi].map(|a| s.tracks[a]["title"].as_str().unwrap_or("").chars().take(30).collect::<String>()).unwrap_or_default();
                let g = got.map(|g| format!("{}\t{:.2}\t{:.2}\t{:.2}\t{:.2}", g.id, g.found.end_s as f64 + (n - g.mark) as f64 / RATE as f64 * g.found.speed as f64, g.found.speed, g.found.score, g.found.rival)).unwrap_or_else(|| "-\t\t\t\t".into());
                out += &format!("{t:.1}\t{g}\t{lock}\t{}\t{:.2}\t{}\n", s.get(fi, "lock_level").unwrap_or(0.0), s.get(fi, "lock_pos_s").unwrap_or(0.0), s.get(fi, "place_ok").unwrap_or(0.0));
            }
        }
        println!("{} s of set in {:?}", end as u32, started.elapsed());
        match std::env::var("KICKLINE_OUT") {
            Ok(f) => std::fs::write(f, out).unwrap(),
            Err(_) => print!("{out}"),
        }
    }

    /// A recorded set through the app's own path from sound to lock: the
    /// tracks as rekordbox logged them, their music files measured in the
    /// background as the app does it, the recogniser, then the lock with the
    /// beat matcher setting the place on the beat. One line every two
    /// seconds: time, the lock's track, its place, whether the beat matcher
    /// set it, then the recorded lock's track, place and whether that was
    /// believed. KICKLINE_SET, KICKLINE_FILES and KICKLINE_OUT as above.
    #[test]
    #[ignore]
    fn sound_lock_replay() {
        use crate::rekordbox::{match_heard, Heard, Loaded};
        use lumen_audio::soundprint::{Listening, Print, Recogniser, RATE};
        use lumen_core::tracklock::onsets;
        let (Ok(set), Ok(files), Ok(out)) = (std::env::var("KICKLINE_SET"), std::env::var("KICKLINE_FILES"), std::env::var("KICKLINE_OUT")) else { return };
        let s = SetFile::read(Path::new(set.trim())).unwrap();
        let plain = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).take(8).collect::<String>();
        // The recorded tracks with a music file here, measured as the app measures them.
        let mut tracks: Vec<(String, Loaded)> = Vec::new();
        for t in &s.tracks {
            let (Some(id), Some(title)) = (t["content_id"].as_str(), t["title"].as_str()) else { continue };
            let Some(file) = files.split(',').map(|f| Path::new(f.trim())).find(|f| plain(f.file_name().unwrap().to_string_lossy().get(9..).unwrap_or("")) == plain(title)) else { continue };
            let grid: Vec<lumen_core::anlz::GridBeat> = t["grid"].as_array().unwrap().iter().filter_map(|b| Some(lumen_core::anlz::GridBeat { ms: b[0].as_u64()? as u32, in_bar: b[1].as_u64()? as u16, bpm: b[2].as_f64()? as f32 })).collect();
            let a = lumen_core::anlz::Analysis { grid, phrases: None, wave: serde_json::from_value(t["wave"].clone()).unwrap_or_default(), low: serde_json::from_value(t["low"].clone()).unwrap_or_default() };
            tracks.push((plain(title), Loaded::new(id.into(), title.into(), a).measuring(Ok(file.to_path_buf()), None)));
        }
        let waited = std::time::Instant::now();
        while tracks.iter().any(|(_, l)| l.print.get().is_none()) && waited.elapsed().as_secs() < 120 {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        println!("{} tracks with a file: {:?}; prints made in {:?}", tracks.len(), tracks.iter().map(|(_, l)| l.map_status_unnamed()).collect::<Vec<_>>(), waited.elapsed());
        let logged: Vec<(f64, String)> = s.events.iter().filter(|e| e["e"] == "track").filter_map(|e| Some((e["t"].as_f64()?, plain(e["title"].as_str()?)))).collect();
        let r = s.to_recording();
        let rate = lumen_core::tracklock::RATE as f64;
        let (mut heard, mut rec) = (Listening::default(), Recogniser::default());
        let (mut level, mut bass): (Vec<f32>, Vec<f32>) = (Vec::new(), Vec::new());
        let end = s.spectra.last().map_or(0.0, |x| x.0);
        let (mut j, mut fi, mut n) = (0usize, 0usize, 0u64);
        let mut lines = String::new();
        while (n as f64) / (RATE as f64) < end {
            let t = n as f64 / RATE as f64;
            while j + 1 < s.spectra.len() && s.spectra[j + 1].0 <= t {
                j += 1;
            }
            let mut p = [0u8; lumen_audio::SPECTRUM_BANDS];
            p.copy_from_slice(&s.spectra[j].1);
            heard.push(&p);
            n += 1;
            // The loudness and the bass at the beat matcher's rate, as the engine keeps them.
            while (level.len() as f64) / rate <= t {
                while fi + 1 < r.frames.len() && r.frames[fi + 1].t <= level.len() as f64 / rate {
                    fi += 1;
                }
                let b = &r.frames[fi].bands.raw;
                level.push(b[lumen_core::AudioBand::Level.index()]);
                bass.push(b[lumen_core::AudioBand::Sub.index()] + b[lumen_core::AudioBand::Bass.index()]);
            }
            if n % 50 != 0 || level.len() < (12.0 * rate) as usize {
                continue;
            }
            let newest: Vec<&String> = logged.iter().filter(|l| l.0 <= t).map(|l| &l.1).rev().take(2).collect();
            let loaded: Vec<Loaded> = tracks.iter().filter(|(name, _)| newest.contains(&name)).map(|(_, l)| l.clone()).collect();
            let prints: Vec<(&str, &Print)> = loaded.iter().filter_map(|l| Some((l.content_id.as_str(), l.print.get()?.as_ref()))).collect();
            let sound = rec.step(&heard, &prints).cloned();
            let from = level.len().saturating_sub((20.0 * rate) as usize);
            let h = Heard {
                curve: onsets(&level[from..]),
                bass: onsets(&bass[from..]),
                level_env: Vec::new(),
                bass_env: Vec::new(),
                at: Instant::now(),
                tracker_tempo: r.frames[fi].tempo,
                beat_clear: true,
                tempo: r.frames[fi].tempo,
                sound: heard.clone(),
                sound_age_s: 0.0,
                mixed: false,
            };
            let lock = match_heard(None, &h, &loaded, sound.as_ref()).and_then(|x| x.0);
            let was = s.active_track[fi].map(|a| s.tracks[a]["title"].as_str().unwrap_or("").chars().take(30).collect::<String>()).unwrap_or_default();
            let now = lock.map(|l| format!("{}\t{:.3}\t{}\t{:.3}", l.track.label.chars().take(30).collect::<String>(), l.end_s, (l.fit.rival_beat != 0.0) as u8, l.pitch)).unwrap_or_else(|| "-\t\t\t".into());
            lines += &format!("{t:.1}\t{now}\t{was}\t{}\t{:.3}\t{}\n", s.get(fi, "lock_level").unwrap_or(0.0), s.get(fi, "lock_pos_s").unwrap_or(0.0), s.get(fi, "place_ok").unwrap_or(0.0));
        }
        std::fs::write(out, lines).unwrap();
    }

    /// A recorded set for a study: its tracks that have a music file here,
    /// measured as the app measures them, and what had been heard by any
    /// moment of it (asked for in order; None at the end). KICKLINE_SET, KICKLINE_FILES.
    pub(crate) fn with_what_was_heard(study: impl FnOnce(&[crate::rekordbox::Loaded], &mut dyn FnMut(f64) -> Option<crate::rekordbox::Heard>)) {
        use crate::rekordbox::Loaded;
        use lumen_audio::soundprint::{Listening, RATE};
        use lumen_core::tracklock::onsets;
        let (Ok(set), Ok(files)) = (std::env::var("KICKLINE_SET"), std::env::var("KICKLINE_FILES")) else { return };
        let s = SetFile::read(Path::new(set.trim())).unwrap();
        let plain = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect::<String>();
        let mut tracks = Vec::new();
        for t in &s.tracks {
            let (Some(id), Some(title)) = (t["content_id"].as_str(), t["title"].as_str()) else { continue };
            let want: String = plain(title).chars().take(14).collect();
            let Some(file) = files.split(',').map(|f| Path::new(f.trim())).find(|f| plain(&f.file_name().unwrap().to_string_lossy()).contains(&want)) else {
                println!("no file for {title}");
                continue;
            };
            let grid: Vec<lumen_core::anlz::GridBeat> = t["grid"].as_array().unwrap().iter().filter_map(|b| Some(lumen_core::anlz::GridBeat { ms: b[0].as_u64()? as u32, in_bar: b[1].as_u64()? as u16, bpm: b[2].as_f64()? as f32 })).collect();
            let a = lumen_core::anlz::Analysis { grid, phrases: None, wave: serde_json::from_value(t["wave"].clone()).unwrap_or_default(), low: serde_json::from_value(t["low"].clone()).unwrap_or_default() };
            tracks.push(Loaded::new(id.into(), title.into(), a).measuring(Ok(file.to_path_buf()), None));
        }
        while tracks.iter().any(|l| l.fine.get().is_none()) {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        let r = s.to_recording();
        let rate = lumen_core::tracklock::RATE as f64;
        let end = s.spectra.last().map_or(0.0, |x| x.0);
        let mut sound = Listening::default();
        let (mut level, mut bass): (Vec<f32>, Vec<f32>) = (Vec::new(), Vec::new());
        let (mut j, mut fi, mut n) = (0usize, 0usize, 0u64);
        let mut heard = |t: f64| {
            if t > end {
                return None;
            }
            while (n as f64) / (RATE as f64) <= t {
                let at = n as f64 / RATE as f64;
                while j + 1 < s.spectra.len() && s.spectra[j + 1].0 <= at {
                    j += 1;
                }
                let mut p = [0u8; lumen_audio::SPECTRUM_BANDS];
                p.copy_from_slice(&s.spectra[j].1);
                sound.push(&p);
                n += 1;
            }
            while (level.len() as f64) / rate <= t {
                while fi + 1 < r.frames.len() && r.frames[fi + 1].t <= level.len() as f64 / rate {
                    fi += 1;
                }
                let b = &r.frames[fi].bands.raw;
                level.push(b[lumen_core::AudioBand::Level.index()]);
                bass.push(b[lumen_core::AudioBand::Sub.index()] + b[lumen_core::AudioBand::Bass.index()]);
            }
            let from = level.len().saturating_sub((20.0 * rate) as usize);
            let tempo = r.frames[fi].tempo;
            Some(crate::rekordbox::Heard { curve: onsets(&level[from..]), bass: onsets(&bass[from..]), level_env: Vec::new(), bass_env: Vec::new(), at: Instant::now(), tracker_tempo: tempo, beat_clear: true, tempo, sound: sound.clone(), sound_age_s: 0.0, mixed: false })
        };
        study(&tracks, &mut heard);
    }

    /// A stand-in for rekordbox's library, for trying the whole app here
    /// (screenshots, `--audio=file:`): an encrypted master.db listing every
    /// music file, analysis files for the ones a recording has the analysis
    /// of, and a history with the track named by KICKLINE_LOGGED played last.
    /// KICKLINE_SET: recordings; KICKLINE_FILES: music files; KICKLINE_OUT: a
    /// folder to use as HOME (on a Mac or Linux).
    #[test]
    #[ignore]
    fn make_a_stand_in_library() {
        let (Ok(sets), Ok(files), Ok(home)) = (std::env::var("KICKLINE_SET"), std::env::var("KICKLINE_FILES"), std::env::var("KICKLINE_OUT")) else { return };
        let logged = std::env::var("KICKLINE_LOGGED").unwrap_or_default();
        let plain = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).take(8).collect::<String>();
        let sets: Vec<SetFile> = sets.split(',').map(|p| SetFile::read(Path::new(p.trim())).unwrap()).collect();
        let root = Path::new(&home).join("Library/Pioneer/rekordbox");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let c = rusqlite::Connection::open(root.join("master.db")).unwrap();
        c.execute_batch(&format!(
            "PRAGMA key = '{}';
             CREATE TABLE djmdContent (ID TEXT, Title TEXT, ArtistID TEXT, BPM INTEGER, Length INTEGER, AnalysisDataPath TEXT, GenreID TEXT, FolderPath TEXT);
             CREATE TABLE djmdArtist (ID TEXT, Name TEXT);
             CREATE TABLE djmdGenre (ID TEXT, Name TEXT);
             CREATE TABLE djmdSongHistory (ID TEXT, ContentID TEXT, created_at DATETIME);",
            crate::rekordbox::db_key().unwrap()
        ))
        .unwrap();
        let tag = |name: &[u8; 4], each: u32, cols: &[u8]| {
            let mut t = name.to_vec();
            t.extend(24u32.to_be_bytes());
            t.extend(((24 + cols.len()) as u32).to_be_bytes());
            t.extend(each.to_be_bytes());
            t.extend(((cols.len() as u32) / each).to_be_bytes());
            t.extend(0x0096_0000u32.to_be_bytes());
            t.extend(cols);
            t
        };
        for (k, f) in files.split(',').enumerate() {
            let path = Path::new(f.trim());
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            let title: String = name.get(9..).unwrap_or(&name).trim_end_matches(".mp3").replace('_', " ");
            let recorded = sets.iter().flat_map(|s| &s.tracks).find(|t| t["title"].as_str().is_some_and(|t| plain(t) == plain(&title)));
            let (mut anlz, mut bpm) = (String::new(), 15000i64);
            if let Some(t) = recorded {
                let grid = t["grid"].as_array().unwrap();
                bpm = (grid[0][2].as_f64().unwrap_or(150.0) * 100.0) as i64;
                let mut q = b"PQTZ".to_vec();
                q.extend(24u32.to_be_bytes());
                q.extend(((24 + grid.len() * 8) as u32).to_be_bytes());
                q.extend(0u32.to_be_bytes());
                q.extend(0x80000u32.to_be_bytes());
                q.extend((grid.len() as u32).to_be_bytes());
                for b in grid {
                    q.extend((b[1].as_u64().unwrap_or(1) as u16).to_be_bytes());
                    q.extend(((b[2].as_f64().unwrap_or(150.0) * 100.0) as u16).to_be_bytes());
                    q.extend((b[0].as_u64().unwrap_or(0) as u32).to_be_bytes());
                }
                let wave: Vec<u8> = serde_json::from_value(t["wave"].clone()).unwrap_or_default();
                let low: Vec<u8> = serde_json::from_value(t["low"].clone()).unwrap_or_default();
                let mut tags = q;
                tags.extend(tag(b"PWV3", 1, &wave));
                tags.extend(tag(b"PWV7", 3, &low.iter().flat_map(|l| [*l, 0, 0]).collect::<Vec<u8>>()));
                let mut file = b"PMAI".to_vec();
                file.extend(28u32.to_be_bytes());
                file.extend(((28 + tags.len()) as u32).to_be_bytes());
                file.extend([0; 16]);
                file.extend(tags);
                anlz = format!("/PIONEER/USBANLZ/t{k}/ANLZ0000.DAT");
                let at = root.join("share").join(anlz.trim_start_matches('/'));
                std::fs::create_dir_all(at.parent().unwrap()).unwrap();
                std::fs::write(at, file).unwrap();
            }
            c.execute("INSERT INTO djmdContent VALUES (?1, ?2, NULL, ?3, 300, ?4, NULL, ?5)", rusqlite::params![format!("{}", 1000 + k), title, bpm, anlz, path.to_string_lossy()]).unwrap();
            if !logged.is_empty() && plain(&title) == plain(&logged) {
                c.execute("INSERT INTO djmdSongHistory VALUES ('h1', ?1, '2026-12-23 08:00:00.000 +00:00')", [format!("{}", 1000 + k)]).unwrap();
            }
            println!("{title}: {}", if anlz.is_empty() { "in the library" } else { "in the library, with rekordbox's analysis" });
        }
    }

    /// A recorded set through the app's library search: every music file
    /// read into a library as the app reads rekordbox's, the tracks rekordbox
    /// logged offered as logged ones, and the finder asked every two seconds
    /// with the tempo the recording was on. A line is time, the file
    /// recognised ("-": none), its place, speed and score, whether rekordbox
    /// had logged it, and how long the look took (ms).
    /// KICKLINE_SET, KICKLINE_FILES and KICKLINE_OUT as above.
    #[test]
    #[ignore]
    fn recognise_from_library() {
        use crate::library::{kept_of, Finder, Library};
        use crate::rekordbox::{Heard, Loaded, Played};
        use lumen_audio::soundprint::{Listening, RATE};
        let (Ok(set), Ok(files), Ok(out)) = (std::env::var("KICKLINE_SET"), std::env::var("KICKLINE_FILES"), std::env::var("KICKLINE_OUT")) else { return };
        let s = SetFile::read(Path::new(set.trim())).unwrap();
        let plain = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).take(8).collect::<String>();
        let kept = std::env::temp_dir().join(format!("kickline-study-prints-{}", std::process::id()));
        let lib = std::sync::Mutex::new(Library::default());
        lib.lock().unwrap().on = true;
        // (name as the recording would have it, the track made ready as a logged one)
        let mut ready: Vec<(String, Loaded)> = Vec::new();
        let made = std::time::Instant::now();
        for (k, f) in files.split(',').enumerate() {
            let path = Path::new(f.trim());
            let name: String = path.file_name().unwrap().to_string_lossy().get(9..).unwrap_or("").chars().take(36).collect();
            let file = kept_of(path, &format!("f{k}"), &kept).unwrap();
            let (print, at) = file.print;
            // Its tempo from the recording, when the recording has the track (else unknown: every speed is tried).
            let recorded = s.tracks.iter().find(|t| t["title"].as_str().is_some_and(|title| plain(title) == plain(&name)));
            let bpm = recorded.and_then(|t| t["grid"][0][2].as_f64()).unwrap_or(0.0) as f32;
            let mut l = lib.lock().unwrap();
            l.tracks.insert(format!("f{k}"), Played { content_id: format!("f{k}"), title: name.clone(), bpm, ..Default::default() });
            l.add(&format!("f{k}"), &print, at);
            l.add_picture(&format!("f{k}"), &file.picture.0, file.picture.1);
            if let Some(t) = recorded {
                let grid: Vec<lumen_core::anlz::GridBeat> = t["grid"].as_array().unwrap().iter().filter_map(|b| Some(lumen_core::anlz::GridBeat { ms: b[0].as_u64()? as u32, in_bar: b[1].as_u64()? as u16, bpm: b[2].as_f64()? as f32 })).collect();
                let a = lumen_core::anlz::Analysis { grid, phrases: None, wave: serde_json::from_value(t["wave"].clone()).unwrap_or_default(), low: serde_json::from_value(t["low"].clone()).unwrap_or_default() };
                let loaded = Loaded::new(format!("f{k}"), name.clone(), a);
                let _ = loaded.print.set(std::sync::Arc::new(print));
                ready.push((plain(&name), loaded));
            }
        }
        println!("{}; prints in {:?}", lib.lock().unwrap().status(), made.elapsed());
        let logged: Vec<(f64, String)> = s.events.iter().filter(|e| e["e"] == "track").filter_map(|e| Some((e["t"].as_f64()?, plain(e["title"].as_str()?)))).collect();
        let r = s.to_recording();
        let (mut heard, mut finder) = (Listening::default(), Finder::default());
        let end = s.spectra.last().map_or(0.0, |x| x.0);
        let (mut j, mut fi, mut n) = (0usize, 0usize, 0u64);
        let mut lines = String::new();
        while (n as f64) / (RATE as f64) < end {
            let t = n as f64 / RATE as f64;
            while j + 1 < s.spectra.len() && s.spectra[j + 1].0 <= t {
                j += 1;
            }
            let mut p = [0u8; lumen_audio::SPECTRUM_BANDS];
            p.copy_from_slice(&s.spectra[j].1);
            heard.push(&p);
            n += 1;
            if n % 50 != 0 {
                continue;
            }
            while fi + 1 < r.frames.len() && r.frames[fi + 1].t <= t {
                fi += 1;
            }
            let newest: Vec<&String> = logged.iter().filter(|l| l.0 <= t).map(|l| &l.1).rev().take(2).collect();
            let offered: Vec<Loaded> = ready.iter().filter(|(name, _)| newest.contains(&name)).map(|(_, l)| l.clone()).collect();
            let tempo = r.frames[fi].tempo;
            let h = Heard { curve: Vec::new(), bass: Vec::new(), level_env: Vec::new(), bass_env: Vec::new(), at: Instant::now(), tracker_tempo: tempo, beat_clear: tempo > 20.0, tempo, sound: heard.clone(), sound_age_s: 0.0, mixed: false };
            let got = finder.step(&h, &offered, &lib);
            let name = |id: &str| lib.lock().unwrap().tracks.get(id).map(|t| t.title.clone()).unwrap_or_default();
            let g = got.as_ref().map(|g| format!("{}\t{:.2}\t{:.2}\t{:.2}\t{}", name(&g.id), g.found.end_s as f64 + (n - g.mark) as f64 / RATE as f64 * g.found.speed as f64, g.found.speed, g.found.score, offered.iter().any(|l| l.content_id == g.id) as u8)).unwrap_or_else(|| "-\t\t\t\t".into());
            // (Study: how alike the newest 4 s and 2 s alone are where the held track leads.)
            let tails = got.as_ref().and_then(|g| {
                let (print, w) = (finder.print(&g.id, &lib)?, heard.window(g.mark)?);
                let bands = w.len() / lumen_audio::soundprint::window_rows();
                let tail = |rows: usize| lumen_audio::soundprint::find(&w[w.len() - rows * bands..], &print, &[g.found.speed], Some((g.found.end_s, 0.1))).map_or(-1.0, |f| f.score);
                Some(format!("{:.2}\t{:.2}\t{:.2}", tail(150), tail(100), tail(50)))
            }).unwrap_or_default();
            lines += &format!("{t:.1}\t{g}\t{:.0}\t{tempo:.1}\t{tails}\n", finder.look_ms);
        }
        std::fs::write(out, lines).unwrap();
        let _ = std::fs::remove_dir_all(&kept);
    }

    /// A recorded set through the app's whole path from sound to lock, as it
    /// runs: the library search, what is under the held track, and the kicks
    /// between looks. A line every half second: time, the lock's track ("-":
    /// none), its place and speed, how it was found, and the next track once
    /// it is found under it. KICKLINE_SET, KICKLINE_FILES and KICKLINE_OUT
    /// as above; KICKLINE_NO_KICKS leaves the kicks out.
    #[test]
    #[ignore]
    fn replay_the_blends() {
        use crate::library::{kept_of, Finder, Library};
        use crate::rekordbox::{match_heard, on_its_kicks, tell_the_finder, Heard, Loaded, Lock, Played};
        use lumen_audio::soundprint::{Listening, RATE};
        use lumen_core::tracklock::onsets;
        use std::time::Duration;
        let (Ok(set), Ok(files), Ok(out)) = (std::env::var("KICKLINE_SET"), std::env::var("KICKLINE_FILES"), std::env::var("KICKLINE_OUT")) else { return };
        let with_kicks = std::env::var("KICKLINE_NO_KICKS").is_err();
        let s = SetFile::read(Path::new(set.trim())).unwrap();
        let plain = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).take(8).collect::<String>();
        let kept = std::env::temp_dir().join("kickline-study-prints");
        let lib = std::sync::Mutex::new(Library::default());
        lib.lock().unwrap().on = true;
        let mut ready: Vec<Loaded> = Vec::new();
        for (k, f) in files.split(',').enumerate() {
            let path = Path::new(f.trim());
            let name: String = path.file_name().unwrap().to_string_lossy().get(9..).unwrap_or("").chars().take(36).collect();
            let file = kept_of(path, &format!("f{k}"), &kept).unwrap();
            let (print, at) = file.print;
            let recorded = s.tracks.iter().find(|t| t["title"].as_str().is_some_and(|title| plain(title) == plain(&name)));
            // (The others' tempos from KICKLINE_BPMS, {"file name": BPM}: with none known a
            // track is looked for at every speed, which the app never has to do.)
            let known = std::env::var("KICKLINE_BPMS").ok().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str::<std::collections::HashMap<String, f32>>(&t).ok()).unwrap_or_default();
            let bpm = recorded.and_then(|t| t["grid"][0][2].as_f64()).map(|b| b as f32).or_else(|| known.get(&*path.file_name()?.to_string_lossy()).copied()).unwrap_or(0.0);
            let id = recorded.and_then(|t| t["content_id"].as_str()).map_or(format!("f{k}"), String::from);
            let mut l = lib.lock().unwrap();
            l.tracks.insert(id.clone(), Played { content_id: id.clone(), title: name.clone(), bpm, ..Default::default() });
            l.add(&id, &print, at);
            l.add_picture(&id, &file.picture.0, file.picture.1);
            if let Some(t) = recorded {
                let grid: Vec<lumen_core::anlz::GridBeat> = t["grid"].as_array().unwrap().iter().filter_map(|b| Some(lumen_core::anlz::GridBeat { ms: b[0].as_u64()? as u32, in_bar: b[1].as_u64()? as u16, bpm: b[2].as_f64()? as f32 })).collect();
                let a = lumen_core::anlz::Analysis { grid, phrases: None, wave: serde_json::from_value(t["wave"].clone()).unwrap_or_default(), low: serde_json::from_value(t["low"].clone()).unwrap_or_default() };
                let loaded = Loaded::new(id, name.clone(), a);
                let _ = loaded.print.set(std::sync::Arc::new(print));
                let sound = lumen_audio::trackfile::decode_mono(path, lumen_audio::soundprint::FILE_RATE).unwrap();
                let _ = loaded.fine.set(std::sync::Arc::new(lumen_audio::blend::Picture::fine(&sound, lumen_audio::soundprint::FILE_RATE as f32)));
                ready.push(loaded);
            }
        }
        println!("{}; {} of the set's tracks have their file here", lib.lock().unwrap().status(), ready.len());
        let r = s.to_recording();
        let rate = lumen_core::tracklock::RATE as f64;
        let start = Instant::now();
        let (mut heard, mut finder, mut lock) = (Listening::default(), Finder::default(), None::<Lock>);
        finder.fine = ready.iter().filter_map(|t| Some((t.content_id.clone(), t.fine.get()?.clone()))).collect();
        let (mut level, mut bass): (Vec<f32>, Vec<f32>) = (Vec::new(), Vec::new());
        let end = s.spectra.last().map_or(0.0, |x| x.0);
        let (mut j, mut fi, mut n) = (0usize, 0usize, 0u64);
        let mut lines = String::new();
        while (n as f64) / (RATE as f64) < end {
            let t = n as f64 / RATE as f64;
            while j + 1 < s.spectra.len() && s.spectra[j + 1].0 <= t {
                j += 1;
            }
            let mut p = [0u8; lumen_audio::SPECTRUM_BANDS];
            p.copy_from_slice(&s.spectra[j].1);
            // (Recorded about 20 times a second, heard 25 times: between two of them, the one that lies between.)
            if let Some(next) = s.spectra.get(j + 1).filter(|n| t >= s.spectra[j].0 && n.0 - s.spectra[j].0 < 0.2) {
                let w = ((t - s.spectra[j].0) / (next.0 - s.spectra[j].0)) as f32;
                p.iter_mut().zip(&next.1).for_each(|(a, b)| *a = (*a as f32 * (1.0 - w) + *b as f32 * w).round() as u8);
            }
            heard.push(&p);
            n += 1;
            while (level.len() as f64 + 1.0) / rate <= t {
                while fi + 1 < r.frames.len() && r.frames[fi + 1].t <= (level.len() as f64 + 0.5) / rate {
                    fi += 1;
                }
                let b = &r.frames[fi].bands.raw;
                level.push(b[lumen_core::AudioBand::Level.index()]);
                bass.push(b[lumen_core::AudioBand::Sub.index()] + b[lumen_core::AudioBand::Bass.index()]);
            }
            let (look, half) = (heard.total() % finder.every() == 0, n % 25 == 0 || n % 25 == 13);
            if level.len() < (12.0 * rate) as usize || !look && !half {
                continue;
            }
            let from = level.len().saturating_sub((20.0 * rate) as usize);
            let tempo = r.frames[fi].tempo;
            let at = start + Duration::from_secs_f64(level.len() as f64 / rate);
            let h = Heard { curve: onsets(&level[from..]), bass: onsets(&bass[from..]), level_env: Vec::new(), bass_env: Vec::new(), at, tracker_tempo: tempo, beat_clear: tempo > 20.0, tempo, sound: heard.clone(), sound_age_s: (level.len() as f64 / rate - t) as f32, mixed: false };
            if look {
                if let Some(l) = lock.as_ref().filter(|_| with_kicks) {
                    tell_the_finder(&mut finder, &h, l);
                }
                let sound = finder.step(&h, &[], &lib);
                let h = Heard { mixed: finder.under.busy(), ..h };
                lock = match_heard(lock.as_ref(), &h, &ready, sound.as_ref()).and_then(|m| m.0);
                if !with_kicks {
                    lock.iter_mut().for_each(|l| l.kicks = Default::default());
                }
            } else if let Some(better) = lock.as_ref().filter(|l| with_kicks && h.at.saturating_duration_since(l.at) >= Duration::from_millis(450)).and_then(|l| on_its_kicks(l, &h)) {
                lock = Some(better);
            }
            if half {
                let next = finder.next().map_or("-".into(), |n| n.id.clone());
                let l = lock.as_ref().map_or("-\t0\t0\t0".into(), |l| format!("{}\t{:.3}\t{:.4}\t{}", l.track.content_id, l.pos_s(h.at, 0.0), l.pitch, l.kicks.times));
                lines += &format!("{:.2}\t{l}\t{next}\t{:.0}\n", level.len() as f64 / rate, finder.look_ms);
            }
        }
        std::fs::write(out, lines).unwrap();
    }

    /// Could a quick rough search pick the likely tracks out of a whole
    /// library, for the full search to check? Every two seconds of a
    /// recorded set, each music file searched with smaller prints: the rows
    /// averaged over `t` pictures and `b` bands, speeds `s` hundredths apart.
    /// A line is time, file, the variant ("t5b2s2"), score, place, speed.
    /// KICKLINE_SET, KICKLINE_FILES and KICKLINE_OUT as above.
    #[test]
    #[ignore]
    fn rough_search_table() {
        use lumen_audio::soundprint::{find, Listening, Print, BANDS, FILE_RATE, RATE};
        let (Ok(set), Ok(files), Ok(out)) = (std::env::var("KICKLINE_SET"), std::env::var("KICKLINE_FILES"), std::env::var("KICKLINE_OUT")) else { return };
        let s = SetFile::read(Path::new(set.trim())).unwrap();
        // Rows averaged over `t` in time (from the first on) and `b` across the bands.
        // (The band averages are written `b` times over, which scores the same as fewer bands.)
        fn rough(rows: &[f32], t: usize, b: usize) -> Vec<f32> {
            let mut out = Vec::new();
            for block in rows.chunks_exact(t * BANDS) {
                let mut row = [0.0f32; BANDS];
                for r in block.chunks_exact(BANDS) {
                    for k in 0..BANDS {
                        row[k] += r[k] / t as f32;
                    }
                }
                for g in row.chunks_exact_mut(b) {
                    let m = g.iter().sum::<f32>() / b as f32;
                    g.iter_mut().for_each(|v| *v = m);
                }
                out.extend_from_slice(&row);
            }
            out
        }
        // (Rows averaged over, bands averaged over, speeds apart in hundredths.)
        let variants = [(5usize, 1usize, 2i32), (5, 2, 2), (10, 1, 2), (2, 1, 2), (5, 1, 1), (4, 1, 1), (3, 1, 1)];
        let end = s.spectra.last().map_or(0.0, |x| x.0);
        let mut windows: Vec<(f64, Vec<f32>)> = Vec::new();
        let mut heard = Listening::default();
        let (mut j, mut n) = (0usize, 0u64);
        while (n as f64) / (RATE as f64) < end {
            let t = n as f64 / RATE as f64;
            while j + 1 < s.spectra.len() && s.spectra[j + 1].0 <= t {
                j += 1;
            }
            let mut p = [0u8; lumen_audio::SPECTRUM_BANDS];
            p.copy_from_slice(&s.spectra[j].1);
            heard.push(&p);
            n += 1;
            if n % 50 == 0 {
                if let Some(w) = heard.window(n) {
                    windows.push((t, w));
                }
            }
        }
        let files: Vec<&str> = files.split(',').collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let lines = std::sync::Mutex::new(String::new());
        let took = std::sync::Mutex::new(vec![std::time::Duration::ZERO; variants.len()]);
        std::thread::scope(|sc| {
            for _ in 0..2 {
                sc.spawn(|| loop {
                    let k = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let Some(f) = files.get(k) else { break };
                    let path = Path::new(f.trim());
                    let sound = lumen_audio::trackfile::decode_mono(path, FILE_RATE).unwrap();
                    let print = Print::from_samples(&sound, FILE_RATE as f32);
                    let name: String = path.file_name().unwrap().to_string_lossy().chars().take(40).collect();
                    let mut mine = String::new();
                    for (vi, &(t, b, step)) in variants.iter().enumerate() {
                        let speeds: Vec<f32> = (-8 / step..=8 / step).map(|i| 1.0 + (i * step) as f32 * 0.01).collect();
                        let small = Print::from_rows(rough(print.rows(), t, b), 0.0);
                        let started = std::time::Instant::now();
                        for (at, w) in &windows {
                            if let Some(f) = find(&rough(w, t, b), &small, &speeds, None) {
                                // (`find` counts the place in rows at `RATE`: these rows are `t` times as long.)
                                mine += &format!("{at:.1}\t{name}\tt{t}b{b}s{step}\t{:.3}\t{:.2}\t{:.2}\n", f.score, f.end_s * t as f32, f.speed);
                            }
                        }
                        took.lock().unwrap()[vi] += started.elapsed();
                    }
                    lines.lock().unwrap().push_str(&mine);
                });
            }
        });
        let searches = (windows.len() * files.len()).max(1) as f64;
        for (v, d) in variants.iter().zip(took.lock().unwrap().iter()) {
            println!("t{}b{}s{}: {:.2} ms a track a look", v.0, v.1, v.2, d.as_secs_f64() * 1000.0 / searches);
        }
        std::fs::write(out, lines.into_inner().unwrap()).unwrap();
    }

    /// Every two seconds of a recorded set, where each music file's search
    /// finds the last ten seconds heard: the raw material for tuning the
    /// recogniser's rule. KICKLINE_SET, KICKLINE_FILES and KICKLINE_OUT as
    /// above; a line is time, file, place, speed, score, rival.
    #[test]
    #[ignore]
    fn sound_search_table() {
        use lumen_audio::soundprint::{find, speeds, Listening, Print, FILE_RATE, RATE};
        let (Ok(set), Ok(files), Ok(out)) = (std::env::var("KICKLINE_SET"), std::env::var("KICKLINE_FILES"), std::env::var("KICKLINE_OUT")) else { return };
        let s = SetFile::read(Path::new(set.trim())).unwrap();
        let end = s.spectra.last().map_or(0.0, |x| x.0);
        let mut windows: Vec<(f64, Vec<f32>)> = Vec::new();
        let mut heard = Listening::default();
        let (mut j, mut n) = (0usize, 0u64);
        while (n as f64) / (RATE as f64) < end {
            let t = n as f64 / RATE as f64;
            while j + 1 < s.spectra.len() && s.spectra[j + 1].0 <= t {
                j += 1;
            }
            let mut p = [0u8; lumen_audio::SPECTRUM_BANDS];
            p.copy_from_slice(&s.spectra[j].1);
            heard.push(&p);
            n += 1;
            if n % 50 == 0 {
                if let Some(w) = heard.window(n) {
                    windows.push((t, w));
                }
            }
        }
        let files: Vec<&str> = files.split(',').collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let lines = std::sync::Mutex::new(String::new());
        std::thread::scope(|sc| {
            for _ in 0..2 {
                sc.spawn(|| loop {
                    let k = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let Some(f) = files.get(k) else { break };
                    let path = Path::new(f.trim());
                    let sound = lumen_audio::trackfile::decode_mono(path, FILE_RATE).unwrap();
                    let print = Print::from_samples(&sound, FILE_RATE as f32);
                    let name: String = path.file_name().unwrap().to_string_lossy().chars().take(40).collect();
                    let mut mine = String::new();
                    for (t, w) in &windows {
                        if let Some(f) = find(w, &print, &speeds(), None) {
                            mine += &format!("{t:.1}\t{name}\t{:.2}\t{:.2}\t{:.3}\t{:.3}\n", f.end_s, f.speed, f.score, f.rival);
                        }
                    }
                    lines.lock().unwrap().push_str(&mine);
                });
            }
        });
        std::fs::write(out, lines.into_inner().unwrap()).unwrap();
    }

    /// Could the playing track be recognised from its sound before rekordbox
    /// logs it? Every known track of all the recordings is tried, at moments
    /// where the right one is known; one line per try, for study. KICKLINE_SET as below.
    #[test]
    #[ignore]
    fn recognise_tracks() {
        use lumen_core::tracklock::{fit_pitch, onsets, track_curve, RATE};
        let Ok(paths) = std::env::var("KICKLINE_SET") else { return };
        let sets: Vec<SetFile> = paths.split(',').map(|p| SetFile::read(Path::new(p.trim())).unwrap()).collect();
        struct T {
            id: String,
            title: String,
            bpm: f32,
            low: Vec<f32>,
        }
        let mut pool: Vec<T> = Vec::new();
        for t in sets.iter().flat_map(|s| &s.tracks) {
            let id = t["content_id"].as_str().unwrap_or("").to_string();
            let low: Vec<u8> = serde_json::from_value(t["low"].clone()).unwrap_or_default();
            let bpm = t["grid"][0][2].as_f64().unwrap_or(0.0) as f32;
            if low.len() < 150 * 60 || low.len() > 150 * 900 || bpm < 60.0 || pool.iter().any(|p| p.id == id) {
                continue;
            }
            pool.push(T { id, title: t["title"].as_str().unwrap_or("").chars().take(22).collect(), bpm, low: track_curve(&low) });
        }
        println!("POOL {}", pool.len());
        for (si, s) in sets.iter().enumerate() {
            let r = s.to_recording();
            let end = r.frames.last().map_or(0.0, |f| f.t);
            // The low end heard, at the matcher's rate.
            let mut env = vec![0.0f32; (end * RATE as f64) as usize + 1];
            let mut j = 0;
            for (k, e) in env.iter_mut().enumerate() {
                while j + 1 < r.frames.len() && r.frames[j + 1].t <= k as f64 / RATE as f64 {
                    j += 1;
                }
                let b = &r.frames[j].bands.raw;
                *e = b[lumen_core::AudioBand::Sub.index()] + b[lumen_core::AudioBand::Bass.index()];
            }
            // Truth: where each newly logged track was first placed, carried back to its start.
            let logged: Vec<(f64, String)> = s.events.iter().filter(|e| e["e"] == "track").skip(1).filter_map(|e| Some((e["t"].as_f64()?, e["title"].as_str()?.to_string()))).collect();
            for (t, title) in logged {
                let Some(id) = s.tracks.iter().find(|x| x["title"].as_str() == Some(&title)).and_then(|x| x["content_id"].as_str()) else { continue };
                let Some(i) = (0..r.frames.len()).find(|&i| r.frames[i].t >= t && r.frames[i].t < t + 25.0 && s.get(i, "lock_level") == Some(3.0) && s.active_track[i].is_some_and(|a| s.tracks[a]["content_id"] == id)) else { continue };
                let (at, pos, pitch) = (r.frames[i].t, s.get(i, "lock_pos_s").unwrap(), s.get(i, "lock_pitch").unwrap());
                for k in 0..11 {
                    let now = t - 20.0 + 4.0 * k as f64;
                    let truth = pos + (now - at) * pitch;
                    let Some(f) = r.frames.iter().find(|f| f.t >= now) else { continue };
                    if truth < 10.0 || f.tempo < 60.0 {
                        continue;
                    }
                    let window = (truth / pitch).min(20.0);
                    let (a, b) = (((now - window) * RATE as f64).max(0.0) as usize, (now * RATE as f64) as usize);
                    let heard = onsets(&env[a..b.min(env.len())]);
                    let mut got: Vec<(f32, f32, &T)> = std::thread::scope(|sc| {
                        let jobs: Vec<_> = pool.chunks(pool.len().div_ceil(2)).map(|c| { let heard = &heard; sc.spawn(move || c.iter().filter_map(|p| {
                            let v = f.tempo as f32 / p.bpm;
                            if !(0.86..1.16).contains(&v) { return None; }
                            let (fit, _) = fit_pitch(heard, &p.low, v, 240.0 / p.bpm, None)?;
                            Some((fit.score, fit.end_s, p))
                        }).collect::<Vec<_>>()) }).collect();
                        jobs.into_iter().flat_map(|j| j.join().unwrap()).collect()
                    });
                    got.sort_by(|a, b| b.0.total_cmp(&a.0));
                    let right = got.iter().position(|g| g.2.id == id);
                    println!("TRY {si}\t{now:.0}\t{:.0}\t{}\t{}\t{}", now - t, title.chars().take(22).collect::<String>(), right.map_or("-".into(), |i| format!("#{} {:.2} at {:.1} true {truth:.1}", i + 1, got[i].0, got[i].1)), got.iter().take(3).map(|g| format!("{} {:.2}@{:.0}", g.2.title, g.0, g.1)).collect::<Vec<_>>().join(" | "));
                }
            }
        }
    }

    /// The parts worked out from each measured file in the recordings. KICKLINE_SET as below.
    #[test]
    #[ignore]
    fn list_wandering_grids() {
        let Ok(paths) = std::env::var("KICKLINE_SET") else { return };
        let mut seen = std::collections::BTreeSet::new();
        for p in paths.split(',') {
            for t in SetFile::read(Path::new(p.trim())).unwrap().tracks {
                let title = t["title"].as_str().unwrap_or("").to_string();
                let grid: Vec<lumen_core::anlz::GridBeat> = t["grid"].as_array().unwrap().iter().filter_map(|b| Some(lumen_core::anlz::GridBeat { ms: b[0].as_u64()? as u32, in_bar: b[1].as_u64()? as u16, bpm: b[2].as_f64()? as f32 })).collect();
                if grid.is_empty() || !seen.insert(title.clone()) {
                    continue;
                }
                let low = t["low"].as_array().into_iter().flatten().filter_map(|b| Some(b.as_u64()? as u8)).collect();
                let was = lumen_core::anlz::Analysis { grid, phrases: None, wave: Vec::new(), low };
                let now = was.clone().steadied();
                let moved: Vec<u32> = now.grid.iter().filter(|b| !was.grid.iter().any(|w| w.ms.abs_diff(b.ms) < 25)).map(|b| b.ms / 1000).collect();
                let fits = |a: &lumen_core::anlz::Analysis| lumen_core::anlz::fits(&a.low, &a.grid);
                println!("FITS {title}: {:.2}, {:.2} now", fits(&was), fits(&lumen_core::anlz::Analysis { low: was.low.clone(), ..now.clone() }));
                println!("GRID {title}: {} beats, {} now, {} moved over 25 ms {:?}", was.grid.len(), now.grid.len(), moved.len(), moved.first().zip(moved.last()));
            }
        }
    }

    #[test]
    #[ignore]
    fn list_drops() {
        let Ok(paths) = std::env::var("KICKLINE_SET") else { return };
        let mut seen = Vec::new();
        for p in paths.split(',') {
            let s = SetFile::read(Path::new(p.trim())).unwrap();
            for t in s.tracks.iter().filter(|t| s.trackmaps.iter().any(|m| m["content_id"] == t["content_id"])) {
                let title = t["title"].as_str().unwrap_or("").to_string();
                if seen.contains(&title) {
                    continue;
                }
                let Some(parts) = parts_of(&s, t) else { continue };
                println!("DROPS {title}");
                seen.push(title);
                for d in &parts.drops {
                    println!("   {}:{:02} to {}:{:02}  size {:.2}", d.from_s as u32 / 60, d.from_s as u32 % 60, d.to_s as u32 / 60, d.to_s as u32 % 60, d.size);
                }
            }
        }
    }

    /// Kicks in the drops of known tracks in recorded sets, as heard and as the
    /// lights get them. `KICKLINE_SET=a,b cargo test list_kicks_in_drops -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn list_kicks_in_drops() {
        use lumen_core::AudioBand;
        let Ok(paths) = std::env::var("KICKLINE_SET") else { return };
        let mut all = [0u64; 3];
        for p in paths.split(',') {
            let s = SetFile::read(Path::new(p.trim())).unwrap();
            let col = |name: &str| s.fields.iter().position(|f| f == name);
            let (Some(beat), Some(tempo), Some(sub), Some(bass), Some(kick), Some(hits), Some(ok), Some(part)) = (col("beat"), col("tempo"), col("v_sub"), col("v_bass"), col("v_kick"), col("hits_kick"), col("place_ok"), col("part_by_track")) else { continue };
            let mut k = lumen_core::kicks::Kicks::default();
            let mut was: Option<[u64; 3]> = None;
            let mut sum = [0u64; 3];
            for f in &s.frames {
                let mut a = lumen_core::AudioBands::default();
                for (b, i) in [(AudioBand::Sub, sub), (AudioBand::Bass, bass), (AudioBand::Kick, kick)] {
                    a.set(b, f[i] as f32);
                }
                a.hits[0] = f[hits] as u64;
                let on = f[ok] > 0.0 && f[part] == 5.0;
                k.step(&mut a, f[beat], f[tempo], on);
                let now = [f[beat].max(0.0) as u64, f[hits] as u64, a.hits[0]];
                if let Some(w) = was.filter(|w| on && now[0] >= w[0] && now[0] - w[0] < 2) {
                    (0..3).for_each(|i| sum[i] += now[i] - w[i]);
                }
                was = Some(now);
            }
            println!("KICKS {}: {} beats in drops, {} heard, {} for the lights", &p[p.len().saturating_sub(23)..], sum[0], sum[1], sum[2]);
            (0..3).for_each(|i| all[i] += sum[i]);
        }
        println!("KICKS in all: {all:?}");
    }

    /// Where the bass goes out by ear in recorded sets, and how soon a cut
    /// that is put in (6 s of every loud minute, the low end down by 30 dB) is
    /// noticed, and its end. `KICKLINE_SET=a,b cargo test list_bass_cuts -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn list_bass_cuts() {
        use lumen_core::basscut::{BassCut, Heard, LOOK_S};
        let Ok(paths) = std::env::var("KICKLINE_SET") else { return };
        let (mut seconds, mut noticed, mut back, mut missed, mut late) = (0.0, Vec::new(), Vec::new(), 0, 0);
        for p in paths.split(',') {
            let s = SetFile::read(Path::new(p.trim())).unwrap();
            let col = |name: &str| s.fields.iter().position(|f| f == name);
            let (Some(t), Some(pos), Some(pitch), Some(sub), Some(bass), Some(mid), Some(high)) = (col("t"), col("lock_pos_s"), col("lock_pitch"), col("raw_sub"), col("raw_bass"), col("raw_lowmid"), col("raw_highmid")) else { continue };
            let full: Vec<Option<lumen_core::trackparts::Fullness>> = s
                .tracks
                .iter()
                .map(|t| {
                    let times: Vec<f64> = t["grid"].as_array()?.iter().filter_map(|b| Some(b[0].as_f64()? / 1000.0)).collect();
                    let low: Vec<u8> = t["low"].as_array()?.iter().filter_map(|x| Some(x.as_u64()? as u8)).collect();
                    lumen_core::trackparts::Fullness::from_waveform(&times, &low, lumen_core::anlz::WAVE_RATE as f64)
                })
                .collect();
            let ends: Vec<f64> = s.tracks.iter().map(|t| t["grid"].as_array().and_then(|g| g.last()?[0].as_f64()).unwrap_or(0.0) / 1000.0).chain([0.0]).collect();
            for put_in in [false, true] {
                let mut b = BassCut::default();
                let (mut last, mut cut, mut next, mut was): (f64, Option<f64>, f64, f32) = (0.0, None, 60.0, 0.0);
                let (mut seen, mut ended) = (false, None::<f64>);
                let (mut since, mut deepest, mut how, mut left) = (0.0, 0.0f32, (0.0, 0.0), 0.0);
                for (f, track) in s.frames.iter().zip(&s.active_track) {
                    let now = f[t];
                    let place = track.and_then(|k| Some((k as u64, full[k].as_ref()?.lately(f[pos], LOOK_S * f[pitch].max(0.1))?)));
                    let loud = place.is_some_and(|p| p.1 > 0.75) && track.is_some_and(|k| ends[k] - f[pos] > 20.0);
                    if put_in && cut.is_none() && ended.is_none() && now >= next && loud && b.out() == 0.0 && b.knows() {
                        (cut, seen) = (Some(now), false);
                    }
                    if let Some(from) = cut.filter(|c| now > c + 6.0 && loud) {
                        (cut, ended, next) = (None, Some(now), from + 60.0);
                        missed += (!seen) as u32;
                        if !seen {
                            println!("MISSED {} {from:.1}: {:?} {:?}", &p[p.len().saturating_sub(23)..], place, b.how());
                        }
                    }
                    let k = if cut.is_some() { 0.03 } else { 1.0 };
                    let hit = b.tick(now - last, Heard { low: (f[sub] + f[bass]) * k, rest: f[mid] + f[high], due: place, ending: ends[track.unwrap_or(0)] - f[pos] < lumen_core::basscut::ENDING_S, knob: None });
                    last = now;
                    if put_in {
                        if let Some(from) = cut.filter(|_| !seen && b.out() > 0.5) {
                            seen = true;
                            noticed.push(now - from);
                        }
                        if let Some(e) = ended {
                            if hit || now > e + 1.5 {
                                if hit { back.push(now - e) } else if seen { late += 1 }
                                ended = None;
                            }
                        }
                    } else {
                        seconds += if place.is_some() { 1.0 / 44.0 } else { 0.0 };
                        if was == 0.0 && b.out() > 0.0 {
                            (since, deepest) = (now, 0.0);
                            how = b.how();
                            left = track.and_then(|k| s.tracks[k]["grid"].as_array()?.last()?[0].as_f64()).unwrap_or(0.0) / 1000.0 - f[pos];
                        }
                        deepest = b.out().max(deepest);
                        if hit || was > 0.0 && b.out() == 0.0 {
                            let mix = s.events.iter().filter(|e| e["e"] == "lock").filter_map(|e| e["t"].as_f64()).map(|x| x - since).min_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap_or(0.0);
                            println!("BASS {} {since:.1} for {:.1} s, {deepest:.2} out{}, nearest change of track {mix:.0} s, fell in {:.2} s, rest {:.2}, {left:.0} s left, {}", &p[p.len().saturating_sub(23)..], now - since, if hit { ", HIT" } else { "" }, how.0, how.1, track.map_or("", |k| s.tracks[k]["title"].as_str().unwrap_or("")));
                        }
                        was = b.out();
                    }
                }
            }
        }
        for v in [&mut noticed, &mut back] {
            v.sort_by(f64::total_cmp);
        }
        let at = |v: &[f64], q: f64| v.get(((v.len() as f64 * q) as usize).min(v.len().saturating_sub(1))).copied().unwrap_or(0.0);
        println!("{:.0} minutes. Put in: {} noticed after {:.2} s ({:.2} at the latest), {missed} missed; hit after {:.2} s ({:.2}), {late} without", seconds / 60.0, noticed.len(), at(&noticed, 0.5), at(&noticed, 1.0), at(&back, 0.5), at(&back, 1.0));
    }

    #[test]
    #[ignore]
    fn list_measured_parts() {
        let Ok(paths) = std::env::var("KICKLINE_SET") else { return };
        for p in paths.split(',') {
            let s = SetFile::read(Path::new(p.trim())).unwrap();
            for t in s.tracks.iter().filter(|t| s.trackmaps.iter().any(|m| m["content_id"] == t["content_id"])) {
                let Some(parts) = parts_of(&s, t) else { continue };
                let list: Vec<String> = parts.bars.chunk_by(|a, b| a.1 == b.1).map(|r| format!("{} {}:{:02}", r[0].1.name(), r[0].0 as u32 / 60, r[0].0 as u32 % 60)).collect();
                println!("PARTS {}: {}", t["title"].as_str().unwrap_or(""), list.join(", "));
            }
        }
    }

    /// A recorded track's parts from rekordbox's own waveform, standing in
    /// for Kickline's measurements of the music file (which the earlier
    /// recordings don't have): the kick and the bass between kicks from its
    /// low band, 150 columns a second. No highs in it, so groove and
    /// breakdown can't be told apart this way.
    fn parts_from_waveform(t: &serde_json::Value) -> Option<lumen_core::trackparts::TrackParts> {
        let grid: Vec<(f64, u16)> = t["grid"].as_array()?.iter().filter_map(|b| Some((b[0].as_f64()? / 1000.0, b[1].as_u64()? as u16))).collect();
        let wave: Vec<u8> = serde_json::from_value(t["wave"].clone()).ok()?;
        let low: Vec<u8> = serde_json::from_value(t["low"].clone()).ok()?;
        if low.is_empty() {
            return None;
        }
        let rate = lumen_core::anlz::WAVE_RATE as f64;
        let span = |v: &[u8], a: f64, b: f64| -> (f32, f32) {
            let (i, j) = (((a * rate).max(0.0) as usize).min(v.len()), ((b * rate).max(0.0) as usize + 1).min(v.len()));
            if j <= i {
                return (0.0, 0.0);
            }
            let s = &v[i..j];
            (s.iter().map(|&x| x as f32).sum::<f32>() / s.len() as f32, s.iter().copied().max().unwrap_or(0) as f32)
        };
        let levels: Vec<lumen_core::trackparts::BeatLevels> = (0..grid.len())
            .map(|i| {
                let t = grid[i].0;
                let d = if i + 1 < grid.len() { grid[i + 1].0 - t } else { t - grid[i - 1].0 };
                let kick = (span(&low, t - 0.02, t + 0.07).1 - span(&low, t + 0.5 * d, t + 0.95 * d).0).max(0.0);
                lumen_core::trackparts::BeatLevels { kick, bass: span(&low, t + 0.45 * d, t + 0.95 * d).0, mid: 0.0, high: 0.0, level: span(&wave, t, t + d).0 }
            })
            .collect();
        lumen_core::trackparts::TrackParts::new(&grid, &levels)
    }

    /// How full a recorded track's low end is beat by beat, from rekordbox's waveform.
    fn fullness_from_waveform(t: &serde_json::Value) -> Option<lumen_core::trackparts::Fullness> {
        let times: Vec<f64> = t["grid"].as_array()?.iter().filter_map(|b| Some(b[0].as_f64()? / 1000.0)).collect();
        let low: Vec<u8> = serde_json::from_value(t["low"].clone()).ok()?;
        lumen_core::trackparts::Fullness::from_waveform(&times, &low, lumen_core::anlz::WAVE_RATE as f64)
    }

    /// How well a track's parts worked out ahead of time match the DJ's
    /// marks, against the live rules, over the frames where the lock claimed
    /// the place in the track: taken as they are, and only where the place
    /// is believed (what is heard agrees with it), with the live rules
    /// otherwise. KICKLINE_SET as below.
    #[test]
    #[ignore]
    fn score_parts_worked_out_ahead() {
        use lumen_core::Section::*;
        let Ok(paths) = std::env::var("KICKLINE_SET") else { return };
        // Groove and Melodic count as one ("calm"): rekordbox's waveform has no highs to split them.
        let class = |s: lumen_core::Section| match s {
            Drop => 0,
            BuildUp => 1,
            Pause => 3,
            _ => 2,
        };
        const NAMES: [&str; 4] = ["live rules", "worked out ahead, taken as it is", "worked out ahead where the place is believed", "the same frames, live rules"];
        let mut total = [[[0.0f64; 4]; 4]; 4];
        let (mut believed_s, mut claimed_s) = (0.0, 0.0);
        let mut dump = std::env::var("KICKLINE_DUMP").ok().and_then(|p| std::fs::File::create(p).ok()).map(std::io::BufWriter::new);
        for p in paths.split(',') {
            let s = SetFile::read(Path::new(p.trim())).unwrap();
            let parts: Vec<_> = s.tracks.iter().map(|t| parts_of(&s, t)).collect();
            let full: Vec<_> = s.tracks.iter().map(fullness_from_waveform).collect();
            let r = s.to_recording();
            let live = r.replay(lumen_core::Genre::HardDance.profile());
            let mut check = lumen_core::trackparts::PlaceCheck::default();
            let titles: Vec<(f64, &str)> = s.events.iter().filter(|e| e["e"] == "track").filter_map(|e| Some((e["t"].as_f64()?, e["title"].as_str()?))).collect();
            let by_sound_at: Vec<(f64, bool)> = s.events.iter().filter(|e| e["e"] == "lock").filter_map(|e| Some((e["t"].as_f64()?, e["by_sound"].as_bool().unwrap_or(false)))).collect();
            let by_sound = |t: f64| by_sound_at.iter().rev().find(|e| e.0 <= t).is_some_and(|e| e.1);
            let mut next_title = 0;
            let mut m = [[[0.0f64; 4]; 4]; 4];
            // Per track: seconds marked while believed, and of those the seconds each way got right.
            let mut by_track: Vec<[f64; 3]> = vec![[0.0; 3]; s.tracks.len()];
            let show = std::env::var("KICKLINE_TRACK").ok();
            let mut shown_at = -10.0;
            for (i, w) in r.frames.windows(2).enumerate() {
                let dt = (w[1].t - w[0].t).max(0.0);
                let (pos, pitch, level) = (s.get(i, "lock_pos_s").unwrap_or(-1.0), s.get(i, "lock_pitch").unwrap_or(1.0), s.get(i, "lock_level"));
                let id = s.active_track[i].filter(|_| level == Some(3.0));
                let raw = |b: lumen_core::AudioBand| w[0].bands.raw[b.index()] as f64;
                // The newest track rekordbox had logged by then (its "track" events).
                while next_title < titles.len() && titles[next_title].0 <= w[0].t {
                    next_title += 1;
                }
                let newest = next_title.checked_sub(1).map(|k| titles[k].1);
                let claim = id.and_then(|id| Some(lumen_core::trackparts::Claim { track: id as u64, pos_s: pos, full: full.get(id)?.as_ref()?.before(pos, pitch)?, newest: s.tracks[id]["title"].as_str() == newest, by_sound: by_sound(w[0].t) }));
                let believed = check.tick(dt, raw(lumen_core::AudioBand::Sub) + raw(lumen_core::AudioBand::Bass), raw(lumen_core::AudioBand::Level) > crate::engine::MUSIC_LEVEL as f64, claim);
                // KICKLINE_DUMP: four rows a second to a file, for looking into the place check.
                if let (Some(out), true) = (dump.as_mut(), i % 11 == 0) {
                    use std::io::Write;
                    let (h, t) = check.reading.unwrap_or((-1.0, -1.0));
                    let title = id.and_then(|id| s.tracks[id]["title"].as_str()).unwrap_or("");
                    let ahead = id.and_then(|id| parts.get(id)?.as_ref()?.at(pos)).map_or("-", |p| p.name());
                    let _ = writeln!(out, "{}\t{:.2}\t{}\t{:.2}\t{:.3}\t{:.5}\t{:.3}\t{:.3}\t{}\t{}\t{}\t{}\t{}", r.created, w[0].t, id.map_or(-1, |i| i as i64), pos, pitch, raw(lumen_core::AudioBand::Sub) + raw(lumen_core::AudioBand::Bass), h, t, believed as u8, w[0].mark, ahead, live[i].name(), title);
                }
                let Some(ahead) = id.and_then(|id| parts.get(id)?.as_ref()?.at(pos)) else { continue };
                if let (Some(want), Some(id)) = (&show, id) {
                    let title = s.tracks[id]["title"].as_str().unwrap_or("");
                    if title.contains(want.as_str()) && w[0].t - shown_at >= 2.0 {
                        shown_at = w[0].t;
                        let (h, t) = check.reading.unwrap_or((-1.0, -1.0));
                        println!("   {:7.1}s  at {:6.1}s  marked {:8}  ahead {:8}  live {:8}  {}  heard {:.2} track {:.2}", w[0].t, pos, lumen_core::recording::section_for_mark(w[0].mark).map_or("-", |m| m.name()), ahead.name(), live[i].name(), if believed { "believed" } else { "DOUBTED " }, h, t);
                    }
                }
                claimed_s += dt;
                if believed {
                    believed_s += dt;
                }
                let Some(mark) = lumen_core::recording::section_for_mark(w[0].mark) else { continue };
                if let (true, Some(id)) = (believed, id) {
                    by_track[id][0] += dt;
                    by_track[id][1] += if class(mark) == class(ahead) { dt } else { 0.0 };
                    by_track[id][2] += if class(mark) == class(live[i]) { dt } else { 0.0 };
                }
                m[0][class(mark)][class(live[i])] += dt;
                m[1][class(mark)][class(ahead)] += dt;
                if believed {
                    m[2][class(mark)][class(ahead)] += dt;
                    m[3][class(mark)][class(live[i])] += dt;
                }
            }
            let pct = |m: &[[f64; 4]; 4]| 100.0 * (0..4).map(|k| m[k][k]).sum::<f64>() / m.iter().flatten().sum::<f64>().max(1e-9);
            let secs = |m: &[[f64; 4]; 4]| m.iter().flatten().sum::<f64>();
            println!("{}: {:.0} s marked with a place claimed: live {:.1}%, ahead {:.1}%. Believed for {:.0} s of them: ahead {:.1}%, live {:.1}%", r.created, secs(&m[0]), pct(&m[0]), pct(&m[1]), secs(&m[2]), pct(&m[2]), pct(&m[3]));
            for (id, t) in by_track.iter().enumerate().filter(|(_, t)| t[0] >= 5.0) {
                println!("     {:5.0} s  ahead {:3.0}%  live {:3.0}%  {}", t[0], 100.0 * t[1] / t[0], 100.0 * t[2] / t[0], s.tracks[id]["title"].as_str().unwrap_or("?"));
            }
            for k in 0..4 {
                for a in 0..4 {
                    for b in 0..4 {
                        total[k][a][b] += m[k][a][b];
                    }
                }
            }
        }
        println!("The place was believed for {:.0} of the {:.0} s it was claimed ({:.0}%).", believed_s, claimed_s, 100.0 * believed_s / f64::max(claimed_s, 1e-9));
        for (k, name) in NAMES.iter().enumerate() {
            let m = &total[k];
            let all: f64 = m.iter().flatten().sum();
            println!("{name}: {:.1}% of {:.0} s. Rows: marked drop, build-up, calm, pause. Columns: shown as the same.", 100.0 * (0..4).map(|i| m[i][i]).sum::<f64>() / all.max(1e-9), all);
            for row in m {
                println!("   {:6.0} {:6.0} {:6.0} {:6.0}", row[0], row[1], row[2], row[3]);
            }
        }
    }

    /// Score the song-part detector against a recorded set's marks. Point
    /// KICKLINE_SET at a recording (it's skipped otherwise).
    #[test]
    #[ignore]
    fn score_a_recorded_set() {
        let Ok(paths) = std::env::var("KICKLINE_SET") else { return };
        let sets: Vec<lumen_core::recording::Recording> = paths.split(',').map(|p| SetFile::read(Path::new(p.trim())).unwrap().to_recording()).collect();
        let profile = lumen_core::Genre::HardDance.profile();
        for set in &sets { report_marked_time(set); }
        let score = |p: lumen_core::GenreProfile| -> (Vec<f64>, f64) {
            let mut each = Vec::new();
            let mut changes = 0.0;
            for r in &sets {
                let parts = r.replay(p);
                let (ok, n) = r.score(&parts, 10.0, 3.0);
                each.push(ok as f64 / n.max(1) as f64);
                let mins = r.frames.last().map_or(1.0, |f| f.t / 60.0);
                changes += parts.windows(2).filter(|w| w[0] != w[1]).count() as f64 / mins / sets.len() as f64;
            }
            (each, changes)
        };
        let show = |label: &str, p: lumen_core::GenreProfile| {
            let (each, ch) = score(p);
            let mean = each.iter().sum::<f64>() / each.len() as f64;
            println!("{label}: mean {:.0}%  each {:?}  {ch:.1} changes a minute", mean * 100.0, each.iter().map(|a| (a * 100.0).round()).collect::<Vec<_>>());
            mean
        };
        show("now", profile);
        // KICKLINE_SWEEP=1: try how full "full" is and how long groove and
        // breakdown hold, print the best few by mean.
        if std::env::var("KICKLINE_SWEEP").is_ok() {
            let mut tried = Vec::new();
            for full in [0.7, 0.75, 0.8, 0.85, 0.9] {
                for hold in [2, 4] {
                    let p = lumen_core::GenreProfile { full_low: full, hold_bars: hold, ..profile };
                    let (each, ch) = score(p);
                    tried.push((each.iter().sum::<f64>() / each.len() as f64, each, full, hold, ch));
                }
            }
            tried.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (m, each, full, hold, ch) in tried.iter().take(8) {
                println!("{:.0}%  each {:?}  full_low {full} hold {hold}  ({ch:.1} changes a minute)", m * 100.0, each.iter().map(|a| (a * 100.0).round()).collect::<Vec<_>>());
            }
        }
        // KICKLINE_TRY="full_low,hold": score those and list every change of the first set.
        if let Ok(v) = std::env::var("KICKLINE_TRY") {
            let x: Vec<f32> = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
            let p = lumen_core::GenreProfile { full_low: x[0], hold_bars: x[1] as u32, ..profile };
            show("try", p);
            if std::env::var("KICKLINE_LIST").is_ok() {
                let r = &sets[0];
                let parts = r.replay(p);
                for (i, w) in parts.windows(2).enumerate() {
                    if w[0] != w[1] {
                        let f = &r.frames[i + 1];
                        println!("  {:6.1}s {:9} -> {:9} (you: {})", f.t, w[0].name(), w[1].name(), lumen_core::recording::section_for_mark(f.mark).map_or("-", |s| s.name()));
                    }
                }
            }
        }
    }

    #[test]
    fn numbers_are_kept_short() {
        assert_eq!(round(1.0).to_string(), "1");
        assert_eq!(round(0.123456).to_string(), "0.1235");
        assert_eq!(round(f64::NAN).to_string(), "-1");
    }
}
