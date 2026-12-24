//! Recognising a track, and the place in it, by its sound.
//!
//! A track's "sound print" is its spectrum picture (`spectrum`) taken 25
//! times a second and gathered into 16 broad bands, keeping only the
//! spectrum's shape and how it differs from the two seconds before: how loud
//! it is overall and how it is equalised drop out. Ten seconds of what is
//! heard, treated the same way, is slid along the print at each playing
//! speed the DJ might use; where the two are alike, that is the track and
//! the place. Unlike the beat matcher (`lumen_core::tracklock`) it tells one
//! track from another, since it goes by everything in the sound and not the
//! kick alone.
//!
//! Tried on a recorded set against fifteen music files: with prints of what
//! comes in from picture to picture, the kick ruled and a wrong track at the
//! same tempo scored as well as the right one one time in 25; with the
//! spectrum's shape, one time in 300.

use crate::spectrum::{spectrum_of, SPECTRUM_BANDS, SPECTRUM_WINDOW};
use std::collections::VecDeque;

/// Pictures a second.
pub const RATE: f32 = 25.0;
/// Broad bands a picture is gathered into.
pub const BANDS: usize = 16;
/// Seconds of what was heard that are matched at a time.
pub const WINDOW_S: f32 = 10.0;
/// Seconds of what was heard that are kept.
pub const KEEP_S: f32 = 20.0;
/// The sample rate a music file is read at for its print (the spectrum
/// picture reaches 16 kHz).
pub const FILE_RATE: u32 = 48_000;

/// The rows in a matching window.
pub fn window_rows() -> usize {
    (WINDOW_S * RATE) as usize
}

/// Pictures the shape is compared with: the two seconds before.
const BEFORE: usize = 50;

/// A picture's shape: gathered into the broad bands, less its own average
/// (so how loud it is overall drops out).
fn shape(picture: &[u8; SPECTRUM_BANDS]) -> [f32; BANDS] {
    let per = SPECTRUM_BANDS / BANDS;
    let mut out = [0.0; BANDS];
    for (b, o) in out.iter_mut().enumerate() {
        *o = picture[b * per..(b + 1) * per].iter().map(|v| *v as f32).sum::<f32>() / per as f32;
    }
    let mean = out.iter().sum::<f32>() / BANDS as f32;
    out.iter_mut().for_each(|o| *o -= mean);
    out
}

/// Turns pictures into a print's rows: each picture's shape less the
/// average shape of the two seconds up to it (so a steady tone, and the
/// DJ's equaliser, drop out).
#[derive(Clone, Debug, Default)]
struct Rows {
    lately: VecDeque<[f32; BANDS]>,
    sum: [f32; BANDS],
}

impl Rows {
    fn next(&mut self, picture: &[u8; SPECTRUM_BANDS]) -> [f32; BANDS] {
        let g = shape(picture);
        self.lately.push_back(g);
        for b in 0..BANDS {
            self.sum[b] += g[b];
        }
        if self.lately.len() > BEFORE + 1 {
            let old = self.lately.pop_front().unwrap();
            for b in 0..BANDS {
                self.sum[b] -= old[b];
            }
        }
        let mut row = [0.0; BANDS];
        for b in 0..BANDS {
            row[b] = g[b] - self.sum[b] / self.lately.len() as f32;
        }
        row
    }
}

/// A track's sound print.
#[derive(Clone, Debug, Default)]
pub struct Print {
    /// `BANDS` values a row, `RATE` rows a second.
    rows: Vec<f32>,
    /// The rows' energy summed up to each row (one more than there are rows).
    energy: Vec<f64>,
    /// The place in the track the first row's picture ends at.
    first_s: f32,
    /// Rows a second: `RATE`, or a third of it for a rough print.
    rate: f32,
}

/// What a saved print starts with.
const SAVED: &[u8; 4] = b"KPR1";

impl Print {
    /// From spectrum pictures `RATE` a second, the first one ending `first_s` into the track.
    pub fn from_pictures(pictures: &[[u8; SPECTRUM_BANDS]], first_s: f32) -> Print {
        let mut rows = Vec::with_capacity(pictures.len() * BANDS);
        let mut maker = Rows::default();
        for p in pictures {
            rows.extend_from_slice(&maker.next(p));
        }
        Print::from_rows(rows, first_s)
    }

    /// From a track's sound (mono, `fs` samples a second).
    pub fn from_samples(samples: &[f32], fs: f32) -> Print {
        let hop = fs as f64 / RATE as f64;
        let mut pictures = Vec::new();
        let mut i = 0usize;
        loop {
            let end = SPECTRUM_WINDOW + (i as f64 * hop).round() as usize;
            if end > samples.len() {
                break;
            }
            pictures.push(spectrum_of(&samples[end - SPECTRUM_WINDOW..end], fs));
            i += 1;
        }
        Print::from_pictures(&pictures, SPECTRUM_WINDOW as f32 / fs)
    }

    /// A print from rows already worked out (`BANDS` values each), the
    /// first one ending `first_s` into the track.
    pub fn from_rows(rows: Vec<f32>, first_s: f32) -> Print {
        Print::at_rate(rows, first_s, RATE)
    }

    fn at_rate(rows: Vec<f32>, first_s: f32, rate: f32) -> Print {
        let mut energy = Vec::with_capacity(rows.len() / BANDS + 1);
        let mut sum = 0.0f64;
        energy.push(0.0);
        for r in rows.chunks_exact(BANDS) {
            sum += r.iter().map(|v| (*v as f64) * (*v as f64)).sum::<f64>();
            energy.push(sum);
        }
        Print { rows, energy, first_s, rate }
    }

    /// The print's rows, `BANDS` values each.
    pub fn rows(&self) -> &[f32] {
        &self.rows
    }

    /// The print as bytes, for keeping on disk: a byte a value.
    pub fn to_bytes(&self) -> Vec<u8> {
        let most = self.rows.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let scale = if most > 0.0 { most / 127.0 } else { 1.0 };
        let mut out = Vec::with_capacity(20 + self.rows.len());
        out.extend_from_slice(SAVED);
        out.extend_from_slice(&self.first_s.to_le_bytes());
        out.extend_from_slice(&self.rate.to_le_bytes());
        out.extend_from_slice(&scale.to_le_bytes());
        out.extend_from_slice(&(self.len() as u32).to_le_bytes());
        out.extend(self.rows.iter().map(|v| (v / scale).round().clamp(-127.0, 127.0) as i8 as u8));
        out
    }

    /// A print read back from `to_bytes` (None: not one).
    pub fn from_bytes(bytes: &[u8]) -> Option<Print> {
        let num = |at: usize| Some(f32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
        if bytes.get(..4)? != SAVED {
            return None;
        }
        let (first_s, rate, scale) = (num(4)?, num(8)?, num(12)?);
        let n = u32::from_le_bytes(bytes.get(16..20)?.try_into().ok()?) as usize;
        let values = bytes.get(20..)?;
        if values.len() != n * BANDS || !(rate > 0.0 && scale > 0.0 && first_s.is_finite()) {
            return None;
        }
        Some(Print::at_rate(values.iter().map(|b| (*b as i8) as f32 * scale).collect(), first_s, rate))
    }

    /// The print with its rows averaged in `ROUGH`s: a third the size, for a
    /// quick first search of many tracks (`rough_window`).
    pub fn rough(&self) -> Print {
        Print::at_rate(averaged(&self.rows), self.first_s + (ROUGH - 1) as f32 / self.rate.max(1e-6), self.rate / ROUGH as f32)
    }

    /// Rows in the print.
    pub fn len(&self) -> usize {
        self.energy.len() - 1
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The place in the track row `k`'s picture ends at.
    pub fn end_s(&self, k: usize) -> f32 {
        self.first_s + k as f32 / self.rate.max(1e-6)
    }
}

/// A track's shapes: its spectrum pictures gathered into the broad bands,
/// each less its own average, but not less the two seconds before as a
/// print's rows are. A window of these is compared less its own average
/// (`find_fresh`), so nothing before the window has a say in it. (After a cut
/// a print's rows still carry the track before for two seconds: over 23
/// tracks started in recorded sets, their first four seconds scored 0.71 as
/// a rule by the rows and 0.87 this way.)
#[derive(Clone, Debug, Default)]
pub struct Shapes {
    rows: Vec<f32>,
    /// The rows summed up to each one, band by band, and their energy.
    sums: Vec<f64>,
    energy: Vec<f64>,
    first_s: f32,
    rate: f32,
}

/// What saved shapes start with.
const SAVED_SHAPES: &[u8; 4] = b"KSH1";

impl Shapes {
    fn new(rows: Vec<f32>, first_s: f32, rate: f32) -> Shapes {
        let n = rows.len() / BANDS;
        let (mut sums, mut energy) = (vec![0.0f64; (n + 1) * BANDS], vec![0.0f64; n + 1]);
        for k in 0..n {
            let mut e = 0.0;
            for b in 0..BANDS {
                let v = rows[k * BANDS + b] as f64;
                sums[(k + 1) * BANDS + b] = sums[k * BANDS + b] + v;
                e += v * v;
            }
            energy[k + 1] = energy[k] + e;
        }
        Shapes { rows, sums, energy, first_s, rate }
    }

    pub fn len(&self) -> usize {
        self.energy.len().saturating_sub(1)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The place in the track row `k`'s picture ends at.
    pub fn end_s(&self, k: usize) -> f32 {
        self.first_s + k as f32 / self.rate.max(1e-6)
    }

    /// The energy of the `m` rows from row `o` on, less their own average.
    fn energy_of(&self, o: usize, m: usize) -> f64 {
        let mut e = self.energy[o + m] - self.energy[o];
        for b in 0..BANDS {
            let d = self.sums[(o + m) * BANDS + b] - self.sums[o * BANDS + b];
            e -= d * d / m as f64;
        }
        e
    }

    /// The shapes with their rows averaged in `ROUGH`s, for a quick first search.
    pub fn rough(&self) -> Shapes {
        Shapes::new(averaged(&self.rows), self.first_s + (ROUGH - 1) as f32 / self.rate.max(1e-6), self.rate / ROUGH as f32)
    }

    /// As bytes, a byte a value (a value is a mean of 0 to 255 levels less another: 127 is never passed by much).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(12 + self.rows.len());
        out.extend_from_slice(SAVED_SHAPES);
        out.extend_from_slice(&self.first_s.to_le_bytes());
        out.extend_from_slice(&self.rate.to_le_bytes());
        out.extend(self.rows.iter().map(|v| v.round().clamp(-127.0, 127.0) as i8 as u8));
        out
    }

    /// Shapes read back from `to_bytes` (None: not some).
    pub fn from_bytes(bytes: &[u8]) -> Option<Shapes> {
        let num = |at: usize| Some(f32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
        if bytes.get(..4)? != SAVED_SHAPES {
            return None;
        }
        let (first_s, rate) = (num(4)?, num(8)?);
        let values = bytes.get(12..)?;
        if values.len() % BANDS != 0 || !(rate > 0.0 && first_s.is_finite()) {
            return None;
        }
        Some(Shapes::new(values.iter().map(|b| (*b as i8) as f32).collect(), first_s, rate))
    }
}

impl Print {
    /// The track's shapes, worked back from the rows: each row is its shape
    /// less the average of the shapes in the two seconds up to it, so with
    /// the ones before known it gives its own. (Each band is out by a steady
    /// amount, the first picture's level, which a window less its own average
    /// takes away; and prints already on disk need no making again.)
    pub fn shapes(&self) -> Shapes {
        let mut out = Vec::with_capacity(self.rows.len());
        let (mut lately, mut sum): (VecDeque<[f64; BANDS]>, [f64; BANDS]) = (VecDeque::new(), [0.0; BANDS]);
        for row in self.rows.chunks_exact(BANDS) {
            if lately.len() > BEFORE {
                let old = lately.pop_front().unwrap();
                for b in 0..BANDS {
                    sum[b] -= old[b];
                }
            }
            // row = shape - (sum + shape) / n, with n pictures in the average.
            let n = lately.len() as f64 + 1.0;
            let mut g = [0.0f64; BANDS];
            if n > 1.0 {
                for b in 0..BANDS {
                    g[b] = (row[b] as f64 * n + sum[b]) / (n - 1.0);
                }
            }
            for b in 0..BANDS {
                sum[b] += g[b];
                out.push(g[b] as f32);
            }
            lately.push_back(g);
        }
        Shapes::new(out, self.first_s, self.rate)
    }
}

/// What has been heard lately, as a print's rows.
#[derive(Clone, Debug, Default)]
pub struct Listening {
    rows: VecDeque<[f32; BANDS]>,
    /// The same pictures' shapes, and whether each had any sound in it.
    shapes: VecDeque<([f32; BANDS], bool)>,
    maker: Rows,
    total: u64,
}

impl Listening {
    /// The newest spectrum picture (call `RATE` times a second).
    pub fn push(&mut self, picture: &[u8; SPECTRUM_BANDS]) {
        let row = self.maker.next(picture);
        self.rows.push_back(row);
        self.shapes.push_back((shape(picture), picture.iter().map(|v| *v as u32).sum::<u32>() > QUIET));
        self.total += 1;
        while self.rows.len() > (KEEP_S * RATE) as usize {
            self.rows.pop_front();
            self.shapes.pop_front();
        }
    }

    /// Pictures heard since the start.
    pub fn total(&self) -> u64 {
        self.total
    }

    /// The window of rows ending with picture number `mark` (counted as
    /// `total` counts), if all of it is still kept.
    pub fn window(&self, mark: u64) -> Option<Vec<f32>> {
        let n = window_rows() as u64;
        let oldest = self.total - self.rows.len() as u64;
        if mark > self.total || mark < oldest + n {
            return None;
        }
        let from = (mark - n - oldest) as usize;
        Some(self.rows.iter().skip(from).take(n as usize).flatten().copied().collect())
    }
}

impl Listening {
    /// The shapes of the `n` pictures ending with picture number `mark`, if
    /// all of them are still kept and there was sound in nearly all of them.
    /// (The music stopping is one big change that fits any track's end: over
    /// 130,000 searches of a wrong track the best single window, 0.86, was
    /// one with a second of silence in it.)
    pub fn shapes(&self, mark: u64, n: usize) -> Option<Vec<f32>> {
        let w = self.shapes_as_heard(mark, n)?;
        let oldest = self.total - self.shapes.len() as u64;
        let quiet = self.shapes.iter().skip((mark - n as u64 - oldest) as usize).take(n).filter(|(_, sound)| !sound).count();
        (quiet <= MOST_QUIET).then_some(w)
    }

    /// The same, silences and all: for following a track that is already
    /// known (hard dance stops dead for a moment before a drop).
    fn shapes_as_heard(&self, mark: u64, n: usize) -> Option<Vec<f32>> {
        let oldest = self.total - self.shapes.len() as u64;
        if mark > self.total || mark < oldest + n as u64 {
            return None;
        }
        Some(self.shapes.iter().skip((mark - n as u64 - oldest) as usize).take(n).flat_map(|(s, _)| *s).collect())
    }
}

/// A picture whose bands add up to no more than this is silence (all of them
/// 3 dB over the quietest level shown), and the most of them a window may hold (0.2 s).
const QUIET: u32 = 8 * SPECTRUM_BANDS as u32;
const MOST_QUIET: usize = 5;

/// Rows of a print that make one row of its rough print.
pub const ROUGH: usize = 3;

/// A window of what was heard (`Listening::window`), for searching rough prints.
/// (Whole threes counted back from the newest row, so the window ends where it did.)
pub fn rough_window(window: &[f32]) -> Vec<f32> {
    let rows = window.len() / BANDS;
    averaged(&window[(rows % ROUGH) * BANDS..])
}

/// Rows averaged in `ROUGH`s from the first on (rows left over at the end are dropped).
fn averaged(rows: &[f32]) -> Vec<f32> {
    let mut out = Vec::with_capacity(rows.len() / ROUGH);
    for block in rows.chunks_exact(ROUGH * BANDS) {
        let mut row = [0.0f32; BANDS];
        for r in block.chunks_exact(BANDS) {
            for b in 0..BANDS {
                row[b] += r[b] / ROUGH as f32;
            }
        }
        out.extend_from_slice(&row);
    }
    out
}

/// Where a window of what was heard is found in a track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    /// The place in the track (seconds at its own speed) at the window's end.
    pub end_s: f32,
    /// Playing speed over the track's own.
    pub speed: f32,
    /// How alike they are there (0 to 1).
    pub score: f32,
    /// How alike they are at the best place at least `RIVAL_S` from there
    /// (0 when only one place was searched).
    pub rival: f32,
}

/// How far off another place must be to count as a rival.
pub const RIVAL_S: f32 = 2.0;

/// The playing speeds searched: 8% either way, a step of 1%.
pub fn speeds() -> Vec<f32> {
    (-8..=8).map(|i| 1.0 + i as f32 * 0.01).collect()
}

/// Find a window of what was heard (`Listening::window`) in `track`, at any
/// of `speeds`; with `near` (a place in seconds and a distance), only that
/// close to it. None when there was nothing to hear, or the track is too short.
pub fn find(heard: &[f32], track: &Print, speeds: &[f32], near: Option<(f32, f32)>) -> Option<Found> {
    let n = heard.len() / BANDS;
    if n < 2 || heard.iter().all(|v| *v == 0.0) {
        return None;
    }
    let mut best: Option<Found> = None;
    // The best score with the window ending at each row of the track, at any speed.
    let mut by_row = vec![0.0f32; track.len()];
    let mut stretched: Vec<f32> = Vec::new();
    for &speed in speeds {
        // What was heard, as it lies in the track: `speed` rows of the track to each row heard.
        let m = ((n - 1) as f32 * speed) as usize + 1;
        if m > track.len() {
            continue;
        }
        stretch(heard, speed, m, &mut stretched);
        let own: f64 = stretched.iter().map(|v| (*v as f64) * (*v as f64)).sum();
        if own < 1e-9 {
            continue;
        }
        let Some((from, to)) = starts(near, m, track.len(), track.first_s, track.rate) else { continue };
        for o in from..=to {
            let theirs = track.energy[o + m] - track.energy[o];
            if theirs < 1e-9 {
                continue;
            }
            let score = (dot(&stretched, &track.rows[o * BANDS..(o + m) * BANDS]) as f64 / (own * theirs).sqrt()) as f32;
            by_row[o + m - 1] = by_row[o + m - 1].max(score);
            if best.is_none_or(|b| score > b.score) {
                best = Some(Found { end_s: track.end_s(o + m - 1), speed, score, rival: 0.0 });
            }
        }
    }
    let mut best = best?;
    best.rival = rival(&by_row, ((best.end_s - track.first_s) * track.rate).round() as usize, track.rate);
    Some(best)
}

/// The least energy a row of a window must have on average to be compared
/// (about half a dB in every band): less is a steady tone or near silence.
const LEAST_ENERGY: f64 = 20.0;

/// Find a window of shapes heard (`Listening::shapes`) in a track's, both
/// less their own average over the window, at any of `speeds`; with `near` (a
/// place in seconds and a distance) only that close to it.
pub fn find_fresh(heard: &[f32], track: &Shapes, speeds: &[f32], near: Option<(f32, f32)>) -> Option<Found> {
    let n = heard.len() / BANDS;
    if n < 2 {
        return None;
    }
    let mut best: Option<Found> = None;
    let mut by_row = vec![0.0f32; track.len()];
    let mut stretched: Vec<f32> = Vec::new();
    for &speed in speeds {
        let m = ((n - 1) as f32 * speed) as usize + 1;
        if m > track.len() {
            continue;
        }
        stretch(heard, speed, m, &mut stretched);
        let mut mean = [0.0f32; BANDS];
        for r in stretched.chunks_exact(BANDS) {
            for b in 0..BANDS {
                mean[b] += r[b] / m as f32;
            }
        }
        for r in stretched.chunks_exact_mut(BANDS) {
            for b in 0..BANDS {
                r[b] -= mean[b];
            }
        }
        let own: f64 = stretched.iter().map(|v| (*v as f64) * (*v as f64)).sum();
        if own < LEAST_ENERGY * m as f64 {
            continue;
        }
        let Some((from, to)) = starts(near, m, track.len(), track.first_s, track.rate) else { continue };
        for o in from..=to {
            let theirs = track.energy_of(o, m);
            if theirs < LEAST_ENERGY * m as f64 {
                continue;
            }
            // (What was heard has no average left, so the track's own drops out of the product.)
            let score = (dot(&stretched, &track.rows[o * BANDS..(o + m) * BANDS]) as f64 / (own * theirs).sqrt()) as f32;
            by_row[o + m - 1] = by_row[o + m - 1].max(score);
            if best.is_none_or(|b| score > b.score) {
                best = Some(Found { end_s: track.end_s(o + m - 1), speed, score, rival: 0.0 });
            }
        }
    }
    let mut best = best?;
    best.rival = rival(&by_row, ((best.end_s - track.first_s) * track.rate).round() as usize, track.rate);
    Some(best)
}

/// The best score away from row `at`.
fn rival(by_row: &[f32], at: usize, rate: f32) -> f32 {
    let apart = (RIVAL_S * rate) as usize;
    by_row.iter().enumerate().filter(|(k, _)| k.abs_diff(at) >= apart).map(|(_, v)| *v).fold(0.0, f32::max)
}

/// What was heard, as it lies in the track: `speed` rows of the track to each row heard, `m` in all.
fn stretch(heard: &[f32], speed: f32, m: usize, out: &mut Vec<f32>) {
    let n = heard.len() / BANDS;
    out.clear();
    for j in 0..m {
        let x = (j as f32 / speed).min((n - 1) as f32);
        let i = (x as usize).min(n - 2);
        let a = x - i as f32;
        for b in 0..BANDS {
            out.push(heard[i * BANDS + b] * (1.0 - a) + heard[(i + 1) * BANDS + b] * a);
        }
    }
}

/// The first and last rows a window of `m` rows may start at in a track of `rows`.
fn starts(near: Option<(f32, f32)>, m: usize, rows: usize, first_s: f32, rate: f32) -> Option<(usize, usize)> {
    let last = rows - m;
    let Some((at, within)) = near else { return Some((0, last)) };
    let row = |s: f32| ((s - first_s) * rate).round() - (m - 1) as f32;
    let (lo, hi) = (row(at - within), row(at + within));
    (hi >= 0.0 && lo <= last as f32).then(|| (lo.max(0.0) as usize, (hi as usize).min(last)))
}

/// The sum of the products, eight at a time (so the compiler can do them side by side).
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut acc = [0.0f32; 8];
    let (ca, cb) = (a.chunks_exact(8), b.chunks_exact(8));
    let tail: f32 = ca.remainder().iter().zip(cb.remainder()).map(|(x, y)| x * y).sum();
    for (x, y) in ca.zip(cb) {
        for k in 0..8 {
            acc[k] += x[k] * y[k];
        }
    }
    acc.iter().sum::<f32>() + tail
}

/// Seconds between the windows matched.
pub const STEP_S: f32 = 2.0;
/// A track is recognised when this many windows in a row are found in it,
/// each where the one before leads: fourteen seconds of it heard. (Two
/// recorded sets against fifteen music files, 12,000 searches of a wrong
/// track: with the score below, three in a row were never wrong and found
/// the right track every time; two in a row were wrong once.)
pub const IN_A_ROW: usize = 3;
/// The least alike a window may be to count. (The same sets: the right
/// track scored 0.82 as a rule and under 0.7 one time in thirty; a wrong
/// one 0.34 as a rule and over 0.7 four times in 12,000.)
pub const MIN_SCORE: f32 = 0.7;
/// How far ahead of every other track searched the windows in a row must be,
/// on average. (With the track playing left out of 29 tracks, three in a row
/// did name a wrong one, 20 times in 136,000 searches: tracks that share a
/// kick, as Timeless and Scrap Attack do. None was 0.2 ahead of the rest; the
/// right track was 99 times in a hundred.) Or this much alike on average,
/// which those never were (0.82 at most): two edits of one recording in a
/// library fit as well as each other.
pub const IN_A_ROW_LEAD: f32 = 0.2;
pub const IN_A_ROW_SCORE: f32 = 0.88;
/// Windows that fit elsewhere in their own track to within this are a kick
/// going round, which another track may share: they must be further ahead.
/// (Heard through the app's own search, which compares the likeliest tracks
/// only, Scrap Attack still passed for Timeless once at 0.2, fitting all over it.)
pub const IN_A_ROW_OWN: f32 = 0.1;
pub const IN_A_ROW_LOOP_LEAD: f32 = 0.3;

/// Whether windows in a row are one track's and no other's: how alike they
/// are, how far ahead of every other track, and of every other place in
/// their own, on average.
fn stands_out(score: f32, lead: f32, own: f32) -> bool {
    score >= IN_A_ROW_SCORE || lead >= if own >= IN_A_ROW_OWN { IN_A_ROW_LEAD } else { IN_A_ROW_LOOP_LEAD }
}
/// How far (seconds) a window may be found from where the one before leads.
pub const IN_STEP_S: f32 = 0.1;
/// The least alike a window may be where a recognised track leads, for the
/// track to be followed on (only that one place is looked at, so less will do).
pub const FOLLOW_SCORE: f32 = 0.5;
/// A recognised track is let go when this many windows in a row aren't found where it leads.
pub const LET_GO: u32 = 3;
/// The newest seconds of a window that must be the held track's too, and the
/// least alike they may be where it leads: under it the track is let go at
/// once. After a cut to another track the whole window is mostly the old
/// one for seconds yet, and the lights went on following it. (Two recorded
/// sets, 1,100 windows: the newest four seconds scored 0.9 as a rule and
/// under 0.4 only after a cut, a jump or the track's end, every one of them.)
pub const TAIL_S: f32 = 4.0;
pub const TAIL_SCORE: f32 = 0.4;

/// Seconds of sound that name a track in one go, taken less their own average (`find_fresh`).
pub const ONE_WINDOW_S: f32 = 6.0;
/// The least alike that window must be, and by how much it must beat every
/// other track in the library. (Eight recorded sets and 22 music files
/// against 29 tracks, the one playing left out: in 143,000 searches of a
/// wrong track none passed; the nearest was 0.82 alike and 0.16 ahead. The
/// right one passed three looks in four, and at the first or second look
/// after 63 of 65 changes of track.)
pub const ONE_WINDOW_SCORE: f32 = 0.8;
pub const ONE_WINDOW_LEAD: f32 = 0.2;
/// A window that fits elsewhere in its own track to within this is a kick
/// going round, which another track may share (Scrap Attack's kick is in
/// Timeless: 0.86, and up to 0.2 ahead of the rest): then the lead must be the larger.
pub const ONE_WINDOW_OWN: f32 = 0.05;
pub const ONE_WINDOW_LOOP_LEAD: f32 = 0.3;
/// Windows a track taken from one window must go on fitting before it is
/// sure, and the least alike they may be; under it, it is dropped at once.
pub const SURE_AFTER: u32 = 2;
pub const SURE_SCORE: f32 = 0.7;

/// Finding the next track under the held one: the seconds of sound looked
/// at once the held track is taken out of them (`without`), the least alike
/// they must be to the next track, and by how much it must beat every other
/// track and every other place in itself. (312 blends made of 39 pairs of
/// tracks, with the bass swapped or not and the next track 12 dB under to
/// level: found before the old one had gone in 40 of a hundred, a wrong one
/// never. With less asked, a lead of 0.08, one wrong track was known in 312
/// blends whose next track was not in the library. Nothing was found under
/// the tracks of six recorded sets, where nothing was: he cuts.)
pub const UNDER_WINDOW_S: f32 = 10.0;
pub const UNDER_SCORE: f32 = 0.3;
pub const UNDER_LEAD: f32 = 0.1;
pub const UNDER_OWN: f32 = 0.1;
/// The least alike it may be where it leads to be followed on under the held one.
pub const UNDER_FOLLOW: f32 = 0.25;
/// Nothing else is playing when the held track alone is this much of the sound.
pub const ALONE: f32 = 0.97;
/// The lights go over to the next track when the newest `TAIL_S` seconds fit
/// it at least this well, and this much better than the held one.
pub const OVER_SCORE: f32 = 0.5;
pub const OVER_LEAD: f32 = 0.1;

/// Which rule recognised a track.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum How {
    /// Found `IN_A_ROW` windows running, each where the one before leads.
    #[default]
    InARow,
    /// Named by one window that no other track came near.
    OneWindow,
    /// Found under the track before it during a blend, and handed over to when it took over.
    Blend,
}

impl How {
    /// For a recording's events.
    pub fn name(self) -> &'static str {
        match self {
            How::InARow => "in a row",
            How::OneWindow => "one window",
            How::Blend => "blend",
        }
    }
}

/// A track recognised by its sound.
#[derive(Clone, Debug, PartialEq)]
pub struct Recognised {
    /// The track's name among those offered.
    pub id: String,
    pub found: Found,
    /// The picture (as `Listening::total` counts) `found` was the place at.
    pub mark: u64,
    pub how: How,
    /// The first picture known to be this track's: what was heard before may be another's.
    pub from: u64,
    /// Windows that have borne it out since one window named it.
    pub borne_out: u32,
}

impl Recognised {
    /// Three windows in a row are sure from the start; one window is
    /// provisional until the next ones fit too.
    pub fn sure(&self) -> bool {
        self.how != How::OneWindow || self.borne_out >= SURE_AFTER
    }

    /// Whether what came before the track is still in the window it is followed by.
    fn young(&self, mark: u64) -> bool {
        self.how != How::InARow && mark < self.from + (window_rows() + BEFORE) as u64
    }
}

/// A track the recogniser may find: its print, the playing speeds to try,
/// and how many windows in a row it must be found in.
#[derive(Clone, Copy, Debug)]
pub struct Offered<'a> {
    pub id: &'a str,
    pub print: &'a Print,
    pub speeds: &'a [f32],
    pub in_a_row: usize,
}

/// A window heard (shapes) with a held track taken out of it: what else is
/// playing. Each band less the held track's own there, as strongly as fits
/// best. Also how much of the window the held track was (0 to 1, as a score).
/// `at`: where the held track is at the window's end.
pub fn without(heard: &[f32], held: &Shapes, at: Found) -> Option<(Vec<f32>, f32)> {
    let n = heard.len() / BANDS;
    if n < 2 || held.len() < 2 {
        return None;
    }
    let less_average = |v: &mut Vec<f32>| {
        for b in 0..BANDS {
            let mean = (0..n).map(|j| v[j * BANDS + b]).sum::<f32>() / n as f32;
            (0..n).for_each(|j| v[j * BANDS + b] -= mean);
        }
    };
    let mut h = heard.to_vec();
    less_average(&mut h);
    let own = dot(&h, &h);
    // The held track's window, to a quarter of a row and half a hundredth of
    // speed: found places are to the row, and what is taken out must lie exactly on it.
    let end = (at.end_s - held.first_s) * held.rate;
    let mut best: Option<(f32, Vec<f32>)> = None;
    for ds in [-0.005, 0.0, 0.005] {
        for d in -4..=4 {
            let speed = at.speed + ds;
            let (first, last) = (end + d as f32 * 0.25 - (n - 1) as f32 * speed, end + d as f32 * 0.25);
            if first < 0.0 || last > (held.len() - 1) as f32 {
                continue;
            }
            let mut t = Vec::with_capacity(h.len());
            for j in 0..n {
                let x = first + j as f32 * speed;
                let i = (x as usize).min(held.len() - 2);
                let a = x - i as f32;
                t.extend((0..BANDS).map(|b| held.rows[i * BANDS + b] * (1.0 - a) + held.rows[(i + 1) * BANDS + b] * a));
            }
            less_average(&mut t);
            let fit = dot(&h, &t) / (own * dot(&t, &t)).sqrt().max(1e-6);
            if best.as_ref().is_none_or(|b| fit > b.0) {
                best = Some((fit, t));
            }
        }
    }
    let (fit, t) = best?;
    for b in 0..BANDS {
        let (mut ht, mut tt) = (0.0f32, 1e-3f32);
        for j in 0..n {
            ht += h[j * BANDS + b] * t[j * BANDS + b];
            tt += t[j * BANDS + b] * t[j * BANDS + b];
        }
        let part = (ht / tt).clamp(0.0, 1.2);
        (0..n).for_each(|j| h[j * BANDS + b] -= part * t[j * BANDS + b]);
    }
    Some((h, fit))
}

/// The track one window names, of the likeliest ones and where each was found
/// best: the best of them, if it is like enough and no other track comes near.
/// (The same recording twice in a library is found at the same place in both:
/// that is no other track.)
pub fn one_window(found: &[(String, Found)], mark: u64) -> Option<Recognised> {
    let (id, best) = found.iter().max_by(|a, b| a.1.score.total_cmp(&b.1.score))?;
    let same = |f: &Found| (f.end_s - best.end_s).abs() < 0.5 && (f.speed - best.speed).abs() < 0.015 && f.score >= ONE_WINDOW_SCORE;
    let next = found.iter().filter(|(i, f)| i != id && !same(f)).map(|(_, f)| f.score).fold(0.0, f32::max);
    let lead = if best.score - best.rival >= ONE_WINDOW_OWN { ONE_WINDOW_LEAD } else { ONE_WINDOW_LOOP_LEAD };
    (best.score >= ONE_WINDOW_SCORE && best.score - next >= lead).then(|| Recognised { id: id.clone(), found: *best, mark, how: How::OneWindow, from: mark - (ONE_WINDOW_S * RATE) as u64, borne_out: 0 })
}

/// The track found under the held one, of the likeliest ones for a window with
/// the held track taken out (`without`), if one stands out.
pub fn one_under(found: &[(String, Found)], mark: u64) -> Option<Recognised> {
    let (id, best) = found.iter().max_by(|a, b| a.1.score.total_cmp(&b.1.score))?;
    let same = |f: &Found| (f.end_s - best.end_s).abs() < 0.5 && (f.speed - best.speed).abs() < 0.015;
    let next = found.iter().filter(|(i, f)| i != id && !same(f)).map(|(_, f)| f.score).fold(0.0, f32::max);
    (best.score >= UNDER_SCORE && best.score - next >= UNDER_LEAD && best.score - best.rival >= UNDER_OWN).then(|| Recognised { id: id.clone(), found: *best, mark, how: How::Blend, from: mark, borne_out: 0 })
}

/// Tells which track is playing, and where, from what is heard: see `IN_A_ROW`.
#[derive(Clone, Debug, Default)]
pub struct Recogniser {
    /// What each track's search found at the newest marks.
    seen: std::collections::HashMap<String, VecDeque<(u64, Option<Found>)>>,
    held: Option<Recognised>,
    /// Windows in a row not found where the held track leads.
    missed: u32,
    /// The track found under the held one, not yet handed over to; and its windows missed.
    next: Option<Recognised>,
    next_missed: u32,
    /// The track last handed over from: going out, not coming in.
    gone: Option<String>,
}

impl Recogniser {
    /// The track recognised now.
    pub fn held(&self) -> Option<&Recognised> {
        self.held.as_ref()
    }

    /// Take a track named by one window (see `one_window`), provisionally: it
    /// is followed from here, and dropped at the first window it doesn't fit.
    pub fn take(&mut self, r: Recognised) {
        *self = Recogniser { held: Some(r), ..Default::default() };
    }

    /// The track found under the held one.
    pub fn next(&self) -> Option<&Recognised> {
        self.next.as_ref()
    }

    /// The track last handed over from.
    pub fn gone(&self) -> Option<&str> {
        self.gone.as_deref()
    }

    /// A look found this track (or none) standing out under the held one.
    /// Two looks running that find the same one, the second where the first
    /// leads, and it is known: from there it is followed (`step_under`).
    pub fn found_under(&mut self, r: Option<Recognised>) {
        let step = (STEP_S * RATE) as u64;
        let again = |r: &Recognised| self.next.as_ref().is_some_and(|n| n.id == r.id && n.mark + step == r.mark && (r.found.end_s - n.found.end_s - STEP_S * r.found.speed).abs() <= IN_STEP_S);
        self.next = r.map(|r| Recognised { borne_out: again(&r) as u32, ..r });
        self.next_missed = 0;
    }

    /// Forget the track under the held one.
    pub fn forget_under(&mut self) {
        self.next = None;
    }

    /// Follow the track under the held one, and go over to it when it takes
    /// over. `rest`: the window ending at `mark` with the held track taken
    /// out. `was`: where the held track was, or would be by now if it has
    /// just been let go. True when the next track is the held one now.
    pub fn step_under(&mut self, heard: &Listening, rest: &[f32], mark: u64, was: (&Shapes, Found), next: &Shapes) -> bool {
        let Some(mut n) = self.next.clone().filter(|n| n.borne_out > 0 && n.mark <= mark) else { return false };
        let leads = n.found.end_s + (mark - n.mark) as f32 / RATE * n.found.speed;
        let around = [n.found.speed - 0.01, n.found.speed, n.found.speed + 0.01];
        match find_fresh(rest, next, &around, Some((leads, IN_STEP_S))).filter(|f| f.score >= UNDER_FOLLOW) {
            Some(found) => {
                n = Recognised { found, mark, ..n };
                self.next = Some(n.clone());
                self.next_missed = 0;
            }
            None => {
                self.next_missed += 1;
                if self.next_missed >= LET_GO {
                    self.next = None;
                    return false;
                }
            }
        }
        let Some(tail) = heard.shapes_as_heard(mark, (TAIL_S * RATE) as usize) else { return false };
        let place = n.found.end_s + (mark - n.mark) as f32 / RATE * n.found.speed;
        let Some(theirs) = find_fresh(&tail, next, &[n.found.speed], Some((place, IN_STEP_S))) else { return false };
        let ours = find_fresh(&tail, was.0, &[was.1.speed], Some((was.1.end_s, IN_STEP_S))).map_or(0.0, |f| f.score);
        // (With the held one already let go there is nothing to stay with: less will do.)
        let (least, lead) = if self.held.is_some() { (OVER_SCORE, OVER_LEAD) } else { (TAIL_SCORE, 0.0) };
        if theirs.score < least || theirs.score < ours + lead {
            return false;
        }
        let gone = self.held.as_ref().map(|h| h.id.clone());
        *self = Recogniser { held: Some(Recognised { found: theirs, mark, how: How::Blend, from: mark - (TAIL_S * RATE) as u64, ..n }), gone, ..Default::default() };
        true
    }

    /// Look again, with what has been heard since. `tracks`: each one's name
    /// and print, found at any speed, `IN_A_ROW` windows running.
    pub fn step(&mut self, heard: &Listening, tracks: &[(&str, &Print)]) -> Option<&Recognised> {
        let all = speeds();
        let offered: Vec<Offered> = tracks.iter().map(|(id, print)| Offered { id, print, speeds: &all, in_a_row: IN_A_ROW }).collect();
        self.step_offered(heard, &offered)
    }

    /// Look again, with what has been heard since, each track by its own rule.
    pub fn step_offered(&mut self, heard: &Listening, tracks: &[Offered]) -> Option<&Recognised> {
        let step = (STEP_S * RATE) as u64;
        let newest = heard.total() / step * step;
        self.seen.retain(|id, _| tracks.iter().any(|t| t.id == id));
        if self.held.as_ref().is_some_and(|h| !tracks.iter().any(|t| t.id == h.id)) {
            self.held = None;
        }
        // Following: is each new window where the track leads?
        if let Some(h) = self.held.clone() {
            let print = tracks.iter().find(|t| t.id == h.id).map(|t| t.print)?;
            let mut at = h;
            let mut mark = at.mark + step;
            let mut young_shapes: Option<Shapes> = None;
            while mark <= newest && self.held.is_some() {
                let leads = at.found.end_s + (mark - at.mark) as f32 / RATE * at.found.speed;
                let around = [at.found.speed - 0.01, at.found.speed, at.found.speed + 0.01];
                if at.young(mark) {
                    // Only what was heard since the track came in is its own.
                    let shapes = young_shapes.get_or_insert_with(|| print.shapes());
                    let rows = ((mark - at.from) as usize).min(window_rows());
                    let w = heard.shapes_as_heard(mark, rows);
                    let found = w.as_ref().and_then(|w| find_fresh(w, shapes, &around, Some((leads, IN_STEP_S))));
                    let tail = w.as_ref().zip(found).and_then(|(w, f)| find_fresh(&w[w.len() - (TAIL_S * RATE) as usize * BANDS..], shapes, &[f.speed], Some((f.end_s, IN_STEP_S))));
                    let least = if at.sure() { FOLLOW_SCORE } else { SURE_SCORE };
                    match found.filter(|f| f.score >= least && tail.is_none_or(|t| t.score >= TAIL_SCORE)) {
                        Some(found) => {
                            at = Recognised { found, mark, borne_out: at.borne_out + 1, ..at };
                            self.held = Some(at.clone());
                        }
                        None => self.held = None,
                    }
                } else if let Some(w) = heard.window(mark) {
                    match find(&w, print, &around, Some((leads, IN_STEP_S))).filter(|f| f.score >= FOLLOW_SCORE) {
                        // Still mostly the track, but not its newest seconds: the music has gone elsewhere.
                        Some(found) if find(&w[w.len() - (TAIL_S * RATE) as usize * BANDS..], print, &[found.speed], Some((found.end_s, IN_STEP_S))).is_some_and(|tail| tail.score < TAIL_SCORE) => {
                            self.held = None;
                        }
                        Some(found) => {
                            at = Recognised { found, mark, ..at };
                            self.held = Some(at.clone());
                            self.missed = 0;
                        }
                        None => {
                            self.missed += 1;
                            if self.missed >= LET_GO {
                                self.held = None;
                            }
                        }
                    }
                }
                mark += step;
            }
            if self.held.is_some() {
                self.seen.clear();
                return self.held.as_ref();
            }
            self.gone = None;
        }
        // Searching: each track's newest windows, wherever in it they are.
        self.missed = 0;
        let most = tracks.iter().map(|t| t.in_a_row).max().unwrap_or(0) as u64;
        let marks: Vec<u64> = (0..most).rev().filter_map(|k| newest.checked_sub(k * step)).collect();
        for t in tracks {
            if t.in_a_row == 0 || marks.len() < t.in_a_row {
                continue;
            }
            let own = &marks[marks.len() - t.in_a_row..];
            let seen = self.seen.entry(t.id.to_string()).or_default();
            seen.retain(|(m, _)| marks.contains(m));
            for &m in own {
                if !seen.iter().any(|(sm, _)| *sm == m) {
                    if let Some(w) = heard.window(m) {
                        seen.push_back((m, find(&w, t.print, t.speeds, None)));
                    }
                }
            }
            seen.make_contiguous().sort_by_key(|(m, _)| *m);
        }
        // How far ahead of every other track a find is (the same recording twice is no other track).
        let ahead = |id: &str, mark: u64, f: &Found| {
            let same = |o: &Found| (o.end_s - f.end_s).abs() < 0.5 && (o.speed - f.speed).abs() < 0.015 && o.score >= MIN_SCORE;
            let others = self.seen.iter().filter(|(o, _)| *o != id).flat_map(|(_, s)| s).filter(|(m, _)| *m == mark);
            f.score - others.filter_map(|(_, o)| o.filter(|o| !same(o))).map(|o| o.score).fold(0.0, f32::max)
        };
        let mut best: Option<Recognised> = None;
        for t in tracks.iter().filter(|t| t.in_a_row > 0 && marks.len() >= t.in_a_row) {
            let own = &marks[marks.len() - t.in_a_row..];
            let Some(seen) = self.seen.get(t.id) else { continue };
            let found: Vec<(u64, Found)> = seen.iter().filter(|(m, _)| own.contains(m)).filter_map(|(m, f)| Some((*m, f.filter(|f| f.score >= MIN_SCORE)?))).collect();
            if found.len() < t.in_a_row {
                continue;
            }
            let in_step = found.windows(2).all(|w| ((w[1].1.end_s - w[0].1.end_s) - STEP_S * w[1].1.speed).abs() <= IN_STEP_S);
            let lead = found.iter().map(|(m, f)| ahead(t.id, *m, f)).sum::<f32>() / found.len() as f32;
            let score = found.iter().map(|(_, f)| f.score).sum::<f32>() / found.len() as f32;
            let own_lead = found.iter().map(|(_, f)| f.score - f.rival).sum::<f32>() / found.len() as f32;
            let last = found[found.len() - 1].1;
            if in_step && stands_out(score, lead, own_lead) && best.as_ref().is_none_or(|b| last.score > b.found.score) {
                best = Some(Recognised { id: t.id.to_string(), found: last, mark: newest, how: How::InARow, from: newest - (window_rows() as u64 + (t.in_a_row as u64 - 1) * step), borne_out: 0 });
            }
        }
        self.held = best;
        self.held.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pictures of made-up music: every band wanders, and things come in at odd moments.
    fn music(seed: u64, n: usize) -> Vec<[u8; SPECTRUM_BANDS]> {
        let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = move || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 40) as f32 / (1u64 << 24) as f32
        };
        let mut level = [120.0f32; SPECTRUM_BANDS];
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            for l in level.iter_mut() {
                *l = (*l * 0.9 + 12.0 + if next() < 0.08 { 60.0 * next() } else { 0.0 }).clamp(0.0, 255.0);
            }
            let mut p = [0u8; SPECTRUM_BANDS];
            for (o, l) in p.iter_mut().zip(&level) {
                *o = *l as u8;
            }
            out.push(p);
        }
        out
    }

    /// What is heard of `pictures` from picture `from` on, played at `speed`:
    /// `n` pictures, each the one nearest in the track.
    fn played(pictures: &[[u8; SPECTRUM_BANDS]], from: usize, speed: f32, n: usize) -> Listening {
        let mut l = Listening::default();
        for j in 0..n {
            l.push(&pictures[from + (j as f32 * speed).round() as usize]);
        }
        l
    }

    #[test]
    fn a_stretch_of_a_track_is_found_where_it_was_taken_from() {
        let track = music(1, 3000);
        let print = Print::from_pictures(&track, 0.0);
        let heard = played(&track, 1200, 1.0, 300);
        let f = find(&heard.window(heard.total()).unwrap(), &print, &speeds(), None).expect("found");
        // The last picture heard was the track's picture 1499: a minute in, less one picture.
        assert!((f.end_s - 1499.0 / RATE).abs() < 0.05, "{f:?}");
        assert!((f.speed - 1.0).abs() < 0.001, "{f:?}");
        assert!(f.score > 0.9, "{f:?}");
    }

    #[test]
    fn a_track_played_faster_is_found_at_its_speed() {
        let track = music(2, 3000);
        let print = Print::from_pictures(&track, 0.0);
        let heard = played(&track, 1000, 1.05, 300);
        let f = find(&heard.window(heard.total()).unwrap(), &print, &speeds(), None).expect("found");
        let last = 1000.0 + 299.0 * 1.05;
        assert!((f.end_s - last / RATE).abs() < 0.1, "{f:?} for {}", last / RATE);
        assert!((f.speed - 1.05).abs() < 0.011, "{f:?}");
        assert!(f.score > 0.6, "{f:?}");
    }

    #[test]
    fn another_tracks_sound_scores_low() {
        let print = Print::from_pictures(&music(3, 3000), 0.0);
        let other = music(4, 3000);
        let heard = played(&other, 1200, 1.0, 300);
        let f = find(&heard.window(heard.total()).unwrap(), &print, &speeds(), None).expect("something");
        assert!(f.score < 0.4, "{f:?}");
    }

    #[test]
    fn silence_is_found_nowhere() {
        let print = Print::from_pictures(&music(5, 3000), 0.0);
        let mut heard = Listening::default();
        for _ in 0..300 {
            heard.push(&[0; SPECTRUM_BANDS]);
        }
        assert_eq!(find(&heard.window(heard.total()).unwrap(), &print, &speeds(), None), None);
    }

    #[test]
    fn a_search_near_a_place_looks_nowhere_else() {
        // The same eight seconds twice in a track: asked near the second, that is the one found.
        let mut track = music(6, 1000);
        let again: Vec<_> = track[400..700].to_vec();
        track.extend(music(7, 500));
        track.extend(again);
        track.extend(music(8, 500));
        let print = Print::from_pictures(&track, 0.0);
        let heard = played(&track, 400, 1.0, 300);
        let second = (1500.0 + 299.0) / RATE;
        let f = find(&heard.window(heard.total()).unwrap(), &print, &speeds(), Some((second, 1.0))).expect("found");
        assert!((f.end_s - second).abs() < 0.05, "{f:?}");
        let nowhere = find(&heard.window(heard.total()).unwrap(), &print, &speeds(), Some((30.0, 1.0))).expect("something");
        assert!(nowhere.score < 0.4, "{nowhere:?}");
    }

    #[test]
    fn a_window_that_fits_in_many_places_has_a_rival_as_good() {
        // Two seconds going round and round (a kick and nothing else): no telling where in it.
        let bar = music(12, 50);
        let looped: Vec<_> = (0..2000).map(|i| bar[i % 50]).collect();
        let print = Print::from_pictures(&looped, 0.0);
        let heard = played(&looped, 500, 1.0, 300);
        let f = find(&heard.window(heard.total()).unwrap(), &print, &speeds(), None).expect("found");
        assert!(f.score > 0.9 && f.rival > 0.9, "{f:?}");
        // Music that never repeats: nowhere else comes close.
        let track = music(13, 2000);
        let print = Print::from_pictures(&track, 0.0);
        let heard = played(&track, 500, 1.0, 300);
        let f = find(&heard.window(heard.total()).unwrap(), &print, &speeds(), None).expect("found");
        assert!(f.score > 0.9 && f.rival < 0.5, "{f:?}");
    }

    #[test]
    fn a_track_shorter_than_the_window_is_not_searched() {
        let track = music(9, 200);
        let print = Print::from_pictures(&track, 0.0);
        let heard = played(&music(9, 400), 0, 1.0, 300);
        assert_eq!(find(&heard.window(heard.total()).unwrap(), &print, &speeds(), None), None);
    }

    #[test]
    fn only_a_whole_window_still_kept_is_handed_out() {
        let track = music(10, 1000);
        let mut l = Listening::default();
        for p in &track[..200] {
            l.push(p);
        }
        assert!(l.window(200).is_none(), "ten seconds haven't been heard yet");
        for p in &track[200..] {
            l.push(p);
        }
        assert_eq!(l.total(), 1000);
        assert_eq!(l.window(1000).unwrap().len(), window_rows() * BANDS);
        assert!(l.window(800).is_some(), "a window that ended eight seconds ago is still kept");
        assert!(l.window(700).is_none(), "one that started more than twenty seconds ago is not");
        assert!(l.window(1001).is_none(), "nor one that hasn't ended yet");
    }

    /// A sound with something of its own in every moment: bursts of noise in
    /// shifting bands at uneven times.
    fn sound(seed: u64, seconds: f32, fs: f32) -> Vec<f32> {
        let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = move || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 40) as f32 / (1u64 << 24) as f32
        };
        let n = (seconds * fs) as usize;
        let mut out = vec![0.0f32; n];
        let mut at = 0usize;
        while at < n {
            let hz = 60.0 * (200.0f32).powf(next());
            let len = (fs * (0.03 + 0.1 * next())) as usize;
            let gain = 0.2 + 0.6 * next();
            for i in 0..len.min(n - at) {
                let t = i as f32 / fs;
                out[at + i] += gain * (2.0 * std::f32::consts::PI * hz * t).sin() * (-t * 30.0).exp();
            }
            at += (fs * (0.05 + 0.2 * next())) as usize;
        }
        out
    }

    #[test]
    fn a_track_heard_through_the_analyzers_pictures_is_found_to_the_place() {
        let fs = 48_000.0;
        let track = sound(11, 60.0, fs);
        let print = Print::from_samples(&track, fs);
        assert!((print.len() as f32 - (60.0 - SPECTRUM_WINDOW as f32 / fs) * RATE).abs() < 2.0, "{}", print.len());
        // Heard from 20.013 s into the track (not on the print's own pictures) for 12 s.
        let start = (20.013 * fs) as usize;
        let mut heard = Listening::default();
        let mut end = start + SPECTRUM_WINDOW;
        let mut last_end = end;
        for _ in 0..300 {
            heard.push(&spectrum_of(&track[end - SPECTRUM_WINDOW..end], fs));
            last_end = end;
            end += (fs / RATE) as usize;
        }
        let f = find(&heard.window(heard.total()).unwrap(), &print, &speeds(), None).expect("found");
        assert!((f.end_s - last_end as f32 / fs).abs() < 0.03, "{f:?} for {}", last_end as f32 / fs);
        assert!(f.score > 0.7, "{f:?}");
    }

    /// A cut in a recorded set leaves the track before in a print's rows for
    /// two seconds more; compared less its own average, a window that starts
    /// with the new track is all that track's. The shapes come from the
    /// print as saved, a byte a value, so prints on disk serve as they are.
    #[test]
    fn a_window_that_starts_at_a_cut_is_found_as_well_as_any_other() {
        let (a, b) = (music(51, 1500), music(52, 6000));
        let shapes = Print::from_bytes(&Print::from_pictures(&b, 0.0).to_bytes()).unwrap().shapes();
        let mut l = Listening::default();
        a[..500].iter().chain(&b[4000..4150]).for_each(|p| l.push(p));
        let w = l.shapes(l.total(), 150).expect("six seconds");
        let f = find_fresh(&w, &shapes, &speeds(), None).expect("found");
        assert!((f.end_s - 4149.0 / RATE).abs() < 0.05 && f.speed == 1.0, "{f:?}");
        assert!(f.score > 0.97 && f.rival < 0.6, "{f:?}");
        // Another track is not found so.
        assert!(find_fresh(&w, &Print::from_pictures(&a, 0.0).shapes(), &speeds(), None).unwrap().score < 0.6);
        // Rough shapes, saved and read back, find the place a third as finely.
        let rough = Shapes::from_bytes(&shapes.rough().to_bytes()).unwrap();
        let f = find_fresh(&rough_window(&w), &rough, &speeds(), None).unwrap();
        assert!((f.end_s - 4149.0 / RATE).abs() < 0.2 && f.score > 0.9, "{f:?}");
        assert!(Shapes::from_bytes(b"KSH1 no").is_none());
    }

    /// From a recorded set: a track's end and the silence after it fitted
    /// another track's end better than anything else wrong ever has (0.86).
    #[test]
    fn a_window_with_silence_in_it_is_not_handed_out() {
        let a = music(53, 500);
        let mut l = Listening::default();
        a[..300].iter().for_each(|p| l.push(p));
        assert!(l.shapes(300, 150).is_some());
        (0..10).for_each(|_| l.push(&[0; SPECTRUM_BANDS]));
        assert!(l.shapes(310, 150).is_none(), "0.4 s of nothing");
        a[300..500].iter().for_each(|p| l.push(p));
        assert!(l.shapes(510, 150).is_some(), "music again for six seconds");
        assert!(l.shapes(511, 150).is_none(), "not heard yet");
    }

    /// Hear `pictures[from..to]`, looking again every two seconds as the app does.
    fn hear(r: &mut Recogniser, l: &mut Listening, pictures: &[[u8; SPECTRUM_BANDS]], (from, to): (usize, usize), tracks: &[(&str, &Print)]) {
        for p in &pictures[from..to] {
            l.push(p);
            if l.total() % 50 == 0 {
                r.step(l, tracks);
            }
        }
    }

    fn hear_offered(r: &mut Recogniser, l: &mut Listening, pictures: &[[u8; SPECTRUM_BANDS]], (from, to): (usize, usize), tracks: &[Offered]) {
        for p in &pictures[from..to] {
            l.push(p);
            if l.total() % 50 == 0 {
                r.step_offered(l, tracks);
            }
        }
    }

    #[test]
    fn a_track_heard_for_long_enough_is_recognised_with_its_place() {
        let (a, b) = (music(21, 1200), music(22, 1200));
        let (pa, pb) = (Print::from_pictures(&a, 0.0), Print::from_pictures(&b, 0.0));
        let tracks = [("a", &pa), ("b", &pb)];
        let (mut r, mut l) = (Recogniser::default(), Listening::default());
        // Ten seconds for a window and two more windows two seconds apart: 14 s. Not before.
        hear(&mut r, &mut l, &b, (100, 400), &tracks);
        assert_eq!(r.held(), None, "12 s heard");
        hear(&mut r, &mut l, &b, (400, 450), &tracks);
        let h = r.held().expect("recognised at 14 s");
        assert_eq!(h.id, "b");
        assert_eq!(h.mark, 350);
        assert!((h.found.end_s - 449.0 / RATE).abs() < 0.05, "{h:?}");
    }

    #[test]
    fn a_track_offered_late_is_recognised_at_once_from_what_was_already_heard() {
        // rekordbox logs a track half a minute after it starts: by then it has been heard.
        let (a, b) = (music(23, 1200), music(24, 1200));
        let (pa, pb) = (Print::from_pictures(&a, 0.0), Print::from_pictures(&b, 0.0));
        let (mut r, mut l) = (Recogniser::default(), Listening::default());
        hear(&mut r, &mut l, &b, (0, 750), &[("a", &pa)]);
        assert_eq!(r.held(), None);
        let h = r.step(&l, &[("a", &pa), ("b", &pb)]).expect("recognised on the first look");
        assert_eq!(h.id, "b");
        assert!((h.found.end_s - 749.0 / RATE).abs() < 0.05, "{h:?}");
    }

    #[test]
    fn windows_found_here_and_there_do_not_make_a_track() {
        // The same four seconds over and over score well each time, but lead nowhere.
        let a = music(25, 1200);
        let pa = Print::from_pictures(&a, 0.0);
        let (mut r, mut l) = (Recogniser::default(), Listening::default());
        let mut looped = Vec::new();
        for _ in 0..12 {
            looped.extend_from_slice(&a[300..400]);
        }
        hear(&mut r, &mut l, &looped, (0, 1200), &[("a", &pa)]);
        assert_eq!(r.held(), None);
    }

    /// The numbers three windows running gave: Timeless while Scrap Attack
    /// played (the same kick, fitting all over it), and right ones.
    #[test]
    fn a_shared_kick_going_round_does_not_stand_out() {
        assert!(!stands_out(0.80, 0.21, 0.02) && !stands_out(0.82, 0.19, 0.06) && !stands_out(0.75, 0.13, 0.12));
        assert!(stands_out(0.75, 0.45, 0.4), "Eravamo coming in");
        assert!(stands_out(0.85, 0.33, 0.01), "Scrap Attack's own intro, a loop too, with nothing near it");
        assert!(stands_out(0.92, 0.0, 0.3), "two edits of one recording");
    }

    /// Scrap Attack played with only Timeless in the library: the two share a
    /// kick, and Timeless was found three windows running (0.82, in step).
    /// What gave it away was that others came nearly as close, so the track
    /// must stand out from the rest, three windows running or not.
    #[test]
    fn a_track_that_hardly_beats_another_three_windows_running_is_not_taken() {
        let playing = music(81, 1200);
        // Two tracks that are half the one playing, half their own.
        let half = |seed: u64| -> Vec<[u8; SPECTRUM_BANDS]> {
            let own = music(seed, 1200);
            playing.iter().zip(&own).map(|(p, o)| std::array::from_fn(|k| ((p[k] as u16 + o[k] as u16) / 2) as u8)).collect()
        };
        let (pb, pc, pp) = (Print::from_pictures(&half(82), 0.0), Print::from_pictures(&half(83)[50..], 0.0), Print::from_pictures(&playing, 0.0));
        let run = |tracks: &[(&str, &Print)]| {
            let (mut r, mut l) = (Recogniser::default(), Listening::default());
            hear(&mut r, &mut l, &playing, (100, 700), tracks);
            r.held().map(|h| h.id.clone())
        };
        assert_eq!(run(&[("b", &pb)]).as_deref(), Some("b"), "like enough on its own");
        assert_eq!(run(&[("b", &pb), ("c", &pc)]), None, "but another is as like");
        assert_eq!(run(&[("b", &pb), ("c", &pc), ("the one", &pp)]).as_deref(), Some("the one"));
        // Two edits of the one recording, a second of intro apart: nothing beats the other, but both fit too well to be anything else.
        let edit = Print::from_pictures(&playing[50..], 0.0);
        assert!(run(&[("the one", &pp), ("its edit", &edit)]).is_some());
    }

    #[test]
    fn a_recognised_track_is_followed_then_let_go_when_the_music_moves_on() {
        let (a, b) = (music(26, 1500), music(27, 1500));
        let pa = Print::from_pictures(&a, 0.0);
        let tracks = [("a", &pa)];
        let (mut r, mut l) = (Recogniser::default(), Listening::default());
        hear(&mut r, &mut l, &a, (0, 1000), &tracks);
        let h = r.held().expect("recognised").clone();
        assert_eq!(h.mark, 1000);
        assert!((h.found.end_s - 999.0 / RATE).abs() < 0.05, "followed to 40 s: {h:?}");
        // Another track comes in: the window is half the old one for a while, then none of it.
        hear(&mut r, &mut l, &b, (0, 50), &tracks);
        assert_eq!(r.held().map(|h| h.id.as_str()), Some("a"), "two seconds on: not let go yet");
        hear(&mut r, &mut l, &b, (50, 500), &tracks);
        assert_eq!(r.held(), None, "twenty seconds on");
    }

    /// From a test on the DJ's PC: after a cut to another track the lights
    /// went on following the old one for twelve seconds, since the ten
    /// seconds looked at were still mostly the old track. The newest four
    /// seconds alone tell at once.
    #[test]
    fn a_track_is_let_go_four_seconds_after_the_music_cuts_to_another() {
        let (a, b) = (music(26, 1500), music(27, 1500));
        let pa = Print::from_pictures(&a, 0.0);
        let tracks = [("a", &pa)];
        let (mut r, mut l) = (Recogniser::default(), Listening::default());
        hear(&mut r, &mut l, &a, (0, 1000), &tracks);
        assert!(r.held().is_some());
        hear(&mut r, &mut l, &b, (0, 100), &tracks);
        assert_eq!(r.held(), None, "four seconds of another track");
    }

    /// The same for a jump to another place in the same track.
    #[test]
    fn a_track_is_let_go_four_seconds_after_a_jump_within_it() {
        let a = music(28, 3000);
        let pa = Print::from_pictures(&a, 0.0);
        let tracks = [("a", &pa)];
        let (mut r, mut l) = (Recogniser::default(), Listening::default());
        hear(&mut r, &mut l, &a, (0, 1000), &tracks);
        assert!(r.held().is_some());
        hear(&mut r, &mut l, &a, (2000, 2100), &tracks);
        assert_eq!(r.held(), None, "four seconds from another place");
        // And found again where it now is, fourteen seconds after the jump.
        hear(&mut r, &mut l, &a, (2100, 2350), &tracks);
        let h = r.held().expect("found again").clone();
        assert!((h.found.end_s - 2349.0 / RATE).abs() < 0.05, "{h:?}");
    }

    /// How long one whole search of a six-minute track takes (run with --release --ignored --nocapture).
    #[test]
    #[ignore]
    fn time_a_whole_search() {
        let track = music(40, 9000);
        let print = Print::from_pictures(&track, 0.0);
        let heard = played(&track, 5000, 1.03, 300);
        let w = heard.window(heard.total()).unwrap();
        let t = std::time::Instant::now();
        let f = find(&w, &print, &speeds(), None);
        println!("{f:?} in {:?}", t.elapsed());
    }

    /// From a recorded set: followed with room for a whole beat either way,
    /// the place slipped a beat, then two, in music that repeats every beat.
    /// A followed track is looked for only where it leads, to a tenth of a second.
    #[test]
    fn a_followed_track_does_not_slip_to_the_beat_next_door() {
        // Eight pictures over and over (a beat at 187 BPM): every beat fits as well as the next.
        let beat = music(29, 8);
        let track: Vec<_> = (0..1500).map(|i| beat[i % 8]).collect();
        let pt = Print::from_pictures(&track, 0.0);
        // Heard with other sound over it, so now one beat fits best, now another.
        let other = music(30, 1500);
        let heard: Vec<_> = (0..1500)
            .map(|i| {
                let mut p = track[i];
                for b in 0..SPECTRUM_BANDS {
                    p[b] = p[b] / 2 + other[i][b] / 4;
                }
                p
            })
            .collect();
        let (mut r, mut l) = (Recogniser::default(), Listening::default());
        // Held at a place by hand, then followed for forty seconds.
        hear(&mut r, &mut l, &heard, (0, 400), &[]);
        r.held = Some(Recognised { id: "t".into(), found: Found { end_s: 399.0 / RATE, speed: 1.0, score: 0.9, rival: 0.9 }, mark: 400, how: How::InARow, from: 0, borne_out: 0 });
        hear(&mut r, &mut l, &heard, (400, 1400), &[("t", &pt)]);
        let h = r.held().expect("still held");
        assert_eq!(h.mark, 1400);
        assert!((h.found.end_s - 1399.0 / RATE).abs() < 0.1, "{h:?}");
    }

    #[test]
    fn a_track_no_longer_offered_is_let_go() {
        let a = music(28, 1200);
        let pa = Print::from_pictures(&a, 0.0);
        let (mut r, mut l) = (Recogniser::default(), Listening::default());
        hear(&mut r, &mut l, &a, (0, 600), &[("a", &pa)]);
        assert!(r.held().is_some());
        assert_eq!(r.step(&l, &[]), None);
    }

    /// One window that no other track comes near names the track; one that
    /// another fits nearly as well (two tracks with the same kick), or that
    /// fits none well, names nothing. The same recording twice in the
    /// library is one track, not two that can't be told apart.
    #[test]
    fn one_window_names_a_track_only_when_no_other_comes_near() {
        let f = |id: &str, end_s: f32, score: f32| (id.to_string(), Found { end_s, speed: 1.0, score, rival: 0.3 });
        assert_eq!(one_window(&[f("a", 50.0, 0.9), f("b", 80.0, 0.55)], 500).map(|r| (r.id.clone(), r.sure(), r.from)), Some(("a".into(), false, 350)));
        assert_eq!(one_window(&[f("a", 50.0, 0.84), f("b", 80.0, 0.75)], 500), None, "the same kick in another track");
        assert_eq!(one_window(&[f("a", 50.0, 0.74), f("b", 80.0, 0.3)], 500), None, "not like enough");
        assert!(one_window(&[f("a", 50.0, 0.9), f("again", 50.1, 0.88), f("b", 80.0, 0.5)], 500).is_some(), "the same recording twice");
        assert_eq!(one_window(&[], 500), None);
        // A window that fits all over its own track is only a kick: it needs the larger lead.
        let kick = |lead: f32| one_window(&[("a".into(), Found { rival: 0.85, ..f("a", 50.0, 0.86).1 }), f("b", 80.0, 0.86 - lead)], 500);
        assert!(kick(0.22).is_none() && kick(0.32).is_some());
    }

    /// Two tracks at once, as in a blend: heard whole, the quieter one is
    /// nowhere near itself; with the louder one taken out it is.
    #[test]
    fn with_the_held_track_taken_out_the_one_under_it_is_found() {
        let (a, b) = (music(71, 1500), music(72, 1500));
        let (sa, sb) = (Print::from_pictures(&a, 0.0).shapes(), Print::from_pictures(&b, 0.0).shapes());
        let mut l = Listening::default();
        for i in 0..300 {
            // (In each band the louder of the two is most of what is heard; the second is quieter by 40.)
            let mut p = [0u8; SPECTRUM_BANDS];
            for (k, v) in p.iter_mut().enumerate() {
                *v = a[600 + i][k].max(b[200 + i][k].saturating_sub(40));
            }
            l.push(&p);
        }
        let w = l.shapes(300, 250).unwrap();
        let held = Found { end_s: 899.0 / RATE, speed: 1.0, score: 0.9, rival: 0.0 };
        let whole = find_fresh(&w, &sb, &speeds(), None).unwrap();
        let (rest, fit) = without(&w, &sa, held).unwrap();
        let f = find_fresh(&rest, &sb, &speeds(), None).unwrap();
        assert!(fit > 0.6, "{fit}");
        assert!((f.end_s - 499.0 / RATE).abs() < 0.05 && f.score > whole.score + 0.1, "{f:?}, whole {whole:?}");
        // Nothing but the held track: hardly anything is left.
        let mut l = Listening::default();
        a[600..900].iter().for_each(|p| l.push(p));
        let (rest, fit) = without(&l.shapes(300, 250).unwrap(), &sa, held).unwrap();
        assert!(fit > 0.98 && dot(&rest, &rest) < 0.05 * dot(&w, &w), "{fit}");
    }

    /// In a blend the old track can stop being made out before the new one is
    /// clearly the louder. While the old one is held the lights stay with it;
    /// once it has been let go, the known next one takes over with less.
    #[test]
    fn the_next_track_takes_over_with_less_once_the_old_one_is_let_go() {
        let (a, b, noise) = (music(91, 1500), music(92, 1500), music(93, 1500));
        let (sa, sb) = (Print::from_pictures(&a, 0.0).shapes(), Print::from_pictures(&b, 0.0).shapes());
        // The next track heard through half as much again of something else.
        let mut l = Listening::default();
        for i in 0..400 {
            l.push(&std::array::from_fn(|k| ((b[100 + i][k] as f32 * 0.38) + noise[i][k] as f32 * 0.62) as u8));
        }
        let at = |mark: u64, from: f32| Found { end_s: (from + mark as f32 - 1.0) / RATE, speed: 1.0, score: 0.9, rival: 0.0 };
        let w = l.shapes(400, 250).unwrap();
        let fit = find_fresh(&w[150 * BANDS..], &sb, &[1.0], Some((at(400, 100.0).end_s, 0.1))).unwrap().score;
        assert!((TAIL_SCORE..OVER_SCORE).contains(&fit), "made to lie between the two rules: {fit}");
        let known = Recognised { id: "b".into(), found: at(350, 100.0), mark: 350, how: How::Blend, from: 350, borne_out: 1 };
        let held = Recognised { id: "a".into(), found: at(400, 700.0), mark: 400, how: How::InARow, from: 0, borne_out: 0 };
        let mut r = Recogniser { held: Some(held.clone()), next: Some(known), ..Default::default() };
        assert!(!r.step_under(&l, &w, 400, (&sa, held.found), &sb));
        assert_eq!(r.held().map(|h| h.id.as_str()), Some("a"));
        r.held = None;
        assert!(r.step_under(&l, &w, 400, (&sa, held.found), &sb));
        assert_eq!(r.held().map(|h| (h.id.as_str(), h.how, h.sure())), Some(("b", How::Blend, true)));
    }

    /// A track taken from one window is provisional until two more fit it.
    /// Its first windows hold nothing of the track before the cut.
    #[test]
    fn a_track_taken_from_one_window_is_followed_from_its_first_picture_and_soon_sure() {
        let (a, b) = (music(61, 1500), music(62, 1500));
        let pb = Print::from_pictures(&b, 0.0);
        let tracks = [("b", &pb)];
        let (mut r, mut l) = (Recogniser::default(), Listening::default());
        hear(&mut r, &mut l, &a, (0, 500), &tracks);
        hear(&mut r, &mut l, &b, (0, 150), &tracks);
        assert_eq!(r.held(), None, "six seconds: too soon for windows in a row");
        let f = find_fresh(&l.shapes(650, 150).unwrap(), &pb.shapes(), &speeds(), None).unwrap();
        r.take(one_window(&[("b".into(), f)], 650).expect("named"));
        assert!(!r.held().unwrap().sure());
        hear(&mut r, &mut l, &b, (150, 200), &tracks);
        assert!(!r.held().expect("still held").sure());
        hear(&mut r, &mut l, &b, (200, 250), &tracks);
        assert!(r.held().expect("still held").sure());
        // And on into ordinary following.
        hear(&mut r, &mut l, &b, (250, 900), &tracks);
        let h = r.held().expect("followed");
        assert!((h.found.end_s - 899.0 / RATE).abs() < 0.05, "{h:?}");
    }

    /// Hard dance stops dead for a moment before a drop. A window with that
    /// silence in it may not name a track, but one just named is followed through it.
    #[test]
    fn a_moment_of_silence_just_after_a_cut_does_not_lose_the_track() {
        let mut b = music(66, 1500);
        b[180..190].iter_mut().for_each(|p| *p = [0; SPECTRUM_BANDS]);
        let pb = Print::from_pictures(&b, 0.0);
        let tracks = [("b", &pb)];
        let (mut r, mut l) = (Recogniser::default(), Listening::default());
        hear(&mut r, &mut l, &b, (0, 150), &tracks);
        let f = find_fresh(&l.shapes(150, 150).unwrap(), &pb.shapes(), &speeds(), None).unwrap();
        r.take(one_window(&[("b".into(), f)], 150).unwrap());
        for upto in (200..900).step_by(50) {
            hear(&mut r, &mut l, &b, (upto - 50, upto), &tracks);
            assert!(r.held().is_some(), "lost at picture {upto}");
        }
    }

    /// A wrong one is dropped at the next window, two seconds on.
    #[test]
    fn a_track_taken_wrongly_from_one_window_is_dropped_at_the_next() {
        let (a, b) = (music(63, 1500), music(64, 1500));
        let pb = Print::from_pictures(&b, 0.0);
        let tracks = [("b", &pb)];
        let (mut r, mut l) = (Recogniser::default(), Listening::default());
        hear(&mut r, &mut l, &a, (0, 500), &tracks);
        r.take(Recognised { id: "b".into(), found: Found { end_s: 30.0, speed: 1.0, score: 0.85, rival: 0.3 }, mark: 500, how: How::OneWindow, from: 350, borne_out: 0 });
        hear(&mut r, &mut l, &a, (500, 550), &tracks);
        assert_eq!(r.held(), None);
    }

    /// A print kept on disk (a byte a value) finds a window where the print itself does.
    #[test]
    fn a_print_saved_and_read_back_finds_the_same_place() {
        let track = music(41, 3000);
        let print = Print::from_pictures(&track, 0.085);
        let bytes = print.to_bytes();
        assert!(bytes.len() < 3000 * BANDS + 64, "{} bytes", bytes.len());
        let back = Print::from_bytes(&bytes).expect("read back");
        assert_eq!(back.len(), print.len());
        let heard = played(&track, 1200, 1.0, 300);
        let w = heard.window(heard.total()).unwrap();
        let (a, b) = (find(&w, &print, &speeds(), None).unwrap(), find(&w, &back, &speeds(), None).unwrap());
        assert_eq!((a.end_s, a.speed), (b.end_s, b.speed));
        assert!((a.score - b.score).abs() < 0.01, "{a:?} {b:?}");
        // Anything else is not a print.
        assert!(Print::from_bytes(&bytes[..bytes.len() - 5]).is_none(), "cut short");
        assert!(Print::from_bytes(b"not a print at all").is_none());
    }

    /// The rough print (rows averaged in threes) is a third the size and
    /// finds a window, roughened the same way, at the same place and speed.
    #[test]
    fn a_rough_print_finds_the_place_a_third_as_finely() {
        let track = music(42, 3000);
        let print = Print::from_pictures(&track, 0.0);
        let small = print.rough();
        assert_eq!(small.len(), 1000);
        let heard = played(&track, 1201, 1.03, 300);
        let w = heard.window(heard.total()).unwrap();
        let full = find(&w, &print, &speeds(), None).unwrap();
        let f = find(&rough_window(&w), &small, &speeds(), None).expect("found");
        assert!((f.end_s - full.end_s).abs() < 0.2, "{f:?} for {full:?}");
        assert!((f.speed - full.speed).abs() < 0.011, "{f:?}");
        assert!(f.score > 0.6, "{f:?}");
        // Saved and read back, it is still a rough print.
        let back = Print::from_bytes(&small.to_bytes()).unwrap();
        let g = find(&rough_window(&w), &back, &speeds(), None).unwrap();
        assert!((g.end_s - f.end_s).abs() < 0.001 && (g.score - f.score).abs() < 0.01, "{g:?} {f:?}");
    }

    /// A track not yet logged by rekordbox is one of hundreds it could be:
    /// it has to be found four windows running, and only at the speeds asked for.
    #[test]
    fn a_track_is_recognised_by_the_rule_it_is_offered_with() {
        let b = music(43, 1200);
        let pb = Print::from_pictures(&b, 0.0);
        let all = speeds();
        let (mut r, mut l) = (Recogniser::default(), Listening::default());
        let four = [Offered { id: "b", print: &pb, speeds: &all, in_a_row: 4 }];
        hear_offered(&mut r, &mut l, &b, (100, 450), &four);
        assert_eq!(r.held(), None, "14 s heard: three windows");
        hear_offered(&mut r, &mut l, &b, (450, 500), &four);
        assert_eq!(r.held().map(|h| h.id.as_str()), Some("b"), "16 s heard: four");
        // Played 8% fast and looked for 8% slow only: not found. At its speed: found.
        let hear_fast = |speeds: &[f32]| {
            let (mut r, mut l) = (Recogniser::default(), Listening::default());
            let offered = [Offered { id: "b", print: &pb, speeds, in_a_row: 3 }];
            for k in 0..600 {
                l.push(&b[100 + (k as f32 * 1.08).round() as usize]);
                if l.total() % 50 == 0 {
                    r.step_offered(&l, &offered);
                }
            }
            r.held().cloned()
        };
        assert_eq!(hear_fast(&[0.92, 0.93]), None);
        assert!(hear_fast(&[1.07, 1.08]).is_some());
    }
}
