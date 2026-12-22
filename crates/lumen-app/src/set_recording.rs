//! Recording a whole set, so it can be replayed and tuned away from the gig.
//!
//! Everything the lights decided from, tick by tick: what the analyser heard
//! (bands, hits), the clock, the song part Kickline chose and your marks of
//! the real one (keys 1 to 5), and the track lock's place. Alongside: the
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
//! - `{"e":"track"|"look"|"lock"|"style"|"alert", "t":…, …}` an event;
//! - `{"track":{…}}` a track's analysis, the first time it's loaded.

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
];

/// Longest set kept: 4 hours.
pub const MAX_S: f64 = 4.0 * 3600.0;

/// A recording in progress.
pub struct SetRecorder {
    tx: Sender<Line>,
    writer: Option<std::thread::JoinHandle<Result<(), String>>>,
    pub path: PathBuf,
    pub started: Instant,
    /// The DJ's mark of the part playing now (0 none, 1-5 as `Section::ALL`).
    pub mark: u8,
    pub frames: u64,
    /// What has been written already, so each change is written once.
    last_look: String,
    last_track: String,
    last_lock: String,
    last_style: String,
    tracks_written: Vec<String>,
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
            last_look: String::new(),
            last_track: String::new(),
            last_lock: String::new(),
            last_style: String::new(),
            tracks_written: Vec::new(),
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

    /// An event, if it changed since the last one of its kind (`key` decides "changed").
    pub fn event(&mut self, kind: &str, key: &str, mut data: serde_json::Value) {
        let t = self.seconds();
        let last = match kind {
            "look" => &mut self.last_look,
            "track" => &mut self.last_track,
            "lock" => &mut self.last_lock,
            "style" => &mut self.last_style,
            _ => {
                data["e"] = kind.into();
                data["t"] = round(t);
                self.send(data);
                return;
            }
        };
        if last == key {
            return;
        }
        *last = key.to_string();
        data["e"] = kind.into();
        data["t"] = round(t);
        self.send(data);
    }

    /// A track's analysis, once per track.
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
#[derive(Debug, Default)]
pub struct SetFile {
    pub header: serde_json::Value,
    pub fields: Vec<String>,
    pub frames: Vec<Vec<f64>>,
    pub events: Vec<serde_json::Value>,
    pub tracks: Vec<serde_json::Value>,
}

#[allow(dead_code)]
impl SetFile {
    /// Read a recording, also one cut short by a crash (up to its last whole line).
    pub fn read(path: &Path) -> Result<Self, String> {
        use std::io::BufRead;
        let f = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let r = std::io::BufReader::new(flate2::read::MultiGzDecoder::new(f));
        let mut out = SetFile::default();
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
                out.frames.push(f.iter().map(|x| x.as_f64().unwrap_or(-1.0)).collect());
            } else if let Some(t) = v.get("track") {
                out.tracks.push(t.clone());
            } else if v.get("e").is_some() {
                out.events.push(v);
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
        for f in &self.frames {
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
            r.frames.push(lumen_core::recording::Frame { t: f[t], beat: f[beat], tempo: f[tempo], peers: 0, bands, mark: f[mark] as u8 });
        }
        r
    }
}

#[cfg(test)]
mod tests {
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

    /// Score the song-part detector against a recorded set's marks. Point
    /// KICKLINE_SET at a recording (it's skipped otherwise).
    #[test]
    #[ignore]
    fn score_a_recorded_set() {
        let Ok(paths) = std::env::var("KICKLINE_SET") else { return };
        let sets: Vec<lumen_core::recording::Recording> = paths.split(',').map(|p| SetFile::read(Path::new(p.trim())).unwrap().to_recording()).collect();
        let profile = lumen_core::Genre::HardDance.profile();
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
        // KICKLINE_SWEEP=1: try sub settings, print the best few by mean.
        if std::env::var("KICKLINE_SWEEP").is_ok() {
            let mut tried = Vec::new();
            for sub in [0.35, 0.4, 0.45, 0.5, 0.55] {
                for high in [0.45, 0.55, 0.65] {
                    for hold in [2, 4] {
                        let p = lumen_core::GenreProfile { drop_sub: sub, drop_high: high, hold_bars: hold, ..profile };
                        let (each, ch) = score(p);
                        tried.push((each.iter().sum::<f64>() / each.len() as f64, each, sub, high, hold, ch));
                    }
                }
            }
            tried.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (m, each, sub, high, hold, ch) in tried.iter().take(8) {
                println!("{:.0}%  each {:?}  drop_sub {sub} drop_high {high} hold {hold}  ({ch:.1} changes a minute)", m * 100.0, each.iter().map(|a| (a * 100.0).round()).collect::<Vec<_>>());
            }
        }
        // KICKLINE_TRY="drop_sub,drop_high,hold": score those and list every change of the first set.
        if let Ok(v) = std::env::var("KICKLINE_TRY") {
            let x: Vec<f32> = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
            let p = lumen_core::GenreProfile { drop_sub: x[0], drop_high: x[1], hold_bars: x[2] as u32, ..profile };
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
