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
//!   track's fullest (a groove can have all a drop's bass at two thirds of
//!   its level), for four bars or more; or the level at its fullest
//!   with a hard kick over a fairly full bass. A bar or two of rest doesn't
//!   break it, nor do a few bars with the bass eased before it is back in full.
//!   Not the kick: where the bass fills the beat the kick stands out less
//!   than in a stretch of kick alone, so a strong kick isn't the sign.
//! - **Build-up**: up to eight bars leading into a drop, as far back as the
//!   kick stops running over its bass (while it runs, the groove is going on);
//!   up to sixteen where the music plainly climbs all that way.
//! - **Groove**: the rhythm running without the drop's weight: a kick
//!   going, or the highs (hats, percussion, a bright riff) in over at least
//!   a light kick. In the confirmed track the groove's kick was light: what
//!   set it apart from the breakdown was the highs.
//! - **Melodic**: neither: a melody over little else.
//!
//! A groove or a breakdown lasts three bars or more: a shorter one goes with
//! the part beside it, since the lights change with every part.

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
/// (Ran-D's Zombie has a long groove whose bass between the kicks is as full
/// as its drops', at 0.6 to 0.7 of their level: the drops of the tracks
/// measured are all at 0.9 or more.)
const FULL_LEVEL: f32 = 0.8;
/// The level a drop's eased bars keep at least.
const EASED_LEVEL: f32 = 0.6;
/// The bass between the kicks from which the rhythm is running, short of a
/// drop: where a bassline fills the beat the kick itself measures low.
const GROOVE_BASS: f32 = 0.55;
/// The highs, against the track's fullest, from which the rhythm is running.
const BRIGHT: f32 = 0.55;
/// The kick, likewise, from which one is running (well short of a drop's).
const KICKED: f32 = 0.45;
/// Bright highs make a groove only over at least this much of a kick. (The
/// kick taken from eleven of the DJ's music files: with none there, these
/// rules said groove 16% of the time before and 6% after.)
const LIGHT_KICK: f32 = 0.2;
/// Where a track's drops differ, the heaviest bass sets the scale and a drop
/// that leans on its kick falls short of it: this loud, with this much kick
/// and bass, it is one all the same.
const HARD_LEVEL: f32 = 0.88;
const HARD_KICK: f32 = 0.7;
const HARD_BASS: f32 = 0.55;
/// Inside a drop the bass can ease to this, for up to this many bars,
/// before the full bass is back.
const EASED: f32 = 0.5;
const EASED_BARS: usize = 4;
/// The shortest drop, and the longest build-up, in bars.
const MIN_DROP_BARS: usize = 4;
const BUILD_BARS: usize = 8;
/// A build-up that plainly climbs may be this long.
const LONG_BUILD_BARS: usize = 16;
/// "Plainly climbs": how closely the bars follow a straight line up (their
/// correlation with it), and how far up that line goes. The highs and the
/// level have lines of their own: the highs swing further. Of the 58 build-ups
/// that were eight bars long in 35 measured tracks, these let four grow:
/// Zombie's second (the level at 0.9 of a line up 0.16), Her Voice's second
/// (its highs at 0.97 of one up 1.1) and Up to No Good's first (0.95, up 1.1),
/// which is among the 35 twice.
const CLIMBS: f32 = 0.7;
const CLIMBS_PLAINLY: f32 = 0.8;
const LEVEL_CLIMB: f32 = 0.1;
const HIGH_CLIMB: f32 = 0.3;
/// The bars added must climb by this much themselves (in the highs), unless a rhythm is rolling in them.
const HIGH_CLIMB_ADDED: f32 = 0.15;
/// The last bars before a drop drop away (the break), and say nothing of the climb.
const BREAK_BARS: usize = 2;
/// Between two drops, a rest of up to this many bars is still the drop. How
/// quiet it is doesn't tell a rest from a real break before a drop: the 17 rests
/// measured (in 13 tracks) are at 0.15 to 0.88 of the fullest level, and
/// Zombie's break before its first drop at 0.41 to 0.63. What comes before
/// does: a drop before a rest, a groove before Zombie's break. And length:
/// what stands between two drops in the 35 tracks measured is of two bars or
/// fewer, or of four and more (Scrap Attack, Awake Me: the kick out for a whole phrase).
const REST_BARS: usize = 2;
/// The shortest groove or breakdown, in bars. In the set of 24 December one
/// track swapped the two every two bars (three seconds) for 22 seconds, and
/// the look changed each time.
const MIN_CALM_BARS: usize = 3;

/// The part playing in each bar of a track.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrackParts {
    /// When each bar starts (seconds into the track), and its part.
    pub bars: Vec<(f64, Section)>,
    /// Where the last bar ends.
    pub end_s: f64,
    /// Its drops, each with how big it is.
    pub drops: Vec<DropSize>,
    /// How full each bar is against the track's fullest (empty: not known): what a drop's size goes by.
    pub full: Vec<f32>,
}

/// A stretch of a track that its DJ says what it is.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Mine {
    pub from_s: f64,
    pub to_s: f64,
    pub part: Section,
}

/// Say what a stretch is: whatever was said of any of it before makes way.
pub fn say(mine: &mut Vec<Mine>, new: Mine) {
    unsay(mine, new.from_s, new.to_s);
    mine.push(new);
    mine.sort_by(|a, b| a.from_s.total_cmp(&b.from_s));
    // (Two side by side that say the same are one.)
    mine.dedup_by(|b, a| {
        let one = a.part == b.part && b.from_s - a.to_s < 0.05;
        if one {
            a.to_s = b.to_s;
        }
        one
    });
}

/// Take back what was said of a stretch.
pub fn unsay(mine: &mut Vec<Mine>, from_s: f64, to_s: f64) {
    // (Less than this left over at an end is rounding, not a stretch.)
    const LEAST_S: f64 = 0.3;
    *mine = mine
        .iter()
        .flat_map(|m| [Mine { to_s: m.to_s.min(from_s), ..*m }, Mine { from_s: m.from_s.max(to_s), ..*m }].into_iter().filter(|m| m.to_s - m.from_s > LEAST_S).collect::<Vec<_>>())
        .collect();
}

/// A drop, and how big it is beside the track's others.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DropSize {
    pub from_s: f64,
    pub to_s: f64,
    /// 1: the track's biggest. The others 0.4 to 0.8, the bigger the higher.
    pub size: f32,
}

/// How big each drop is beside the others, from how many bars it has and how
/// full it is (its level, bass and highs against the track's fullest).
///
/// This music is mastered as loud as it goes: the 50 drops of 14 of the DJ's
/// tracks are all at 0.87 to 1.0 of the fullest level. So where a drop comes
/// counts most, as a track is built towards its last; one that is plainly
/// fuller or longer can still be bigger than a later one.
fn sizes(drops: &[(f32, f32)]) -> Vec<f32> {
    let n = drops.len();
    let spread = |v: &dyn Fn(usize) -> f32, least: f32| {
        let (lo, hi) = (0..n).map(v).fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(x), h.max(x)));
        (lo, (hi - lo).max(least))
    };
    let (full, bars) = (|i: usize| drops[i].1, |i: usize| drops[i].0.min(32.0));
    // (Drops nearly as full as each other are as full: 0.1 of a difference counts whole.)
    let ((full_lo, full_by), (bars_lo, bars_by)) = (spread(&full, 0.1), spread(&bars, 16.0));
    let score: Vec<f32> = (0..n).map(|i| 0.45 * i as f32 / (n - 1).max(1) as f32 + 0.35 * (full(i) - full_lo) / full_by + 0.2 * (bars(i) - bars_lo) / bars_by).collect();
    // (Of two alike, the later.)
    let bigger = |i: usize| (0..n).filter(|&j| score[j] > score[i] || score[j] == score[i] && j > i).count();
    (0..n).map(|i| match bigger(i) { 0 => 1.0, k => 0.8 - 0.4 * (k - 1) as f32 / (n - 2).max(1) as f32 }).collect()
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
        // Drops: the bass and the level both full, or as loud as the track
        // gets with a hard kick over a bass that is only fairly full.
        let hard = |i: usize| level[i] >= HARD_LEVEL && kick[i] >= HARD_KICK && bass[i] >= HARD_BASS;
        let strong: Vec<bool> = (0..nb).map(|i| bass[i] >= FULL && level[i] >= FULL_LEVEL || hard(i)).collect();
        let eased: Vec<bool> = (0..nb).map(|i| bass[i] >= EASED && level[i] >= EASED_LEVEL).collect();
        let mut full = strong.clone();
        // Between two full stretches, a one-bar fill doesn't break the drop,
        // nor do a few bars with the bass only eased (the answer to a phrase).
        for gap in runs(&strong) {
            let between = !strong[gap.start] && gap.start > 0 && gap.end < nb;
            if between && (gap.len() == 1 || gap.len() <= EASED_BARS && gap.clone().all(|i| eased[i])) {
                full[gap].fill(true);
            }
        }
        // One eased bar straight after a drop is its last (the bassline
        // resting before a break), and a single bar left between that and
        // the next full one is a fill like any other.
        let ends: Vec<usize> = (1..nb).filter(|&i| full[i - 1] && !full[i] && eased[i]).collect();
        for i in ends {
            full[i] = true;
        }
        for i in 1..nb.saturating_sub(1) {
            if !full[i] && full[i - 1] && full[i + 1] {
                full[i] = true;
            }
        }
        // Under four bars isn't a drop.
        for run in runs(&full) {
            if full[run.start] && run.len() < MIN_DROP_BARS {
                full[run].fill(false);
            }
        }
        // A bar or two of rest between two drops is still the drop.
        for run in runs(&full) {
            if !full[run.start] && run.start > 0 && run.end < nb && run.len() <= REST_BARS {
                full[run].fill(true);
            }
        }
        let mut parts: Vec<Section> = (0..nb).map(|i| if full[i] { Section::Drop } else if kick[i] >= KICKED || bass[i] >= GROOVE_BASS || high[i] >= BRIGHT && kick[i] >= LIGHT_KICK { Section::Groove } else { Section::Melodic }).collect();
        // What leads into a drop is its build-up.
        for i in 1..nb {
            if full[i] && !full[i - 1] {
                // (Not the bars where the kick is still running over its bass: that is the groove going on.)
                let mut from = (0..i).rev().take(BUILD_BARS).take_while(|&j| !full[j] && !(kick[j] >= KICKED && bass[j] >= GROOVE_BASS)).last().unwrap_or(i);
                // (One bar with the kick out is the moment before the drop, and
                // too short for a look of its own: the bar before it goes with it.)
                if i - from == 1 && i >= 2 && !full[i - 2] {
                    from = i - 2;
                }
                parts[from..i].fill(Section::BuildUp);
            }
        }
        settle(&mut parts);
        // Where a build-up was cut off at its eight bars, the climb may have begun before them.
        for i in 1..nb {
            if parts[i] == Section::Drop && i > BUILD_BARS && parts[i - BUILD_BARS..i].iter().all(|p| *p == Section::BuildUp) && parts[i - BUILD_BARS - 1] != Section::BuildUp {
                let from = climb_from(i, &parts, &kick, &high, &level);
                parts[from..i].fill(Section::BuildUp);
            }
        }
        settle(&mut parts);
        let full = (0..nb).map(|i| (level[i] + bass[i].min(1.0) + high[i].min(1.0)) / 3.0).collect();
        let mut out = TrackParts { bars: (0..nb).map(|i| (time(starts[i]), parts[i])).collect(), end_s: time(starts[nb]), drops: Vec::new(), full };
        out.drops = out.sized();
        Some(out)
    }

    /// Its drops, and how big each is beside the others.
    fn sized(&self) -> Vec<DropSize> {
        let is: Vec<bool> = self.bars.iter().map(|b| b.1 == Section::Drop).collect();
        let runs: Vec<_> = runs(&is).into_iter().filter(|r| is[r.start]).collect();
        let full = |r: &std::ops::Range<usize>| r.clone().map(|i| self.full.get(i).copied().unwrap_or(1.0)).sum::<f32>() / r.len() as f32;
        let size = sizes(&runs.iter().map(|r| (r.len() as f32, full(r))).collect::<Vec<_>>());
        runs.iter().zip(size).map(|(r, size)| DropSize { from_s: self.bar_s(r.start), to_s: self.bar_s(r.end), size }).collect()
    }

    /// When a bar starts (seconds into the track); one past the last: when that ends.
    pub fn bar_s(&self, bar: usize) -> f64 {
        self.bars.get(bar).map_or(self.end_s, |b| b.0)
    }

    /// The bar line nearest to a place.
    pub fn nearest_line(&self, pos_s: f64) -> usize {
        let after = self.bars.partition_point(|b| b.0 <= pos_s);
        if after > 0 && pos_s - self.bar_s(after - 1) < self.bar_s(after) - pos_s { after - 1 } else { after }
    }

    /// The bars that a stretch covers: those whose middle is in it. (A grid of
    /// Mixxx's and one of rekordbox's need not have their bars in the same places.)
    pub fn bars_in(&self, from_s: f64, to_s: f64) -> std::ops::Range<usize> {
        let middle = |i: usize| (self.bar_s(i) + self.bar_s(i + 1)) / 2.0;
        let line = |s: f64| (0..self.bars.len()).take_while(|&i| middle(i) < s).count();
        line(from_s)..line(to_s).max(line(from_s))
    }

    /// These parts as their DJ has put them right.
    pub fn corrected(&self, mine: &[Mine]) -> TrackParts {
        let mut out = self.clone();
        for m in mine {
            for i in self.bars_in(m.from_s, m.to_s) {
                out.bars[i].1 = m.part;
            }
        }
        if !mine.is_empty() {
            out.drops = out.sized();
        }
        out
    }

    /// The stretches of one part each: the bars it has, and the part.
    pub fn stretches(&self) -> Vec<(std::ops::Range<usize>, Section)> {
        let parts: Vec<Section> = self.bars.iter().map(|b| b.1).collect();
        if parts.is_empty() {
            return Vec::new();
        }
        runs(&parts).into_iter().map(|r| (r.clone(), parts[r.start])).collect()
    }

    /// The part at this place in the track (None before its first bar or past what was measured).
    pub fn at(&self, pos_s: f64) -> Option<Section> {
        if pos_s >= self.end_s {
            return None;
        }
        let i = self.bars.partition_point(|b| b.0 <= pos_s).checked_sub(1)?;
        Some(self.bars[i].1)
    }

    /// How big the drop playing at this place is, 1 being the track's biggest (None: no drop).
    pub fn drop_at(&self, pos_s: f64) -> Option<f32> {
        self.drops.iter().find(|d| d.from_s <= pos_s && pos_s < d.to_s).map(|d| d.size)
    }

    /// Seconds since the part playing at this place began.
    pub fn since_change(&self, pos_s: f64) -> Option<f64> {
        let now = self.at(pos_s)?;
        let i = self.bars.partition_point(|b| b.0 <= pos_s);
        self.bars[..i].iter().rev().take_while(|b| b.1 == now).last().map(|b| pos_s - b.0)
    }

    /// Seconds from this place until another part starts (None: not before the end).
    pub fn until_change(&self, pos_s: f64) -> Option<f64> {
        let now = self.at(pos_s)?;
        let i = self.bars.partition_point(|b| b.0 <= pos_s);
        self.bars[i..].iter().find(|b| b.1 != now).map(|b| b.0 - pos_s)
    }

    /// Seconds from this place until a drop, when that is the next part (None: another part is, or it is a drop already).
    pub fn until_drop(&self, pos_s: f64) -> Option<f64> {
        let s = self.until_change(pos_s)?;
        (self.at(pos_s + s + 1e-3) == Some(Section::Drop)).then_some(s)
    }
}

/// How closely `v` follows a straight line (its correlation with one: 1 for
/// a line up), and how far up that line goes from end to end.
fn line_up(v: &[f32]) -> (f32, f32) {
    let n = v.len() as f32;
    if v.len() < 3 {
        return (0.0, 0.0);
    }
    let (mid, mean) = ((n - 1.0) / 2.0, v.iter().sum::<f32>() / n);
    let (mut xy, mut xx, mut yy) = (0.0, 0.0, 0.0);
    for (i, y) in v.iter().enumerate() {
        let (dx, dy) = (i as f32 - mid, y - mean);
        xy += dx * dy;
        xx += dx * dx;
        yy += dy * dy;
    }
    if yy < 1e-9 {
        return (0.0, 0.0);
    }
    (xy / (xx * yy).sqrt(), xy / xx * (n - 1.0))
}

/// The bar from which the climb into the drop at bar `drop` runs, whose last
/// eight bars are a build-up already: up to `LONG_BUILD_BARS` before the drop.
///
/// Not past a bar with the kick running, whatever the rest does: that is the
/// groove going on. (Nor is a kick that thins out a climb by itself: Bella
/// Ciao's does so for thirteen bars, from 0.9 to 0.1, and its DJ hears a
/// groove in the first five of them.)
///
/// Two things count. The highs of the whole stretch climb, and of the bars
/// added too (so a breakdown that steps up at the eight-bar line, as many do,
/// stays a breakdown). Or a groove rolls on a light kick and the level climbs
/// from there to the break: Zombie's second drop, where the rhythm comes back
/// 16 bars ahead.
fn climb_from(drop: usize, parts: &[Section], kick: &[f32], high: &[f32], level: &[f32]) -> usize {
    let cut = drop - BUILD_BARS;
    let calm = |j: usize| matches!(parts[j], Section::Groove | Section::Melodic);
    let earliest = drop.saturating_sub(LONG_BUILD_BARS);
    let first = (earliest..cut).rev().take_while(|&j| calm(j) && kick[j] < KICKED).last().unwrap_or(cut);
    let climbs = |&from: &usize| {
        let (highs, levels, added) = (line_up(&high[from..drop - BREAK_BARS]), line_up(&level[from..drop - BREAK_BARS]), line_up(&high[from..cut]));
        let rises = highs.0 >= CLIMBS_PLAINLY && highs.1 >= HIGH_CLIMB && added.0 >= CLIMBS_PLAINLY && added.1 >= HIGH_CLIMB_ADDED;
        let rolls = parts[from..cut].iter().all(|p| *p == Section::Groove) && levels.0 >= CLIMBS && levels.1 >= LEVEL_CLIMB;
        rises || rolls
    };
    // (With fewer bars than half a phrase added there is no telling a climb.)
    let Some(from) = (first..cut).take_while(|f| cut - f >= 4).find(climbs) else { return cut };
    // A bar or two left of what came before is too short to be a part: it is the climb's own start.
    let began = (0..from).rev().take_while(|&j| parts[j] == parts[from]).last().unwrap_or(from);
    if from - began < MIN_CALM_BARS && began >= earliest { began } else { from }
}

/// A groove or a breakdown under `MIN_CALM_BARS` is a blip, not a part: it
/// goes with the longer groove or breakdown beside it. First the single bars,
/// the one with the longest neighbour first, so two side by side don't swap.
/// Then those of two bars, first the one whose going leaves the fewest (two
/// bars of groove between two short breakdowns make one breakdown of all
/// three, and what is beside them stays as it is), then likewise.
///
/// A blip with no groove or breakdown beside it, between a drop and a
/// build-up, is the drop's last sound ringing on, and goes with the build-up.
/// At either end of the track it stays: a drop can't be stretched over silence.
fn settle(parts: &mut [Section]) {
    let calm = |s: Section| matches!(s, Section::Groove | Section::Melodic);
    for min in 2..=MIN_CALM_BARS {
        let blip = |parts: &[Section], run: &std::ops::Range<usize>| run.len() < min && calm(parts[run.start]);
        loop {
            let all = runs(parts);
            let first = (0..all.len())
                .filter(|&k| blip(parts, &all[k]))
                .filter_map(|k| {
                    let beside: Vec<usize> = [k.checked_sub(1), Some(k + 1).filter(|&j| j < all.len())].into_iter().flatten().collect();
                    let longest = beside.iter().copied().filter(|&j| calm(parts[all[j].start])).max_by_key(|&j| all[j].len());
                    let build = || beside.iter().copied().find(|&j| beside.len() == 2 && parts[all[j].start] == Section::BuildUp);
                    let to = longest.or_else(build)?;
                    let mut after = parts.to_vec();
                    after[all[k].clone()].fill(parts[all[to].start]);
                    // (Single bars alternate where the rhythm is on the line: how many are left says nothing there.)
                    let left = if min > 2 { runs(&after).iter().filter(|r| blip(&after, r)).count() } else { 0 };
                    Some(((std::cmp::Reverse(left), all[to].len()), after))
                })
                .max_by_key(|b| b.0);
            let Some((_, after)) = first else { break };
            parts.copy_from_slice(&after);
        }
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
/// "Full" for the sound heard is this much of the fullest it has been over
/// the last two minutes. The very fullest is a peak (two basses in a mix, a
/// louder first phrase), and a track with a lighter low end than the one
/// before it should not look half empty for the next two minutes.
const HEARD_FULL: f64 = 0.8;
const HEARD_WINDOW_S: f64 = 120.0;
/// How far the fullness heard and the fullness at the claimed place may sit
/// apart. In recorded sets the right place stayed within about 0.15; a wrong
/// one was 0.4 to 0.8 out.
const CHECK_APART: f32 = 0.3;
/// How long they must sit apart before a believed place is doubted.
const DOUBT_AFTER_S: f64 = 3.0;
/// How long they must agree before a place is believed: on the track
/// rekordbox logged last, and for a claim that has to prove itself (on the
/// track before that one, or doubted once already). In a recorded set every
/// wrong claim was on the track before, and agreed for up to seven and a
/// half seconds before the two parted.
const TRUST_AFTER_S: f64 = 2.0;
const PROVE_S: f64 = 10.0;
/// A claim whose place moves by more than this in one go is a new claim.
const CLAIM_JUMP_S: f64 = 1.5;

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

    /// From rekordbox's waveform: its low band, `rate` columns a second,
    /// taken beat by beat. None without one.
    pub fn from_waveform(times: &[f64], low: &[u8], rate: f64) -> Option<Self> {
        let column = |t: f64| ((t * rate).max(0.0) as usize).min(low.len());
        let mut levels = Vec::with_capacity(times.len());
        for (i, &t) in times.iter().enumerate() {
            let len = if i + 1 < times.len() { times[i + 1] - t } else if i > 0 { t - times[i - 1] } else { 0.0 };
            let (a, b) = (column(t), column(t + len));
            // (Beats past the end of the waveform aren't known.)
            if b <= a {
                break;
            }
            levels.push(low[a..b].iter().map(|&x| x as f32).sum::<f32>() / (b - a) as f32);
        }
        Self::new(&times[..levels.len()], &levels)
    }

    /// How full the track is over the `for_s` seconds up to this place. None outside the track.
    pub fn lately(&self, pos_s: f64, for_s: f64) -> Option<f32> {
        if pos_s < self.beats.first()?.0 || pos_s >= self.end_s {
            return None;
        }
        let last = self.beats.partition_point(|b| b.0 <= pos_s) - 1;
        let (mut sum, mut long) = (0.0f64, 0.0f64);
        for i in (0..=last).rev() {
            let to = self.beats.get(i + 1).map_or(self.end_s, |b| b.0).min(pos_s);
            let from = self.beats[i].0.max(pos_s - for_s);
            if to < from {
                break;
            }
            sum += (to - from) * self.beats[i].1 as f64;
            long += to - from;
        }
        Some(if long > 1e-9 { (sum / long) as f32 } else { self.beats[last].1 })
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

/// The place the track lock claims.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Claim {
    /// Any number that tells one track from another.
    pub track: u64,
    /// Seconds into it.
    pub pos_s: f64,
    /// How full the track is there (`Fullness::before`).
    pub full: f32,
    /// On the track rekordbox logged last (the one most likely playing), not the one before it.
    pub newest: bool,
    /// The place was found by the track's sound (`soundprint`), which doesn't go by loudness.
    pub by_sound: bool,
}

/// Whether what is heard agrees with the place in a track that the track
/// lock claims. The lock matches the pattern of the hits, and a kick fits a
/// kick: with two tracks at one tempo it has claimed a quiet stretch of a
/// track that had ended, again and again, while the next track's drop
/// played. How full the low end sounds against how full the track is at that
/// place tells the two apart, whatever the input gain.
#[derive(Clone, Debug, Default)]
pub struct PlaceCheck {
    /// Seconds of music heard (the clock stands still while nothing plays).
    t: f64,
    /// The low end heard, smoothed over `CHECK_S`.
    heard: Option<f64>,
    /// Its recent peaks (time, level), newest last and falling: the first is
    /// the fullest of the last `HEARD_WINDOW_S`.
    peaks: std::collections::VecDeque<(f64, f64)>,
    /// The claim as last seen: its track and place.
    last: Option<(u64, f64)>,
    apart_for: f64,
    agree_for: f64,
    believed: bool,
    /// This claim was believed and then doubted: it has to prove itself now.
    doubted: bool,
    /// The last comparison: how full the sound heard, how full the place claimed.
    pub reading: Option<(f32, f32)>,
}

impl PlaceCheck {
    /// One frame: the time since the last, the un-levelled low end heard
    /// (sub and bass), whether anything is playing at all, and the place the
    /// lock claims, if any. True while the place is believed.
    pub fn tick(&mut self, dt: f64, heard_low: f64, playing: bool, claim: Option<Claim>) -> bool {
        let heard = match self.heard {
            Some(h) => h + (1.0 - (-dt.max(0.0) / CHECK_S).exp()) * (heard_low - h),
            None => heard_low,
        };
        self.heard = Some(heard);
        // The two minutes looked back on are two minutes of music: with
        // nothing playing they don't run down, and there is nothing to add.
        if playing {
            self.t += dt;
            while self.peaks.back().is_some_and(|p| p.1 <= heard) {
                self.peaks.pop_back();
            }
            self.peaks.push_back((self.t, heard));
            while self.peaks.front().is_some_and(|p| p.0 < self.t - HEARD_WINDOW_S) {
                self.peaks.pop_front();
            }
        }
        let full = HEARD_FULL * self.peaks.front().map_or(0.0, |p| p.1);
        let Some(claim) = claim else {
            (self.last, self.apart_for, self.agree_for, self.believed, self.doubted, self.reading) = (None, 0.0, 0.0, false, false, None);
            return false;
        };
        // The same claim carrying on, or a new one (another track, another place)?
        let carries_on = self.last.is_some_and(|(track, pos)| track == claim.track && (claim.pos_s - pos - dt).abs() < CLAIM_JUMP_S);
        self.last = Some((claim.track, claim.pos_s));
        if !carries_on {
            (self.apart_for, self.agree_for, self.believed, self.doubted) = (0.0, 0.0, false, false);
        }
        let heard_full = if full > 1e-9 { (heard / full).min(1.0) as f32 } else { 0.0 };
        self.reading = Some((heard_full, claim.full));
        // The track's sound found this place, and goes on finding it every
        // two seconds: that match doesn't go by loudness, and this check does.
        if claim.by_sound {
            (self.apart_for, self.agree_for, self.believed, self.doubted) = (0.0, 0.0, true, false);
            return true;
        }
        if (heard_full - claim.full).abs() > CHECK_APART {
            self.apart_for += dt;
            self.agree_for = 0.0;
            if self.apart_for >= DOUBT_AFTER_S {
                self.doubted |= self.believed;
                self.believed = false;
            }
        } else {
            self.agree_for += dt;
            self.apart_for = 0.0;
            let needed = if claim.newest && !self.doubted { TRUST_AFTER_S } else { PROVE_S };
            if self.agree_for >= needed {
                self.believed = true;
            }
        }
        self.believed
    }

    pub fn believed(&self) -> bool {
        self.believed
    }

    /// How loud the low end is when the music is full, as far as it has
    /// been heard (None: nothing yet). In the unit the sound is given in.
    pub fn full_level(&self) -> Option<f64> {
        self.peaks.front().map(|p| HEARD_FULL * p.1).filter(|l| *l > 1e-9)
    }

    /// Start from a full level kept from before (`full_level`), so the first
    /// track isn't judged against nothing but itself. It counts as heard
    /// just now: if the levels have changed since, it is gone in two minutes
    /// of music like anything else.
    pub fn remember(&mut self, full_level: f64) {
        if !full_level.is_finite() || full_level <= 0.0 {
            return;
        }
        let peak = full_level / HEARD_FULL;
        while self.peaks.back().is_some_and(|p| p.1 <= peak) {
            self.peaks.pop_back();
        }
        self.peaks.push_back((self.t, peak));
    }
}

/// The part kept while one track has gone and the next isn't recognised yet.
/// In a fading mix listening alone called a pause, a build-up and a groove
/// within four seconds, and the lights jumped with each of them.
#[derive(Clone, Copy, Debug, Default)]
pub struct Handover {
    kept: Option<Section>,
    left_s: f64,
}

/// How long the part is kept (seconds). (In the 33 mixes recorded since the
/// library recognises tracks, the next one was followed after 1 to 6.5 s; a
/// track the library doesn't have is left to listening from then on.)
const HANDOVER_S: f64 = 7.0;

impl Handover {
    /// `part`: by the playing track's own parts, when they are followed.
    /// `same_track`: the track followed last is still the one playing (its
    /// place is in doubt, or its parts are over: then listening decides).
    /// Returns the part to go by.
    pub fn tick(&mut self, dt: f64, part: Option<Section>, same_track: bool) -> Option<Section> {
        match part {
            // (Not a pause: the lights would stay dark into the next track.)
            Some(p) => (self.kept, self.left_s) = ((p != Section::Pause).then_some(p), HANDOVER_S),
            None if same_track => self.kept = None,
            None => {
                self.left_s -= dt;
                if self.left_s <= 0.0 {
                    self.kept = None;
                }
                return self.kept;
            }
        }
        part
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

    /// Behind These Hazel Eyes, 27 December: a drop of 28 bars whose first 16
    /// its DJ calls a groove, so that the lights hit where the drop is.
    #[test]
    fn its_dj_can_put_a_part_right() {
        let part = |i: usize| match i { 0..8 => Section::BuildUp, 8..36 => Section::Drop, 36..44 => Section::Melodic, _ => Section::Drop };
        let own = TrackParts { bars: (0..60).map(|i| (i as f64 * 2.0, part(i))).collect(), end_s: 120.0, drops: Vec::new(), full: vec![0.9; 60] };
        // (A grid half a second out covers the same bars.)
        for off in [0.0, 0.5, -0.5] {
            let c = own.corrected(&[Mine { from_s: 16.0 + off, to_s: 48.0 + off, part: Section::Groove }]);
            assert_eq!((c.at(15.0), c.at(16.1), c.at(47.9), c.at(48.1)), (Some(Section::BuildUp), Some(Section::Groove), Some(Section::Groove), Some(Section::Drop)));
            assert_eq!(c.until_drop(46.0), Some(2.0), "the moment before the drop is there");
            assert_eq!(c.drops.iter().map(|d| (d.from_s, d.to_s)).collect::<Vec<_>>(), [(48.0, 72.0), (88.0, 120.0)]);
            assert!(c.drops.iter().any(|d| d.size == 1.0));
        }
        assert_eq!(own.corrected(&[]), own);
        assert_eq!((own.nearest_line(16.9), own.nearest_line(17.1), own.nearest_line(500.0)), (8, 9, 60));
    }

    #[test]
    fn what_is_said_last_of_a_stretch_counts() {
        let of = |from_s: f64, to_s: f64, part| Mine { from_s, to_s, part };
        let mut m = Vec::new();
        say(&mut m, of(10.0, 30.0, Section::Groove));
        say(&mut m, of(16.0, 20.0, Section::Drop));
        assert_eq!(m, [of(10.0, 16.0, Section::Groove), of(16.0, 20.0, Section::Drop), of(20.0, 30.0, Section::Groove)]);
        say(&mut m, of(16.0, 20.0, Section::Groove));
        assert_eq!(m, [of(10.0, 30.0, Section::Groove)]);
        unsay(&mut m, 0.0, 12.0);
        assert_eq!(m, [of(12.0, 30.0, Section::Groove)]);
        unsay(&mut m, 0.0, 99.0);
        assert!(m.is_empty());
    }


    /// From a set on 25 December: a track faded out, and for the four seconds
    /// before the next was recognised the lights went through four parts.
    #[test]
    fn the_part_is_kept_while_the_next_track_is_being_recognised() {
        let mut h = Handover::default();
        assert_eq!(h.tick(0.02, None, false), None, "nothing was followed yet: listen");
        assert_eq!(h.tick(0.02, Some(Section::Groove), true), Some(Section::Groove));
        for _ in 0..325 {
            assert_eq!(h.tick(0.02, None, false), Some(Section::Groove), "six and a half seconds");
        }
        assert_eq!(h.tick(0.02, Some(Section::Melodic), true), Some(Section::Melodic), "the next one's own part");
        for _ in 0..360 {
            h.tick(0.02, None, false);
        }
        assert_eq!(h.tick(0.02, None, false), None, "a track nobody knows is left to listening");
    }

    /// The same track still playing with its place in doubt is no mix.
    #[test]
    fn nothing_is_kept_while_the_same_track_plays_on() {
        let mut h = Handover::default();
        h.tick(0.02, Some(Section::Drop), true);
        assert_eq!(h.tick(0.02, None, true), None);
        assert_eq!(h.tick(0.02, None, false), None, "and it isn't dug up later");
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

    /// rekordbox's own waveform gives the same fullness: its low band, a
    /// column every 150th of a second, taken beat by beat.
    #[test]
    fn fullness_comes_from_rekordboxs_low_band_too() {
        let times: Vec<f64> = (0..300).map(|i| i as f64 * 0.4).collect();
        // Columns: 20 high in the full parts, 4 in a breakdown from 40 s to 60 s.
        let low: Vec<u8> = (0..150 * 120).map(|c| if (40.0..60.0).contains(&(c as f64 / 150.0)) { 4 } else { 20 }).collect();
        let f = Fullness::from_waveform(&times, &low, 150.0).expect("fullness");
        let own = track_fullness();
        for pos in [10.0, 30.0, 41.0, 45.0, 58.0, 61.0, 100.0] {
            assert!((f.before(pos, 1.0).unwrap() - own.before(pos, 1.0).unwrap()).abs() < 0.01, "at {pos} s: the same as from the levels themselves");
        }
        assert!((f.before(30.0, 1.0).unwrap() - 1.0).abs() < 0.02 && (f.before(58.0, 1.0).unwrap() - 0.2).abs() < 0.02);
        // No low band (an older analysis): nothing to go on.
        assert_eq!(Fullness::from_waveform(&times, &[], 150.0), None);
        // A grid that runs on past the waveform is taken as far as the waveform goes.
        let f = Fullness::from_waveform(&times, &low[..150 * 50], 150.0).expect("fullness");
        assert!(f.before(45.0, 1.0).is_some());
        assert_eq!(f.before(55.0, 1.0), None);
    }

    /// 44 frames a second through the check: `heard(t)` is the low end heard
    /// at session time t, `claim(t)` the place the lock claims in the track
    /// `f` (on the newest track rekordbox logged, or the one before it).
    /// Returns whether the place was believed at each second.
    fn run_claims(c: &mut PlaceCheck, f: &Fullness, secs: u32, heard: impl Fn(f64) -> f64, claim: impl Fn(f64) -> Option<f64>, newest: bool) -> Vec<bool> {
        let mut out = Vec::new();
        for k in 0..secs * 44 {
            let t = k as f64 / 44.0;
            let claim = claim(t).and_then(|pos_s| Some(Claim { track: 7, pos_s, full: f.before(pos_s, 1.0)?, newest, by_sound: false }));
            let believed = c.tick(1.0 / 44.0, heard(t), true, claim);
            if k % 44 == 43 {
                out.push(believed);
            }
        }
        out
    }

    fn run_check(c: &mut PlaceCheck, f: &Fullness, secs: u32, heard: impl Fn(f64) -> f64, claim: impl Fn(f64) -> Option<f64>) -> Vec<bool> {
        run_claims(c, f, secs, heard, claim, true)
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
        assert!(!c.tick(1.0 / 44.0, 0.03, true, None));
        assert!(!c.believed());
    }

    /// From a recording on Windows: the volume went up tenfold for two
    /// minutes, and for two minutes after it every track sounded a fifth as
    /// full as it is, so places the sound itself had found were thrown out.
    /// The sound's match doesn't go by loudness: its place needs no second opinion.
    #[test]
    fn a_place_found_by_the_tracks_sound_is_believed_however_loud_it_plays() {
        let mut c = PlaceCheck::default();
        let dt = 1.0 / 44.0;
        // Two minutes of loud music, nothing claimed.
        for _ in 0..(120 * 44) {
            c.tick(dt, 1.0, true, None);
        }
        // Then a track at a fifth of that, at a place where it is at its fullest.
        for _ in 0..(10 * 44) {
            c.tick(dt, 0.2, true, None);
        }
        let claim = |k: usize, by_sound| Some(Claim { track: 3, pos_s: 60.0 + k as f64 * dt, full: 0.9, newest: true, by_sound });
        let mut beat = c.clone();
        let by_beat: Vec<bool> = (0..(30 * 44)).map(|k| beat.tick(dt, 0.2, true, claim(k, false))).collect();
        assert!(by_beat.iter().all(|b| !b), "a place the beat matcher claims still has to sound as full as the track");
        let by_sound: Vec<bool> = (0..(30 * 44)).map(|k| c.tick(dt, 0.2, true, claim(k, true))).collect();
        assert!(by_sound.iter().all(|b| *b), "believed for {} of {} frames", by_sound.iter().filter(|b| **b).count(), by_sound.len());
        // Let go of, it is believed no longer.
        assert!(!c.tick(dt, 0.2, true, None));
    }

    /// From the same set, second by second: the wrong claim was always on the
    /// track before the newest one rekordbox had logged, it kept coming back
    /// at one spot (a full stretch running into a quiet one), and each time
    /// it agreed with the drop that was playing for six or seven seconds.
    /// Believed after two, it showed that track's quiet part over the drop
    /// for five seconds, four times over.
    #[test]
    fn a_claim_on_the_track_before_the_newest_has_to_agree_for_longer() {
        let f = track_fullness();
        // The claim: 7 s of the full stretch, then on into the breakdown. Heard: a drop all through.
        let claim = |t: f64| Some(33.0 + t);
        let mut c = PlaceCheck::default();
        let seen = run_claims(&mut c, &f, 20, |_| 0.03, claim, false);
        assert!(seen.iter().all(|b| !*b), "never believed: {seen:?}");
        // The same claim on the newest track is taken at its word after two seconds.
        let mut c = PlaceCheck::default();
        let seen = run_claims(&mut c, &f, 6, |_| 0.03, claim, true);
        assert!(seen[3] && seen[5], "{seen:?}");
        // And a claim on the older track that goes on agreeing is believed in the end (a long blend).
        let mut c = PlaceCheck::default();
        let seen = run_claims(&mut c, &f, 16, |_| 0.03, |t| Some(5.0 + t), false);
        assert!(!seen[7] && seen[11] && seen[15], "after ten seconds or so: {seen:?}");
    }

    /// A claim that jumps to another place is a new claim: what was believed
    /// of the old one says nothing about it.
    #[test]
    fn a_claim_that_jumps_starts_from_nothing() {
        let f = track_fullness();
        let mut c = PlaceCheck::default();
        run_claims(&mut c, &f, 15, |_| 0.03, |t| Some(5.0 + t), false);
        assert!(c.believed());
        // The same track, 60 seconds on, also full: not believed until it has agreed for as long again.
        let seen = run_claims(&mut c, &f, 14, |_| 0.03, |t| Some(80.0 + t), false);
        assert!(!seen[0] && !seen[7] && seen[12], "{seen:?}");
        // Another track at the very same place likewise.
        assert!(!c.tick(1.0 / 44.0, 0.03, true, Some(Claim { track: 8, pos_s: 94.0, full: 1.0, newest: false, by_sound: false })));
        // The lock's small corrections (a tenth of a second here) are not jumps.
        let mut c = PlaceCheck::default();
        let seen = run_claims(&mut c, &f, 10, |_| 0.03, |t| Some(5.0 + t + if ((t * 2.0) as u32).is_multiple_of(2) { 0.1 } else { 0.0 }), true);
        assert!(seen[3..].iter().all(|b| *b), "{seen:?}");
    }

    /// From two recorded sets: a track with a lighter low end than the one
    /// before it (0.6 of it, in its drops) was doubted for a minute and more,
    /// until the louder one had left the two minutes looked back on. The very
    /// fullest moment is a peak (two basses in a mix, a louder first phrase):
    /// "full" is a little under it.
    #[test]
    fn a_lighter_track_after_a_heavier_one_is_still_believed() {
        let f = track_fullness();
        let mut c = PlaceCheck::default();
        // 30 s of a heavier track's drop with no place claimed, then this track's drop at 0.65 of that.
        run_check(&mut c, &f, 30, |_| 0.03, |_| None);
        let seen = run_check(&mut c, &f, 20, |_| 0.03 * 0.65, |t| Some(5.0 + t));
        assert!(seen[5..].iter().all(|b| *b), "{seen:?}");
        // At under half of it, a place that claims a drop is not what is playing.
        let mut c = PlaceCheck::default();
        run_check(&mut c, &f, 30, |_| 0.03, |_| None);
        let seen = run_check(&mut c, &f, 20, |_| 0.03 * 0.45, |t| Some(5.0 + t));
        assert!(seen[8..].iter().all(|b| !*b), "once the heavier drop has faded from the two seconds looked back on: {seen:?}");
    }

    /// Stop the music for five minutes and start another track from its quiet
    /// opening: "full" is still what the last track's drop sounded like. The
    /// two minutes looked back on are two minutes of music, or every track
    /// played after a pause would be judged against nothing but itself.
    #[test]
    fn silence_does_not_run_the_two_minutes_down() {
        let f = track_fullness();
        let stopped = |c: &mut PlaceCheck, secs: u32, playing: bool, heard: f64| {
            for _ in 0..secs * 5 {
                c.tick(0.2, heard, playing, None);
            }
        };
        let mut c = PlaceCheck::default();
        run_check(&mut c, &f, 30, |_| 0.03, |_| None);
        stopped(&mut c, 300, false, 0.0);
        // A quiet opening (a fifth as full), claimed at a place as quiet.
        let seen = run_check(&mut c, &f, 8, |_| 0.006, |t| Some(45.0 + t));
        assert!(seen[4..].iter().all(|b| *b), "{seen:?}");
        // With music playing all that time, at a fifth of the level, it is the
        // new level that counts as full (the gain turned down, a quieter night).
        let mut c = PlaceCheck::default();
        run_check(&mut c, &f, 30, |_| 0.03, |_| None);
        stopped(&mut c, 300, true, 0.006);
        let seen = run_check(&mut c, &f, 8, |_| 0.006, |t| Some(5.0 + t));
        assert!(seen[4..].iter().all(|b| *b), "full again at the new level: {seen:?}");
    }

    /// The first track after the app opens has nothing to be judged against
    /// until its first drop has been heard, so that drop was never the
    /// track's own. How loud "full" is can be kept from one launch to the next.
    #[test]
    fn how_loud_full_is_can_be_kept_and_given_back() {
        let f = track_fullness();
        let mut last_night = PlaceCheck::default();
        assert_eq!(last_night.full_level(), None, "nothing heard yet");
        run_check(&mut last_night, &f, 10, |_| 0.03, |_| None);
        let kept = last_night.full_level().expect("a level");
        assert!((kept - 0.8 * 0.03).abs() < 0.001, "{kept}");
        // Tonight: a quiet opening, claimed at a place as quiet.
        let quiet_opening = |c: &mut PlaceCheck| run_check(c, &f, 8, |_| 0.006, |t| Some(45.0 + t));
        let mut cold = PlaceCheck::default();
        assert!(quiet_opening(&mut cold).iter().all(|b| !*b), "against nothing but itself, a quiet opening sounds full");
        let mut tonight = PlaceCheck::default();
        tonight.remember(kept);
        let seen = quiet_opening(&mut tonight);
        assert!(seen[4..].iter().all(|b| *b), "{seen:?}");
        assert!((tonight.full_level().unwrap() - kept).abs() < 1e-9);
        // Nonsense is not remembered.
        let mut c = PlaceCheck::default();
        for junk in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            c.remember(junk);
        }
        assert_eq!(c.full_level(), None);
    }

    /// Once doubted, a place has to prove itself: two seconds of agreement
    /// would have it believed and doubted in turn every few seconds.
    #[test]
    fn a_place_doubted_once_takes_longer_to_believe_again() {
        let f = track_fullness();
        let mut c = PlaceCheck::default();
        run_check(&mut c, &f, 10, |_| 0.03, Some);
        assert!(c.believed());
        // The low end gone for 8 s (the claim says drop), then back.
        let seen = run_check(&mut c, &f, 24, |t| if t < 8.0 { 0.002 } else { 0.03 }, |t| Some(10.0 + t));
        assert!(!seen[6] && !seen[7], "doubted: {seen:?}");
        assert!(!seen[14], "back for five seconds: not yet. {seen:?}");
        assert!(seen[22], "back for fourteen: believed again. {seen:?}");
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
        // (The second groove's last three seconds have no kick under the highs
        // and now read as a breakdown before the build-up: the price of bright
        // breakdowns no longer counting as grooves.)
        assert_eq!(runs.iter().map(|r| r.1).collect::<Vec<_>>(), [Melodic, Groove, BuildUp, Drop, Melodic, Groove, Melodic, BuildUp, Drop, Melodic], "{runs:?}");
        assert!(p.bars.chunk_by(|a, b| a.1 == b.1).all(|run| run.len() >= 2), "{runs:?}");
        assert_eq!(p.at(-1.0), None);
        assert_eq!(p.at(1000.0), None, "past the end of what was measured");
    }

    /// Auto waits with a new look when another part is about to start: how far
    /// off that is, in seconds of the track.
    #[test]
    fn how_long_until_the_part_changes_is_known() {
        use Section::*;
        let p = TrackParts { bars: vec![(0.0, Groove), (2.0, Groove), (4.0, BuildUp), (6.0, Drop), (8.0, Drop)], end_s: 10.0, ..Default::default() };
        assert_eq!(p.until_change(1.0), Some(3.0), "the bar line between two bars of groove is no change");
        assert_eq!(p.until_change(5.5), Some(0.5));
        assert_eq!(p.until_change(7.0), None, "the drop goes on to the end");
        assert_eq!(p.until_change(12.0), None);
    }

    /// Ran-D's Zombie, as its DJ hears it: from 0:38 to 1:48 a groove (a hard
    /// kick over half the bass of the drops), four seconds with the kick out,
    /// the real drop at 1:53; a breakdown, a build-up climbing from about
    /// 2:56, the second drop at 3:22. The rules made three drops of the
    /// groove with short build-ups squeezed between, so the real drop had
    /// nothing left to give; and the climb was half groove and breakdown.
    #[test]
    fn zombies_long_groove_is_one_groove_and_its_real_drops_stand_out() {
        let (beats, levels) = measured(include_str!("../tests/fixtures/zombie-map.json"));
        let p = TrackParts::new(&beats, &levels).expect("parts");
        use Section::*;
        let runs = stretches(&p);
        let at = |m: u32, s: u32| p.at((m * 60 + s) as f64).unwrap();
        for (m, s) in [(0, 45), (0, 55), (1, 5), (1, 15), (1, 25), (1, 35), (1, 42)] {
            assert_eq!(at(m, s), Groove, "at {m}:{s:02}; the whole track: {runs:?}");
        }
        // Two drops, on their bars.
        let drops = drop_starts(&p);
        assert_eq!(drops.len(), 2, "{drops:?}; {runs:?}");
        assert!((drops[0] - 113.0).abs() < 2.0 && (drops[1] - 202.5).abs() < 2.0, "{drops:?}");
        for (m, s) in [(2, 0), (2, 20), (3, 30), (3, 40)] {
            assert_eq!(at(m, s), Drop, "at {m}:{s:02}; {runs:?}");
        }
        assert_eq!(at(2, 40), Melodic, "{runs:?}");
        // The climb into the second drop is one build-up from the bar the
        // rhythm comes back in (2:58.2; its DJ hears it from about 2:56) to the drop.
        let climb = lengths(&p).into_iter().find(|r| r.1 == BuildUp && r.0 > 130).unwrap();
        assert_eq!((climb.0, climb.2), (178, 16), "{runs:?}");
        // The groove before the first drop runs right up to its three-bar break.
        assert!(lengths(&p).iter().any(|r| (r.0, r.1, r.2) == (108, BuildUp, 3)), "{runs:?}");
        // No part shorter than two bars anywhere (a bar is 1.55 s).
        assert!(p.bars.chunk_by(|a, b| a.1 == b.1).all(|run| run.len() >= 2), "{runs:?}");
    }

    /// How many bars each stretch has: (the second it starts, its part, its bars).
    fn lengths(p: &TrackParts) -> Vec<(u32, Section, usize)> {
        p.bars.chunk_by(|a, b| a.1 == b.1).map(|r| (r[0].0 as u32, r[0].1, r.len())).collect()
    }

    /// What Is This Called, from the set of 24 December: Groove and Melodic
    /// swapped every two bars from 0:27 to 0:49, and the lights changed look
    /// with each: seven looks in ten seconds. The two short bars of light kick
    /// at 0:30 go with the breakdown either side of them (the music file has
    /// no kick to speak of from 0:27 to 0:36), and the two quiet ones at 0:43
    /// with the groove either side of them.
    #[test]
    fn a_groove_and_a_breakdown_do_not_swap_every_two_bars() {
        let (beats, levels) = measured(include_str!("../tests/fixtures/what-is-this-called-map.json"));
        let p = TrackParts::new(&beats, &levels).expect("parts");
        use Section::*;
        let within: Vec<_> = lengths(&p).into_iter().filter(|r| (18..58).contains(&r.0)).map(|r| (r.1, r.2)).collect();
        assert_eq!(within, [(Groove, 6), (Melodic, 6), (Groove, 10), (Melodic, 5)], "{:?}", lengths(&p));
        assert!(lengths(&p).iter().all(|r| !matches!(r.1, Groove | Melodic) || r.2 >= 3), "{:?}", lengths(&p));
        // Two bars with the kick thinned out lead from a groove into a drop, twice: those breaks stay.
        for s in [102, 142] {
            assert_eq!(p.at(s as f64), Some(BuildUp), "at {s} s: {:?}", lengths(&p));
        }
    }

    /// From the same set: a Build-up of two bars (three seconds) sat inside
    /// the drops of Awake Me, Up to No Good and Life Beyond Earth, and the
    /// lights left the drop and came back to it. A drop that rests for two
    /// bars is still the drop.
    #[test]
    fn two_bars_of_rest_between_two_drops_do_not_break_the_drop() {
        use Section::*;
        for (json, drops) in [
            (include_str!("../tests/fixtures/awake-me-map.json"), vec![(30, 40), (48, 58), (144, 164), (198, 212)]),
            (include_str!("../tests/fixtures/up-to-no-good-map.json"), vec![(27, 71), (96, 114)]),
            (include_str!("../tests/fixtures/life-beyond-earth-map.json"), vec![(34, 69), (143, 166), (181, 204)]),
        ] {
            let (beats, levels) = measured(json);
            let p = TrackParts::new(&beats, &levels).expect("parts");
            assert_eq!(drop_starts(&p).len(), drops.len(), "{:?}", lengths(&p));
            for (from, to) in drops {
                assert!((from + 1..to).all(|s| p.at(s as f64) == Some(Drop)), "{from} s to {to} s is one drop: {:?}", lengths(&p));
            }
            assert!(lengths(&p).windows(3).all(|w| !(w[0].1 == Drop && w[2].1 == Drop && w[1].2 <= 2)), "{:?}", lengths(&p));
        }
        // Four bars with the kick thinning out, at 0:42 of Awake Me, are a real break: they stay.
        let (beats, levels) = measured(include_str!("../tests/fixtures/awake-me-map.json"));
        let p = TrackParts::new(&beats, &levels).expect("parts");
        assert!(lengths(&p).iter().any(|r| (r.0, r.1, r.2) == (42, BuildUp, 4)), "{:?}", lengths(&p));
    }

    /// TNT's 2005 (its numbers): a groove runs right up to one bar with the
    /// kick out, and then the drop. That bar is the moment before the drop and
    /// stays a break, but a look for one bar (a second and a half) is a
    /// flicker: it takes the bar before it (a fill) along.
    #[test]
    fn a_single_bar_with_the_kick_out_before_a_drop_is_a_break_of_two() {
        use Section::*;
        let mut bars = vec![(0.7, 0.6, 0.9); 12];
        bars.push((0.64, 0.6, 0.88)); // bar 12: the fill
        bars.push((0.06, 0.04, 0.38)); // bar 13: nothing
        bars.extend([DROP; 15]);
        let p = made(&bars);
        assert_eq!((p.bars[11].1, p.bars[12].1, p.bars[13].1, p.bars[14].1), (Groove, BuildUp, BuildUp, Drop), "{:?}", lengths(&p));
        // A groove that runs straight into the drop has no break, and gets none.
        let mut bars = vec![(0.7, 0.6, 0.9); 12];
        bars.extend([DROP; 15]);
        let p = made(&bars);
        assert_eq!((p.bars[11].1, p.bars[12].1), (Groove, Drop));
    }

    /// Your Madre Is Loca (its numbers): one bar of the drop's tail rang on as
    /// a breakdown between the drop and the build-up after it. With no groove
    /// or breakdown beside it to join, it goes with the build-up.
    #[test]
    fn a_bar_or_two_between_a_drop_and_a_build_up_belong_to_the_build_up() {
        use Section::*;
        let mut bars = vec![DROP; 8];
        bars.push((0.17, 0.18, 0.66));
        bars.extend([(0.01, 0.06, 0.2); 8]);
        bars.extend([DROP; 8]);
        let p = made(&bars);
        assert_eq!(lengths(&p).iter().map(|r| (r.1, r.2)).collect::<Vec<_>>(), [(Drop, 8), (BuildUp, 9), (Drop, 8)]);
    }

    /// Up to No Good opens on sixteen bars that do nothing but climb: the
    /// highs from nothing to their fullest, a little more in every bar. It is
    /// one build-up, not half a breakdown. The same rise after the first drop
    /// starts out of that drop's tail, falling before it climbs, and keeps its
    /// eight bars.
    #[test]
    fn a_riser_of_sixteen_bars_is_a_build_up_all_the_way() {
        use Section::*;
        let (beats, levels) = measured(include_str!("../tests/fixtures/up-to-no-good-map.json"));
        let p = TrackParts::new(&beats, &levels).expect("parts");
        let builds: Vec<_> = lengths(&p).into_iter().filter(|r| r.1 == BuildUp).map(|r| (r.0, r.2)).collect();
        assert_eq!(builds, [(0, 16), (82, 8)], "{:?}", lengths(&p));
    }

    /// The other side of it: what stands before a build-up and does not climb
    /// stays what it is. Bella Ciao's kick thins out for thirteen bars before
    /// its second drop, but its level and highs stay where they were, and its
    /// DJ hears a groove there (1:41 to 1:50); Life Beyond Earth's grooves
    /// and Awake Me's likewise go on to the last eight bars.
    #[test]
    fn a_groove_or_a_breakdown_that_does_not_climb_is_not_a_build_up() {
        for json in [
            include_str!("../tests/fixtures/hardstyle-map.json"),
            include_str!("../tests/fixtures/hardstyle-map-2.json"),
            include_str!("../tests/fixtures/life-beyond-earth-map.json"),
            include_str!("../tests/fixtures/awake-me-map.json"),
            include_str!("../tests/fixtures/what-is-this-called-map.json"),
        ] {
            let (beats, levels) = measured(json);
            let p = TrackParts::new(&beats, &levels).expect("parts");
            assert!(lengths(&p).iter().all(|r| r.1 != Section::BuildUp || r.2 <= BUILD_BARS), "{:?}", lengths(&p));
        }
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
        // (Hats over a light kick: with no kick at all they would be a breakdown.)
        let hats = (0.4, 0.3, 0.8);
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

    /// From a recorded set (a hardstyle track through rekordbox's waveform):
    /// a drop in four-bar phrases, two bars of full bass and two with it
    /// eased to 0.6 of that. Where one of the eased bars came out a shade
    /// over the line the phrase was a drop; four bars on, with both a shade
    /// under, the very same phrase was a breakdown.
    #[test]
    fn a_drop_whose_bass_eases_for_a_bar_or_two_is_still_the_drop() {
        use Section::*;
        let eased = (1.0, 0.6, 0.9);
        let mut bars = vec![MELODY; 16];
        bars.extend([DROP, DROP, eased, eased, DROP, DROP, eased]); // bars 16 to 22
        bars.extend([MELODY; 8]); // a break, bars 23 to 30
        bars.extend([DROP; 8]); // bars 31 to 38
        bars.extend([(0.9, 0.6, 0.3); 8]); // the outro: the bass eased, and never back
        let p = made(&bars);
        let part = |bar: usize| p.bars[bar].1;
        assert_eq!((16..=22).map(part).collect::<Vec<_>>(), [Drop; 7], "through the eased bars, and the one that ends the phrase");
        assert_eq!((part(23), part(30)), (BuildUp, BuildUp));
        assert_eq!((part(31), part(38)), (Drop, Drop));
        assert_eq!(part(39), Drop, "one eased bar straight after is the drop's last");
        assert_eq!((part(40), part(46)), (Groove, Groove), "the bass never comes back: the outro, not the drop");
        // Eased for longer than half a phrase, the drop has ended. The kick is
        // still running over its bass, so it is a groove going on, not a
        // build-up (as Zombie's long groove before its first drop).
        let mut bars = vec![MELODY; 8];
        bars.extend([DROP; 8]);
        bars.extend([eased; 6]);
        bars.extend([DROP; 8]);
        let p = made(&bars);
        let part = |bar: usize| p.bars[bar].1;
        assert_eq!((part(15), part(16), part(17), part(21), part(22)), (Drop, Drop, Groove, Groove, Drop));
        // Eased bars with nothing full before them are no drop at all.
        let mut bars = vec![MELODY; 8];
        bars.extend([eased; 8]);
        bars.extend([MELODY; 8]);
        bars.extend([DROP; 8]);
        let p = made(&bars);
        assert!((8..16).all(|b| p.bars[b].1 == Groove), "{:?}", stretches(&p));
    }

    /// From a track measured from its file, with its DJ's marks: the last bar
    /// of a phrase eased, then one bar with the bass out, then the drop
    /// again. Two bars are not a part of their own: the drop runs through.
    #[test]
    fn an_eased_bar_and_a_one_bar_gap_do_not_break_a_drop() {
        use Section::*;
        let mut bars = vec![MELODY; 8];
        bars.extend([DROP; 8]);
        bars.push((1.1, 0.65, 0.7)); // bar 16: eased
        bars.push((0.9, 0.34, 1.0)); // bar 17: the bass out
        bars.extend([DROP; 8]);
        bars.extend([MELODY; 4]);
        let p = made(&bars);
        assert!((8..26).all(|b| p.bars[b].1 == Drop), "{:?}", stretches(&p));
        assert_eq!(drop_starts(&p).len(), 1);
        // Two bars with the bass right out are a rest in the drop (they were a
        // Build-up of three seconds, and flickered: `two_bars_of_rest_between_two_drops_do_not_break_the_drop`). Four are a break, and lead into the drop that follows.
        let with_out = |out: usize| {
            let mut bars = vec![MELODY; 8];
            bars.extend([DROP; 8]);
            bars.extend(vec![(0.4, 0.1, 0.6); out]);
            bars.extend([DROP; 8]);
            made(&bars)
        };
        let p = with_out(2);
        assert!((8..26).all(|b| p.bars[b].1 == Drop), "{:?}", stretches(&p));
        let p = with_out(4);
        assert_eq!((p.bars[15].1, p.bars[16].1, p.bars[19].1, p.bars[20].1), (Drop, BuildUp, BuildUp, Drop));
    }

    /// From a recorded set (measured from the file): a track's first drop had
    /// a bass so heavy that its last one, a hard kick over 0.66 of that bass
    /// and just as loud, showed as a groove for 40 seconds.
    #[test]
    fn a_second_drop_with_more_kick_and_less_bass_is_still_a_drop() {
        use Section::*;
        let bar = |kick: f32, bass: f32, high: f32, level: f32| [BeatLevels { kick, bass, mid: 0.5, high, level }; 4];
        let mut bars = vec![bar(0.05, 0.2, 0.2, 0.4); 16];
        bars.extend(vec![bar(0.1, 1.0, 0.3, 0.97); 16]);
        bars.extend(vec![bar(0.05, 0.2, 0.2, 0.4); 16]);
        bars.extend(vec![bar(1.0, 0.66, 0.5, 0.95); 16]); // bars 48 to 63
        bars.extend(vec![bar(1.0, 0.25, 0.7, 0.5); 16]); // a kick alone: groove
        let levels: Vec<BeatLevels> = bars.concat();
        let beats: Vec<(f64, u16)> = (0..levels.len()).map(|i| (i as f64 * 0.4, (i % 4 + 1) as u16)).collect();
        let p = TrackParts::new(&beats, &levels).unwrap();
        let part = |b: usize| p.bars[b].1;
        assert_eq!((part(16), part(31), part(48), part(63)), (Drop, Drop, Drop, Drop), "{:?}", stretches(&p));
        assert_eq!((part(47), part(70)), (BuildUp, Groove));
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

    /// Three drops as loud as each other: the later the bigger. One that is
    /// plainly fuller and longer is the biggest wherever it comes; and a track with one drop has it all.
    #[test]
    fn a_tracks_last_drop_is_its_biggest_unless_another_plainly_is() {
        assert_eq!(sizes(&[(16.0, 0.95), (16.0, 0.95), (16.0, 0.95)]), [0.4, 0.8, 1.0]);
        assert_eq!(sizes(&[(32.0, 0.98), (8.0, 0.85)]), [1.0, 0.8]);
        assert_eq!(sizes(&[(16.0, 0.9)]), [1.0]);
        assert!(sizes(&[]).is_empty());
    }

    #[test]
    fn how_long_a_part_has_been_going_is_counted_from_where_it_began() {
        use crate::sections::Section::{Drop, Groove};
        let p = TrackParts { bars: vec![(0.0, Groove), (2.0, Groove), (4.0, Drop), (6.0, Drop)], end_s: 8.0, drops: vec![DropSize { from_s: 4.0, to_s: 8.0, size: 1.0 }], ..Default::default() };
        assert_eq!((p.since_change(3.0), p.since_change(7.5), p.since_change(8.0)), (Some(3.0), Some(3.5), None));
        assert_eq!((p.drop_at(3.9), p.drop_at(4.0)), (None, Some(1.0)));
    }
}
