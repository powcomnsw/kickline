//! Studies of how soon a track can be recognised by its sound, on recorded
//! sets and on blends made here from music files. Every one is an ignored
//! test, run with `--release -- --ignored --nocapture` and told what to work
//! on by the environment.

use crate::set_recording::SetFile;
use lumen_audio::soundprint::{FILE_RATE, RATE};
use lumen_audio::spectrum::{spectrum_of, SPECTRUM_BANDS, SPECTRUM_WINDOW};
use std::path::{Path, PathBuf};

pub type Picture = [u8; SPECTRUM_BANDS];

const FS: f64 = FILE_RATE as f64;

/// A music file read for the study.
pub struct Song {
    pub name: String,
    pub samples: Vec<f32>,
    /// Its tempo (120 to 220) and the time of one of its beats, worked out
    /// from its kicks, for lining two tracks up as a DJ does.
    pub bpm: f64,
    pub beat_s: f64,
}

/// The music files named in KICKLINE_FILES, comma-separated.
pub fn files() -> Vec<PathBuf> {
    std::env::var("KICKLINE_FILES").unwrap_or_default().split(',').filter(|f| !f.trim().is_empty()).map(|f| PathBuf::from(f.trim())).collect()
}

/// A file's name without the upload id in front.
pub fn title(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().get(9..).unwrap_or("").trim_end_matches(".mp3").to_string()
}

pub fn song(path: &Path) -> Song {
    let samples = lumen_audio::trackfile::decode_mono(path, FILE_RATE).unwrap();
    let (bpm, beat_s) = beat_of(&samples);
    Song { name: title(path), samples, bpm, beat_s }
}

/// The steady tempo that fits a track's kicks best, and where its beats fall:
/// the low end's rises, 200 a second, against each tempo's pulse.
fn beat_of(samples: &[f32]) -> (f64, f64) {
    let hop = FILE_RATE as usize / 200;
    let (mut low, mut env) = (0.0f32, Vec::new());
    let k = 1.0 - (-2.0 * std::f32::consts::PI * 120.0 / FILE_RATE as f32).exp();
    for block in samples.chunks(hop) {
        let mut e = 0.0;
        for s in block {
            low += k * (s - low);
            e += low * low;
        }
        env.push((e / block.len() as f32).sqrt());
    }
    let rise: Vec<f64> = env.windows(2).map(|w| (w[1] - w[0]).max(0.0) as f64).collect();
    let pulse = |bpm: f64| {
        let w = 2.0 * std::f64::consts::PI * bpm / 60.0 / 200.0;
        let (mut re, mut im) = (0.0, 0.0);
        for (i, r) in rise.iter().enumerate() {
            re += r * (w * i as f64).cos();
            im += r * (w * i as f64).sin();
        }
        (re.hypot(im), im.atan2(re) / w / 200.0)
    };
    let best = |from: f64, to: f64, step: f64| {
        let n = ((to - from) / step) as usize;
        (0..=n).map(|i| from + i as f64 * step).max_by(|a, b| pulse(*a).0.total_cmp(&pulse(*b).0)).unwrap()
    };
    let rough = best(120.0, 220.0, 0.05);
    let bpm = best(rough - 0.05, rough + 0.05, 0.002);
    (bpm, pulse(bpm).1)
}

/// The spectrum pictures of a sound, 25 a second, as the app takes them of live sound.
pub fn pictures(samples: &[f32]) -> Vec<Picture> {
    let hop = FS / RATE as f64;
    (0..)
        .map(|i| SPECTRUM_WINDOW + (i as f64 * hop).round() as usize)
        .take_while(|end| *end <= samples.len())
        .map(|end| spectrum_of(&samples[end - SPECTRUM_WINDOW..end], FILE_RATE as f32))
        .collect()
}

/// A recording's pictures at 25 a second (the newest one there was at each moment, as the app would have had).
pub fn recorded(s: &SetFile) -> Vec<Picture> {
    let end = s.spectra.last().map_or(0.0, |x| x.0);
    let (mut j, mut n, mut out) = (0usize, 0u64, Vec::new());
    while (n as f64) / (RATE as f64) < end {
        let t = n as f64 / RATE as f64;
        while j + 1 < s.spectra.len() && s.spectra[j + 1].0 <= t {
            j += 1;
        }
        let mut p = [0u8; SPECTRUM_BANDS];
        p.copy_from_slice(&s.spectra[j].1);
        out.push(p);
        n += 1;
    }
    out
}

fn save(path: &Path, p: &[Picture]) {
    std::fs::write(path, p.iter().flatten().copied().collect::<Vec<u8>>()).unwrap();
}

/// How a blend is made. All times in seconds of what is heard.
#[derive(Clone, Copy, Debug)]
pub struct Mix {
    pub what: &'static str,
    /// The outgoing track alone, both together, then the incoming one alone.
    pub alone: f64,
    pub both: f64,
    pub after: f64,
    /// The incoming track's level under the outgoing one (dB), at the start of the blend and at its middle.
    pub from_db: f64,
    pub mid_db: f64,
    /// The incoming track without its bass (under 250 Hz) until the middle, then the outgoing one without its own.
    pub swap_bass: bool,
    /// The outgoing track fades from the middle on (else it stays full until the end of the blend).
    pub fades: bool,
}

/// Blends as DJs make them: 45 s of two tracks.
pub const MIXES: [Mix; 8] = [
    Mix { what: "level_-12", alone: 24.0, both: 48.0, after: 24.0, from_db: -12.0, mid_db: -12.0, swap_bass: false, fades: false },
    Mix { what: "level_-9", alone: 24.0, both: 48.0, after: 24.0, from_db: -9.0, mid_db: -9.0, swap_bass: false, fades: false },
    Mix { what: "level_-6", alone: 24.0, both: 48.0, after: 24.0, from_db: -6.0, mid_db: -6.0, swap_bass: false, fades: false },
    Mix { what: "level_-3", alone: 24.0, both: 48.0, after: 24.0, from_db: -3.0, mid_db: -3.0, swap_bass: false, fades: false },
    Mix { what: "level_0", alone: 24.0, both: 48.0, after: 24.0, from_db: 0.0, mid_db: 0.0, swap_bass: false, fades: false },
    Mix { what: "bass_cut_-6", alone: 24.0, both: 48.0, after: 24.0, from_db: -6.0, mid_db: -6.0, swap_bass: true, fades: false },
    Mix { what: "bass_cut_0", alone: 24.0, both: 48.0, after: 24.0, from_db: 0.0, mid_db: 0.0, swap_bass: true, fades: false },
    Mix { what: "bass_swap_faders", alone: 24.0, both: 48.0, after: 24.0, from_db: -24.0, mid_db: 0.0, swap_bass: true, fades: true },
];

/// Two tracks blended: the outgoing one from `a_from` at its own speed, the
/// incoming one from `b_from`, played at the outgoing one's tempo (pitch and
/// all, as a deck without key lock does) with their beats together.
/// Returns the sound, and the incoming track's playing speed and its place at the time `alone`.
pub fn blend(a: &Song, a_from: f64, b: &Song, b_from: f64, m: &Mix) -> Option<(Vec<f32>, f64, f64)> {
    let speed = a.bpm / b.bpm;
    if !(0.925..=1.075).contains(&speed) {
        return None;
    }
    let total = m.alone + m.both + m.after;
    // The incoming track starts on a beat of the outgoing one: move its start by less than a beat.
    let a_beat = 60.0 / a.bpm;
    let a_phase = ((a_from + m.alone - a.beat_s) / a_beat).rem_euclid(1.0);
    let b_beat = 60.0 / b.bpm;
    let b_phase = ((b_from - b.beat_s) / b_beat).rem_euclid(1.0);
    let b_at = b_from + (a_phase - b_phase).rem_euclid(1.0) * b_beat;
    if ((a_from + m.alone + m.both) * FS) as usize + 2 >= a.samples.len() || ((b_at + (m.both + m.after) * speed) * FS) as usize + 2 >= b.samples.len() {
        return None;
    }
    let read = |s: &[f32], at: f64| {
        let x = at * FS;
        let i = x as usize;
        let f = (x - i as f64) as f32;
        s[i] * (1.0 - f) + s[i + 1] * f
    };
    let gain = |db: f64| 10f64.powf(db / 20.0) as f32;
    // (Two one-pole filters in a row at 250 Hz take a track's bass out.)
    let k = 1.0 - (-2.0 * std::f32::consts::PI * 250.0 / FILE_RATE as f32).exp();
    let (mut la, mut lb) = ([0.0f32; 2], [0.0f32; 2]);
    let without_bass = |x: f32, l: &mut [f32; 2]| {
        l[0] += k * (x - l[0]);
        let y = x - l[0];
        l[1] += k * (y - l[1]);
        y - l[1]
    };
    let mut out = Vec::with_capacity((total * FS) as usize);
    for i in 0..(total * FS) as usize {
        let t = i as f64 / FS;
        let into = (t - m.alone) / m.both;
        let mut sum = 0.0;
        if into < 1.0 {
            let x = read(&a.samples, a_from + t);
            let cut = without_bass(x, &mut la);
            let x = if m.swap_bass && into > 0.5 { cut } else { x };
            sum += x * if m.fades && into > 0.5 { gain(-30.0 * (into - 0.5) * 2.0) } else { 1.0 };
        }
        if into >= 0.0 {
            let x = read(&b.samples, b_at + (t - m.alone) * speed);
            let cut = without_bass(x, &mut lb);
            let x = if m.swap_bass && into < 0.5 { cut } else { x };
            let db = if into < 0.5 { m.from_db + (m.mid_db - m.from_db) * into * 2.0 } else if into < 1.0 { m.mid_db } else { 0.0 };
            sum += x * gain(db);
        }
        out.push(sum * 0.7);
    }
    Some((out, speed, b_at))
}

/// Pairs of tracks to blend: each with the `each` next ones round the list it can be brought to the tempo of.
pub fn pairs(songs: &[Song], each: usize) -> Vec<(usize, usize)> {
    let n = songs.len();
    let mut out = Vec::new();
    for a in 0..n {
        let fits = (1..n).map(|d| (a + d) % n).filter(|&b| (0.925..=1.075).contains(&(songs[a].bpm / songs[b].bpm)));
        out.extend(fits.take(each).map(|b| (a, b)));
    }
    out
}

fn on_two_threads<T: Send, F: Fn(usize) -> T + Sync>(n: usize, f: F) -> Vec<T> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|sc| {
        for _ in 0..2 {
            sc.spawn(|| loop {
                let k = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if k >= n {
                    break;
                }
                let v = f(k);
                out.lock().unwrap().push((k, v));
            });
        }
    });
    let mut v = out.into_inner().unwrap();
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}

/// Everything the studies outside the app need, as plain bytes (64 a picture,
/// 25 pictures a second) in KICKLINE_OUT: each music file (f0.pic…), each
/// recording in KICKLINE_SET (its file name), and blends of KICKLINE_PAIRS
/// pairs a track (index.tsv says what each is).
#[test]
#[ignore]
fn save_pictures_for_study() {
    let Ok(out) = std::env::var("KICKLINE_OUT") else { return };
    let out = Path::new(&out);
    let files = files();
    let mut index = String::new();
    let songs = on_two_threads(files.len(), |k| song(&files[k]));
    for (k, s) in songs.iter().enumerate() {
        index += &format!("file\tf{k}\t{}\t{:.3}\t{:.3}\t{:.1}\n", s.name, s.bpm, s.beat_s, s.samples.len() as f64 / FS);
    }
    on_two_threads(songs.len(), |k| save(&out.join(format!("f{k}.pic")), &pictures(&songs[k].samples)));
    for f in std::env::var("KICKLINE_SET").unwrap_or_default().split(',').filter(|f| !f.is_empty()) {
        let s = SetFile::read(Path::new(f)).unwrap();
        let name = Path::new(f).file_name().unwrap().to_string_lossy().trim_end_matches(".json.gz").to_string();
        save(&out.join(format!("{name}.pic")), &recorded(&s));
        // The tempo the lights were on, every two seconds.
        let mut i = 0;
        let mut tempo = String::new();
        for k in 0..(s.spectra.last().map_or(0.0, |x| x.0) / 2.0) as usize {
            while i + 1 < s.frames.len() && s.get(i + 1, "t").unwrap_or(0.0) <= k as f64 * 2.0 {
                i += 1;
            }
            tempo += &format!("{}\n", s.get(i, "tempo").unwrap_or(0.0));
        }
        std::fs::write(out.join(format!("{name}.tempo")), tempo).unwrap();
        index += &format!("set\t{name}\n");
    }
    let each = std::env::var("KICKLINE_PAIRS").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
    let pairs = pairs(&songs, each);
    let lines = on_two_threads(pairs.len(), |k| {
        let (a, b) = pairs[k];
        let mut lines = String::new();
        // The outgoing track from 55% of the way in; the incoming one from its start.
        let a_from = songs[a].samples.len() as f64 / FS * 0.55;
        for m in &MIXES {
            if let Some((sound, speed, b_at)) = blend(&songs[a], a_from, &songs[b], 0.0, m) {
                let name = format!("b{a}_{b}_{}", m.what);
                save(&out.join(format!("{name}.pic")), &pictures(&sound));
                lines += &format!("blend\t{name}\t{a}\t{b}\t{a_from:.4}\t{b_at:.4}\t{speed:.5}\t{}\t{}\n", m.alone, m.both);
            }
        }
        lines
    });
    index += &lines.concat();
    std::fs::write(out.join("index.tsv"), index).unwrap();
}

/// The ways one track gives way to the next in the blends made here, as a
/// hard dance DJ does it and as the recorded sets have it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    /// Tempo and beats matched, this many bars of both: the incoming track
    /// without its bass and brought up over the first quarter; at the middle,
    /// on the beat, the basses change places; then the outgoing one fades.
    BassSwap(u32),
    /// The same over 32 bars, but from the middle on the outgoing track is
    /// taken away by a high-pass filter turned up, not by its fader.
    FilterSweep,
    /// On a beat, from one to the other with nothing between.
    Cut,
    /// As the recorded sets of December 2026 have it: each track at its own
    /// tempo, not beat matched, over this many seconds, the one down as the other comes up.
    Crossfade(u32),
}

pub const WAYS: [Way; 7] = [Way::BassSwap(16), Way::BassSwap(32), Way::BassSwap(64), Way::FilterSweep, Way::Cut, Way::Crossfade(4), Way::Crossfade(8)];

impl Way {
    pub fn name(self) -> String {
        match self {
            Way::BassSwap(bars) => format!("swap{bars}"),
            Way::FilterSweep => "sweep32".into(),
            Way::Cut => "cut".into(),
            Way::Crossfade(s) => format!("xfade{s}"),
        }
    }
}

/// A blend made by `dj`, and what is true of it. Times are seconds of what is heard.
pub struct Mixed {
    pub sound: Vec<f32>,
    /// The incoming track starts, the lights should be on it (the bass swap;
    /// the middle of a crossfade), and the outgoing one is gone.
    pub start: f64,
    pub swap: f64,
    pub end: f64,
    /// Each track's playing speed, and its place when the sound starts (the
    /// incoming one's is before its first sample).
    pub speeds: (f64, f64),
    pub places: (f64, f64),
}

/// A second-order high-pass filter (Butterworth) whose corner can move as it goes.
#[derive(Default)]
struct Filter {
    x: [f64; 2],
    y: [f64; 2],
}

impl Filter {
    fn high_pass(&mut self, x: f64, hz: f64) -> f64 {
        let k = (std::f64::consts::PI * hz / FS).tan();
        let n = 1.0 / (1.0 + std::f64::consts::SQRT_2 * k + k * k);
        let y = n * (x - 2.0 * self.x[0] + self.x[1]) - 2.0 * (k * k - 1.0) * n * self.y[0] - (1.0 - std::f64::consts::SQRT_2 * k + k * k) * n * self.y[1];
        (self.x, self.y) = ([x, self.x[0]], [y, self.y[0]]);
        y
    }
}

/// Two tracks given to a DJ: `a` gives way to `b` (from its start) so that
/// `a` is gone two seconds before its end, with 24 s of `a` alone before and
/// `after` seconds of `b` alone after. `a_speed`: how fast `a` plays itself.
pub fn dj(a: &Song, b: &Song, way: Way, a_speed: f64, after: f64) -> Option<Mixed> {
    let alone = 24.0;
    let matched = !matches!(way, Way::Crossfade(_));
    let b_speed = if matched { a.bpm * a_speed / b.bpm } else { 1.0 };
    if matched && !(0.94..=1.06).contains(&(b_speed / a_speed)) || !(0.92..=1.08).contains(&b_speed) {
        return None;
    }
    let beat = 60.0 / (a.bpm * a_speed);
    let both = match way {
        Way::BassSwap(bars) => bars as f64 * 4.0 * beat,
        Way::FilterSweep => 128.0 * beat,
        Way::Cut => 0.0,
        Way::Crossfade(s) => s as f64,
    };
    // The blend starts on a phrase of the outgoing track (32 beats), as late as lets it finish.
    let a_len = a.samples.len() as f64 / FS;
    let phrase = 32.0 * 60.0 / a.bpm;
    let latest = a_len - 2.0 - both * a_speed;
    let into = a.beat_s + ((latest - a.beat_s) / phrase).floor() * phrase;
    let a_at = into - alone * a_speed;
    // The incoming track's first beat falls on that phrase line.
    let b_first = b.beat_s.rem_euclid(60.0 / b.bpm);
    let b_at = if matched { b_first - alone * b_speed } else { -alone * b_speed };
    if a_at < 0.0 || (b_at + (alone + both + after) * b_speed) * FS + 2.0 >= b.samples.len() as f64 {
        return None;
    }
    let read = |s: &[f32], at: f64| {
        let x = at * FS;
        if x < 0.0 {
            return 0.0;
        }
        let i = x as usize;
        let f = x - i as f64;
        s[i] as f64 * (1.0 - f) + s[i + 1] as f64 * f
    };
    let db = |v: f64| 10f64.powf(v / 20.0);
    let (mut fa, mut fb): ([Filter; 2], [Filter; 2]) = Default::default();
    let mut sound = Vec::with_capacity(((alone + both + after) * FS) as usize);
    for i in 0..((alone + both + after) * FS) as usize {
        let t = i as f64 / FS;
        // How far into the blend: 0 at its start, 1 at its end.
        let u = if both > 0.0 { (t - alone) / both } else if t < alone { -1.0 } else { 2.0 };
        // Each track's level (dB) and where its bass is cut (Hz; 10: nowhere).
        let half = |down: f64| 0.5 + 0.5 * (down.clamp(0.0, 1.0) * std::f64::consts::PI).cos();
        let ((ga, ca), (gb, cb)) = match way {
            Way::BassSwap(_) | Way::FilterSweep => {
                let a_side = if u < 0.5 { (0.0, 10.0) } else if way == Way::FilterSweep { (0.0, 200.0 * 20f64.powf((u - 0.5) * 2.0)) } else { (-30.0 * (u - 0.5) * 2.0, 200.0) };
                (a_side, (-14.0 * (1.0 - u * 4.0).clamp(0.0, 1.0), if u < 0.5 { 200.0 } else { 10.0 }))
            }
            Way::Cut => ((0.0, 10.0), (0.0, 10.0)),
            Way::Crossfade(_) => ((20.0 * half(u).max(1e-4).log10(), 10.0), (20.0 * half(1.0 - u).max(1e-4).log10(), 10.0)),
        };
        let mut sum = 0.0;
        // (Two filters in a row: an equaliser's low knob turned right down.)
        let [f1, f2] = &mut fa;
        if u < 1.0 {
            sum += f2.high_pass(f1.high_pass(read(&a.samples, a_at + t * a_speed), ca), ca) * db(ga);
        }
        let [f1, f2] = &mut fb;
        if u >= 0.0 {
            sum += f2.high_pass(f1.high_pass(read(&b.samples, b_at + t * b_speed), cb), cb) * db(gb);
        }
        sound.push((sum * 0.6) as f32);
    }
    Some(Mixed { sound, start: alone, swap: alone + both / 2.0, end: alone + both, speeds: (a_speed, b_speed), places: (a_at, b_at) })
}

/// Every way of giving way (`WAYS`) for KICKLINE_PAIRS pairs a track, as
/// pictures in KICKLINE_OUT, and `mixes.tsv` there: a line each with its
/// name, the two files' numbers, start, swap, end, speeds and places
/// (`Mixed`). Every third pair's outgoing track is itself played 3% fast,
/// as it is once it came in through a blend. KICKLINE_SKIP: pairs a track to pass over
/// first (to try a rule on pairs it wasn't made on).
#[test]
#[ignore]
fn save_mixes_for_study() {
    let Ok(out) = std::env::var("KICKLINE_OUT") else { return };
    let num = |k: &str, or: usize| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
    let (each, skip) = (num("KICKLINE_PAIRS", 1), num("KICKLINE_SKIP", 0));
    let files = files();
    let songs = on_two_threads(files.len(), |k| song(&files[k]));
    let n = songs.len();
    // For each way, the tracks it can be done with, going round the list.
    let mut jobs = Vec::new();
    for a in 0..n {
        for matched in [true, false] {
            let fits = (1..n).map(|d| (a + d) % n).filter(|&b| !matched || (0.94..=1.06).contains(&(songs[a].bpm / songs[b].bpm)));
            jobs.extend(fits.skip(skip).take(each).map(|b| (a, b, matched)));
        }
    }
    let lines = on_two_threads(jobs.len(), |k| {
        let (a, b, matched) = jobs[k];
        let a_speed = if matched && k % 3 == 2 { 1.03 } else { 1.0 };
        let mut lines = String::new();
        for way in WAYS.into_iter().filter(|w| matched != matches!(w, Way::Crossfade(_))) {
            let Some(m) = dj(&songs[a], &songs[b], way, a_speed, 24.0) else { continue };
            let name = format!("m{a}_{b}_{}", way.name());
            save(&Path::new(&out).join(format!("{name}.pic")), &pictures(&m.sound));
            lines += &format!("{name}\t{}\t{a}\t{b}\t{:.3}\t{:.3}\t{:.3}\t{:.5}\t{:.5}\t{:.4}\t{:.4}\n", way.name(), m.start, m.swap, m.end, m.speeds.0, m.speeds.1, m.places.0, m.places.1);
        }
        lines
    });
    std::fs::write(Path::new(&out).join("mixes.tsv"), lines.concat()).unwrap();
}

/// The app's own search (`library::Finder`) heard through saved pictures
/// (`save_pictures_for_study`), many times over. KICKLINE_FILES: the library;
/// KICKLINE_JOBS: a file with a line a job, tab-separated: a name, the
/// pictures' file, how many of them to skip first (so the looks fall
/// elsewhere), the tracks to leave out of the library (their numbers in
/// KICKLINE_FILES, comma-separated, or "-"), and the rules ("new"; "cuts"
/// for new but nothing looked for under a held track; "old" for three windows in a row only). KICKLINE_OUT: a line for every look at
/// which the answer changed: job, seconds, track ("-": none), place, speed, score, rule, sure;
/// and "next" for the rule when a track is found under the held one.
/// (Every playing speed is tried, as when no clear beat is heard.)
/// KICKLINE_BPMS: the files' tempos, comma-separated, as rekordbox would have
/// them. Without them the library has none, and a search that goes by
/// tempo tries every speed: the studies ran like that until December 2026 and
/// never saw that a track played at its own tempo was not looked for in a blend.
#[test]
#[ignore]
fn replay_the_finder() {
    use crate::library::{kept_of, Finder, Library};
    use crate::rekordbox::{Heard, Played};
    use lumen_audio::soundprint::{Found, Listening, Recognised};
    use std::sync::Mutex;
    let (Ok(jobs), Ok(out)) = (std::env::var("KICKLINE_JOBS"), std::env::var("KICKLINE_OUT")) else { return };
    let kept = std::env::temp_dir().join("kickline-study-prints");
    let files = files();
    let bpms: Vec<f32> = std::env::var("KICKLINE_BPMS").unwrap_or_default().split(',').filter_map(|v| v.parse().ok()).collect();
    let kept_files = on_two_threads(files.len(), |k| kept_of(&files[k], &format!("f{k}"), &kept).unwrap());
    let jobs: Vec<Vec<String>> = std::fs::read_to_string(jobs).unwrap().lines().map(|l| l.split('\t').map(String::from).collect()).collect();
    let started = std::time::Instant::now();
    // The slowest look, all of them together (ms), and the seconds of sound heard.
    let times = Mutex::new((0.0f32, 0.0f64, 0.0f64));
    let lines = on_two_threads(jobs.len(), |k| {
        let j = &jobs[k];
        let without: Vec<&str> = j[3].split(',').collect();
        let mut lib = Library::default();
        lib.on = true;
        for (k, file) in kept_files.iter().enumerate().filter(|(k, _)| !without.contains(&k.to_string().as_str())) {
            let id = format!("f{k}");
            lib.tracks.insert(id.clone(), Played { content_id: id.clone(), bpm: bpms.get(k).copied().unwrap_or(0.0), ..Default::default() });
            lib.add(&id, &file.print.0, file.print.1.clone());
            lib.add_picture(&id, &file.picture.0, file.picture.1.clone());
        }
        if j[4] == "old" {
            lib.forget_shapes();
        }
        let lib = Mutex::new(lib);
        let bytes = std::fs::read(&j[1]).unwrap();
        let skip: usize = j[2].parse().unwrap();
        let (mut heard, mut finder) = (Listening::default(), Finder::default());
        finder.never_under = j[4] != "new";
        let (mut was, mut next, mut lines) = (String::from("-"), String::new(), String::new());
        for (n1, p) in bytes.chunks_exact(SPECTRUM_BANDS).enumerate().skip(skip) {
            heard.push(p.try_into().unwrap());
            if heard.total() % finder.every() != 0 {
                continue;
            }
            let h = Heard { curve: Vec::new(), bass: Vec::new(), level_env: Vec::new(), bass_env: Vec::new(), at: std::time::Instant::now(), tracker_tempo: 0.0, beat_clear: false, tempo: 0.0, sound: heard.clone(), sound_age_s: 0.0, mixed: false };
            let got = finder.step(&h, &[], &lib);
            let mut t = times.lock().unwrap();
            *t = (t.0.max(finder.look_ms), t.1 + finder.look_ms as f64, t.2);
            drop(t);
            // (Where it is by now: the look may have been a second ago. Another place in the same track is a change too.)
            let got = got.map(|r| Recognised { found: Found { end_s: r.found.end_s + (heard.total() - r.mark) as f32 / RATE * r.found.speed, ..r.found }, mark: heard.total(), ..r });
            let key = got.as_ref().map_or("-".into(), |r| format!("{} {:.0} {}", r.id, (r.found.end_s - (r.mark + skip as u64) as f32 / RATE * r.found.speed) / 2.0, r.sure()));
            if key != was {
                lines += &got.as_ref().map_or(format!("{}\t{:.2}\t-\n", j[0], (n1 + 1) as f32 / RATE), |r| format!("{}\t{:.2}\t{}\t{:.2}\t{:.2}\t{:.2}\t{}\t{}\n", j[0], (n1 + 1) as f32 / RATE, r.id, r.found.end_s, r.found.speed, r.found.score, r.how.name(), r.sure()));
                was = key;
            }
            let under = finder.next().map_or(String::new(), |n| n.id.clone());
            if let Some(n) = finder.next().filter(|_| under != next) {
                lines += &format!("{}\t{:.2}\t{}\t{:.2}\t{:.2}\t{:.2}\tnext\t\n", j[0], (n1 + 1) as f32 / RATE, n.id, n.found.end_s, n.found.speed, n.found.score);
            }
            next = under;
        }
        times.lock().unwrap().2 += heard.total() as f64 / RATE as f64;
        lines
    });
    let (most, all, s) = times.into_inner().unwrap();
    println!("{} jobs in {:?}, the slowest look {most:.0} ms, {:.2} ms of looking a second of sound", jobs.len(), started.elapsed(), all / s);
    std::fs::write(out, lines.concat()).unwrap();
}

/// What is left of blends once the track known to be playing is taken out
/// (`lumen_audio::blend`), second by second, with the truth known: what the
/// search in it finds and how loud each side is, for setting the rules by.
/// KICKLINE_PICS: a folder with the library's pictures (f0.pic…).
/// KICKLINE_JOBS: a line a blend, tab-separated: name, its pictures' file,
/// outgoing and incoming track (numbers), the seconds to look from and to,
/// the two speeds and places at 0 s, the matched speed. KICKLINE_OUT: a line for each look and
/// length of window: name, seconds, window, share of cells clear in the newest 2 s,
/// each side's bass and whole loudness over the newest second, the raw 4 s
/// fits of both tracks where they are, the incoming one's fit in what is
/// left at its true place, then the four likeliest tracks: number, place, speed, score, rival.
#[test]
#[ignore]
fn see_what_is_left() {
    use lumen_audio::blend::{row_of, Left, Picture as Kept};
    use lumen_audio::soundprint::{find_fresh, Found, Listening, Print};
    let (Ok(pics), Ok(jobs), Ok(out)) = (std::env::var("KICKLINE_PICS"), std::env::var("KICKLINE_JOBS"), std::env::var("KICKLINE_OUT")) else { return };
    let read = |p: &str| -> Vec<Picture> { std::fs::read(p).unwrap().chunks_exact(SPECTRUM_BANDS).map(|p| p.try_into().unwrap()).collect() };
    let first = SPECTRUM_WINDOW as f32 / FILE_RATE as f32;
    let files: Vec<Vec<Picture>> = (0..).map(|k| format!("{pics}/f{k}.pic")).take_while(|p| Path::new(p).exists()).map(|p| read(&p)).collect();
    let kept: Vec<Kept> = files.iter().map(|f| Kept::from_pictures(f, first)).collect();
    let rough: Vec<_> = kept.iter().map(Kept::rough).collect();
    let shapes: Vec<_> = files.iter().map(|f| Print::from_pictures(f, first).shapes()).collect();
    let jobs: Vec<Vec<String>> = std::fs::read_to_string(jobs).unwrap().lines().map(|l| l.split('\t').map(String::from).collect()).collect();
    let started = std::time::Instant::now();
    let lines = on_two_threads(jobs.len(), |k| {
        let j = &jobs[k];
        let num = |i: usize| j[i].parse::<f64>().unwrap();
        let (a, b) = (num(2) as usize, num(3) as usize);
        let (from, to) = ((num(4) * 25.0) as usize, (num(5) * 25.0) as usize);
        let heard = read(&j[1]);
        let mut l = Listening::default();
        let (mut lines, mut alone) = (String::new(), None);
        for (n, p) in heard.iter().enumerate().take(to) {
            l.push(p);
            let mark = n + 1;
            if mark < from.max(260) || mark % 25 != 0 {
                continue;
            }
            // (Picture n of what is heard ends at `first` + n / 25 s.)
            let t = (mark - 1) as f64 / 25.0 + first as f64;
            let at = |place: f64, speed: f64| Found { end_s: (place + t * speed) as f32, speed: speed as f32, score: 1.0, rival: 0.0 };
            let (pa, pb) = (at(num(8), num(6)), at(num(9), num(7)));
            let rows: Vec<_> = heard[mark - 250..mark].iter().map(row_of).collect();
            let Some(left) = Left::of(&rows, &kept[a], pa, alone) else { continue };
            if alone.is_none() {
                let mut v = left.level.to_vec();
                v.sort_by(f32::total_cmp);
                alone = Some(v[v.len() / 2]);
            }
            let (bass, all) = (left.sides(25, true), left.sides(25, false));
            let tail = l.shapes(mark as u64, 100);
            let raw = |k: usize, p: Found| tail.as_ref().and_then(|w| find_fresh(w, &shapes[k], &[p.speed], Some((p.end_s, 0.1)))).map_or(0.0, |f| f.score);
            let mut speeds = vec![1.0f32];
            let matched = num(10) as f32;
            if (0.92..=1.08).contains(&matched) && (matched - 1.0).abs() > 0.01 {
                speeds.push((matched * 100.0).round() / 100.0);
            }
            for n in [100usize, 250] {
                let there = left.find(n, &kept[b], &[pb.speed], Some((pb.end_s, 0.1))).map_or(0.0, |f| f.score);
                lines += &format!("{}\t{t:.2}\t{n}\t{:.3}\t{:.1}\t{:.1}\t{:.1}\t{:.1}\t{:.2}\t{:.2}\t{there:.2}", j[0], left.share(50), bass.held, bass.left, all.held, all.left, raw(a, pa), raw(b, pb));
                if let Some(s) = left.search(n) {
                    let mut picked: Vec<(usize, Found)> = (0..rough.len()).filter(|k| *k != a).filter_map(|k| Some((k, s.rough(&rough[k], &speeds, true)?))).collect();
                    picked.sort_by(|x, y| y.1.score.total_cmp(&x.1.score));
                    let mut close: Vec<(usize, Found)> = picked.iter().take(8).filter_map(|(k, f)| Some((*k, left.find(n, &kept[*k], &[f.speed - 0.01, f.speed, f.speed + 0.01], Some((f.end_s, 0.3)))?))).collect();
                    close.sort_by(|x, y| y.1.score.total_cmp(&x.1.score));
                    for (i, (k, f)) in close.iter().take(4).enumerate() {
                        let f = if i < 2 { left.find(n, &kept[*k], &[f.speed], None).unwrap_or(*f) } else { *f };
                        lines += &format!("\t{k}\t{:.2}\t{:.2}\t{:.3}\t{:.3}", f.end_s, f.speed, f.score, f.rival);
                    }
                }
                lines += "\n";
            }
        }
        lines
    });
    println!("{} blends in {:?}", jobs.len(), started.elapsed());
    std::fs::write(out, lines.concat()).unwrap();
}
