//! The parts of a track, bar by bar, from Kickline's own measurements of its
//! music file.
//!
//! Known for the whole track ahead of time, so with the place in the track
//! known the lights change on the bar and nothing has to be guessed from the
//! live sound. The rules come from two hardstyle tracks, one with its parts
//! confirmed by its DJ (the fixtures in the tests); they are a first cut to
//! be tuned on recorded sets.
//!
//! - **Drop**: the bass between the kicks and the level both near the
//!   track's fullest, for four bars or more (a one-bar fill doesn't break
//!   it). Not the kick: where the bass fills the beat the kick stands out
//!   less than in a stretch of kick alone, so a strong kick isn't the sign.
//! - **Build-up**: up to eight bars leading into a drop.
//! - **Groove**: the rhythm running without the drop's weight: the highs
//!   (hats, percussion, a bright riff) in, or a kick going. In the confirmed
//!   track the groove had no kick at all: what set it apart from the
//!   breakdown was the highs.
//! - **Melodic**: neither: a melody over little else.

use crate::sections::Section;

/// One beat as measured from the file (see lumen-audio's `TrackMap`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BeatLevels {
    pub kick: f32,
    pub bass: f32,
    pub mid: f32,
    pub high: f32,
    pub level: f32,
}

/// The bass between the kicks, against the track's fullest beats, from which
/// a bar is part of a drop, with at least this much level.
const FULL: f32 = 0.7;
const FULL_LEVEL: f32 = 0.6;
/// The highs, against the track's fullest, from which the rhythm is running.
const BRIGHT: f32 = 0.55;
/// The kick, likewise, from which one is running (well short of a drop's).
const KICKED: f32 = 0.35;
/// The shortest drop, and the longest build-up, in bars.
const MIN_DROP_BARS: usize = 4;
const BUILD_BARS: usize = 8;

/// The part playing in each bar of a track.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrackParts {
    /// When each bar starts (seconds into the track), and its part.
    pub bars: Vec<(f64, Section)>,
    /// Where the last bar ends.
    pub end_s: f64,
}

/// The value a tenth of the beats are above (the track's "fullest").
fn top(v: impl Iterator<Item = f32>) -> f32 {
    let mut s: Vec<f32> = v.collect();
    s.sort_by(f32::total_cmp);
    s.get(s.len() * 9 / 10).copied().unwrap_or(0.0)
}

impl TrackParts {
    /// From the grid's beats (seconds into the track, and the beat's number
    /// in its bar, 1 to 4) and what was measured on each. None with fewer
    /// than four bars, or no sound.
    pub fn new(beats: &[(f64, u16)], levels: &[BeatLevels]) -> Option<Self> {
        let n = beats.len().min(levels.len());
        // Bars run from downbeat to downbeat; the last one measured in full
        // counts too, though no downbeat follows it.
        let mut starts: Vec<usize> = (0..n).filter(|&i| beats[i].1 == 1).collect();
        if let [.., a, b] = starts[..] {
            if n - b >= b - a {
                starts.push(n);
            }
        }
        if starts.len() < 5 {
            return None;
        }
        let time = |i: usize| if i < beats.len() { beats[i].0 } else { beats[n - 1].0 + (beats[n - 1].0 - beats[n - 2].0) };
        let (kick_top, bass_top, high_top, level_top) = (top(levels[..n].iter().map(|l| l.kick)), top(levels[..n].iter().map(|l| l.bass)), top(levels[..n].iter().map(|l| l.high)), top(levels[..n].iter().map(|l| l.level)));
        if level_top < 1e-4 {
            return None;
        }
        let over = |i: usize, f: fn(&BeatLevels) -> f32, top: f32| {
            let bar = &levels[starts[i]..starts[i + 1]];
            bar.iter().map(f).sum::<f32>() / bar.len() as f32 / top.max(1e-6)
        };
        let nb = starts.len() - 1;
        let kick: Vec<f32> = (0..nb).map(|i| over(i, |l| l.kick, kick_top)).collect();
        let bass: Vec<f32> = (0..nb).map(|i| over(i, |l| l.bass, bass_top)).collect();
        let high: Vec<f32> = (0..nb).map(|i| over(i, |l| l.high, high_top)).collect();
        let level: Vec<f32> = (0..nb).map(|i| over(i, |l| l.level, level_top)).collect();
        // Drops: the bass and the level both full. A one-bar fill inside one
        // doesn't break it, and under four bars isn't one.
        let mut full: Vec<bool> = (0..nb).map(|i| bass[i] >= FULL && level[i] >= FULL_LEVEL).collect();
        for i in 1..nb.saturating_sub(1) {
            if !full[i] && full[i - 1] && full[i + 1] {
                full[i] = true;
            }
        }
        for run in runs(&full) {
            if full[run.start] && run.len() < MIN_DROP_BARS {
                full[run].fill(false);
            }
        }
        let mut parts: Vec<Section> = (0..nb).map(|i| if full[i] { Section::Drop } else if high[i] >= BRIGHT || kick[i] >= KICKED { Section::Groove } else { Section::Melodic }).collect();
        // What leads into a drop is its build-up.
        for i in 1..nb {
            if full[i] && !full[i - 1] {
                let from = (0..i).rev().take(BUILD_BARS).take_while(|&j| !full[j]).last().unwrap_or(i);
                parts[from..i].fill(Section::BuildUp);
            }
        }
        // A bar of groove in a breakdown (or the other way) is a blip, not a
        // part: it goes with the longer stretch beside it. (The blip with the
        // longest neighbour first, so two blips side by side don't swap.)
        let calm = |s: Section| matches!(s, Section::Groove | Section::Melodic);
        loop {
            let all = runs(&parts);
            let blip = (0..all.len())
                .filter(|&k| all[k].len() < 2 && calm(parts[all[k].start]))
                .filter_map(|k| {
                    let beside = [k.checked_sub(1), Some(k + 1).filter(|&j| j < all.len())];
                    let longest = beside.into_iter().flatten().filter(|&j| calm(parts[all[j].start])).max_by_key(|&j| all[j].len())?;
                    Some((all[longest].len(), all[k].clone(), parts[all[longest].start]))
                })
                .max_by_key(|b| b.0);
            let Some((_, run, to)) = blip else { break };
            parts[run].fill(to);
        }
        Some(TrackParts { bars: (0..nb).map(|i| (time(starts[i]), parts[i])).collect(), end_s: time(starts[nb]) })
    }

    /// The part at this place in the track (None before its first bar or past what was measured).
    pub fn at(&self, pos_s: f64) -> Option<Section> {
        if pos_s >= self.end_s {
            return None;
        }
        let i = self.bars.partition_point(|b| b.0 <= pos_s).checked_sub(1)?;
        Some(self.bars[i].1)
    }
}

/// The stretches of equal values in `v`.
fn runs<T: PartialEq>(v: &[T]) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let mut from = 0;
    for i in 1..=v.len() {
        if i == v.len() || v[i] != v[from] {
            out.push(from..i);
            from = i;
        }
    }
    out
}

/// How long the place check looks back (seconds of sound heard): long
/// enough to ride over a fill or the DJ's filter, short enough to follow a
/// breakdown.
const CHECK_S: f64 = 2.0;
/// How far the fullness heard and the fullness at the claimed place may sit
/// apart. In recorded sets the right place stayed within about 0.15; a wrong
/// one was 0.4 to 0.8 out.
const CHECK_APART: f32 = 0.3;
/// How long they must sit apart before the place is doubted, and agree before it is believed.
const DOUBT_AFTER_S: f64 = 3.0;
const TRUST_AFTER_S: f64 = 2.0;
/// "Full" for the sound heard is the fullest it has been over this long.
const HEARD_WINDOW_S: f64 = 120.0;

/// How full a track's low end is, beat by beat, against its fullest beats:
/// what the sound heard is checked against (see `PlaceCheck`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fullness {
    /// When each beat starts (seconds into the track) and how full it is (about 0 to 1).
    beats: Vec<(f64, f32)>,
    end_s: f64,
}

impl Fullness {
    /// From each beat's time (seconds into the track) and the level of its
    /// low end, in any unit. None with fewer than 16 beats or no low end at all.
    pub fn new(times: &[f64], low: &[f32]) -> Option<Self> {
        let n = times.len().min(low.len());
        if n < 16 {
            return None;
        }
        let fullest = top(low[..n].iter().copied());
        if fullest < 1e-6 {
            return None;
        }
        Some(Fullness { beats: (0..n).map(|i| (times[i], low[i] / fullest)).collect(), end_s: times[n - 1] + (times[n - 1] - times[n - 2]) })
    }

    /// How full the track has been over the last couple of seconds heard up
    /// to this place, played at `pitch` times its own speed: the newest
    /// counts most, as in `PlaceCheck`'s view of the sound. None outside the track.
    pub fn before(&self, pos_s: f64, pitch: f64) -> Option<f32> {
        if pos_s < self.beats.first()?.0 || pos_s >= self.end_s {
            return None;
        }
        let tau = CHECK_S * pitch.clamp(0.5, 2.0);
        let last = self.beats.partition_point(|b| b.0 <= pos_s) - 1;
        let (mut sum, mut weight) = (0.0f64, 0.0f64);
        for i in (0..=last).rev() {
            let (from, to) = (self.beats[i].0, self.beats.get(i + 1).map_or(self.end_s, |b| b.0).min(pos_s));
            if pos_s - to > 8.0 * tau {
                break;
            }
            let w = (-(pos_s - to) / tau).exp() - (-(pos_s - from) / tau).exp();
            sum += w * self.beats[i].1 as f64;
            weight += w;
        }
        (weight > 1e-9).then(|| (sum / weight) as f32)
    }
}

/// Whether what is heard agrees with the place in a track that the track
/// lock claims. The lock matches the pattern of the hits, and a kick fits a
/// kick: with two tracks at one tempo it has claimed a quiet stretch of a
/// track that had ended, for minutes, while the next track's drop played.
/// How full the low end sounds against how full the track is at that place
/// tells the two apart, whatever the input gain.
#[derive(Clone, Debug, Default)]
pub struct PlaceCheck {
    t: f64,
    /// The low end heard, smoothed over `CHECK_S`.
    heard: Option<f64>,
    /// Its recent peaks (time, level), newest last and falling: the first is
    /// the fullest of the last `HEARD_WINDOW_S`.
    peaks: std::collections::VecDeque<(f64, f64)>,
    apart_for: f64,
    agree_for: f64,
    believed: bool,
    /// The last comparison: how full the sound heard, how full the place claimed.
    pub reading: Option<(f32, f32)>,
}

impl PlaceCheck {
    /// One frame: the time since the last, the un-levelled low end heard
    /// (sub and bass), and how full the track is at the place the lock
    /// claims (`Fullness::before`; None when it claims none). True while the
    /// place is believed.
    pub fn tick(&mut self, dt: f64, heard_low: f64, track_full: Option<f32>) -> bool {
        self.t += dt;
        let heard = match self.heard {
            Some(h) => h + (1.0 - (-dt.max(0.0) / CHECK_S).exp()) * (heard_low - h),
            None => heard_low,
        };
        self.heard = Some(heard);
        while self.peaks.back().is_some_and(|p| p.1 <= heard) {
            self.peaks.pop_back();
        }
        self.peaks.push_back((self.t, heard));
        while self.peaks.front().is_some_and(|p| p.0 < self.t - HEARD_WINDOW_S) {
            self.peaks.pop_front();
        }
        let fullest = self.peaks.front().map_or(0.0, |p| p.1);
        let Some(track) = track_full else {
            (self.apart_for, self.agree_for, self.believed, self.reading) = (0.0, 0.0, false, None);
            return false;
        };
        let heard_full = if fullest > 1e-9 { (heard / fullest) as f32 } else { 0.0 };
        self.reading = Some((heard_full, track));
        if (heard_full - track).abs() > CHECK_APART {
            self.apart_for += dt;
            self.agree_for = 0.0;
            if self.apart_for >= DOUBT_AFTER_S {
                self.believed = false;
            }
        } else {
            self.agree_for += dt;
            self.apart_for = 0.0;
            if self.agree_for >= TRUST_AFTER_S {
                self.believed = true;
            }
        }
        self.believed
    }

    pub fn believed(&self) -> bool {
        self.believed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A track for the place check: 150 BPM; full for 40 s, a breakdown
    /// (a fifth as full) for 20 s, full again for 60 s.
    fn track_fullness() -> Fullness {
        let times: Vec<f64> = (0..300).map(|i| i as f64 * 0.4).collect();
        let low: Vec<f32> = times.iter().map(|&t| if (40.0..60.0).contains(&t) { 0.02 } else { 0.1 }).collect();
        Fullness::new(&times, &low).expect("fullness")
    }

    #[test]
    fn fullness_is_against_the_tracks_fullest_and_looks_back_a_couple_of_seconds() {
        let f = track_fullness();
        assert!((f.before(30.0, 1.0).unwrap() - 1.0).abs() < 0.02);
        assert!((f.before(58.0, 1.0).unwrap() - 0.2).abs() < 0.02, "deep in the breakdown");
        // Just into the breakdown it is still coming down, as the sound heard is.
        let just_in = f.before(41.0, 1.0).unwrap();
        assert!((0.5..0.9).contains(&just_in), "{just_in}");
        // Played faster, the same stretch of track is less time heard: it has come down less.
        assert!(f.before(41.0, 1.3).unwrap() > just_in + 0.03);
        assert_eq!(f.before(-1.0, 1.0), None);
        assert_eq!(f.before(500.0, 1.0), None, "past the end");
        assert_eq!(Fullness::new(&[0.0, 0.4], &[0.1, 0.1]), None, "too little to go on");
        let times: Vec<f64> = (0..300).map(|i| i as f64 * 0.4).collect();
        assert_eq!(Fullness::new(&times, &vec![0.0; 300]), None, "silence");
    }

    /// The sound of `f` played from `from_s`, at 44 frames a second, through
    /// the check: `heard(t)` is the low end heard at session time t (None:
    /// the track's own, at a twelfth of its fullness scale), `claim(t)` the
    /// place the lock claims. Returns whether the place was believed at each second.
    fn run_check(c: &mut PlaceCheck, f: &Fullness, secs: u32, heard: impl Fn(f64) -> f64, claim: impl Fn(f64) -> Option<f64>) -> Vec<bool> {
        let mut out = Vec::new();
        for k in 0..secs * 44 {
            let t = k as f64 / 44.0;
            let believed = c.tick(1.0 / 44.0, heard(t), claim(t).and_then(|pos| f.before(pos, 1.0)));
            if k % 44 == 43 {
                out.push(believed);
            }
        }
        out
    }

    /// From a recorded set: with the right place, how full the low end
    /// sounded and how full the track's waveform was there stayed within a
    /// tenth or so of each other, through drops and breakdowns alike.
    #[test]
    fn the_right_place_is_believed_through_a_breakdown_and_back() {
        let f = track_fullness();
        let mut c = PlaceCheck::default();
        // Heard: the track itself from its start (whatever the input gain).
        let own = |t: f64| if (40.0..60.0).contains(&t) { 0.006 } else { 0.03 };
        let seen = run_check(&mut c, &f, 100, own, Some);
        assert!(seen[4..].iter().all(|b| *b), "believed from a few seconds in, and all the way: {seen:?}");
        assert!(!seen[0], "not before there is anything to go on");
    }

    /// From the same set: after a track ended, the lock claimed a quiet
    /// stretch of it for minutes while the next track's drop was playing
    /// (both tracks at one tempo, and a kick fits a kick). The low end heard
    /// was full; the waveform at the claimed place a fifth of that.
    #[test]
    fn a_drop_heard_against_a_quiet_place_is_not_believed() {
        let f = track_fullness();
        let mut c = PlaceCheck::default();
        // 30 s at the right place in a drop, then the lock claims the breakdown while the drop goes on.
        let seen = run_check(&mut c, &f, 60, |_| 0.03, |t| Some(if t < 30.0 { t } else { 45.0 + (t - 30.0) * 0.3 }));
        assert!(seen[5..30].iter().all(|b| *b), "{seen:?}");
        assert!(seen[30..].iter().skip(5).all(|b| !*b), "doubted within five seconds, and for as long as it lasts: {seen:?}");
        // The claim comes right again (a full place for a full sound): believed again within a few seconds.
        let seen = run_check(&mut c, &f, 10, |_| 0.03, |t| Some(70.0 + t));
        assert!(seen[4..].iter().all(|b| *b), "{seen:?}");
        // The other way round: the track says drop, hardly any low end is heard.
        let seen = run_check(&mut c, &f, 12, |_| 0.004, |t| Some(80.0 + t));
        assert!(seen[8..].iter().all(|b| !*b), "{seen:?}");
        // No place claimed: nothing to believe.
        assert!(!c.tick(1.0 / 44.0, 0.03, None));
        assert!(!c.believed());
    }

    /// Quiet against quiet agrees too (a breakdown heard, a breakdown
    /// claimed), and a blip of disagreement doesn't flip it.
    #[test]
    fn a_moment_of_disagreement_does_not_flip_it() {
        let f = track_fullness();
        let mut c = PlaceCheck::default();
        run_check(&mut c, &f, 30, |_| 0.03, Some);
        // One second of the low end cutting out (the DJ's filter), then back.
        let seen = run_check(&mut c, &f, 8, |t| if t < 1.0 { 0.003 } else { 0.03 }, |t| Some(30.0 + t));
        assert!(seen.iter().all(|b| *b), "{seen:?}");
    }

    /// A real track's measurements (numbers per beat, no audio) and its grid.
    fn measured(json: &str) -> (Vec<(f64, u16)>, Vec<BeatLevels>) {
        let v: serde_json::Value = serde_json::from_str(json).unwrap();
        let col = |k: &str| -> Vec<f32> { v[k].as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32).collect() };
        let (kick, bass, mid, high, level) = (col("kick"), col("bass"), col("mid"), col("high"), col("level"));
        let (first, bpm) = (v["first_s"].as_f64().unwrap(), v["bpm"].as_f64().unwrap());
        let beats = (0..kick.len()).map(|i| (first + i as f64 * 60.0 / bpm, (i % 4 + 1) as u16)).collect();
        let levels = (0..kick.len()).map(|i| BeatLevels { kick: kick[i], bass: bass[i], mid: mid[i], high: high[i], level: level[i] }).collect();
        (beats, levels)
    }

    /// The whole track's parts, as stretches: (the second each starts, part).
    fn stretches(p: &TrackParts) -> Vec<(u32, Section)> {
        let mut out: Vec<(u32, Section)> = Vec::new();
        for &(t, s) in &p.bars {
            if out.last().map(|l| l.1) != Some(s) {
                out.push((t as u32, s));
            }
        }
        out
    }

    fn drop_starts(p: &TrackParts) -> Vec<f64> {
        p.bars.windows(2).filter(|w| w[0].1 != Section::Drop && w[1].1 == Section::Drop).map(|w| w[1].0).collect()
    }

    /// Reported by the DJ on this track: breakdown 0:05-0:24, groove
    /// 0:26-0:37, build-up 0:38-0:48, drop 0:50-1:13, breakdown to 1:40,
    /// groove, build-up, drop from 2:06. Live listening never showed a groove
    /// and got builds right 18% of the time.
    #[test]
    fn a_hardstyle_tracks_parts_come_out_as_its_dj_hears_them() {
        let (beats, levels) = measured(include_str!("../tests/fixtures/hardstyle-map.json"));
        let p = TrackParts::new(&beats, &levels).expect("parts");
        use Section::*;
        let at = |m: u32, s: u32| p.at((m * 60 + s) as f64).unwrap();
        for (m, s, want) in [(0, 5, Melodic), (0, 10, Melodic), (0, 20, Melodic), (0, 28, Groove), (0, 35, Groove), (0, 40, BuildUp), (0, 47, BuildUp), (0, 51, Drop), (1, 2, Drop), (1, 12, Drop), (1, 20, Melodic), (1, 38, Melodic), (1, 44, Groove), (1, 51, Groove), (1, 56, BuildUp), (2, 3, BuildUp), (2, 7, Drop), (2, 28, Drop)] {
            assert_eq!(at(m, s), want, "at {m}:{s:02}; the whole track: {:?}", stretches(&p));
        }
        // The drops start on their bar: 0:50.3 and 2:06.3.
        let drops = drop_starts(&p);
        assert_eq!(drops.len(), 2, "{drops:?}");
        assert!((drops[0] - 50.34).abs() < 0.05 && (drops[1] - 126.29).abs() < 0.05, "{drops:?}");
        // The one-bar fill at 1:02 doesn't break the drop, and nothing flickers:
        // nine parts in all, none shorter than two bars.
        let runs = stretches(&p);
        assert_eq!(runs.iter().map(|r| r.1).collect::<Vec<_>>(), [Melodic, Groove, BuildUp, Drop, Melodic, Groove, BuildUp, Drop, Melodic], "{runs:?}");
        assert!(p.bars.chunk_by(|a, b| a.1 == b.1).all(|run| run.len() >= 2), "{runs:?}");
        assert_eq!(p.at(-1.0), None);
        assert_eq!(p.at(1000.0), None, "past the end of what was measured");
    }

    /// A second hardstyle track, not used to make the rules. Its two drops
    /// are plain in the numbers; the rest is what the rules say, until its DJ
    /// confirms or corrects it: no groove in it, a breakdown and a build-up
    /// before each drop.
    #[test]
    fn a_second_hardstyle_tracks_drops_land_on_their_bars() {
        let (beats, levels) = measured(include_str!("../tests/fixtures/hardstyle-map-2.json"));
        let p = TrackParts::new(&beats, &levels).expect("parts");
        use Section::*;
        let drops = drop_starts(&p);
        assert_eq!(drops.len(), 2, "{drops:?}");
        assert!((drops[0] - 29.1).abs() < 0.05 && (drops[1] - 93.1).abs() < 0.05, "0:29.1 and 1:33.1: {drops:?}");
        let runs = stretches(&p);
        assert_eq!(runs.iter().map(|r| r.1).collect::<Vec<_>>(), [Melodic, BuildUp, Drop, Melodic, BuildUp, Drop, Melodic], "{runs:?}");
        assert!(p.bars.chunk_by(|a, b| a.1 == b.1).all(|run| run.len() >= 2), "{runs:?}");
    }

    /// Made-up tracks: the rules, one at a time. Each bar: (kick, bass, highs).
    fn made(bars: &[(f32, f32, f32)]) -> TrackParts {
        let beats: Vec<(f64, u16)> = (0..bars.len() * 4 + 1).map(|i| (i as f64 * 0.4, (i % 4 + 1) as u16)).collect();
        let levels: Vec<BeatLevels> = bars.iter().flat_map(|&(kick, bass, high)| [BeatLevels { kick, bass, mid: 0.5, high, level: 0.3 + 0.7 * bass }; 4]).collect();
        TrackParts::new(&beats, &levels).unwrap()
    }

    const MELODY: (f32, f32, f32) = (0.0, 0.1, 0.1);
    const DROP: (f32, f32, f32) = (1.0, 1.0, 1.0);

    #[test]
    fn a_drop_is_kick_and_bass_together_and_a_build_is_what_leads_into_it() {
        use Section::*;
        let hats = (0.1, 0.3, 0.8);
        let mut bars = vec![MELODY; 16];
        bars.extend([hats; 16]);
        bars.extend([DROP; 16]);
        // A strong kick with no bass under it is not a drop.
        bars.extend([(1.5, 0.2, 0.9); 8]);
        bars.extend([DROP; 16]);
        let p = made(&bars);
        let part = |bar: usize| p.bars[bar].1;
        assert_eq!((part(0), part(4), part(15)), (Melodic, Melodic, Melodic));
        assert_eq!((part(16), part(23)), (Groove, Groove), "the highs in, well before the drop");
        assert_eq!((part(24), part(31)), (BuildUp, BuildUp), "the eight bars into the drop");
        assert_eq!((part(32), part(47)), (Drop, Drop));
        assert_eq!((part(48), part(55)), (BuildUp, BuildUp), "kick alone between two drops leads into the second");
        assert_eq!((part(56), part(71)), (Drop, Drop));
        assert_eq!(p.bars.len(), 72);
    }

    /// From a recorded set: where the bass fills the whole beat, the kick
    /// stands out less than in a stretch of kick alone. The drop is still the drop.
    #[test]
    fn a_drop_whose_bass_swallows_the_kick_is_still_a_drop() {
        use Section::*;
        let mut bars = vec![(1.0, 0.15, 0.6); 16]; // kick alone: it stands right out
        bars.extend([(0.4, 1.0, 1.0); 32]); // the drop: bass all through the beat
        bars.extend([(1.0, 0.15, 0.6); 8]);
        let p = made(&bars);
        let part = |bar: usize| p.bars[bar].1;
        assert_eq!((part(0), part(7)), (Groove, Groove));
        assert_eq!((part(8), part(15)), (BuildUp, BuildUp));
        assert_eq!((part(16), part(47)), (Drop, Drop));
        assert_eq!((part(48), part(55)), (Groove, Groove));
    }

    #[test]
    fn a_kick_running_is_a_groove_even_with_nothing_bright_over_it() {
        use Section::*;
        // An intro: 16 bars of a kick alone (half a drop's, no bass, no hats), 8 of melody, then the track.
        let mut bars = vec![(0.5, 0.1, 0.05); 16];
        bars.extend([MELODY; 8]);
        bars.extend([DROP; 16]);
        // An outro: the drop's kick carries on with the bass gone, to the end.
        bars.extend([(0.9, 0.2, 0.3); 16]);
        let p = made(&bars);
        let part = |bar: usize| p.bars[bar].1;
        assert_eq!((part(0), part(15)), (Groove, Groove));
        assert_eq!((part(16), part(23)), (BuildUp, BuildUp), "eight bars of melody into the drop: its build-up");
        assert_eq!((part(40), part(55)), (Groove, Groove), "nothing follows it: not a build-up");
    }

    #[test]
    fn a_short_drop_is_not_one_and_a_one_bar_fill_does_not_break_one() {
        use Section::*;
        let mut bars = vec![MELODY; 12];
        bars.extend([DROP; 2]); // two loud bars in a breakdown
        bars.extend([MELODY; 12]);
        bars.extend([DROP; 7]);
        bars.push((0.3, 0.4, 0.4)); // a fill
        bars.extend([DROP; 8]);
        bars.extend([MELODY; 4]);
        let p = made(&bars);
        let part = |bar: usize| p.bars[bar].1;
        assert_ne!(part(12), Drop, "two bars isn't a drop");
        assert_eq!((part(26), part(33), part(34), part(41)), (Drop, Drop, Drop, Drop), "through the fill");
        assert_eq!(drop_starts(&p).len(), 1);
        // A blip of one bar in a breakdown isn't a part of its own.
        let mut bars = vec![MELODY; 8];
        bars.push((0.1, 0.3, 0.9));
        bars.extend([MELODY; 8]);
        bars.extend([DROP; 8]);
        let p = made(&bars);
        assert_eq!(p.bars[8].1, Melodic);
    }

    #[test]
    fn too_little_to_go_on_gives_no_parts() {
        assert_eq!(TrackParts::new(&[], &[]), None);
        let beats: Vec<(f64, u16)> = (0..12).map(|i| (i as f64 * 0.4, (i % 4 + 1) as u16)).collect();
        assert_eq!(TrackParts::new(&beats, &[BeatLevels::default(); 12]), None, "three bars");
        // Silence all through: nothing to call a part.
        let beats: Vec<(f64, u16)> = (0..64).map(|i| (i as f64 * 0.4, (i % 4 + 1) as u16)).collect();
        assert_eq!(TrackParts::new(&beats, &[BeatLevels::default(); 64]), None);
    }
}
