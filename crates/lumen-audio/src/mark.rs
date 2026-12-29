//! A recording's sound mark: what tells it from another of the same name.
//!
//! Whether the sound is getting brighter or duller, between each of five bands
//! and the next, every half second through the track. A copy has the same
//! mark, wherever it is kept and in whatever format, and however loud it is;
//! another recording has another. A few hundred bytes for a track.

use crate::filter::{Biquad, Chain};

/// Where the bands meet (Hz).
const CUTS: [f32; 4] = [150.0, 600.0, 2400.0, 6000.0];
/// Quarter seconds in the second that each is measured over, in a stretch that is compared by
/// itself (half a minute), and by how many two copies may start apart (two seconds).
const SECOND: usize = 4;
const STRETCH: usize = 120;
const SHIFT: i32 = 8;

/// Two marks no further apart than this are of one recording. (Measured on 36
/// tracks: copies in other formats, quieter, louder, or starting a little
/// earlier or later came to 0.31 at most; the same track with eight seconds
/// taken out to 0.41 at least, and two tracks to 0.46.)
const SAME: f32 = 0.36;

/// Four bits for every quarter of a second.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mark(Vec<u8>);

impl Mark {
    /// Of a track's sound (mono, `fs` samples a second). None: too short to say.
    pub fn of(samples: &[f32], fs: f32) -> Option<Mark> {
        let quarter = (fs * 0.25) as usize;
        let n = samples.len() / quarter.max(1);
        if n < 20 * SECOND {
            return None;
        }
        let q = std::f32::consts::FRAC_1_SQRT_2;
        let mut bands: Vec<Chain> = (0..=CUTS.len())
            .map(|b| {
                let from = b.checked_sub(1).map(|i| Biquad::highpass(fs, CUTS[i], q));
                Chain(from.into_iter().chain(CUTS.get(b).map(|f| Biquad::lowpass(fs, *f, q))).collect())
            })
            .collect();
        let mut power = vec![[0.0f32; CUTS.len() + 1]; n];
        for (k, part) in samples.chunks_exact(quarter).enumerate().take(n) {
            for (b, f) in bands.iter_mut().enumerate() {
                power[k][b] = part.iter().map(|x| f.process(*x).powi(2)).sum::<f32>() / quarter as f32;
            }
        }
        // (A thousandth as loud as the track is silence: one copy's hiss isn't another's.)
        let floor = power.iter().map(|p| p.iter().sum::<f32>()).fold(0.0, f32::max) * 1e-6 + 1e-12;
        // Each over a second, and against the second before it.
        let over = |k: usize, b: usize| (power[k..k + SECOND].iter().map(|p| p[b]).sum::<f32>() + floor).ln();
        let tilt = |k: usize, b: usize| over(k, b) - over(k, b + 1);
        Some(Mark((SECOND..=n - SECOND).map(|k| (0..CUTS.len()).fold(0, |bits, b| bits << 1 | (tilt(k, b) > tilt(k - SECOND, b)) as u8)).collect()))
    }

    /// For keeping in a file: a digit for every quarter of a second.
    pub fn to_text(&self) -> String {
        self.0.iter().filter_map(|b| char::from_digit(*b as u32, 16)).collect()
    }

    pub fn from_text(text: &str) -> Option<Mark> {
        text.chars().map(|c| c.to_digit(16).map(|d| d as u8)).collect::<Option<Vec<u8>>>().filter(|m| !m.is_empty()).map(Mark)
    }

    /// Whether the two are of one recording, all the way through.
    pub fn same(&self, other: &Mark) -> bool {
        self.apart(other) <= SAME
    }

    /// How much two differ where they differ most: 0 for the same recording,
    /// about a half for two that have nothing to do with each other.
    pub fn apart(&self, other: &Mark) -> f32 {
        // (Nothing long enough to compare is no sign that they are the same.)
        (-SHIFT..=SHIFT).filter_map(|by| self.stretches(other, by).into_iter().reduce(f32::max)).fold(1.0, f32::min)
    }

    fn stretches(&self, other: &Mark, by: i32) -> Vec<f32> {
        let (Some(a), Some(b)) = (self.0.get(by.max(0) as usize..), other.0.get((-by).max(0) as usize..)) else { return Vec::new() };
        let n = a.len().min(b.len());
        let differ = |(a, b): (&[u8], &[u8])| a.iter().zip(b).map(|(x, y)| (x ^ y).count_ones()).sum::<u32>() as f32 / (a.len().max(1) * CUTS.len()) as f32;
        a[..n].chunks(STRETCH).zip(b[..n].chunks(STRETCH)).filter(|s| s.0.len() * 2 > STRETCH).map(differ).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 8_000.0;

    /// Something like a track: each half second a kick, a tone and some hiss, all of them as loud as they come out.
    pub fn track(seed: u64, seconds: usize) -> Vec<f32> {
        let mut x = seed | 1;
        let mut any = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 40) as f32 / (1u64 << 24) as f32
        };
        let half = (FS * 0.5) as usize;
        (0..seconds * 2)
            .flat_map(|_| {
                let (kick, tone, hiss, f) = (any(), any() * 0.5, any() * 0.2, 200.0 + any() * 2000.0);
                (0..half).map(|i| {
                    let t = i as f32 / FS;
                    let wave = |f: f32| (std::f32::consts::TAU * f * t).sin();
                    kick * wave(55.0) * (-t * 9.0).exp() + tone * wave(f) + hiss * (any() * 2.0 - 1.0)
                }).collect::<Vec<_>>()
            })
            .collect()
    }

    /// The same recording kept twice: quieter, with a little silence before it and another's hiss on it.
    #[test]
    fn a_copy_has_the_same_mark_and_another_recording_has_not() {
        let mark = |s: &[f32]| Mark::of(s, FS).unwrap();
        let (a, b) = (track(1, 100), track(2, 100));
        let copy: Vec<f32> = std::iter::repeat_n(0.0, 2_600).chain(a.iter().map(|v| v * 0.3)).zip(track(9, 101)).map(|(v, n)| v + n * 0.001).collect();
        assert!(mark(&a).same(&mark(&copy)) && mark(&copy).same(&mark(&a)), "{}", mark(&a).apart(&mark(&copy)));
        assert!(!mark(&a).same(&mark(&b)), "{}", mark(&a).apart(&mark(&b)));
        // Another edit of it is another recording: from where it parts, its parts are elsewhere.
        let edit: Vec<f32> = a.iter().copied().take(50 * FS as usize).chain(a.iter().copied().skip(58 * FS as usize)).collect();
        assert!(!mark(&a).same(&mark(&edit)), "{}", mark(&a).apart(&mark(&edit)));
    }

    #[test]
    fn a_mark_is_kept_as_text() {
        let m = Mark::of(&track(3, 30), FS).unwrap();
        assert_eq!(Mark::from_text(&m.to_text()), Some(m.clone()));
        assert_eq!(m.to_text().len(), 30 * 4 - 2 * SECOND + 1);
        assert_eq!((Mark::from_text(""), Mark::from_text("12x")), (None, None));
        assert!(Mark::of(&track(3, 18), FS).is_none(), "too short to say");
        assert!(!m.same(&Mark::from_text("0").unwrap()));
    }
}
