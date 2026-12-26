//! What rekordbox's analysis would have said of a track, for one that comes
//! with a plain beat grid only.
//!
//! Mixxx keeps a tempo and a first beat for each track. Kickline goes by more
//! than that: which beat is the "1" of a bar, and the waveform with its low
//! band apart. Those are worked out here from the music file. The grid itself
//! is checked too: Mixxx has Behind These Hazel Eyes half a beat out, and
//! every flash would have landed between the kicks.

use crate::analyzer::Analyzer;
use crate::filter::Chain;
use lumen_core::anlz::{Analysis, GridBeat, WAVE_RATE};

/// A tempo and a first beat, as a DJ app without bars has them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlainGrid {
    pub bpm: f64,
    /// When its first beat plays (seconds into the file).
    pub first_s: f64,
}

/// What was made of it: the bars, and rekordbox's two waveforms.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    /// The grid it was made from, as the DJ app had it, and that grid put right.
    pub given: PlainGrid,
    pub grid: PlainGrid,
    /// Which beat of that grid, counted from 0, is the first "1".
    pub one: usize,
    pub wave: Vec<u8>,
    pub low: Vec<u8>,
}

impl PlainGrid {
    /// Its beats up to `end_s`.
    pub fn beats(&self, end_s: f64) -> Vec<f64> {
        if !(20.0..=400.0).contains(&self.bpm) || !self.first_s.is_finite() {
            return Vec::new();
        }
        let beat = 60.0 / self.bpm;
        // (From the first beat in the file, wherever the grid was started from.)
        let first = self.first_s - (self.first_s / beat + 1e-6).floor() * beat;
        (0..).map(|k| first + k as f64 * beat).take_while(|t| *t < end_s).collect()
    }
}

impl Made {
    /// As rekordbox's analysis files would have had it.
    pub fn analysis(&self) -> Analysis {
        let end = self.wave.len() as f64 / WAVE_RATE as f64;
        let grid = self.grid.beats(end).iter().enumerate().map(|(i, t)| GridBeat { in_bar: ((i + 4 - self.one % 4) % 4) as u16 + 1, bpm: self.grid.bpm as f32, ms: (t * 1000.0).round() as u32 }).collect();
        Analysis { grid, phrases: None, wave: self.wave.clone(), low: self.low.clone() }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        for x in [self.given.bpm, self.given.first_s, self.grid.bpm, self.grid.first_s] {
            out.extend(x.to_le_bytes());
        }
        out.push((self.one % 4) as u8);
        out.extend((self.wave.len() as u32).to_le_bytes());
        out.extend(&self.wave);
        out.extend(&self.low);
        out
    }

    pub fn from_bytes(b: &[u8]) -> Option<Self> {
        let b = b.strip_prefix(MAGIC)?;
        let number = |i: usize| Some(f64::from_le_bytes(b.get(i * 8..i * 8 + 8)?.try_into().ok()?));
        let n = u32::from_le_bytes(b.get(33..37)?.try_into().ok()?) as usize;
        let waves = b.get(37..).filter(|w| w.len() == n.saturating_mul(2))?;
        Some(Made {
            given: PlainGrid { bpm: number(0)?, first_s: number(1)? },
            grid: PlainGrid { bpm: number(2)?, first_s: number(3)? },
            one: b[32] as usize % 4,
            wave: waves[..n].to_vec(),
            low: waves[n..].to_vec(),
        })
    }
}

/// (Another number when what is worked out changes: what was kept is made again.)
const MAGIC: &[u8] = b"kickline plain 1\n";

/// The bands the changes of a track are looked for in (Hz).
const BANDS: [(f32, f32); 7] = [(40.0, 120.0), (0.0, 200.0), (120.0, 250.0), (250.0, 2000.0), (2000.0, 6000.0), (6000.0, 0.0), (0.0, 0.0)];
/// How many beats before a beat are held against as many from it on.
const SPANS: [usize; 2] = [4, 8];
/// How much the bass note counts against the changes. (Over 35 tracks against
/// rekordbox's bars: the changes alone had 32 right, the note alone 31, together
/// 33. The other two are RAGE, for its changes of tempo, and Mozart.)
const NOTE: f64 = 2.0;
/// Beats closer than this (of a beat) to the grid's are the grid's; further off, it is half a beat out.
const HALF_OUT: f64 = 0.35;

/// Work out the rest of `sound` (mono, `rate` a second) from a plain grid. None for too short a track.
pub fn made_of(sound: &[f32], rate: f32, given: PlainGrid) -> Option<Made> {
    let end = sound.len() as f64 / rate as f64;
    if given.beats(end).len() < 32 {
        return None;
    }
    let step = rate as f64 / WAVE_RATE as f64;
    let steps = (end * WAVE_RATE as f64) as usize;
    // Each band's level and peak, a waveform's column at a time.
    let column = |i: usize| ((i as f64 * step) as usize, (((i + 1) as f64 * step) as usize).min(sound.len()));
    let mut bands: Vec<Option<Chain>> = BANDS
        .iter()
        .map(|&(lo, hi)| match (lo > 0.0, hi > 0.0) {
            (true, true) => Some(Chain::band(rate, lo, hi)),
            (false, true) => Some(Chain::lp4(rate, hi)),
            (true, false) => Some(Chain::hp4(rate, lo)),
            _ => None,
        })
        .collect();
    let mut level = vec![Vec::with_capacity(steps); BANDS.len()];
    let mut peak = vec![Vec::with_capacity(steps); BANDS.len()];
    for i in 0..steps {
        let (a, b) = column(i);
        for (k, band) in bands.iter_mut().enumerate() {
            let (mut sum, mut top) = (0.0f32, 0.0f32);
            for &x in &sound[a..b] {
                let y = band.as_mut().map_or(x, |f| f.process(x));
                sum += y * y;
                top = top.max(y.abs());
            }
            level[k].push((sum / (b - a).max(1) as f32).sqrt());
            peak[k].push(top);
        }
    }
    let grid = on_the_beat(sound, rate, given);
    let beats = grid.beats(end);
    let one = first_one(&level, &notes(sound, rate, &beats), &beats);
    // As rekordbox draws them: the whole sound's peaks to 31, the low end's to about 100.
    let drawn = |v: &[f32], top: f32| {
        let most = v.iter().fold(1e-6f32, |m, x| m.max(*x));
        v.iter().map(|x| (x / most * top).round() as u8).collect::<Vec<u8>>()
    };
    Some(Made { given, grid, one, wave: drawn(&peak[6], 31.0), low: drawn(&peak[1], 100.0) })
}

/// The grid, moved by half a beat when that is where the beat is heard.
fn on_the_beat(sound: &[f32], rate: f32, grid: PlainGrid) -> PlainGrid {
    let beat = 60.0 / grid.bpm;
    let mut a = Analyzer::new(rate);
    let (mut on, mut off) = (0.0, 0.0);
    // (A look every two seconds, with the same ear as the live sound.)
    for (i, c) in sound.chunks((rate * 0.01) as usize).enumerate() {
        a.process(c);
        if (i + 1) % 200 == 0 {
            let Some(b) = a.pulse().0.beat(grid.bpm) else { continue };
            let t = (i + 1) as f64 * 0.01 - b.ago_s;
            let out = ((t - grid.first_s) / beat).rem_euclid(1.0);
            let clear = (b.like - b.rival).max(0.0);
            *(if out.min(1.0 - out) > HALF_OUT { &mut off } else { &mut on }) += clear;
        }
    }
    if off > on * 2.0 { PlainGrid { first_s: grid.first_s + beat / 2.0, ..grid } } else { grid }
}

/// How much the bass note changes at each beat: the low end's spectrum over the beat against the one before.
fn notes(sound: &[f32], rate: f32, beats: &[f64]) -> Vec<f64> {
    // (Up to 340 Hz, so an eighteenth of the samples at 48 kHz are plenty.)
    let every = (rate / 2700.0).round().max(1.0) as usize;
    let mut under = Chain::lp4(rate, 700.0);
    let thin: Vec<f32> = sound.iter().map(|x| under.process(*x)).enumerate().filter(|(i, _)| i % every == 0).map(|(_, y)| y).collect();
    let thin_rate = rate as f64 / every as f64;
    const TONES: usize = 64;
    let spectrum = |from: f64, to: f64| -> Option<[f64; TONES]> {
        let part = thin.get((from * thin_rate) as usize..(to * thin_rate) as usize).filter(|p| p.len() > 100)?;
        let mut out = [0.0; TONES];
        for (k, o) in out.iter_mut().enumerate() {
            let w = std::f64::consts::TAU * (k as f64 + 1.0) * 5.3 / thin_rate;
            let (c, mut s1, mut s2) = (2.0 * w.cos(), 0.0f64, 0.0f64);
            for (i, x) in part.iter().enumerate() {
                let window = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / part.len() as f64).cos();
                let s = *x as f64 * window + c * s1 - s2;
                (s2, s1) = (s1, s);
            }
            *o = (s1 * s1 + s2 * s2 - c * s1 * s2).max(0.0).sqrt();
        }
        Some(out)
    };
    let spectra: Vec<Option<[f64; TONES]>> = beats.windows(2).map(|w| spectrum(w[0], w[1])).collect();
    let mut loud: Vec<f64> = spectra.iter().map(|s| s.map_or(0.0, |s| s.iter().sum())).collect();
    let all = loud.clone();
    loud.sort_by(f64::total_cmp);
    let quiet = loud.get(loud.len() / 2).copied().unwrap_or(0.0) * 0.1;
    let mut change = vec![0.0; beats.len()];
    for i in 1..spectra.len() {
        let (Some(a), Some(b)) = (&spectra[i - 1], &spectra[i]) else { continue };
        if all[i] <= quiet || all[i - 1] <= quiet {
            continue;
        }
        // (How far apart two shares of the same whole are: Jensen and Shannon's measure.)
        change[i] = a
            .iter()
            .zip(b)
            .map(|(x, y)| {
                let (p, q) = (x / all[i - 1] + 1e-9, y / all[i] + 1e-9);
                let m = (p + q) / 2.0;
                0.5 * p * (p / m).ln() + 0.5 * q * (q / m).ln()
            })
            .sum();
    }
    change
}

/// Which of the first four beats is a "1": parts of a song start on one, and
/// so, more often than not, does a new note in the bass.
fn first_one(level: &[Vec<f32>], note: &[f64], beats: &[f64]) -> usize {
    let n = beats.len();
    let columns = level[0].len();
    let at = |i: usize| ((beats[i.min(n - 1)] * WAVE_RATE as f64) as usize).min(columns);
    // Each beat's bands, by how loud they are for the track.
    let heard: Vec<Vec<f64>> = level
        .iter()
        .map(|v| {
            let most = v.iter().fold(1e-6f32, |m, x| m.max(*x)) as f64 * 0.02;
            (0..n - 1).map(|i| (v[at(i)..at(i + 1)].iter().map(|x| *x as f64).sum::<f64>() / (at(i + 1) - at(i)).max(1) as f64 / most + 1.0).ln()).collect()
        })
        .collect();
    let beats = n - 1;
    // Where the music is: not the silence before it, nor how it ends.
    let mut whole = heard[6].clone();
    whole.sort_by(f64::total_cmp);
    let playing = |i: &usize| heard[6][*i] > whole[beats / 2] * 0.35;
    let (from, to) = ((0..beats).find(playing).unwrap_or(0) + 2, (0..beats).rev().find(playing).unwrap_or(0).saturating_sub(6));
    let mut score = [0.0f64; 4];
    let mut add = |by: [f64; 4], weight: f64| {
        let all: f64 = by.iter().sum::<f64>() + 1e-9;
        score.iter_mut().zip(by).for_each(|(s, b)| *s += b / all * weight);
    };
    for span in SPANS {
        let mean = |b: &[f64], i: usize| b[i..i + span].iter().sum::<f64>() / span as f64;
        let change: Vec<f64> = (0..beats).map(|i| if i >= span && i + span <= beats { heard.iter().map(|b| (mean(b, i) - mean(b, i - span)).abs()).sum() } else { 0.0 }).collect();
        // A part starts where that is more than at the beats either side.
        let mut edges: Vec<f64> = (0..beats).map(|i| if i < from.max(1) || i >= to.min(beats - 1) { 0.0 } else { (change[i] - change[i - 1].max(change[i + 1])).max(0.0) }).collect();
        // (One big one, a stop or a drop, isn't to say it all: no more than the fifth biggest.)
        let mut sorted: Vec<f64> = edges.iter().copied().filter(|e| *e > 0.0).collect();
        sorted.sort_by(|a, b| b.total_cmp(a));
        if sorted.len() > 8 {
            edges.iter_mut().for_each(|e| *e = e.min(sorted[4]));
        }
        let mut by = [0.0; 4];
        edges.iter().enumerate().for_each(|(i, e)| by[i % 4] += e.powf(1.5));
        add(by, 1.0 / SPANS.len() as f64);
    }
    let mut by = [0.0; 4];
    note.iter().enumerate().for_each(|(i, x)| by[i % 4] += x);
    add(by, NOTE);
    (0..4).max_by(|a, b| score[*a].total_cmp(&score[*b])).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 24_000.0;

    /// A kick on every beat from `first_s` on, a new bass note every bar, and
    /// the bass and the hats coming and going every eight bars; the first "1" is beat `one`.
    fn track(bpm: f64, first_s: f64, one: usize, long: f64) -> Vec<f32> {
        let beat = 60.0 / bpm;
        let mut noise = 1u32;
        (0..(long * RATE as f64) as usize)
            .map(|i| {
                let t = i as f64 / RATE as f64 - first_s;
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                if t < 0.0 {
                    return 0.0;
                }
                let (k, at) = ((t / beat) as usize + 4 - one, t % beat);
                let hiss = (noise >> 16) as f64 / 32768.0 - 1.0;
                let kick = 0.7 * (-at * 18.0).exp() * (std::f64::consts::TAU * (52.0 * at + 6.0 * (1.0 - (-at * 40.0).exp()))).sin();
                let part = k / 32 % 2;
                let hat = if part == 1 && at > beat / 2.0 { (-(at - beat / 2.0) * 60.0).exp() * hiss * 0.2 } else { 0.0 };
                let bass = if part == 1 { 0.15 } else { 0.05 } * (std::f64::consts::TAU * [55.0, 65.4, 49.0, 73.4][k / 4 % 4] * t).sin();
                (kick + hat + bass) as f32
            })
            .collect()
    }

    fn ones(m: &Made) -> Vec<f64> {
        m.analysis().grid.iter().filter(|b| b.in_bar == 1).map(|b| b.ms as f64 / 1000.0).collect()
    }

    /// Mixxx says where the beats are and not which is the "1".
    #[test]
    fn the_one_of_each_bar_is_found_in_the_music() {
        for (bpm, one) in [(150.0, 0), (150.0, 2), (136.0, 3), (175.0, 1)] {
            let beat = 60.0 / bpm;
            let m = made_of(&track(bpm, 0.2, one, 90.0), RATE, PlainGrid { bpm, first_s: 0.2 }).unwrap();
            let want = 0.2 + one as f64 * beat;
            assert!((ones(&m)[0] - want).abs() < 0.01, "{bpm}, {one}: {:?} for {want}", ones(&m)[0]);
            assert!(m.analysis().grid.windows(5).all(|w| w[0].in_bar == w[4].in_bar));
        }
    }

    /// Behind These Hazel Eyes in Mixxx: 148 BPM is right, and every beat is between two kicks.
    #[test]
    fn a_grid_half_a_beat_out_is_put_right() {
        let sound = track(148.0, 0.1, 0, 90.0);
        let half = 30.0 / 148.0;
        let m = made_of(&sound, RATE, PlainGrid { bpm: 148.0, first_s: 0.1 + half }).unwrap();
        let off = ((m.grid.first_s - 0.1) / (half * 2.0)).rem_euclid(1.0);
        assert!(off.min(1.0 - off) < 0.02, "{off}");
        let kept = made_of(&sound, RATE, PlainGrid { bpm: 148.0, first_s: 0.1 }).unwrap();
        assert_eq!(kept.grid, kept.given, "a good one stays as it is");
    }

    /// The low end has a waveform of its own, as in rekordbox's: that is how a drop is seen coming.
    #[test]
    fn the_waveform_has_the_low_end_apart_and_is_kept_whole() {
        let m = made_of(&track(150.0, 0.0, 0, 60.0), RATE, PlainGrid { bpm: 150.0, first_s: 0.0 }).unwrap();
        assert_eq!((m.wave.len(), m.low.len()), (9000, 9000));
        assert_eq!((m.wave.iter().max(), m.low.iter().max()), (Some(&31), Some(&100)));
        // On the kick against just before it.
        assert!(m.low[60 * 10 + 5] > m.low[60 * 10 - 5] * 2, "{:?}", &m.low[590..610]);
        assert_eq!(Made::from_bytes(&m.to_bytes()), Some(m.clone()));
        assert_eq!(Made::from_bytes(&m.to_bytes()[..5000]), None, "a file cut short is made again");
    }

    #[test]
    fn a_track_without_a_usable_grid_is_left() {
        let sound = track(150.0, 0.0, 0, 60.0);
        for grid in [PlainGrid { bpm: 0.0, first_s: 0.0 }, PlainGrid { bpm: 150.0, first_s: f64::NAN }] {
            assert_eq!(made_of(&sound, RATE, grid), None);
        }
        assert_eq!(made_of(&sound[..RATE as usize * 4], RATE, PlainGrid { bpm: 150.0, first_s: 0.0 }), None, "too short");
    }
}
