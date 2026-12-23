//! Kickline's own measurements of a track, beat by beat, from its music file.
//!
//! On rekordbox's beat grid: the kick on the beat (the 40-120 Hz thump at the
//! front of the beat against what is left in its back half) and the bass
//! between the kicks (40-250 Hz in the back half of the beat) are measured
//! apart, with the mids, highs and level. The live bands and rekordbox's waveform can't separate a kick's own
//! thump from a bassline, and that is the difference between a groove and a
//! drop. (The two measures follow the approach of the rekordbox.tools project.)

use crate::filter::Chain;

/// Samples per step of the envelopes (about 3 ms at 22 kHz).
const HOP: usize = 64;
/// How far the grid may sit from the hits in the file (decoders pad differently).
const MAX_OFFSET_S: f64 = 0.06;
/// How long after a kick's first click its low thump can take to peak: the
/// body of a kick sweeps down to the bass after the click. (Measured on a
/// hard techno track against rekordbox's grid: 30 to 85 ms.)
const THUMP_S: f64 = 0.14;

/// What a track sounds like on each beat of its grid. Levels are as in the
/// file (0 to about 1), not scaled to the track.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrackMap {
    /// Seconds added to the grid's beat times to line them up with the hits
    /// in the file (where the sound jumps: a kick's first click).
    pub offset_s: f32,
    /// The kick: the low thump on the beat, over what is left later in the beat.
    pub kick: Vec<f32>,
    /// The bass between the kicks: the low end over the back half of the beat.
    pub bass: Vec<f32>,
    /// The low end over each quarter of the beat (its shape: a kick dying away, an offbeat bass).
    pub low_q: Vec<[f32; 4]>,
    /// 250 Hz to 4 kHz (leads, vocals, melody), 6 kHz and up (hats, air), and everything.
    pub mid: Vec<f32>,
    pub high: Vec<f32>,
    pub level: Vec<f32>,
}

impl TrackMap {
    /// Each beat's levels, as a track's parts are worked out from them.
    pub fn levels(&self) -> Vec<lumen_core::trackparts::BeatLevels> {
        (0..self.kick.len()).map(|i| lumen_core::trackparts::BeatLevels { kick: self.kick[i], bass: self.bass[i], mid: self.mid[i], high: self.high[i], level: self.level[i] }).collect()
    }

    /// The low end over each whole beat (kick and bass together), as the
    /// place check compares with what is heard.
    pub fn low(&self) -> Vec<f32> {
        self.low_q.iter().map(|q| q.iter().sum::<f32>() / 4.0).collect()
    }
}

/// A band's loudness every `HOP` samples, as a running sum so the mean over
/// any stretch is two lookups.
struct Envelope {
    env: Vec<f32>,
    cum: Vec<f64>,
    per_s: f64,
}

impl Envelope {
    fn new(samples: &[f32], rate: f32, mut band: Option<Chain>) -> Self {
        let mut env = Vec::with_capacity(samples.len() / HOP + 1);
        for chunk in samples.chunks(HOP) {
            let sum: f32 = chunk.iter().map(|&x| band.as_mut().map_or(x, |b| b.process(x))).map(|y| y * y).sum();
            env.push((sum / chunk.len() as f32).sqrt());
        }
        let mut cum = Vec::with_capacity(env.len() + 1);
        cum.push(0.0);
        for &e in &env {
            cum.push(cum.last().unwrap() + e as f64);
        }
        Envelope { env, cum, per_s: rate as f64 / HOP as f64 }
    }

    fn index(&self, t: f64) -> usize {
        ((t * self.per_s).max(0.0) as usize).min(self.env.len())
    }

    fn mean(&self, from: f64, to: f64) -> f32 {
        let (a, b) = (self.index(from), self.index(to));
        if b <= a {
            return 0.0;
        }
        ((self.cum[b] - self.cum[a]) / (b - a) as f64) as f32
    }

    fn peak(&self, from: f64, to: f64) -> f32 {
        let (a, b) = (self.index(from), (self.index(to) + 1).min(self.env.len()));
        self.env.get(a..b).into_iter().flatten().fold(0.0, |m, &x| m.max(x))
    }

    fn at(&self, t: f64) -> f32 {
        self.env.get(self.index(t)).copied().unwrap_or(0.0)
    }
}

/// Measure a track: its mono `samples` at `rate` a second, and the times of
/// its grid's beats (seconds). Beats past the end of the sound are left out.
/// None without sound or with fewer than 8 beats in it.
pub fn measure(samples: &[f32], rate: f32, beats: &[f64]) -> Option<TrackMap> {
    if samples.is_empty() || rate <= 0.0 {
        return None;
    }
    let end = samples.len() as f64 / rate as f64;
    let beats: Vec<f64> = beats.iter().copied().take_while(|&t| t + MAX_OFFSET_S < end).collect();
    if beats.len() < 8 {
        return None;
    }
    let kick = Envelope::new(samples, rate, Some(Chain::band(rate, 40.0, 120.0)));
    let low = Envelope::new(samples, rate, Some(Chain::band(rate, 40.0, 250.0)));
    let mid = Envelope::new(samples, rate, Some(Chain::band(rate, 250.0, 4000.0)));
    let high = Envelope::new(samples, rate, Some(Chain::hp4(rate, 6000.0)));
    let full = Envelope::new(samples, rate, None);
    // Where the hits really are against the grid: the shift that puts the
    // sharpest jumps in loudness on the beats, over the middle half of the
    // track. (Not the low thump's peak: that comes well after the hit.)
    let middle = &beats[beats.len() / 4..beats.len() * 3 / 4];
    let step = 1.0 / full.per_s;
    let jump = |t: f64| (full.at(t + step) - full.at(t - step)).max(0.0);
    let mut offset = 0.0;
    let mut best = 0.0;
    let steps = (MAX_OFFSET_S / step) as i32;
    for k in -steps..=steps {
        let off = k as f64 * step;
        let v: f32 = middle.iter().map(|&t| jump(t + off)).sum();
        // (The nearer shift wins a tie, so a track without hits stays where the grid put it.)
        if v > best * 1.0001 || (v >= best && off.abs() < f64::abs(offset)) {
            (best, offset) = (v, off);
        }
    }
    let mut m = TrackMap { offset_s: offset as f32, ..Default::default() };
    for (i, &beat) in beats.iter().enumerate() {
        let t = beat + offset;
        let d = if i + 1 < beats.len() { beats[i + 1] - beat } else { beat - beats[i - 1] };
        if t + d > end {
            break;
        }
        // The thump at the front of the beat against what is left in its back half.
        m.kick.push((kick.peak(t, t + THUMP_S.min(0.4 * d)) - kick.mean(t + 0.55 * d, t + 0.92 * d)).max(0.0));
        m.bass.push(low.mean(t + 0.5 * d, t + 0.92 * d));
        m.low_q.push(std::array::from_fn(|q| low.mean(t + 0.25 * d * q as f64, t + 0.25 * d * (q + 1) as f64)));
        m.mid.push(mid.mean(t, t + d));
        m.high.push(high.mean(t, t + d));
        m.level.push(full.mean(t, t + d));
    }
    Some(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 22_050.0;

    /// 48 beats at 120 BPM, the sound 30 ms behind the grid: 16 beats of a
    /// melody alone, 16 of a kick with hats, 16 of the kick, hats and a
    /// bassline between the kicks.
    fn song() -> (Vec<f32>, Vec<f64>) {
        let beats: Vec<f64> = (0..48).map(|b| b as f64 * 0.5).collect();
        let n = (24.5 * RATE) as usize;
        let tau = std::f32::consts::TAU;
        let samples = (0..n)
            .map(|i| {
                let t = i as f32 / RATE - 0.03;
                let beat = (t / 0.5).floor();
                let into = t - beat * 0.5;
                if t < 0.0 {
                    0.0
                } else if beat < 16.0 {
                    0.3 * (tau * 1000.0 * t).sin()
                } else {
                    let kick = 0.9 * (-into / 0.05).exp() * (tau * 55.0 * into).sin();
                    let hats = 0.15 * (tau * 8000.0 * t).sin();
                    let bass = if beat >= 32.0 && into > 0.2 { 0.5 * (tau * 80.0 * t).sin() } else { 0.0 };
                    kick + hats + bass
                }
            })
            .collect();
        (samples, beats)
    }

    fn mean(v: &[f32]) -> f32 {
        v.iter().sum::<f32>() / v.len() as f32
    }

    /// The point of reading the file: a kick on the beat and bass between
    /// the kicks are told apart, which six live bands and rekordbox's
    /// waveform couldn't do. No kick is a breakdown, a kick alone is a
    /// groove, a kick with bass between is a drop.
    #[test]
    fn a_kick_and_the_bass_between_kicks_are_measured_apart() {
        let (samples, beats) = song();
        let m = measure(&samples, RATE, &beats).expect("a map");
        assert_eq!((m.kick.len(), m.bass.len(), m.low_q.len(), m.mid.len(), m.high.len(), m.level.len()), (48, 48, 48, 48, 48, 48));
        assert!((0.025..=0.04).contains(&m.offset_s), "the sound is 30 ms behind the grid: {}", m.offset_s);
        // The same sound with the grid on time is found 30 ms earlier.
        let on_time: Vec<f64> = beats.iter().map(|b| b + 0.03).collect();
        let m0 = measure(&samples, RATE, &on_time).unwrap();
        assert!((m.offset_s - m0.offset_s - 0.03).abs() < 0.006, "{} vs {}", m.offset_s, m0.offset_s);
        let (melody, groove, drop) = (1..15, 17..31, 33..47);
        let k = |r: std::ops::Range<usize>| mean(&m.kick[r]);
        assert!(k(groove.clone()) > 8.0 * k(melody.clone()) && k(drop.clone()) > 8.0 * k(melody.clone()), "kick: {} {} {}", k(melody.clone()), k(groove.clone()), k(drop.clone()));
        let b = |r: std::ops::Range<usize>| mean(&m.bass[r]);
        assert!(b(drop.clone()) > 4.0 * b(groove.clone()) && b(drop.clone()) > 4.0 * b(melody.clone()), "bass between kicks: {} {} {}", b(melody.clone()), b(groove.clone()), b(drop.clone()));
        // The kick is in the first quarter of the beat, the bassline in the rest.
        let q = m.low_q[40];
        assert!(q[2] > 2.0 * m.low_q[20][2] && q[3] > 2.0 * m.low_q[20][3], "{q:?} vs {:?}", m.low_q[20]);
        assert!(m.low_q[20][0] > 3.0 * m.low_q[20][3], "a kick alone dies away: {:?}", m.low_q[20]);
        assert!(mean(&m.mid[melody.clone()]) > 5.0 * mean(&m.mid[groove.clone()]), "the melody is in the mids");
        assert!(mean(&m.high[groove.clone()]) > 5.0 * mean(&m.high[melody.clone()]), "the hats are in the highs");
        assert!(mean(&m.level[drop]) > mean(&m.level[groove]));
    }

    /// The measurements are what a track's parts and its fullness are worked
    /// out from (`lumen_core::trackparts`): 16 bars of melody, 16 of kick and
    /// hats, 16 of kick, hats and bass come out as breakdown, groove, the
    /// build-up into the drop, and the drop.
    #[test]
    fn the_measurements_give_the_tracks_parts_and_how_full_it_is() {
        use lumen_core::trackparts::{Fullness, TrackParts};
        use lumen_core::Section::*;
        let tau = std::f32::consts::TAU;
        let samples: Vec<f32> = (0..(96.5 * RATE) as usize)
            .map(|i| {
                let t = i as f32 / RATE;
                let beat = (t / 0.5).floor();
                let into = t - beat * 0.5;
                if beat < 64.0 {
                    0.3 * (tau * 1000.0 * t).sin()
                } else {
                    let kick = 0.9 * (-into / 0.05).exp() * (tau * 55.0 * into).sin();
                    let bass = if beat >= 128.0 && into > 0.2 { 0.5 * (tau * 80.0 * t).sin() } else { 0.0 };
                    kick + 0.15 * (tau * 8000.0 * t).sin() + bass
                }
            })
            .collect();
        let grid: Vec<(f64, u16)> = (0..192).map(|b| (b as f64 * 0.5, (b % 4 + 1) as u16)).collect();
        let times: Vec<f64> = grid.iter().map(|b| b.0).collect();
        let m = measure(&samples, RATE, &times).expect("a map");
        let levels = m.levels();
        assert_eq!(levels.len(), 192);
        assert_eq!((levels[150].kick, levels[150].bass, levels[150].mid, levels[150].high, levels[150].level), (m.kick[150], m.bass[150], m.mid[150], m.high[150], m.level[150]));
        let parts = TrackParts::new(&grid, &levels).expect("parts");
        let at = |bar: usize| parts.at(bar as f64 * 2.0 + 0.1).unwrap();
        assert_eq!((at(0), at(15), at(16), at(23), at(24), at(31), at(32), at(47)), (Melodic, Melodic, Groove, Groove, BuildUp, BuildUp, Drop, Drop));
        // How full the low end is: the whole beat's, kick and bass together.
        let low = m.low();
        assert_eq!(low.len(), 192);
        assert!((low[150] - m.low_q[150].iter().sum::<f32>() / 4.0).abs() < 1e-6);
        let f = Fullness::new(&times, &low).expect("fullness");
        let (melody, kick_only, drop) = (f.before(20.0, 1.0).unwrap(), f.before(50.0, 1.0).unwrap(), f.before(80.0, 1.0).unwrap());
        assert!(melody < 0.05 && (0.9..=1.1).contains(&drop), "{melody} {drop}");
        assert!((0.1..0.6).contains(&kick_only), "a kick alone is well short of full: {kick_only}");
    }

    #[test]
    fn nothing_to_measure_gives_no_map() {
        let (samples, beats) = song();
        assert_eq!(measure(&[], RATE, &beats), None);
        assert_eq!(measure(&samples, RATE, &beats[..3]), None, "too few beats");
        assert_eq!(measure(&samples, 0.0, &beats), None);
        // A grid running past the end of the file is measured as far as the sound goes.
        let long: Vec<f64> = (0..80).map(|b| b as f64 * 0.5).collect();
        assert_eq!(measure(&samples, RATE, &long).unwrap().kick.len(), 48);
    }
}
