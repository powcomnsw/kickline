//! Landing the drop on time.
//!
//! Naming the part of a song from the live sound is a bar or two late and often
//! wrong, and the drop is where that shows most. With the place in the playing
//! track known (track lock), the track's own waveform says where a drop is due
//! (`DropCues`), and a real bass attack heard at that moment confirms it
//! (`ImpactWatch`). The forecast never fires by itself: without the attack
//! nothing happens. Worked out offline against sets a DJ marked (the
//! auto-engine-v2 experiment), where it put 15 of 26 drops within a beat of
//! the DJ's mark against 1 of 26 for section changes alone; unproven on other
//! recordings.

use crate::anlz::{GridBeat, WAVE_RATE};
use std::collections::VecDeque;

/// A drop the track's waveform shows: where the bass comes back (seconds into
/// the track), where the build before it starts, and whether it is a clear one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cue {
    pub at: f64,
    pub build: f64,
    pub strong: bool,
}

/// What a track's waveform says about its drops.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DropCues {
    /// Sustained returns of the bass on a downbeat, after a stretch without it.
    pub cues: Vec<Cue>,
    /// The bass coming back after a one-bar dip inside a full part (seconds into the track).
    pub returns: Vec<f64>,
}

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len().max(1) as f64
}

/// Against the 90th percentile, so one odd beat doesn't set the scale.
fn normalise(v: &mut [f64]) {
    let mut sorted = v.to_vec();
    sorted.sort_by(f64::total_cmp);
    let peak = sorted[sorted.len() * 9 / 10].max(0.001);
    for x in v {
        *x /= peak;
    }
}

impl DropCues {
    /// From rekordbox's analysis of a track: its beat grid, its waveform's
    /// overall height and low band, and the beats (counted from 0) where
    /// rekordbox's phrases say a drop starts. None without a usable grid or
    /// the 3-band waveform.
    pub fn new(grid: &[GridBeat], wave: &[u8], low: &[u8], drop_phrase_beats: &[u64]) -> Option<Self> {
        if grid.windows(2).any(|w| w[0].ms >= w[1].ms) {
            return None;
        }
        crate::tracklock::BarLevels::new(grid, wave, low)?;
        let rate = WAVE_RATE as f64;
        let (mut bass, mut level) = (Vec::new(), Vec::new());
        for pair in grid.windows(2) {
            let index = |b: &GridBeat| (b.ms as f64 * rate / 1000.0) as usize;
            let range = index(&pair[0])..index(&pair[1]);
            if range.end > low.len().min(wave.len()) || range.is_empty() {
                break;
            }
            let avg = |v: &[u8]| v[range.clone()].iter().map(|&x| x as f64).sum::<f64>() / range.len() as f64;
            bass.push(avg(low));
            level.push(avg(wave));
        }
        if bass.len() < 16 {
            return None;
        }
        normalise(&mut bass);
        normalise(&mut level);
        Some(DropCues { cues: analyse(grid, &bass, &level, drop_phrase_beats), returns: return_cues(grid, &bass) })
    }
}

/// Where the bass comes back for at least a bar, per beat of the track. A
/// phrase label alone never makes a cue; it only supports a weaker step.
fn analyse(grid: &[GridBeat], bass: &[f64], level: &[f64], phrases: &[u64]) -> Vec<Cue> {
    let mut cues = Vec::new();
    let mut last: Option<usize> = None;
    for i in 8..bass.len().saturating_sub(7) {
        if grid[i].in_bar != 1 || last.is_some_and(|j| i < j + 8) {
            continue;
        }
        let before = mean(&bass[i - 8..i]);
        let after = mean(&bass[i..i + 8]);
        let step = after - before;
        let gap = level[i - 1] < 0.45 && bass[i - 1] < 0.4;
        let phrase = phrases.iter().any(|b| b.abs_diff(i as u64) <= 1);
        // Not the one-bar fills that come round inside a drop.
        let recent_full_bass = i >= 16 && mean(&bass[i - 16..i - 8]) >= after * 0.85;
        if recent_full_bass && before > after * 0.55 && !phrase {
            continue;
        }
        if after < 0.65 || mean(&bass[i..i + 4]) < 0.6 || bass[i] < 0.48 || !(step >= 0.32 || (step >= 0.18 && (gap || phrase))) {
            continue;
        }
        let strong = step >= 0.45 || (step >= 0.30 && (gap || phrase));
        // Back through up to four bars with the bass held back (a last short
        // silence aside): that is the build.
        let mut start = i;
        for k in 1..=4 {
            let Some(j) = i.checked_sub(4 * k) else { break };
            if mean(&bass[j..j + 4]) > after * 0.78 || (k > 1 && mean(&level[j..j + 4]) < 0.35) {
                break;
            }
            start = j;
        }
        cues.push(Cue { at: grid[i].ms as f64 / 1000.0, build: grid[start].ms as f64 / 1000.0, strong });
        last = Some(i);
    }
    cues
}

/// A one-bar dip inside a full part with two full bars after it, and no
/// similar dip four bars earlier (that would be a fill that keeps coming round).
fn return_cues(grid: &[GridBeat], bass: &[f64]) -> Vec<f64> {
    let starts: Vec<usize> = grid.iter().take(bass.len() + 1).enumerate().filter_map(|(i, b)| (b.in_bar == 1).then_some(i)).collect();
    let mut bars: Vec<f64> = starts.windows(2).map(|w| mean(&bass[w[0]..w[1]])).collect();
    if bars.len() < 7 {
        return vec![];
    }
    normalise(&mut bars);
    bars.windows(7)
        .enumerate()
        .filter_map(|(i, b)| {
            let after = b[5].min(b[6]);
            let full_before = b[0] > 0.7 && b[1].min(b[2]) > 0.85;
            let dip = b[4] > 0.35 && b[4] + 0.1 < after;
            (full_before && dip && after > 0.9).then(|| grid[starts[i + 5]].ms as f64 / 1000.0)
        })
        .collect()
}

/// Where the DJ is in a track right now.
#[derive(Clone, Copy, Debug)]
pub struct Place<'a> {
    /// Which track (any number that differs between tracks).
    pub track: u64,
    /// Seconds into the track, and how fast it is being played (1 = as recorded).
    pub pos: f64,
    pub pitch: f64,
    pub cues: &'a DropCues,
    /// Whether that place falls inside the track's bars (past its first downbeat, before its end).
    pub in_bars: bool,
}

/// One moment of sound: when, and the un-levelled sub, sub+bass and overall level.
#[derive(Clone, Copy, Debug, Default)]
struct Heard {
    t: f64,
    sub: f64,
    low: f64,
    level: f64,
}

/// Watches for a forecast drop being confirmed by the sound. Fed every frame.
#[derive(Clone, Debug, Default)]
pub struct ImpactWatch {
    // The forecast drop (a sustained bass return).
    previous: Option<(u64, f64, f64, f64)>,
    since: f64,
    armed: Option<f64>,
    fired: Option<f64>,
    hold_until: f64,
    bass: f64,
    level: f64,
    last_tick: Option<f64>,
    /// When the attack was first heard, and how strong, until it has lasted.
    candidate: Option<(f64, f64)>,
    // The bass back after a short dip.
    last: Option<(u64, f64, f64)>,
    return_since: f64,
    return_fired: Option<usize>,
    /// The last twelve seconds of sound, newest last.
    heard: VecDeque<Heard>,
}

/// How much sound is kept: eight beats of the slowest music worth handling.
const KEEP_S: f64 = 12.5;

impl ImpactWatch {
    fn cancel(&mut self, t: f64) {
        self.armed = None;
        self.previous = None;
        self.since = t;
        self.fired = None;
        self.candidate = None;
        self.hold_until = 0.0;
    }

    /// One frame: the time (seconds, any steady clock), the tempo, the
    /// un-levelled sub, bass and overall level, the place in the track (None
    /// when it isn't known), and whether the music is in a pause. True when a
    /// drop has just landed.
    pub fn tick(&mut self, t: f64, tempo: f64, sub: f64, bass: f64, level: f64, place: Option<Place>, paused: bool) -> bool {
        let low = sub + bass;
        self.heard.push_back(Heard { t, sub, low, level });
        while self.heard.len() > 2 && self.heard[1].t < t - KEEP_S {
            self.heard.pop_front();
        }
        let beat = 60.0 / tempo;
        let attack = self.forecast(t, tempo, low, level, place, paused) && self.contrast(beat);
        let back = self.dip_return(t, tempo, place);
        attack || back
    }

    /// A forecast drop arriving: armed two to sixteen beats ahead, dropped when
    /// the place is lost, the track changes or the position jumps, and
    /// confirmed only by a bass attack that lasts a tenth of a beat.
    fn forecast(&mut self, t: f64, tempo: f64, low: f64, level: f64, place: Option<Place>, paused: bool) -> bool {
        let dt = self.last_tick.replace(t).map_or(0.0, |old| t - old);
        if !tempo.is_finite() || tempo <= 0.0 {
            self.cancel(t);
            return false;
        }
        let beat = 60.0 / tempo;
        let old = self.bass;
        let alpha = 1.0 - (-dt.max(0.0) / (4.0 * beat)).exp();
        self.bass += alpha * (low - self.bass);
        self.level += alpha * (level - self.level);
        let Some(p) = place.filter(|p| p.pitch > 0.0 && p.pos >= 0.0) else {
            self.cancel(t);
            return false;
        };
        if !self.previous.is_some_and(|(id, pos, pitch, time)| id == p.track && dt > 0.0 && dt <= beat && (pos + (t - time) * pitch - p.pos).abs() < beat * 0.5 * p.pitch) {
            self.cancel(t);
        }
        self.previous = Some((p.track, p.pos, p.pitch, t));
        if t - self.since < 2.0 * beat {
            return false;
        }
        if paused {
            self.hold_until = 0.0;
        }
        if t < self.hold_until {
            return false;
        }
        let unit = beat * p.pitch;
        let cues = &p.cues.cues;
        let index = cues.partition_point(|c| c.at < p.pos - unit);
        let Some(cue) = cues.get(index).filter(|c| c.at - p.pos <= 16.0 * unit) else {
            self.armed = None;
            return false;
        };
        if self.fired == Some(cue.at) {
            return false;
        }
        let left = (cue.at - p.pos) / unit;
        if self.armed.is_some_and(|at| at != cue.at) {
            self.armed = None;
        }
        if left >= 2.0 && self.armed.is_none() {
            self.candidate = None;
            self.armed = Some(cue.at);
        }
        if self.armed.is_none() {
            return false;
        }
        // The forecast can't fire by itself: a real bass attack, above the bar
        // before and above the rest of the mix.
        let attack = low > old * 1.45 && low > level && level > self.level * 0.7 && level > 1e-5;
        // The grid can trail the downbeat that is heard, so an attack up to a
        // beat early counts once it has lasted a tenth of a beat.
        if left > 1.0 || dt > 0.25 * beat || low < level || self.candidate.is_some_and(|(_, peak)| low < peak * 0.7) {
            self.candidate = None;
        }
        if left <= 1.0 && attack && self.candidate.is_none() {
            self.candidate = Some((t, low));
        }
        if self.candidate.is_some_and(|(start, _)| t - start >= 0.1 * beat) {
            self.candidate = None;
            self.armed = None;
            self.fired = Some(cue.at);
            self.hold_until = t + 8.0 * beat;
            return true;
        }
        false
    }

    /// The attack just heard against the two bars before it: the last bar
    /// much quieter in the bass, the one before it somewhat. (The first kick
    /// after a short fill doesn't pass.) Needs two bars of unbroken sound.
    fn contrast(&self, beat: f64) -> bool {
        let Some(now) = self.heard.back().copied() else { return false };
        let mut area = [0.0; 2];
        let mut end = now.t;
        for h in self.heard.iter().rev().skip(1) {
            let start = h.t;
            if end - start > beat || start >= end {
                return false;
            }
            for (k, sum) in area.iter_mut().enumerate() {
                let upper = now.t - 4.0 * beat * k as f64;
                let width = end.min(upper) - start.max(upper - 4.0 * beat);
                *sum += h.low * width.max(0.0);
            }
            if start <= now.t - 8.0 * beat {
                let peak = now.low;
                return peak > 0.0 && area[0] < 4.0 * beat * peak * 0.4 && area[1] < 4.0 * beat * peak * 0.75;
            }
            end = start;
        }
        false
    }

    /// The bass back after a one-bar dip the waveform showed: heard as the
    /// sub and bass doubling against the last 3½ beats, the sub's share of the
    /// mix rising, and the bass back near where it was the bar before.
    fn dip_return(&mut self, t: f64, tempo: f64, place: Option<Place>) -> bool {
        let Some(p) = place.filter(|p| p.in_bars && tempo > 0.0 && p.pitch > 0.0) else {
            self.last = None;
            return false;
        };
        let beat = 60.0 / tempo;
        if !self.last.is_some_and(|(old, t0, pos0)| p.track == old && t - t0 <= beat && t > t0 && (p.pos - pos0 - (t - t0) * p.pitch).abs() < 0.5 * beat * p.pitch) {
            self.return_since = t;
            self.return_fired = None;
        }
        self.last = Some((p.track, t, p.pos));
        if t - self.return_since < 2.0 * beat {
            return false;
        }
        let window = 2.0 * beat * p.pitch;
        let returns = &p.cues.returns;
        let k = returns.partition_point(|at| *at < p.pos - window);
        if returns.get(k).is_some_and(|at| *at <= p.pos + window) && self.return_fired != Some(k) && self.sub_back(beat) {
            self.return_fired = Some(k);
            return true;
        }
        false
    }

    /// See `dip_return`: the newest half beat, the 3½ beats before it and the
    /// bar before that, each weighted by time.
    fn sub_back(&self, beat: f64) -> bool {
        let n = self.heard.len();
        if n < 2 {
            return false;
        }
        let now = self.heard[n - 1].t;
        let edges = [0.0, 0.5, 4.0, 8.0];
        let mut bands = [Heard::default(); 3];
        for j in (0..n - 1).rev() {
            let h = self.heard[j];
            let start = (now - h.t) / beat;
            let end = (now - self.heard[j + 1].t) / beat;
            if start <= end || start - end > 0.5 {
                return false;
            }
            for (w, v) in edges.windows(2).zip(&mut bands) {
                let weight = (start.min(w[1]) - end.max(w[0])).max(0.0) / (w[1] - w[0]);
                v.low += weight * h.low;
                v.sub += weight * h.sub;
                v.level += weight * h.level;
            }
            if start >= 8.0 {
                let [hit, dip, prior] = bands;
                return dip.level > 1e-5
                    && hit.level > 1e-5
                    && hit.low > hit.level
                    && hit.low > 2.0 * dip.low
                    && hit.sub > 2.0 * dip.sub
                    && hit.sub / hit.level > dip.sub / dip.level + 0.1
                    && (0.3 * prior.low..0.7 * prior.low).contains(&dip.low)
                    && (0.7 * prior.low..1.6 * prior.low).contains(&hit.low);
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(beats: u32) -> Vec<GridBeat> {
        (0..beats).map(|i| GridBeat { ms: 500 * i, bpm: 120.0, in_bar: (i % 4 + 1) as u16 }).collect()
    }

    /// A phrase label and a one-bar fill don't make a drop; four bars without
    /// bass and then its return do.
    #[test]
    fn a_phrase_and_a_short_fill_do_not_make_a_drop() {
        let g = grid(48);
        let mut low = [1.0; 48];
        low[12..16].fill(0.4);
        assert!(analyse(&g, &low, &[1.0; 48], &[32]).is_empty());
        low[16..32].fill(0.2);
        let cues = analyse(&g, &low, &[1.0; 48], &[32]);
        assert_eq!(cues.len(), 1);
        assert!(cues[0].strong);
        assert_eq!((cues[0].build, cues[0].at), (8.0, 16.0));
    }

    /// The bass back after a one-bar dip is a cue, unless the same dip came
    /// four bars earlier (a fill that keeps coming round) or the bass doesn't stay.
    #[test]
    fn a_dip_that_keeps_coming_round_is_not_a_return() {
        let g = grid(29);
        let mut low = [1.0; 28];
        low[16..20].fill(0.5);
        assert_eq!(return_cues(&g, &low), vec![10.0]);
        low[0..4].fill(0.5);
        assert!(return_cues(&g, &low).is_empty());
        low[0..4].fill(1.0);
        low[24..].fill(0.3);
        assert!(return_cues(&g, &low).is_empty());
    }

    /// A drop forecast at 10 s into a track played at 120 BPM, 40 frames a
    /// second. `place(t)` is where the DJ is; `loud(t)` is when the bass is in.
    fn run(place: impl Fn(f64) -> Option<(u64, f64)>, loud: impl Fn(f64) -> bool) -> Vec<f64> {
        let cues = DropCues { cues: vec![Cue { at: 10.0, build: 2.0, strong: true }], returns: vec![] };
        let mut w = ImpactWatch::default();
        let mut hits = Vec::new();
        for i in 0..450 {
            let t = i as f64 / 40.0;
            let p = place(t).map(|(track, pos)| Place { track, pos, pitch: 1.0, cues: &cues, in_bars: true });
            // (Only the forecast here: the two-bar contrast has its own test.)
            if w.forecast(t, 120.0, if loud(t) { 1.4 } else { 0.45 }, 1.0, p, false) {
                hits.push(t);
            }
        }
        hits
    }

    #[test]
    fn a_forecast_needs_the_bass_to_land_and_fires_once() {
        assert!(run(|t| Some((0, t)), |_| false).is_empty(), "the forecast alone does nothing");
        let hits = run(|t| Some((0, t)), |t| t >= 10.0);
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert!((10.0..10.1).contains(&hits[0]), "{hits:?}");
    }

    /// The beat grid can trail what is heard: an attack up to a beat early
    /// counts, at the moment it has lasted a tenth of a beat (never backdated).
    #[test]
    fn an_attack_a_little_early_counts_once_it_has_lasted() {
        let hits = run(|t| Some((0, t)), |t| t >= 9.6);
        assert_eq!(hits.len(), 1);
        assert!((9.65..9.7).contains(&hits[0]), "{hits:?}");
        assert!(run(|t| Some((0, t)), |t| t == 10.0).is_empty(), "a one-frame spike isn't an attack");
    }

    #[test]
    fn losing_the_place_a_new_track_or_a_jump_calls_it_off() {
        for mode in 0..3 {
            let hits = run(
                |t| {
                    if t < 9.5 {
                        Some((0, t))
                    } else {
                        match mode {
                            0 => None,
                            1 => Some((1, t)),
                            _ => Some((0, t + 0.35)),
                        }
                    }
                },
                |t| t >= 10.0,
            );
            assert!(hits.is_empty(), "mode {mode}: {hits:?}");
        }
    }

    fn heard(w: &mut ImpactWatch, t: f64, sub: f64, low: f64, level: f64) {
        w.heard.push_back(Heard { t, sub, low, level });
    }

    /// The attack has to stand out from the two bars before it, and there
    /// have to be two unbroken bars to compare with.
    #[test]
    fn the_attack_must_stand_out_from_the_two_bars_before() {
        let fill = |full_first_bar: bool, from: usize| {
            let mut w = ImpactWatch::default();
            for i in from..=80 {
                let low = if i == 80 || (full_first_bar && i < 40) { 1.0 } else { 0.1 };
                heard(&mut w, i as f64 * 0.05, 0.0, low, 0.5);
            }
            w
        };
        assert!(fill(false, 0).contrast(0.5));
        assert!(!fill(false, 0).contrast(0.6), "not two bars of history at this tempo");
        assert!(!fill(true, 0).contrast(0.5), "the bar before last was full: a fill, not a build");
        assert!(!fill(false, 40).contrast(0.5), "only one bar heard");
    }

    /// The bass back after a dip is a change in the spectrum, not just in
    /// loudness, whatever the input gain; and it needs unbroken sound.
    #[test]
    fn the_bass_coming_back_is_a_change_of_spectrum_not_of_volume() {
        for gain in [0.1, 1.0, 2.0] {
            let build = |hit: (f64, f64), skip: std::ops::Range<usize>, upto: usize| {
                let mut w = ImpactWatch::default();
                for i in (0..=upto).filter(|i| !skip.contains(i)) {
                    let (sub, bass, mix) = if (40..75).contains(&i) {
                        (0.1, 0.3, 0.35)
                    } else if i >= 75 {
                        (hit.0, hit.1, 0.875)
                    } else {
                        (0.5, 0.5, 0.875)
                    };
                    heard(&mut w, i as f64 / 20.0, sub * gain, (sub + bass) * gain, mix * gain);
                }
                w
            };
            assert!(build((0.5, 0.5), 0..0, 80).sub_back(0.5));
            assert!(!build((0.25, 0.75), 0..0, 80).sub_back(0.5), "louder, but the sub's share didn't rise");
            assert!(!build((0.5, 0.5), 10..20, 70).sub_back(0.5), "a gap in the sound");
        }
    }
}
