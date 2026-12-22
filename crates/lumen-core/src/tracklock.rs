//! Find where in a track the DJ is, by matching what Kickline hears against
//! rekordbox's waveform of that track. With the place known, rekordbox's own
//! beat grid gives the beat and the bar, and its phrases the part of the song.
//!
//! Both sides are turned into "where the sound gets louder" curves at 50 a
//! second (onsets survive EQ and level changes better than loudness itself),
//! then the last stretch of what was heard, sped up or slowed down by the
//! DJ's pitch, is slid along the whole track. The best fit is the place; how
//! far it beats the next best place elsewhere says how sure that is.

use crate::anlz::{GridBeat, WAVE_RATE};

/// Samples a second on both sides of the match.
pub const RATE: f32 = 50.0;

/// rekordbox's waveform heights as an onset curve at `RATE`.
pub fn track_curve(wave: &[u8]) -> Vec<f32> {
    let step = (WAVE_RATE / RATE).round() as usize; // 3
    let env: Vec<f32> = wave.chunks(step).map(|c| c.iter().map(|&h| h as f32).sum::<f32>() / c.len() as f32).collect();
    onsets(&env)
}

/// A loudness curve (any units, at `RATE`) as an onset curve: how much it rose.
/// Spread a little (40 ms either side), so a kick that lands a slot early
/// or late in one curve still lines up with the other: at 175 BPM a beat is
/// 17.1 slots, so rounding alone puts the two a slot apart.
pub fn onsets(env: &[f32]) -> Vec<f32> {
    let mut rise = Vec::with_capacity(env.len());
    let mut prev = env.first().copied().unwrap_or(0.0);
    for &e in env {
        rise.push((e - prev).max(0.0));
        prev = e;
    }
    const W: [f32; 5] = [1.0, 2.0, 3.0, 2.0, 1.0];
    (0..rise.len())
        .map(|i| W.iter().enumerate().filter_map(|(k, w)| (i + k).checked_sub(2).and_then(|j| rise.get(j)).map(|r| r * w)).sum::<f32>() / 9.0)
        .collect()
}

/// Where the heard stretch fits in a track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// The place in the track (seconds at its own speed) at the end of what was heard.
    pub end_s: f32,
    /// How alike they are there (a correlation, -1 to 1).
    pub score: f32,
    /// The best score at a place between the beats (it would move the beat).
    pub rival_beat: f32,
    /// The best score whole beats but not whole bars away (it would move the
    /// "1"). Beats 1 and 3 look alike in most dance music, so this is the hard one.
    pub rival_bar: f32,
    /// The best score at any place at least two seconds away.
    pub rival_place: f32,
}

impl Fit {
    fn beats(score: f32, rival: f32) -> bool {
        score > 0.3 && score > rival * 1.2 + 0.04
    }
    /// Sure of the beat.
    pub fn sure_of_beat(&self) -> bool {
        Self::beats(self.score, self.rival_beat)
    }
    /// Sure of the bar's "1" too.
    pub fn sure_of_bar(&self) -> bool {
        self.sure_of_beat() && self.score > self.rival_bar * 1.05 + 0.01
    }
    /// Sure of the very place too (for the song's phrases).
    pub fn sure_of_place(&self) -> bool {
        Self::beats(self.score, self.rival_place)
    }
}

/// Slide `heard` (an onset curve at `RATE`, oldest first) along `track`, with
/// the track playing at `pitch` times its own speed. `bar_s` is a bar's length
/// in the track (from its grid).
pub fn fit(heard: &[f32], track: &[f32], pitch: f32, bar_s: f32) -> Option<Fit> {
    fit_in(heard, track, pitch, bar_s, None)
}

/// Like `fit`, but only near where the track should be by now (`end_s` give
/// or take `radius_s`): once the place is known, repeats elsewhere in the
/// track can't pull it away, and the bar and phrase stay where they were.
/// Keep `radius_s` under half a beat, or a look-alike beat (1 and 3, 2 and 4)
/// can win.
pub fn fit_near(heard: &[f32], track: &[f32], pitch: f32, bar_s: f32, end_s: f32, radius_s: f32) -> Option<Fit> {
    fit_in(heard, track, pitch, bar_s, Some((end_s, radius_s)))
}

/// `fit` (or `fit_near`, given where it should be and how far to look),
/// searching the speed around `pitch` too. Returns the fit and its speed.
/// The speed is the beat tracker's tempo over the track's, which can be 1-2%
/// out; over 20 s heard even 0.3% drifts far enough to spoil the match.
pub fn fit_pitch(heard: &[f32], track: &[f32], pitch: f32, bar_s: f32, near: Option<(f32, f32)>) -> Option<(Fit, f32)> {
    let try_at = |p: f32| fit_in(heard, track, p, bar_s, near).map(|f| (f, p));
    let best_of = |ps: &mut dyn Iterator<Item = f32>| ps.filter_map(try_at).max_by(|a, b| a.0.score.total_cmp(&b.0.score));
    // Coarse: 2% either side in 0.5% steps; then 0.1% steps around the best.
    let coarse = best_of(&mut (-4..=4).map(|k| pitch * (1.0 + k as f32 * 0.005)))?;
    best_of(&mut (-4..=4).map(|k| coarse.1 * (1.0 + k as f32 * 0.001))).or(Some(coarse))
}

fn fit_in(heard: &[f32], track: &[f32], pitch: f32, bar_s: f32, near: Option<(f32, f32)>) -> Option<Fit> {
    if heard.len() < (RATE * 8.0) as usize || !(0.7..1.4).contains(&pitch) || !(bar_s > 0.5) {
        return None;
    }
    // Where each heard sample falls in the track, relative to the start of the stretch.
    let idx: Vec<usize> = (0..heard.len()).map(|k| (k as f32 * pitch).round() as usize).collect();
    let span = *idx.last()? + 1;
    if track.len() <= span {
        return None;
    }
    let n = heard.len() as f32;
    let hm = heard.iter().sum::<f32>() / n;
    let hd: Vec<f32> = heard.iter().map(|h| h - hm).collect();
    let hn = hd.iter().map(|x| x * x).sum::<f32>().sqrt();
    if hn < 1e-6 {
        return None;
    }
    // The start offsets to try: everywhere, or around where the end should be.
    let (lo, hi) = match near {
        Some((end_s, r)) => {
            let at = ((end_s * RATE) as isize - span as isize + 1).max(0) as usize;
            let r = (r * RATE) as usize;
            (at.saturating_sub(r), (at + r + 1).min(track.len() - span))
        }
        None => (0, track.len() - span),
    };
    if lo >= hi {
        return None;
    }
    let scores: Vec<f32> = (lo..hi)
        .map(|o| {
            let (mut s, mut tm, mut tt) = (0.0f32, 0.0f32, 0.0f32);
            for (k, &i) in idx.iter().enumerate() {
                let t = track[o + i];
                s += hd[k] * t;
                tm += t;
                tt += t * t;
            }
            let var = tt - tm * tm / n;
            if var < 1e-9 { 0.0 } else { s / (hn * var.sqrt()) }
        })
        .collect();
    let (best, &score) = scores.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    let away = (RATE * 2.0) as usize;
    let rival_place = scores.iter().enumerate().filter(|(o, _)| o.abs_diff(best) > away).map(|(_, s)| *s).fold(0.0, f32::max);
    // How far a place is from the best, in beats (a bar is four).
    let beats_away = |o: usize| o.abs_diff(best) as f32 / RATE / (bar_s / 4.0);
    let whole = |d: f32| d.fract() < 0.125 || d.fract() > 0.875;
    let rival_beat = scores.iter().enumerate().filter(|(o, _)| !whole(beats_away(*o))).map(|(_, s)| *s).fold(0.0, f32::max);
    let rival_bar = scores
        .iter()
        .enumerate()
        .filter(|(o, _)| {
            let d = beats_away(*o);
            whole(d) && d > 0.5 && (d.round() as i64).rem_euclid(4) != 0
        })
        .map(|(_, s)| *s)
        .fold(0.0, f32::max);
    Some(Fit { end_s: (lo + best + span - 1) as f32 / RATE, score, rival_beat, rival_bar, rival_place })
}

/// The beat at a place in the track, from rekordbox's grid: the beat's number
/// (from 0, fractional), its place in the bar (0 to 4), and the tempo there.
pub fn grid_at(grid: &[GridBeat], pos_ms: f64) -> Option<(f64, f64, f32)> {
    if grid.len() < 2 || pos_ms < grid[0].ms as f64 {
        return None;
    }
    let i = grid.partition_point(|b| (b.ms as f64) <= pos_ms).saturating_sub(1);
    let (a, next) = (grid[i], grid.get(i + 1).copied());
    let len = match next {
        Some(b) => (b.ms - a.ms) as f64,
        None => 60_000.0 / a.bpm.max(1.0) as f64,
    };
    let frac = ((pos_ms - a.ms as f64) / len.max(1.0)).clamp(0.0, 1.0);
    if next.is_none() && frac >= 1.0 {
        return None;
    }
    Some((i as f64 + frac, (a.in_bar.max(1) - 1) as f64 + frac, a.bpm))
}

/// Each bar of a track as rekordbox's waveform shows it: how full its low
/// band and its overall height are against the track's fullest bars. With the
/// place in the track known, this is how a drop is seen before it is heard.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BarLevels {
    /// When each bar starts (its downbeat), from the track's first downbeat on.
    starts_ms: Vec<f64>,
    low: Vec<f32>,
    wave: Vec<f32>,
}

impl BarLevels {
    /// None without a grid or without the 3-band waveform's low band.
    pub fn new(grid: &[GridBeat], wave: &[u8], low: &[u8]) -> Option<Self> {
        if low.is_empty() || wave.is_empty() {
            return None;
        }
        let starts_ms: Vec<f64> = grid.iter().filter(|b| b.in_bar == 1).map(|b| b.ms as f64).collect();
        let mean = |v: &[u8], a: f64, b: f64| {
            let (i, j) = ((a / 1000.0 * WAVE_RATE as f64) as usize, ((b / 1000.0 * WAVE_RATE as f64) as usize).min(v.len()));
            (j > i).then(|| v[i..j].iter().map(|&x| x as f32).sum::<f32>() / (j - i) as f32)
        };
        let (mut lows, mut waves) = (Vec::new(), Vec::new());
        for w in starts_ms.windows(2) {
            let (Some(l), Some(h)) = (mean(low, w[0], w[1]), mean(wave, w[0], w[1])) else { break };
            lows.push(l);
            waves.push(h);
        }
        if lows.len() < 4 {
            return None;
        }
        // Against the track's fullest bars (its 90th percentile, so one odd bar doesn't set the scale).
        let scale = |v: &mut Vec<f32>| {
            let mut sorted = v.clone();
            sorted.sort_by(f32::total_cmp);
            let top = sorted[(sorted.len() * 9 / 10).min(sorted.len() - 1)].max(1e-3);
            v.iter_mut().for_each(|x| *x /= top);
        };
        scale(&mut lows);
        scale(&mut waves);
        Some(BarLevels { starts_ms, low: lows, wave: waves })
    }

    /// The bar playing at this place in the track, and what the waveform
    /// shows around its first beat (when there are two bars each side of it).
    pub fn at(&self, pos_ms: f64) -> Option<crate::sections::TrackBar> {
        let b = self.starts_ms.partition_point(|&s| s <= pos_ms).checked_sub(1)?;
        if b >= self.low.len() {
            return None;
        }
        let two = |v: &[f32], i: usize| (v[i] + v[i + 1]) / 2.0;
        let ahead = (b >= 2 && b + 2 <= self.low.len()).then(|| crate::sections::Ahead { before: two(&self.low, b - 2), after: two(&self.low, b), wave_after: two(&self.wave, b) });
        Some(crate::sections::TrackBar { bar: b as i64, ahead })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A track's bars as its waveform shows them: 8 quiet bars, then 8 full
    /// ones. At bar 8 the levels before and after the line are both known.
    #[test]
    fn bar_levels_show_what_comes_after_a_line() {
        let beat_ms = 60_000.0 / 150.0;
        // The first beat is the 4 of a bar; the first downbeat is the second beat.
        let grid: Vec<GridBeat> = (0..66).map(|i| GridBeat { in_bar: ((i + 3) % 4) as u16 + 1, bpm: 150.0, ms: (100.0 + i as f64 * beat_ms) as u32 }).collect();
        let first_one = 100.0 + beat_ms;
        let cols = ((first_one + 16.0 * 4.0 * beat_ms) / 1000.0 * crate::anlz::WAVE_RATE as f64) as usize + 10;
        let full_from = ((first_one + 8.0 * 4.0 * beat_ms) / 1000.0 * crate::anlz::WAVE_RATE as f64) as usize;
        let low: Vec<u8> = (0..cols).map(|c| if c >= full_from { 20 } else { 4 }).collect();
        let wave: Vec<u8> = (0..cols).map(|c| if c >= full_from { 30 } else { 15 }).collect();
        let bars = BarLevels::new(&grid, &wave, &low).expect("a grid and a low band");
        let at = |bar: f64| bars.at(first_one + bar * 4.0 * beat_ms + 5.0);
        let b8 = at(8.0).expect("in the track");
        assert_eq!(b8.bar, 8);
        let a = b8.ahead.expect("two bars each side");
        assert!((a.before - 0.2).abs() < 0.03 && (a.after - 1.0).abs() < 0.03 && (a.wave_after - 1.0).abs() < 0.03, "{a:?}");
        assert_eq!(at(5.5).map(|b| b.bar), Some(5), "mid-bar is still that bar");
        assert_eq!(at(1.0).map(|b| (b.bar, b.ahead)), Some((1, None)), "not two bars behind it yet");
        assert_eq!(bars.at(50.0), None, "before the first downbeat");
        assert!(BarLevels::new(&grid, &wave, &[]).is_none(), "no low band, nothing to see ahead with");
    }

    const BPM: f32 = 145.0;
    fn bar_s() -> f32 {
        4.0 * 60.0 / BPM
    }

    /// A made-up track's waveform at 145 BPM, with what real tracks have: a
    /// kick on every beat, snares on 2 and 4, a crash on the first bar of
    /// each eight, 16-bar parts that differ (a breakdown with no kick, a part
    /// with off-beat hats), and a fill before each part. Deterministic.
    fn waveform(seconds: f32) -> Vec<u8> {
        let n = (seconds * WAVE_RATE) as usize;
        let spb = 60.0 / BPM;
        (0..n)
            .map(|i| {
                let t = i as f32 / WAVE_RATE;
                let beat = t / spb;
                let b = beat as u32;
                let ph = beat.fract();
                let (bar, in_bar) = (b / 4, b % 4);
                let part = bar / 16;
                let breakdown = part % 4 == 2;
                let kick = if breakdown { 0.0 } else { (-(ph * 12.0)).exp() * 14.0 };
                let snare = if in_bar % 2 == 1 { (-(ph * 9.0)).exp() * 9.0 } else { 0.0 };
                let crash = if bar % 8 == 0 && in_bar == 0 { (-(ph * 2.0)).exp() * 8.0 } else { 0.0 };
                let hats = if part % 2 == 1 && (beat * 2.0).fract() > 0.5 && (beat * 2.0).fract() < 0.6 { 5.0 } else { 0.0 };
                let fill = if bar % 16 == 15 && in_bar >= 2 { ((beat * 4.0).fract() < 0.3) as u8 as f32 * 7.0 } else { 0.0 };
                let pad = if breakdown { 10.0 } else { 4.0 } + ((bar * 7919) % 5) as f32 * 0.5;
                let grain = ((i as u32).wrapping_mul(2654435761) >> 29) as f32 * 0.4;
                (pad + kick + snare + crash + hats + fill + grain).min(31.0) as u8
            })
            .collect()
    }

    /// What Kickline would hear of `wave` from `start_s` for `secs`, at
    /// `pitch`, through a different EQ and with noise, at `RATE`.
    fn heard(wave: &[u8], start_s: f32, secs: f32, pitch: f32) -> Vec<f32> {
        let n = (secs * RATE) as usize;
        let env: Vec<f32> = (0..n)
            .map(|k| {
                let t = start_s + k as f32 / RATE * pitch;
                let h = wave[((t * WAVE_RATE) as usize).min(wave.len() - 1)] as f32;
                let noise = ((k as u32).wrapping_mul(2246822519) >> 26) as f32 * 0.08;
                0.02 * h * h + noise
            })
            .collect();
        onsets(&env)
    }

    #[test]
    fn finds_the_place_in_a_track_played_faster() {
        let wave = waveform(240.0);
        let curve = track_curve(&wave);
        for (start, pitch) in [(30.0, 156.0 / 145.0), (95.5, 1.0), (150.2, 0.94)] {
            let h = heard(&wave, start, 16.0, pitch);
            let f = fit(&h, &curve, pitch, bar_s()).unwrap();
            let want = start + 16.0 * pitch - pitch / RATE;
            // On the beat (whole beats off at most), and sure of that; when it
            // claims to be sure of the bar, whole bars off at most.
            let beats_off = (f.end_s - want) / (bar_s() / 4.0);
            assert!((beats_off - beats_off.round()).abs() * bar_s() / 4.0 < 0.06, "start {start}: found {} want {want}", f.end_s);
            assert!(f.sure_of_beat(), "{f:?}");
            if f.sure_of_bar() {
                assert_eq!((beats_off.round() as i64).rem_euclid(4), 0, "sure of the bar but {beats_off} beats off: {f:?}");
            }

        }
    }

    /// From a live report: the speed comes from the beat tracker, which was
    /// often 1% out, and 20 s heard 1% slow drifts a fifth of a second: the
    /// match fell apart. The speed has to be searched too.
    #[test]
    fn finds_the_place_when_the_speed_is_guessed_a_little_wrong() {
        let wave = waveform(240.0);
        let curve = track_curve(&wave);
        let pitch = 175.0 / 170.0;
        for (start, guess) in [(40.0, pitch * 1.012), (120.0, pitch * 0.99), (60.0, pitch * 1.004)] {
            let h = heard(&wave, start, 20.0, pitch);
            let want = start + 20.0 * pitch - pitch / RATE;
            let (f, found) = fit_pitch(&h, &curve, guess, bar_s(), None).unwrap();
            assert!((found / pitch - 1.0).abs() < 0.0015, "start {start}: speed {found} want {pitch}");
            let beats_off = (f.end_s - want) / (bar_s() / 4.0);
            assert!((beats_off - beats_off.round()).abs() * bar_s() / 4.0 < 0.06, "start {start}: found {} want {want}", f.end_s);
            assert!(f.sure_of_beat(), "{f:?}");
            // And once known, following it searches the speed too.
            let (g, _) = fit_pitch(&h, &curve, guess, bar_s(), Some((want + 0.05, 0.4 * bar_s() / 4.0))).unwrap();
            assert!((g.end_s - want).abs() < 0.06 && g.sure_of_beat(), "{g:?}");
        }
    }

    #[test]
    fn once_the_place_is_known_it_follows_it_exactly() {
        let wave = waveform(240.0);
        let curve = track_curve(&wave);
        let pitch = 156.0 / 145.0;
        for start in [30.0, 80.0, 140.0] {
            let want = start + 16.0 * pitch - pitch / RATE;
            // The prediction is a little out (the pitch is only roughly known);
            // the search covers 0.4 of a beat either side.
            let f = fit_near(&heard(&wave, start, 16.0, pitch), &curve, pitch, bar_s(), want + 0.1, 0.4 * bar_s() / 4.0).unwrap();
            assert!((f.end_s - want).abs() < 0.06, "start {start}: {} vs {want}", f.end_s);
            assert!(f.sure_of_beat(), "{f:?}");
        }
    }

    #[test]
    fn a_breakdown_with_no_kick_is_not_claimed() {
        let wave = waveform(240.0);
        // Bars 32 to 47 are this track's breakdown.
        let start = 33.0 * bar_s();
        let f = fit(&heard(&wave, start, 12.0, 1.0), &track_curve(&wave), 1.0, bar_s());
        if let Some(f) = f {
            let beats_off = (f.end_s - (start + 12.0 - 1.0 / RATE)) / (bar_s() / 4.0);
            assert!(!f.sure_of_beat() || (beats_off - beats_off.round()).abs() < 0.15, "{f:?}");
        }
    }

    #[test]
    fn another_track_is_not_sure() {
        let a = waveform(240.0);
        // Another track: the same kind of music at another tempo with its parts elsewhere.
        let b: Vec<u8> = waveform(300.0).iter().skip(4321).step_by(1).copied().map(|h| h.saturating_sub(((h as u32 * 13) % 5) as u8)).collect();
        let h = heard(&b, 60.0, 16.0, 1.0);
        let f = fit(&h, &track_curve(&a), 1.0, bar_s()).unwrap();
        assert!(!f.sure_of_place(), "{f:?}");
    }

    #[test]
    fn too_little_or_silence_finds_nothing() {
        let curve = track_curve(&waveform(120.0));
        assert!(fit(&vec![0.0; 1000], &curve, 1.0, bar_s()).is_none());
        assert!(fit(&vec![1.0; 100], &curve, 1.0, bar_s()).is_none());
        assert!(fit(&vec![1.0; 1000], &curve[..50], 1.0, bar_s()).is_none());
    }

    #[test]
    fn the_grid_gives_the_beat_and_the_bar() {
        let grid: Vec<GridBeat> = (0..16).map(|k| GridBeat { in_bar: (k % 4 + 1) as u16, bpm: 120.0, ms: 200 + k * 500 }).collect();
        assert_eq!(grid_at(&grid, 100.0), None);
        let (b, bar, bpm) = grid_at(&grid, 200.0 + 500.0 * 5.5).unwrap();
        assert!((b - 5.5).abs() < 1e-9 && (bar - 1.5).abs() < 1e-9 && bpm == 120.0);
        let (b, bar, _) = grid_at(&grid, 200.0 + 500.0 * 15.25).unwrap();
        assert!((b - 15.25).abs() < 1e-9 && (bar - 3.25).abs() < 1e-9);
        assert_eq!(grid_at(&grid, 200.0 + 500.0 * 17.0), None);
    }

    #[test]
    fn matching_a_six_minute_track_is_quick_enough() {
        let wave = waveform(360.0);
        let curve = track_curve(&wave);
        let h = heard(&wave, 200.0, 20.0, 1.05);
        let t = std::time::Instant::now();
        let f = fit(&h, &curve, 1.05, bar_s()).unwrap();
        // Debug build here; the release app is many times faster. It runs off the light thread anyway.
        assert!(t.elapsed().as_secs_f32() < 3.0, "{:?}", t.elapsed());
        let beats_off = (f.end_s - (200.0 + 21.0)) / (bar_s() / 4.0);
        assert!((beats_off - beats_off.round()).abs() * bar_s() / 4.0 < 0.1, "{f:?}");
        assert!(f.sure_of_beat(), "{f:?}");
    }
}
