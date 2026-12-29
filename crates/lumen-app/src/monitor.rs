//! Kickline watching itself during a set: alerts when something's wrong
//! (the beat lost, the output failing, the track never matched…), a note of
//! each in the log with the evidence saved, and a live status file that
//! anything else on the computer (Claude, a script) can read every second.

use crate::trace::Sample;
use serde::Serialize;
use std::path::{Path, PathBuf};

/// Something wrong right now.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Alert {
    pub id: &'static str,
    /// "warn" or "error".
    pub level: &'static str,
    pub message: String,
    pub hint: &'static str,
    /// Seconds since the app started when it began.
    pub since: f64,
}

/// Music is playing (not a pause between tracks).
fn playing(s: &Sample) -> bool {
    s.level > 0.02
}

/// The alerts that hold at the end of `samples` (oldest first, one a
/// second). `look_changes_10s` is how often Auto changed look in the last 10 s.
pub fn evaluate(samples: &[Sample], look_changes_10s: usize) -> Vec<(&'static str, &'static str, String, &'static str)> {
    let mut out = Vec::new();
    let Some(last) = samples.last() else { return out };
    let tail = |n: usize| &samples[samples.len().saturating_sub(n)..];
    let full = |n: usize| samples.len() >= n;

    if last.output_on {
        if let Some(p) = last.ports.iter().find(|p| p.ends_with("not connected")) {
            let what = if p.starts_with("USB") { format!("Lights {p}") } else { format!("Lights network port {p}") };
            out.push(("output_port", "error", what, "Check the adapter and its cable; Kickline sends again as soon as it's back."));
        } else if full(3) && tail(3).iter().all(|s| s.errors > 0) {
            let why = last.last_error.clone().unwrap_or_default();
            out.push(("output_errors", "error", format!("Lights output failing: {why}"), "Check the cable and the node's IP; on macOS allow Kickline under Local Network."));
        }
    }
    if full(10) && tail(10).iter().all(|s| playing(s) && !s.steady) {
        out.push(("beat_lost", "warn", format!("Beat unsure for 10 s (lights at {:.1} BPM)", last.tempo), "Busy or quiet music can do this; it holds the last tempo. With rekordbox, Link on the decks gives the beat directly."));
    }
    if full(5) && tail(5).iter().all(|s| playing(s) && s.clock == "MANUAL") {
        out.push(("typed_tempo", "warn", format!("Lights on the typed tempo ({:.1} BPM) while music plays", last.tempo), "The beat tracker hasn't found the beat yet; tap tempo or wait for a clear kick."));
    }
    let heard_music = samples.iter().any(playing);
    if last.output_on && heard_music && full(10) && tail(10).iter().all(|s| s.level < 0.002) {
        out.push(("no_sound", "warn", "No sound coming in for 10 s".to_string(), "Check the audio source in Music settings (rekordbox direct capture needs rekordbox running)."));
    }
    if let Some(n) = &last.note {
        if n.contains("not following Link") {
            out.push(("link_ignored", "warn", n.clone(), "Turn on LINK on the rekordbox decks, or turn Link off in Kickline."));
        }
    }
    // A track heard for 90 s with a clear beat that never matched.
    if !last.track.is_empty() && last.lock.is_empty() {
        let heard = samples.iter().rev().take_while(|s| s.track == last.track).filter(|s| playing(s) && s.lock.is_empty()).count();
        if heard >= 90 {
            out.push(("no_track_lock", "warn", format!("No place found in \"{}\" after {heard} s", last.track), "Saved what was compared (in the next diagnostics report) so it can be looked at."));
        }
    }
    if look_changes_10s > 6 {
        out.push(("look_flicker", "warn", format!("Auto changed look {look_changes_10s} times in 10 s"), "Switch on a few more looks for this part of the song, or hold Auto (H)."));
    }
    out
}

/// Keeps track of which alerts are active and what to do when one starts.
#[derive(Debug, Default)]
pub struct Monitor {
    pub active: Vec<Alert>,
    /// Every alert raised this session (oldest first, up to 100).
    pub history: Vec<Alert>,
}

impl Monitor {
    /// Update from the newest second; returns the alerts that just started.
    pub fn update(&mut self, samples: &[Sample], look_changes_10s: usize) -> Vec<Alert> {
        let now = samples.last().map_or(0.0, |s| s.t);
        let holding = evaluate(samples, look_changes_10s);
        let mut started = Vec::new();
        let mut next = Vec::new();
        for (id, level, message, hint) in holding {
            match self.active.iter().find(|a| a.id == id) {
                Some(a) => next.push(Alert { message, ..a.clone() }),
                None => {
                    let a = Alert { id, level, message, hint, since: now };
                    started.push(a.clone());
                    next.push(a);
                }
            }
        }
        self.active = next;
        for a in &started {
            self.history.push(a.clone());
        }
        if self.history.len() > 100 {
            self.history.drain(..self.history.len() - 100);
        }
        started
    }
}

/// Where the live status file and saved alerts go.
pub fn status_path() -> PathBuf {
    crate::paths::data_dir().join("status.json")
}

pub fn alerts_dir() -> PathBuf {
    crate::paths::data_dir().join("alerts")
}

/// Write `value` to `path` whole: to a temporary file first, then renamed,
/// so a reader never sees half a file.
pub fn write_atomic(path: &Path, value: &serde_json::Value) -> std::io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(value).unwrap_or_default())?;
    std::fs::rename(&tmp, path)
}

type Job = Box<dyn FnOnce() + Send>;

/// Do `job` (writing a file) on a thread of its own, after those asked for before it.
pub fn write_later(job: impl FnOnce() + Send + 'static) {
    static DESK: std::sync::OnceLock<std::sync::Mutex<std::sync::mpsc::Sender<Job>>> = std::sync::OnceLock::new();
    let desk = DESK.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<Job>();
        let _ = std::thread::Builder::new().name("status-files".into()).spawn(move || rx.into_iter().for_each(|job| job()));
        std::sync::Mutex::new(tx)
    });
    if let Ok(tx) = desk.lock() {
        let _ = tx.send(Box::new(job));
    }
}

/// Wait until all that was asked for is written.
#[cfg(test)]
pub fn finish_writing() {
    let (tx, rx) = std::sync::mpsc::channel();
    write_later(move || {
        let _ = tx.send(());
    });
    let _ = rx.recv();
}

/// Save the evidence for an alert that just started, keeping the newest `keep`.
pub fn save_evidence(dir: &Path, alert: &Alert, evidence: &serde_json::Value, keep: usize) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let stamp = chrono_like_stamp();
    let path = dir.join(format!("{stamp}-{}.json", alert.id));
    write_atomic(&path, &serde_json::json!({ "alert": alert, "evidence": evidence }))?;
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)?.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
    files.sort();
    while files.len() > keep {
        let _ = std::fs::remove_file(files.remove(0));
    }
    Ok(path)
}

/// A sortable UTC time stamp for file names (YYYYMMDD-HHMMSS-mmm).
fn chrono_like_stamp() -> String {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let secs = d.as_secs() as i64;
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // Civil date from days since 1970 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + (month <= 2) as i64;
    format!("{year:04}{month:02}{day:02}-{:02}{:02}{:02}-{:03}", rem / 3600, rem % 3600 / 60, rem % 60, d.subsec_millis())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sec(t: f64) -> Sample {
        Sample { t, clock: "AUDIO", steady: true, tempo: 175.0, level: 0.3, output_on: true, ports: vec!["en9".into()], ..Default::default() }
    }

    fn run(n: usize, f: impl Fn(usize, &mut Sample)) -> Vec<Sample> {
        (0..n)
            .map(|k| {
                let mut s = sec(k as f64);
                f(k, &mut s);
                s
            })
            .collect()
    }

    fn ids(samples: &[Sample], flicker: usize) -> Vec<&'static str> {
        evaluate(samples, flicker).into_iter().map(|a| a.0).collect()
    }

    #[test]
    fn a_good_set_raises_nothing() {
        assert!(ids(&run(120, |_, _| {}), 1).is_empty());
    }

    /// The live report's problems, each one an alert.
    #[test]
    fn each_problem_from_the_live_report_is_an_alert() {
        // The beat unsure, the lights on the typed tempo.
        let s = run(30, |k, s| {
            if k >= 15 {
                s.steady = false;
                s.clock = "MANUAL";
                s.tempo = 165.0;
            }
        });
        let got = ids(&s, 0);
        assert!(got.contains(&"beat_lost") && got.contains(&"typed_tempo"), "{got:?}");
        // The adapter unplugged.
        let s = run(5, |_, s| s.ports = vec!["en9 not connected".into()]);
        assert_eq!(ids(&s, 0), vec!["output_port"]);
        // Errors sending.
        let s = run(5, |_, s| {
            s.errors = 900;
            s.last_error = Some("No route to host (os error 65)".into());
        });
        let a = evaluate(&s, 0);
        assert_eq!(a[0].0, "output_errors");
        assert!(a[0].2.contains("No route to host"));
        // A track playing two minutes without a match.
        let s = run(120, |_, s| s.track = "Te_Voy (Hardtechno)".into());
        assert_eq!(ids(&s, 0), vec!["no_track_lock"]);
        let s = run(120, |k, s| {
            s.track = "Te_Voy (Hardtechno)".into();
            if k > 100 {
                s.lock = "beat Te_Voy @80s score 0.6".into();
            }
        });
        assert!(ids(&s, 0).is_empty(), "matched now");
        // The look flicker.
        assert_eq!(ids(&run(20, |_, _| {}), 261), vec!["look_flicker"]);
        // Link stuck on another tempo.
        let s = run(3, |_, s| s.note = Some("Link says 168.2 BPM but the music is 156.6: not following Link.".into()));
        assert_eq!(ids(&s, 0), vec!["link_ignored"]);
        // The sound stopping after music played.
        assert_eq!(ids(&run(14, |k, s| if k >= 2 { s.level = 0.0 }), 0), vec!["no_sound"]);
    }

    /// From a live report: a minute of silence before the first track raised
    /// "no sound". It's only news when the sound stops after music played.
    #[test]
    fn silence_before_any_music_is_not_an_alert() {
        assert!(!ids(&run(60, |_, s| s.level = 0.0), 0).contains(&"no_sound"));
        let s = run(60, |k, s| {
            if k >= 30 {
                s.level = 0.0;
            }
        });
        assert!(ids(&s, 0).contains(&"no_sound"));
    }

    #[test]
    fn a_pause_between_tracks_is_not_a_lost_beat() {
        let s = run(30, |k, s| {
            if k >= 15 {
                s.steady = false;
                s.level = 0.01;
            }
        });
        assert!(!ids(&s, 0).contains(&"beat_lost"));
    }

    #[test]
    fn an_alert_starts_once_and_ends_when_it_clears() {
        let mut m = Monitor::default();
        let mut samples = run(5, |_, s| s.ports = vec!["en9 not connected".into()]);
        let started = m.update(&samples, 0);
        assert_eq!(started.len(), 1);
        assert_eq!(started[0].since, 4.0);
        samples.push(Sample { t: 5.0, ports: vec!["en9 not connected".into()], ..sec(5.0) });
        assert!(m.update(&samples, 0).is_empty(), "still the same alert");
        assert_eq!(m.active.len(), 1);
        samples.push(sec(6.0));
        m.update(&samples, 0);
        assert!(m.active.is_empty());
        assert_eq!(m.history.len(), 1);
    }

    #[test]
    fn evidence_is_saved_and_only_the_newest_kept() {
        let dir = std::env::temp_dir().join(format!("kickline-alerts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let a = Alert { id: "beat_lost", level: "warn", message: "x".into(), hint: "", since: 1.0 };
        for k in 0..5 {
            save_evidence(&dir, &a, &serde_json::json!({ "k": k }), 3).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
        let files: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
        assert_eq!(files.len(), 3);
        let status = dir.join("status.json");
        write_atomic(&status, &serde_json::json!({ "ok": true })).unwrap();
        let back: serde_json::Value = serde_json::from_slice(&std::fs::read(&status).unwrap()).unwrap();
        assert_eq!(back["ok"], true);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The live status file is written every second, by the thread that sends
    /// to the lights: a disk that took a second over it stopped the lights for
    /// a second. Whoever asks for a write no longer waits for it.
    #[test]
    fn a_slow_disk_holds_nobody_up() {
        let done = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let t = std::time::Instant::now();
        for _ in 0..3 {
            let done = done.clone();
            write_later(move || {
                std::thread::sleep(std::time::Duration::from_millis(100));
                done.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            });
        }
        assert!(t.elapsed().as_millis() < 60, "{:?}", t.elapsed());
        finish_writing();
        assert_eq!(done.load(std::sync::atomic::Ordering::SeqCst), 3, "all written, in the end");
    }

    #[test]
    fn time_stamps_sort_and_look_right() {
        let s = chrono_like_stamp();
        assert_eq!(s.len(), "20261217-083000-123".len(), "{s}");
        assert!(s.starts_with("20"), "{s}");
    }
}
