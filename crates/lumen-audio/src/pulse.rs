//! The beat by the whole sound: how the loudness of every band rises, how
//! often those rises repeat, and where in that a beat lies.
//!
//! The beat tracker went by the kicks it could pick out, one by one. In a
//! breakdown there are none, on a loud master many are missed, and many
//! tempos fit a handful of hits. The sound as a whole still repeats every
//! beat, and a beat has much the same shape in most of the DJ's tracks.

use std::collections::VecDeque;

/// Bands: sub, bass, low mids, high mids, highs.
pub const BANDS: usize = 5;
/// Seconds kept, and those the tempo is worked out from.
const KEPT_S: f64 = 20.0;
const WINDOW_S: f64 = 12.0;
/// The fewest seconds a tempo is said from.
const LEAST_S: f64 = 6.0;
/// The slowest and fastest tempo it will say.
pub const SLOWEST: f64 = 90.0;
pub const FASTEST: f64 = 212.0;
const STEP: f64 = 0.25;
/// Octaves outside the usual tempos at which one counts for 0.6 of what it
/// would inside. (One usual tempo, 155, had tracks sped up to 204 BPM read
/// as 136. From 135 to 205 all alike: right 98% of the time from 186 to 204,
/// and 95% as before for 34 tracks at their own.)
const OUTSIDE: f64 = 0.3;
/// The older half of a beat's evidence counts for a third: seconds.
const FORGET_S: f64 = 8.0;

/// Steps a beat is divided in.
const STEPS: usize = 32;
/// How much each band rises over a beat, from the beat on, less its average:
/// what 33 of the DJ's tracks have in common on rekordbox's own beat grids.
/// The kick's click in every band but the sub at the beat, its body in the
/// sub just after, the hi-hat half way. (Each track found with itself left
/// out, at its known tempo, its beat was within a tenth of where it belongs
/// 86% of the time; by single kicks it was 55%.)
const SHAPE: [[f32; STEPS]; BANDS] = [
    [-0.15, -0.15, -0.07, 0.03, 0.14, 0.23, 0.28, 0.31, 0.31, 0.32, 0.33, 0.27, 0.17, 0.05, -0.05, -0.10, -0.12, -0.11, -0.06, -0.04, -0.06, -0.06, -0.06, -0.09, -0.12, -0.15, -0.17, -0.18, -0.21, -0.21, -0.16, -0.12],
    [0.46, 0.69, 0.60, 0.30, 0.11, 0.01, -0.07, -0.10, -0.10, -0.08, -0.08, -0.09, -0.10, -0.12, -0.12, -0.08, -0.02, 0.01, -0.01, -0.07, -0.11, -0.13, -0.12, -0.10, -0.08, -0.09, -0.12, -0.15, -0.17, -0.16, -0.07, 0.15],
    [0.36, 0.25, 0.07, -0.05, -0.08, -0.09, -0.08, -0.07, -0.06, -0.08, -0.09, -0.08, -0.07, -0.04, 0.04, 0.11, 0.12, 0.07, -0.01, -0.05, -0.07, -0.07, -0.07, -0.06, -0.06, -0.08, -0.09, -0.10, -0.09, -0.02, 0.17, 0.34],
    [0.22, 0.12, 0.01, -0.05, -0.06, -0.07, -0.06, -0.04, -0.05, -0.06, -0.07, -0.06, -0.06, -0.03, 0.05, 0.12, 0.12, 0.07, -0.01, -0.05, -0.06, -0.06, -0.05, -0.03, -0.04, -0.06, -0.07, -0.07, -0.06, 0.01, 0.16, 0.25],
    [0.28, 0.13, -0.01, -0.07, -0.09, -0.10, -0.08, -0.06, -0.07, -0.08, -0.09, -0.09, -0.08, -0.03, 0.09, 0.20, 0.23, 0.14, 0.00, -0.08, -0.09, -0.09, -0.07, -0.05, -0.05, -0.07, -0.09, -0.09, -0.08, 0.01, 0.20, 0.32],
];

/// How much the sound rises, `rate` times a second, over the newest seconds.
#[derive(Clone, Debug)]
pub struct Pulse {
    /// By band, in dB; and the same by how near the band is to its loudest.
    rises: VecDeque<([f32; BANDS], [f32; BANDS])>,
    rate: f64,
    peaks: [f32; BANDS],
}

/// The tempo the sound repeats at, and how alike it is a beat, two, four and eight later (0..1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tempo {
    pub bpm: f64,
    pub alike: f64,
}

/// Where the beat lies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beat {
    /// Seconds from the newest beat to the newest sound.
    pub ago_s: f64,
    /// How like the shape of a beat it is there (0..1), and at the likeliest place a quarter of a beat or more away.
    pub like: f64,
    pub rival: f64,
}

impl Pulse {
    pub fn new(rate: f64) -> Self {
        Pulse { rises: VecDeque::new(), rate, peaks: [-100.0; BANDS] }
    }

    /// The newest step: each band's level and how much it rose (dB).
    pub fn push(&mut self, level: [f32; BANDS], rise: [f32; BANDS]) {
        let mut weighed = [0.0; BANDS];
        for b in 0..BANDS {
            // (The loudest lately: it sinks by half a dB a second.)
            self.peaks[b] = (self.peaks[b] - 0.5 / self.rate as f32).max(level[b]);
            weighed[b] = rise[b] * 10f32.powf((level[b] - self.peaks[b]) / 20.0);
        }
        if self.rises.len() >= (KEPT_S * self.rate) as usize {
            self.rises.pop_front();
        }
        self.rises.push_back((rise, weighed));
    }

    /// The likeliest tempo. `usual`: the slowest and fastest that music like
    /// this has, which picks between one and its double, or three to two.
    pub fn tempo(&self, usual: (f64, f64)) -> Option<Tempo> {
        let n = self.rises.len().min((WINDOW_S * self.rate) as usize);
        if n < (LEAST_S * self.rate) as usize {
            return None;
        }
        let from = self.rises.len() - n;
        // Less the average around it (half a second), so a swell isn't a rise.
        let half = (self.rate * 0.25) as usize;
        let mut sum = vec![0.0f64; n + 1];
        for (i, (r, _)) in self.rises.range(from..).enumerate() {
            sum[i + 1] = sum[i] + r.iter().sum::<f32>() as f64;
        }
        let x: Vec<f32> = (0..n)
            .map(|i| {
                let (a, b) = (i.saturating_sub(half), (i + half).min(n));
                (sum[i + 1] - sum[i] - (sum[b] - sum[a]) / (b - a) as f64) as f32
            })
            .collect();
        let zero = x.iter().map(|v| v * v).sum::<f32>() / n as f32;
        if zero < 1e-4 {
            return None;
        }
        // (Early on, eight slow beats are more than there is: as many as leave a third of it to compare.)
        let most = ((8.0 * 60.0 / SLOWEST * self.rate) as usize + 2).min(n * 2 / 3);
        let after: Vec<f32> = (0..most).map(|k| x[..n - k].iter().zip(&x[k..]).map(|(a, b)| a * b).sum::<f32>() / (n - k) as f32 / zero).collect();
        let alike = |bpm: f64| {
            let (mut sum, mut of) = (0.0, 0.0);
            for (beats, w) in [(1.0, 1.0), (2.0, 1.0), (4.0, 1.0), (8.0, 0.7)] {
                let lag = beats * 60.0 / bpm * self.rate;
                let (i, a) = (lag as usize, lag.fract());
                if i + 1 < after.len() {
                    sum += w * (after[i] as f64 * (1.0 - a) + after[i + 1] as f64 * a);
                    of += w;
                }
            }
            sum / of
        };
        // Octaves outside the usual tempos.
        let outside = |bpm: f64| (usual.0 / bpm).log2().max((bpm / usual.1).log2()).max(0.0);
        let steps = ((FASTEST - SLOWEST) / STEP) as usize;
        let likely = |bpm: f64| alike(bpm) * (-0.5 * (outside(bpm) / OUTSIDE).powi(2)).exp();
        let best = (0..=steps).map(|i| SLOWEST + i as f64 * STEP).max_by(|a, b| likely(*a).total_cmp(&likely(*b)))?;
        // Finer around that.
        let bpm = (-8..=8).map(|i| (best + i as f64 * STEP / 8.0).clamp(SLOWEST, FASTEST)).max_by(|a, b| alike(*a).total_cmp(&alike(*b)))?;
        Some(Tempo { bpm, alike: alike(bpm) })
    }

    /// Where the beat of a tempo lies: where the newest seconds, laid over
    /// each other beat by beat, look most like `SHAPE`.
    pub fn beat(&self, bpm: f64) -> Option<Beat> {
        if self.rises.len() < (4.0 * self.rate) as usize || !(20.0..=400.0).contains(&bpm) {
            return None;
        }
        let per_step = bpm / 60.0 / self.rate;
        let fades = (-1.0 / (FORGET_S * self.rate)).exp() as f32;
        let mut laid = [[0.0f32; STEPS]; BANDS];
        let mut counts = 1.0f32;
        // (Steps counted back from the newest sound.)
        for (i, (_, w)) in self.rises.iter().rev().enumerate() {
            let at = ((i as f64 * per_step).fract() * STEPS as f64) as usize % STEPS;
            for b in 0..BANDS {
                laid[b][at] += w[b] * counts;
            }
            counts *= fades;
        }
        for band in &mut laid {
            let was = *band;
            let mean = was.iter().sum::<f32>() / STEPS as f32;
            for k in 0..STEPS {
                band[k] = (was[(k + STEPS - 1) % STEPS] + 2.0 * was[k] + was[(k + 1) % STEPS]) / 4.0 - mean;
            }
            let size = band.iter().map(|v| v * v).sum::<f32>().sqrt();
            band.iter_mut().for_each(|v| *v /= size + 1e-6);
        }
        // The beat `ago` steps back: step k of the shape came k steps after it.
        let like: Vec<f32> = (0..STEPS).map(|ago| (0..BANDS).map(|b| (0..STEPS).map(|k| SHAPE[b][k] * laid[b][(ago + STEPS - k) % STEPS]).sum::<f32>()).sum::<f32>() / WHOLE).collect();
        let best = (0..STEPS).max_by(|a, b| like[*a].total_cmp(&like[*b]))?;
        let rival = (0..STEPS).filter(|k| { let d = k.abs_diff(best); d.min(STEPS - d) >= STEPS / 4 }).map(|k| like[k]).fold(0.0, f32::max);
        // Between two steps, by the parabola through the best three.
        let (l, m, r) = (like[(best + STEPS - 1) % STEPS], like[best], like[(best + 1) % STEPS]);
        let between = if l + r < 2.0 * m { 0.5 * (l - r) / (l - 2.0 * m + r) } else { 0.0 };
        let ago = (best as f64 + 0.5 + between as f64).rem_euclid(STEPS as f64);
        Some(Beat { ago_s: ago / STEPS as f64 * 60.0 / bpm, like: m as f64, rival: rival as f64 })
    }
}

/// What `SHAPE` is like itself: the sizes of its five bands.
const WHOLE: f32 = 4.1;

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 93.75;

    /// `seconds` of a hard dance beat at `bpm`, its first beat at `first` s:
    /// a click in every band, the kick's body after it, a hi-hat half way.
    /// `kick`: whether there is a kick at a moment.
    fn beats(bpm: f64, first: f64, seconds: f64, kick: impl Fn(f64) -> bool) -> Pulse {
        let mut p = Pulse::new(RATE);
        for i in 0..(seconds * RATE) as usize {
            let t = i as f64 / RATE;
            let at = ((t - first) * bpm / 60.0).rem_euclid(1.0);
            let near = |x: f64| { let d = (at - x).abs(); (-(d.min(1.0 - d) / 0.04).powi(2)).exp() as f32 };
            // (Something of no beat at all, too.)
            let stray = ((i as u32).wrapping_mul(2_654_435_761) >> 24) as f32 / 255.0;
            let (k, h) = (if kick(t) { 9.0 } else { 0.0 }, near(0.52) * 5.0);
            p.push([if kick(t) { -12.0 } else { -40.0 }, -14.0, -20.0, -26.0, -28.0], [near(0.28) * k * 0.4 + stray, near(0.0) * k + stray, near(0.0) * k * 0.5 + h * 0.4 + stray, near(0.0) * k * 0.5 + h * 0.5 + stray, near(0.0) * k * 0.6 + h + stray]);
        }
        p
    }

    /// The DJ plays up to 206 BPM, and by ear nothing over 180 could be heard:
    /// JUDAS, at 177, was read as 132 (three quarters of it) on 25 December.
    #[test]
    fn a_tempo_is_heard_from_house_to_the_fastest_hard_dance() {
        for bpm in [128.0, 150.0, 177.0, 190.0, 206.0] {
            let t = beats(bpm, 0.1, 13.0, |_| true).tempo((120.0, 205.0)).expect("clear enough");
            assert!((t.bpm / bpm - 1.0).abs() < 0.003 && t.alike > 0.4, "{bpm}: {t:?}");
        }
        assert_eq!(beats(150.0, 0.0, 5.0, |_| true).tempo((120.0, 205.0)), None, "too little to go by yet");
        assert!(beats(150.0, 0.0, 6.5, |_| true).tempo((120.0, 205.0)).is_some_and(|t| (t.bpm / 150.0 - 1.0).abs() < 0.02), "soon enough");
    }

    /// Where the beat lies, wherever that is, and not at the hi-hat between two.
    #[test]
    fn the_beat_is_found_where_the_kick_lands() {
        for (bpm, first) in [(150.0, 0.0), (150.0, 0.13), (150.0, 0.3), (177.0, 0.2), (200.0, 0.05)] {
            let p = beats(bpm, first, 14.0, |_| true);
            let b = p.beat(bpm).unwrap();
            let newest = (14.0 * RATE).floor() / RATE - 1.0 / RATE;
            let off = ((newest - b.ago_s - first) * bpm / 60.0 + 0.5).rem_euclid(1.0) - 0.5;
            assert!(off.abs() < 0.06, "{bpm} from {first}: {off} of a beat out, {b:?}");
            assert!(b.like > 0.6 && b.like > b.rival + 0.2, "{b:?}");
        }
    }

    /// Silence, or a sound that stays the same, has no tempo.
    #[test]
    fn nothing_is_said_of_silence() {
        let mut p = Pulse::new(RATE);
        (0..1500).for_each(|_| p.push([-60.0; BANDS], [0.0; BANDS]));
        assert_eq!(p.tempo((120.0, 205.0)), None);
        assert!(p.beat(150.0).is_none_or(|b| b.like < 0.1));
    }
}
