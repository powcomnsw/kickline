//! Two tracks at once: the one Kickline knows is playing taken out of what
//! is heard, and the one coming in under it recognised in what is left.
//!
//! The held track's file, place and speed are known, so how loud it should
//! be in every band at every moment is known too, but for the DJ's fader and
//! equaliser. Those are read off the sound: whatever else plays can only
//! add, so where the held track is what is heard, heard and file differ by
//! the same amount all over a stretch of bands, and that is its level. What
//! is louder than the held track can account for is something else, and only
//! there is the something else heard: the next track is compared with those
//! moments and bands alone ("cells"), and the rest are left out rather than
//! guessed at. (Wave against wave would cancel far more, but the DJ's
//! equaliser, filter, effects and pitch all change the wave.)
//!
//! This works on levels in dB with the loudness kept, which a sound print
//! (`soundprint::Print`, shapes alone) no longer has: hence a track's `Picture`.

use crate::soundprint::{Found, RATE, RIVAL_S};
use crate::spectrum::{spectrum_of, SPECTRUM_BANDS, SPECTRUM_DB_STEP, SPECTRUM_WINDOW};

/// Bands a picture is kept in: pairs of the spectrum picture's 64. (Four
/// seconds of what is left, 6 to 8 s into eight-second crossfades: the
/// likeliest wrong track came within 0.65 with 16 bands and 0.56 with 32,
/// the right one had 0.76 to 0.93 with both; 64 were no better than 32.)
pub const BANDS: usize = SPECTRUM_BANDS / 2;
/// A picture: how loud each band is, in the spectrum picture's own steps.
pub type Row = [u8; BANDS];
type Levels = [f32; BANDS];

/// A spectrum picture in `BANDS` bands.
pub fn row_of(picture: &[u8; SPECTRUM_BANDS]) -> Row {
    std::array::from_fn(|b| (picture[2 * b] as u16 + picture[2 * b + 1] as u16).div_ceil(2) as u8)
}

fn db(row: &Row) -> Levels {
    row.map(|v| v as f32 * SPECTRUM_DB_STEP)
}

/// 10 to the tenth of `db`, near enough for adding sounds up (within 0.05 dB) and quicker.
fn power(db: f32) -> f32 {
    2f32.powf(db * 0.332_192_8)
}

fn level(power: f32) -> f32 {
    10.0 * power.max(0.1).log10()
}

/// A track's spectrum pictures, `RATE` a second.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    rows: Vec<Row>,
    /// The place in the track the first one ends at.
    first_s: f32,
    /// Rows to one of the `RATE` a second (0 is 1): see `Picture::fine`.
    to_one: u8,
}

/// The steps (seconds) a place is looked for in (`Picture::place`).
const PLACE_STEP_S: f32 = 0.01;

/// Rows of a fine picture to one ordinary one: 100 a second.
const FINE: u8 = 4;

/// What a saved picture starts with.
const SAVED: &[u8; 4] = b"KPI1";

/// Pictures that make one of the rough ones a library is searched through first.
pub const ROUGH: usize = 3;

impl Picture {
    /// From spectrum pictures `RATE` a second, the first one ending `first_s` into the track.
    pub fn from_pictures(pictures: &[[u8; SPECTRUM_BANDS]], first_s: f32) -> Picture {
        Picture { rows: pictures.iter().map(row_of).collect(), first_s, to_one: 1 }
    }

    /// A track's picture four times as fine, from its sound (mono, `fs`
    /// samples a second), for taking it out of what is heard (`Left::of`).
    /// The music is heard at any moment between two ordinary pictures, 40 ms
    /// apart, and a kick rises 40 dB in less: heard halfway, 22 music files
    /// taken out of themselves left a fifth of the sound over as a rule and
    /// up to 0.46, as much as another track coming in; with
    /// this one, none of it at any moment. (Not to be searched through, nor kept on disk.)
    pub fn fine(samples: &[f32], fs: f32) -> Picture {
        let hop = fs as f64 / RATE as f64 / FINE as f64;
        let ends = (0..).map(|i| SPECTRUM_WINDOW + (i as f64 * hop).round() as usize).take_while(|end| *end <= samples.len());
        Picture { rows: ends.map(|end| row_of(&spectrum_of(&samples[end - SPECTRUM_WINDOW..end], fs))).collect(), first_s: SPECTRUM_WINDOW as f32 / fs, to_one: FINE }
    }

    /// Rows to an ordinary one.
    fn finer(&self) -> f32 {
        self.to_one.max(1) as f32
    }

    /// Where the track is by all of the sound, `heard` being its newest rows
    /// and `at` where it should be: the place at the newest row, and how alike
    /// they are there (up to 1). None at the edge of the search. (In sets of 25
    /// December this put tracks to a hundredth of a second, with or without a
    /// kick, where the place by the kicks came and went by three.)
    pub fn place(&self, heard: &[Row], at: Found) -> Option<(f32, f32)> {
        let n = heard.len();
        if n < 2 * AROUND || self.len() < 2 {
            return None;
        }
        let less_average = |v: Vec<Levels>| -> Vec<Levels> {
            let mean: Levels = std::array::from_fn(|b| v.iter().map(|r| r[b]).sum::<f32>() / n as f32);
            v.iter().map(|r| std::array::from_fn(|b| r[b] - mean[b])).collect()
        };
        let h = less_average(heard.iter().map(db).collect());
        let own = h.iter().flatten().map(|x| x * x).sum::<f32>();
        let alike = |d: i32, v: f32| {
            let end = self.row_at(at.end_s + d as f32 * PLACE_STEP_S);
            let f = less_average((0..n).map(|j| self.level_at(end - (n - 1 - j) as f32 * v * self.finer())).collect());
            let (both, file) = h.iter().flatten().zip(f.iter().flatten()).fold((0.0f32, 0.0f32), |(a, b), (x, y)| (a + x * y, b + y * y));
            both / (own * file).sqrt().max(1e-6)
        };
        const MOST: i32 = 8;
        // (Its speed first, roughly placed; then the place at that speed.)
        let speeds = [-0.03f32, -0.02, -0.01, 0.0, 0.01, 0.02, 0.03].map(|d| at.speed + d);
        let v = speeds.into_iter().map(|v| (v, (-MOST..=MOST).step_by(2).map(|d| alike(d, v)).fold(f32::MIN, f32::max))).max_by(|a, b| a.1.total_cmp(&b.1))?.0;
        let scores: Vec<f32> = (-MOST..=MOST).map(|d| alike(d, v)).collect();
        let (i, &score) = scores.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
        if i == 0 || i + 1 == scores.len() {
            return None;
        }
        let (a, c) = (scores[i - 1], scores[i + 1]);
        let bend = a - 2.0 * score + c;
        let between = if bend < 0.0 { 0.5 * (a - c) / bend } else { 0.0 };
        Some((at.end_s + ((i as i32 - MOST) as f32 + between) * PLACE_STEP_S, score))
    }

    /// As bytes, for keeping on disk (800 a second of music).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(8 + self.rows.len() * BANDS);
        out.extend_from_slice(SAVED);
        out.extend_from_slice(&self.first_s.to_le_bytes());
        out.extend(self.rows.iter().flatten());
        out
    }

    /// Read back from `to_bytes` (None: not one).
    pub fn from_bytes(bytes: &[u8]) -> Option<Picture> {
        let first_s = f32::from_le_bytes(bytes.get(4..8)?.try_into().ok()?);
        let values = bytes.get(8..)?;
        if bytes.get(..4)? != SAVED || values.len() % BANDS != 0 || !first_s.is_finite() {
            return None;
        }
        Some(Picture { rows: values.chunks_exact(BANDS).map(|r| r.try_into().unwrap()).collect(), first_s, to_one: 1 })
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// How loud each band is, `RATE` rows a second, and the place in the
    /// track (seconds) the first of them ends at: for drawing the track.
    pub fn rows(&self) -> (&[Row], f32) {
        (&self.rows, self.first_s)
    }

    /// The place in the track row `k`'s picture ends at, and the row (and part of one) at a place.
    fn end_s(&self, k: f32) -> f32 {
        self.first_s + k / RATE / self.finer()
    }

    fn row_at(&self, s: f32) -> f32 {
        (s - self.first_s) * RATE * self.finer()
    }

    /// Every three pictures as one, their power averaged (what is left of
    /// a sound once another is taken out adds up as power does): for a
    /// quick first search of many tracks.
    pub fn rough(&self) -> Rough {
        let one = |c: &[Row]| std::array::from_fn(|b| (level(c.iter().map(|r| power(r[b] as f32 * SPECTRUM_DB_STEP)).sum::<f32>() / ROUGH as f32) / SPECTRUM_DB_STEP).round() as u8);
        Rough(Picture { rows: self.rows.chunks_exact(ROUGH).map(one).collect(), first_s: self.first_s, to_one: 1 })
    }
}

/// A track's rough picture (`Picture::rough`): a third the size, kept in memory for every track.
#[derive(Clone, Debug, Default)]
pub struct Rough(Picture);

/// Rows of heard sound looked at together to find the held track's level: a second, half of it either side.
const AROUND: usize = 12;
/// Bands that share one level: a DJ's equaliser and filters move broad stretches.
const GROUP: usize = 4;
const GROUPS: usize = BANDS / GROUP;
/// The share of a stretch's cells that are taken to be the held track alone.
/// (Its level is where heard less file lies lowest, all but the odd one: the
/// other sound only adds. With 0.3 the level came out within 1 dB of the
/// track's own with another track over it up to its own loudness.)
const LEAST_SHARE: f32 = 0.3;
/// Those lowest cells lie together where they are the held track's (alone, 1
/// to 2 dB apart). When they are further apart (dB) than this, from the
/// lowest `FEWEST_SHARE` up, most of them are not: then the level is where
/// the lowest few lie. (A track that had stopped still seemed to play on, a
/// few dB down.) At the level it had when it last played alone, within
/// `AS_ALONE`, there is no doubt.
const TOGETHER: f32 = 3.0;
const AS_ALONE: f32 = 2.0;
const FEWEST_SHARE: f32 = 0.1;
/// See `Left::still_there`.
const STILL_DB: f32 = 1.5;
const STILL_SPREAD_DB: f32 = 2.0;
const STILL: usize = 3;
/// Louder than the held track by this much (dB) is something else: alone, a
/// track lies within 1 to 2 dB of its file (seven changes of track in the
/// set of 24 December 2026, 1 s at a time).
const LOUDER: f32 = 4.0;
/// Under this (dB over the quietest level shown) nothing is made out.
const FAINT: f32 = 10.0;
/// How much louder than when it last played alone the held track may be
/// taken to be: more is another track where the held one is quiet.
const LOUDER_THAN_ALONE: f32 = 4.0;
/// Bands under about 210 Hz: the kick and the bass, what a DJ swaps.
const LOW: usize = 10;

/// The seconds of what is left that are looked for: four find a track that
/// has only just come in (a window must lie inside the track, so one of ten
/// found nothing in its first ten seconds, and by then a crossfade was
/// over), ten one that shows only now and then under a loud track.
pub const WINDOWS_S: [f32; 2] = [4.0, 10.0];
/// The least alike what is left must be to a track, and by how much it must
/// beat every other track, and every other place in its own, at each of two
/// looks a second apart that agree on the place. (Made on 41 changes in
/// recorded sets and 137 blends made of 22 music files, a look a second: no
/// wrong track and no wrong place, with the track coming in left out of the
/// library or not. With a lead of 0.15 two wrong ones were named when the
/// right one was left out; with 0.1 over other places, a right one a phrase out.)
pub const SCORE: f32 = 0.4;
pub const LEAD: f32 = 0.2;
pub const OWN_LEAD: f32 = 0.15;
/// Or less, for a track within its first `OPENING_S` seconds.
pub const OPENING_S: f32 = 60.0;
pub const OPENING_LEAD: f32 = 0.12;
pub const OPENING_OWN_LEAD: f32 = 0.12;
/// Or it is the likeliest at `LIKELIEST_FOR` looks running, each time where the
/// look before leads, with these leads on average. (A track that opens with
/// a loop fits a beat out nearly as well: its own lead stayed under 0.1 for
/// half a minute, though it was first and in the same place every second.
/// In thirteen mixes made of the DJ's own tracks this named eight of the nine
/// that were named at all, three of them 17 to 60 s sooner; nothing wrong was, nor
/// with only two thirds of these leads.)
pub const LIKELIEST_FOR: usize = 3;
pub const LIKELIEST_LEAD: f32 = 0.15;
pub const LIKELIEST_OWN_LEAD: f32 = 0.05;
/// How far (seconds) the second look may be from where the first leads.
pub const IN_STEP_S: f32 = 0.15;
/// The least alike it may be where it leads to be followed on.
pub const FOLLOW: f32 = 0.3;
/// Something else is playing when this share of the newest two seconds is
/// more than the held track accounts for. (Alone, tracks in the recorded sets
/// left 0.08 as a rule; two seconds into a change it was 0.4.)
pub const SOMETHING: f32 = 0.12;
/// The lights go over to the next track when, over the newest second, its
/// bass is this much louder (dB) than the held track's: the moment a DJ
/// swaps the basses, or a crossfade passes its middle.
pub const OVER_DB: f32 = 3.0;
/// The held track's own bass is having a pause when, over the newest second,
/// its file has this much less of it (dB) than over the whole window: a
/// second without a kick handed the lights over ten seconds before the swap.
const PAUSE_DB: f32 = 8.0;
/// And it is back within these seconds: else the track is in its breakdown, or running out.
const BACK_IN_S: f32 = 3.0;
/// It must be bass, though: no more than this (dB) under everything
/// together, and the next track no more than `OVER_DB` quieter over all. (A
/// kick with its bass cut still thumps a little; under a breakdown that
/// alone took the lights over up to 20 s before the swap.)
const REAL_BASS_DB: f32 = 10.0;
/// Or, bass or none, all of it is this much louder than all of the held track.
/// (273 blends made of 22 music files, from when both are known: over 2 s
/// after the swap as a rule in blends of 16 and 32 bars and 1 s in ones of
/// 64, where the rule before, the newest four seconds fitting the new track
/// better, took 4, 4 and 3; early by over 3 s in 9 of 71 long ones, where it was in 13.)
const GONE_DB: f32 = 10.0;
/// Where the held track has no real bass by now, this much louder is enough.
const LOUDER_DB: f32 = 4.0;
/// Once the next track is known, the lights are its own as soon as the held
/// one goes down: by this much (dB). (Mixxx's own mixes keep the track before
/// at full until past the middle, and it was the louder one for 23 to 27 s of
/// 30. Playing alone, a track stays within half a dB of its level.)
const FADED_DB: f32 = 2.0;
/// Stretches of bands that are this near (dB) to each other say the same level.
const AGREE_DB: f32 = 1.0;

/// What is heard with the held track taken out.
#[derive(Clone, Debug)]
pub struct Left {
    /// How loud what is left is, and 1 where anything is made out (0: the
    /// held track covers it, or nothing plays there).
    rows: Vec<Levels>,
    clear: Vec<Levels>,
    heard: Vec<Levels>,
    held: Vec<Levels>,
    /// The held track's level in each stretch of bands over the newest second (dB against its file).
    pub level: [f32; GROUPS],
    /// How far apart (dB) the lowest cells of each stretch lie over the newest
    /// second (see `TOGETHER`): close together, they are the held track's.
    pub spread: [f32; GROUPS],
    /// Its bass has stopped for a moment in the track itself, by its file: that is no swap of the basses.
    pub pausing: bool,
    /// The held track's place at the newest row and its speed, finer than they were given.
    pub at: (f32, f32),
}

/// How loud each side is over the newest seconds (dB): the held track, and what is left without it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sides {
    pub held: f32,
    pub left: f32,
}

/// The rule for when the lights go over (see `OVER_DB`, `REAL_BASS_DB`, `LOUDER_DB` and `GONE_DB`).
fn belongs_to_the_next(bass: Sides, all: Sides) -> bool {
    let with_bass = bass.left >= bass.held + OVER_DB && bass.left >= all.held.max(all.left) - REAL_BASS_DB && all.left >= all.held - OVER_DB;
    // (No kick or bass in the held track either: nothing to wait for.)
    let without = bass.held < all.held - REAL_BASS_DB && all.left >= all.held + LOUDER_DB;
    with_bass || without || all.left >= all.held + GONE_DB
}

impl Left {
    /// Take `held`, at `at` (its place at the newest row, and speed), out of
    /// the rows `heard`. `alone`: its level when it last played alone, if known.
    pub fn of(heard: &[Row], held: &Picture, at: Found, alone: Option<f32>) -> Option<Left> {
        let n = heard.len();
        if n < 2 * AROUND || held.len() < 2 {
            return None;
        }
        let heard: Vec<Levels> = heard.iter().map(db).collect();
        let (file, at) = on_the_spot(&heard, held, at);
        let to_come: Vec<Levels> = (1..=(BACK_IN_S * RATE) as usize).map(|j| held.level_at(held.row_at(at.0) + j as f32 * at.1 * held.finer())).collect();
        let mut level = vec![[f32::NAN; GROUPS]; n];
        let mut apart: Vec<f32> = Vec::new();
        let mut spread = [f32::INFINITY; GROUPS];
        for g in 0..GROUPS {
            let bands = g * GROUP..(g + 1) * GROUP;
            let loudest: Levels = std::array::from_fn(|b| file.iter().map(|r| r[b]).fold(0.0, f32::max));
            let mut last = f32::NAN;
            for from in (0..n).step_by(5) {
                apart.clear();
                for t in from.saturating_sub(AROUND)..(from + AROUND + 1).min(n) {
                    apart.extend(bands.clone().filter(|&b| file[t][b] > FAINT + 10.0 && file[t][b] > loudest[b] - 25.0).map(|b| heard[t][b] - file[t][b]));
                }
                if apart.len() >= 2 * GROUP {
                    let k = (apart.len() as f32 * LEAST_SHARE) as usize;
                    let (lowest, own, _) = apart.select_nth_unstable_by(k, f32::total_cmp);
                    last = *own;
                    let few = *lowest.select_nth_unstable_by((k as f32 * FEWEST_SHARE / LEAST_SHARE) as usize, f32::total_cmp).1;
                    spread[g] = last - few;
                    if last - few > TOGETHER && alone.is_none_or(|a| (last - a).abs() > AS_ALONE) {
                        last = few;
                    }
                    if let Some(most) = alone {
                        last = last.min(most + LOUDER_THAN_ALONE);
                    }
                }
                level[from..(from + 5).min(n)].iter_mut().for_each(|l| l[g] = last);
            }
            // (Quiet at the start of the window: as it is when first made out; never made out: not there.)
            let first = level.iter().map(|l| l[g]).find(|v| !v.is_nan()).unwrap_or(-90.0);
            level.iter_mut().filter(|l| l[g].is_nan()).for_each(|l| l[g] = first);
        }
        let bass = |rows: &[Levels]| self::level(rows.iter().flat_map(|r| &r[..LOW]).map(|v| power(*v)).sum::<f32>() / rows.len() as f32);
        let least = bass(&file) - PAUSE_DB;
        let pausing = bass(&file[n - 2 * AROUND..]) < least && bass(&to_come) >= least;
        let held: Vec<Levels> = file.iter().zip(&level).map(|(f, l)| std::array::from_fn(|b| f[b] + l[b / GROUP])).collect();
        let clear: Vec<Levels> = heard.iter().zip(&held).map(|(h, p)| std::array::from_fn(|b| (h[b] > p[b] + LOUDER && h[b] > FAINT) as u8 as f32)).collect();
        let rows = heard.iter().zip(&held).map(|(h, p)| std::array::from_fn(|b| self::level(power(h[b]) - power(p[b])))).collect();
        Some(Left { rows, clear, heard, held, level: level[n - 1], spread, pausing, at })
    }

    /// Whether the held track can still be made out under whatever else plays:
    /// in some stretches of bands the lowest cells lie close together, just at
    /// the level it had when it last played `alone`. (In two mixes of 32 bars,
    /// a look a second: three to six stretches of the eight while it was up,
    /// none or one from when it was faded down or its bass was gone.)
    pub fn still_there(&self, alone: f32) -> bool {
        self.level.iter().zip(&self.spread).filter(|(l, s)| (*l - alone).abs() <= STILL_DB && **s <= STILL_SPREAD_DB).count() >= STILL
    }

    /// The share of the newest `n` rows' cells where something else is heard (of those with any sound).
    pub fn share(&self, n: usize) -> f32 {
        let from = self.heard.len().saturating_sub(n);
        let sound = self.heard[from..].iter().flatten().filter(|v| **v > FAINT).count();
        self.clear[from..].iter().flatten().sum::<f32>() / sound.max(1) as f32
    }

    /// How loud each side is over the newest `n` rows, in the bass alone or in every band.
    pub fn sides(&self, n: usize, bass: bool) -> Sides {
        let bands = if bass { LOW } else { BANDS };
        let from = self.heard.len().saturating_sub(n);
        let (mut held, mut left) = (0.0, 0.0);
        for t in from..self.heard.len() {
            for b in 0..bands {
                let all = power(self.heard[t][b]);
                let own = power(self.held[t][b]).min(all);
                held += own;
                left += (all - own) * self.clear[t][b];
            }
        }
        Sides { held: self::level(held / (self.heard.len() - from) as f32), left: self::level(left / (self.heard.len() - from) as f32) }
    }

    /// Whether the lights belong to what is left now, not to the held track (see `OVER_DB`).
    pub fn has_taken_over(&self) -> bool {
        let second = RATE as usize;
        !self.pausing && belongs_to_the_next(self.sides(second, true), self.sides(second, false))
    }

    /// The held track's level (dB against its file), when most stretches of
    /// bands say the same: it is made out clearly, whatever else plays.
    pub fn level_heard(&self) -> Option<f32> {
        let mut levels = self.level;
        levels.sort_by(f32::total_cmp);
        let middle = levels[GROUPS / 2];
        (levels.iter().filter(|l| (*l - middle).abs() <= AGREE_DB).count() > GROUPS / 2).then_some(middle)
    }

    /// Whether the held track is being faded out: down by `FADED_DB` from its
    /// level when it played `alone`, in the middle one of its stretches. (Only
    /// its bass cut, it isn't: the other stretches stay up.)
    pub fn is_fading(&self, alone: f32) -> bool {
        let mut levels = self.level;
        levels.sort_by(f32::total_cmp);
        levels[GROUPS / 2] <= alone - FADED_DB
    }

    /// Whether the held track is too quiet by now to matter under what is left.
    pub fn is_drowned(&self) -> bool {
        let all = self.sides(RATE as usize, false);
        all.left >= all.held + GONE_DB
    }

    /// The newest `n` rows, as they are searched for.
    fn newest(&self, n: usize) -> Cells {
        let from = self.rows.len().saturating_sub(n);
        Cells { rows: self.rows[from..].to_vec(), clear: self.clear[from..].to_vec(), slack: 1000.0 }
    }

    /// The same in threes, the newest three (less `skip` rows) last.
    fn newest_rough(&self, n: usize, skip: usize) -> Cells {
        let to = self.rows.len() - skip;
        let from = to.saturating_sub(n / ROUGH * ROUGH);
        let mut out = Cells { rows: Vec::new(), clear: Vec::new(), slack: 400.0 };
        for k in (from..=to - ROUGH).step_by(ROUGH) {
            let mean = |v: &[Levels], b: usize| v[k..k + ROUGH].iter().map(|r| power(r[b])).sum::<f32>() / ROUGH as f32;
            let all: Levels = std::array::from_fn(|b| mean(&self.heard, b));
            let rest: Levels = std::array::from_fn(|b| (all[b] - mean(&self.held, b)).max(0.0));
            out.rows.push(rest.map(level));
            out.clear.push(std::array::from_fn(|b| (rest[b] > 0.5 * all[b] && level(all[b]) > FAINT) as u8 as f32));
        }
        out
    }
}

/// The held track's file as it lies under `heard`, to a quarter of a row and
/// a few thousandths of speed: a found place is to the row, and a kick
/// rises 40 dB in one.
fn on_the_spot(heard: &[Levels], held: &Picture, at: Found) -> (Vec<Levels>, (f32, f32)) {
    let n = heard.len();
    let less_average = |v: &[Levels]| -> Vec<Levels> {
        let mean: Levels = std::array::from_fn(|b| v.iter().map(|r| r[b]).sum::<f32>() / n as f32);
        v.iter().map(|r| std::array::from_fn(|b| r[b] - mean[b])).collect()
    };
    let alike = |a: &[Levels], b: &[Levels]| a.iter().flatten().zip(b.iter().flatten()).map(|(x, y)| x * y).sum::<f32>();
    let h = less_average(heard);
    let read = |by: f32, speed: f32| -> Vec<Levels> {
        let end = held.row_at(at.end_s) + by * held.finer();
        (0..n).map(|j| held.level_at(end - (n - 1 - j) as f32 * speed * held.finer())).collect()
    };
    let mut best = (f32::NEG_INFINITY, 0.0, at.speed);
    for ds in [-0.004, -0.002, 0.0, 0.002, 0.004] {
        for d in -4..=4 {
            let f = less_average(&read(d as f32 * 0.25, at.speed + ds));
            let fit = alike(&h, &f) / alike(&f, &f).sqrt().max(1e-6);
            if fit > best.0 {
                best = (fit, d as f32 * 0.25, at.speed + ds);
            }
        }
    }
    let file = read(best.1, best.2);
    let place = (at.end_s + best.1 / RATE, best.2);
    // Played faster it sounds higher (no key lock): each band is what lay a little lower in the file.
    let up = best.2.log2() / ((crate::spectrum::SPECTRUM_HZ.1 / crate::spectrum::SPECTRUM_HZ.0).log2() / BANDS as f32);
    let higher: Vec<Levels> = file
        .iter()
        .map(|r| {
            std::array::from_fn(|b| {
                let x = (b as f32 - up).clamp(0.0, (BANDS - 1) as f32);
                let i = (x as usize).min(BANDS - 2);
                r[i] + (r[i + 1] - r[i]) * (x - i as f32)
            })
        })
        .collect();
    if up.abs() < 0.05 {
        return (file, place);
    }
    // (With key lock it does not: whichever fits.)
    let fit = |f: &[Levels]| {
        let f = less_average(f);
        alike(&h, &f) / alike(&f, &f).sqrt().max(1e-6)
    };
    (if fit(&higher) > fit(&file) { higher } else { file }, place)
}

impl Picture {
    /// The levels at row `x`, between two rows (silence before the track and after it).
    fn level_at(&self, x: f32) -> Levels {
        if x < 0.0 || x > (self.rows.len() - 1) as f32 {
            return [0.0; BANDS];
        }
        let i = (x as usize).min(self.rows.len() - 2);
        let a = x - i as f32;
        std::array::from_fn(|b| (self.rows[i][b] as f32 * (1.0 - a) + self.rows[i + 1][b] as f32 * a) * SPECTRUM_DB_STEP)
    }
}

/// Cells to look for in a track.
struct Cells {
    rows: Vec<Levels>,
    clear: Vec<Levels>,
    /// Added to both sides' energy (dB squared): a handful of cells that
    /// happen to rise and fall together are no likeness.
    slack: f32,
}

/// `Cells` as they lie in a track played at one speed: for each row with
/// anything clear in it, how far it is from the first, how clear and how loud.
struct Laid {
    rows: usize,
    cells: Vec<(usize, Levels, Levels)>,
    clear: Levels,
    energy: f32,
    slack: f32,
}

impl Cells {
    fn laid(&self, speed: f32) -> Laid {
        let n = self.rows.len();
        let m = ((n - 1) as f32 * speed) as usize + 1;
        let mut cells: Vec<(usize, Levels, Levels)> = Vec::with_capacity(m);
        // (Counted back from the newest row: that is the place that is asked for.)
        for j in 0..m {
            let x = ((n - 1) as f32 - (m - 1 - j) as f32 / speed).max(0.0);
            let i = (x as usize).min(n - 2);
            let a = x - i as f32;
            let w: Levels = std::array::from_fn(|b| self.clear[i][b] * (1.0 - a) + self.clear[i + 1][b] * a);
            if w.iter().all(|v| *v == 0.0) {
                continue;
            }
            let x: Levels = std::array::from_fn(|b| (self.rows[i][b] * self.clear[i][b] * (1.0 - a) + self.rows[i + 1][b] * self.clear[i + 1][b] * a) / w[b].max(1e-6));
            cells.push((j, w, x));
        }
        // Each band less its own average over its cells: how the track is equalised is not known.
        let clear: Levels = std::array::from_fn(|b| cells.iter().map(|c| c.1[b]).sum::<f32>());
        let mean: Levels = std::array::from_fn(|b| cells.iter().map(|c| c.1[b] * c.2[b]).sum::<f32>() / clear[b].max(1e-6));
        let mut energy = 0.0;
        for (_, w, x) in cells.iter_mut() {
            for b in 0..BANDS {
                let v = x[b] - mean[b];
                energy += w[b] * v * v;
                x[b] = w[b] * v;
            }
        }
        Laid { rows: m, cells, clear, energy, slack: self.slack }
    }
}

impl Laid {
    /// How alike the cells and the track are with the first row at `o` (-1 to 1).
    fn alike(&self, track: &[Levels], o: usize) -> f32 {
        let (mut both, mut sum, mut squares) = ([0.0f32; BANDS], [0.0f32; BANDS], [0.0f32; BANDS]);
        for (j, w, x) in &self.cells {
            let y = &track[o + j];
            for b in 0..BANDS {
                let wy = w[b] * y[b];
                both[b] += x[b] * y[b];
                sum[b] += wy;
                squares[b] += wy * y[b];
            }
        }
        let theirs: f32 = (0..BANDS).map(|b| squares[b] - sum[b] * sum[b] / self.clear[b].max(1e-3)).sum();
        both.iter().sum::<f32>() / ((self.energy + self.slack) * (theirs.max(0.0) + self.slack)).sqrt()
    }

    /// The best place in the track (its last row), of the last rows `from` to `to`.
    fn best(&self, track: &[Levels], from: usize, to: usize, mut each: impl FnMut(usize, f32)) -> Option<(usize, f32)> {
        let (lo, hi) = ((from + 1).max(self.rows) - 1, to.min(track.len().checked_sub(1)?));
        let mut best: Option<(usize, f32)> = None;
        for last in lo..=hi {
            let s = self.alike(track, last + 1 - self.rows);
            each(last, s);
            if best.is_none_or(|b| s > b.1) {
                best = Some((last, s));
            }
        }
        best
    }
}

/// What is left of the newest `n` rows, ready to be looked for in many
/// tracks' rough pictures at one of a few speeds.
pub struct Search {
    /// The three ways the newest rows fall into threes.
    ways: [Cells; ROUGH],
}

impl Left {
    /// Ready the newest `n` rows for `Search::rough` (None: hardly anything is left of them).
    pub fn search(&self, n: usize) -> Option<Search> {
        let cells = self.newest(n);
        // (About one row's worth of cells in every second is the least that says anything.)
        (cells.clear.iter().flatten().sum::<f32>() >= (BANDS * n) as f32 / RATE && self.rows.len() >= n && n >= 3 * ROUGH).then(|| Search { ways: std::array::from_fn(|skip| self.newest_rough(n, skip)) })
    }

    /// Where the newest `n` rows are in a track: near a place (seconds, and
    /// how far off), or anywhere in it.
    pub fn find(&self, n: usize, track: &Picture, speeds: &[f32], near: Option<(f32, f32)>) -> Option<Found> {
        let cells = self.newest(n);
        let track_db: Vec<Levels> = track.rows.iter().map(db).collect();
        let (from, to) = match near {
            Some((at, off)) => (track.row_at(at - off).max(0.0) as usize, track.row_at(at + off).max(0.0).ceil() as usize),
            None => (0, track.len()),
        };
        let mut by_row = vec![0.0f32; track.len()];
        let mut best: Option<Found> = None;
        for &speed in speeds {
            if let Some((row, score)) = cells.laid(speed).best(&track_db, from, to, |k, s| by_row[k] = by_row[k].max(s)) {
                if best.is_none_or(|b| score > b.score) {
                    best = Some(Found { end_s: track.end_s(row as f32), speed, score, rival: 0.0 });
                }
            }
        }
        let mut best = best?;
        let at = track.row_at(best.end_s).round() as usize;
        let apart = (RIVAL_S * RATE) as usize;
        best.rival = by_row.iter().enumerate().filter(|(k, _)| k.abs_diff(at) >= apart).map(|(_, v)| *v).fold(0.0, f32::max);
        Some(best)
    }
}

/// The track that stands out of those found in what is left, if one does (see `SCORE`).
pub fn stands_out(found: &[(String, Found)]) -> Option<&(String, Found)> {
    let best = found.iter().max_by(|a, b| a.1.score.total_cmp(&b.1.score))?;
    // (The same recording twice in a library is found at one place in both: no other track.)
    let same = |f: &Found| (f.end_s - best.1.end_s).abs() < 0.5 && (f.speed - best.1.speed).abs() < 0.015;
    let next = found.iter().filter(|(id, f)| *id != best.0 && !same(f)).map(|(_, f)| f.score).fold(0.0, f32::max);
    (best.1.score >= SCORE && best.1.score - next >= LEAD && best.1.score - best.1.rival >= OWN_LEAD).then_some(best)
}

/// The track that is likeliest and in its opening, at about its own speed:
/// where a track coming in is, so it needs less of a lead (`OPENING_LEAD`).
pub fn is_coming_in(found: &[(String, Found)]) -> Option<&(String, Found)> {
    let best = found.iter().max_by(|a, b| a.1.score.total_cmp(&b.1.score))?;
    let next = found.iter().filter(|(id, _)| *id != best.0).map(|(_, f)| f.score).fold(0.0, f32::max);
    let f = best.1;
    let opening = f.end_s <= OPENING_S && (f.speed - 1.0).abs() <= 0.045;
    (opening && f.score >= SCORE && f.score - next >= OPENING_LEAD && f.score - f.rival >= OPENING_OWN_LEAD).then_some(best)
}

/// Whether a track with these leads at looks running (over every other track
/// and over every other place in its own) is the one coming in: see `LIKELIEST_FOR`.
pub fn likeliest_long_enough(leads: &[(f32, f32)]) -> bool {
    let n = leads.len().max(1) as f32;
    leads.len() >= LIKELIEST_FOR && leads.iter().map(|l| l.0).sum::<f32>() / n >= LIKELIEST_LEAD && leads.iter().map(|l| l.1).sum::<f32>() / n >= LIKELIEST_OWN_LEAD
}

impl Search {
    /// The best place in a track's rough picture (`Picture::rough`), with
    /// the newest rows in threes one way; or, `well`, all three ways.
    pub fn rough(&self, of: &Rough, speeds: &[f32], well: bool) -> Option<Found> {
        self.rough_to(of, speeds, well, f32::INFINITY)
    }

    /// The same, for a place no later than `to_s` in the track.
    pub fn rough_to(&self, of: &Rough, speeds: &[f32], well: bool, to_s: f32) -> Option<Found> {
        let rows = ((to_s - of.0.first_s).max(0.0) * RATE / ROUGH as f32) as usize;
        let track: Vec<Levels> = of.0.rows.iter().take(rows).map(db).collect();
        let mut best: Option<Found> = None;
        for (skip, cells) in self.ways.iter().enumerate().take(if well { ROUGH } else { 1 }) {
            for &speed in speeds {
                if let Some((row, score)) = cells.laid(speed).best(&track, 0, track.len(), |_, _| {}) {
                    if best.is_none_or(|b| score > b.score) {
                        let k = (row * ROUGH + ROUGH - 1) as f32 + skip as f32 * speed;
                        best = Some(Found { end_s: of.0.first_s + k / RATE, speed, score, rival: 0.0 });
                    }
                }
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Pic = [u8; SPECTRUM_BANDS];

    /// Pictures of made-up music: every band wanders, and things come in at odd moments.
    fn music(seed: u64, n: usize) -> Vec<Pic> {
        let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = move || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 40) as f32 / (1u64 << 24) as f32
        };
        let mut level = [120.0f32; SPECTRUM_BANDS];
        (0..n)
            .map(|_| {
                std::array::from_fn(|b| {
                    level[b] = (level[b] * 0.9 + 12.0 + if next() < 0.08 { 60.0 * next() } else { 0.0 }).clamp(0.0, 255.0);
                    level[b] as u8
                })
            })
            .collect()
    }

    /// Two sounds at once: at each moment and band their levels (in a picture's steps), their power added.
    fn both(n: usize, a: impl Fn(usize, usize) -> f32, b: impl Fn(usize, usize) -> f32) -> Vec<Row> {
        let sum = |a: f32, b: f32| level(power(a * SPECTRUM_DB_STEP) + power(b * SPECTRUM_DB_STEP)) / SPECTRUM_DB_STEP;
        (0..n).map(|i| row_of(&std::array::from_fn(|k| sum(a(i, k), b(i, k)).clamp(0.0, 255.0) as u8))).collect()
    }

    fn at(row: usize) -> Found {
        Found { end_s: row as f32 / RATE, speed: 1.0, score: 1.0, rival: 0.0 }
    }

    /// The point of it all: a track 8 dB under another is found, and to the
    /// place; and a track that isn't playing is not.
    #[test]
    fn the_track_under_a_louder_one_is_found_in_what_is_left() {
        let (a, b, c) = (music(1, 1500), music(2, 1500), music(3, 1500));
        let [pa, pb, pc] = [&a, &b, &c].map(|m| Picture::from_pictures(m, 0.0));
        let heard = both(250, |i, k| a[600 + i][k] as f32, |i, k| b[200 + i][k] as f32 - 21.0);
        let left = Left::of(&heard, &pa, at(849), Some(0.0)).unwrap();
        for n in [100, 250] {
            let f = left.find(n, &pb, &[0.99, 1.0, 1.01], None).unwrap();
            assert!((f.end_s - 449.0 / RATE).abs() < 0.05 && f.score > SCORE && f.score - f.rival > OWN_LEAD, "{n} rows: {f:?}");
            assert!(left.find(n, &pc, &[1.0], None).unwrap().score < f.score - LEAD, "{n} rows");
            // The quick search finds the same place, a little more roughly.
            let rough = left.search(n).unwrap().rough(&pb.rough(), &[1.0], true).unwrap();
            assert!((rough.end_s - f.end_s).abs() < 0.1, "{rough:?} for {f:?}");
        }
    }

    /// From the recorded sets: a track alone lies within a couple of dB of
    /// its file, whatever the fader and the equaliser do to it, and leaves
    /// hardly anything: nothing to look for.
    #[test]
    fn a_track_alone_leaves_hardly_anything_however_it_is_equalised() {
        let a = music(4, 1500);
        let pa = Picture::from_pictures(&a, 0.0);
        // 9 dB down, and its bass another 20 dB down from the middle on.
        let heard = both(250, |i, k| a[700 + i][k] as f32 - 24.0 - if i > 125 && k < 16 { 53.0 } else { 0.0 }, |_, _| 0.0);
        let left = Left::of(&heard, &pa, at(949), None).unwrap();
        assert!(left.share(50) < SOMETHING, "{}", left.share(50));
        assert!((left.level[6] + 9.0).abs() < 1.5 && (left.level[0] + 29.0).abs() < 2.5, "{:?}", left.level);
        assert!(!left.has_taken_over());
    }

    /// From a mix made of two of the DJ's tracks: the first one's own kick
    /// stopped for a second while the next came in over it without its bass,
    /// and the lights went over ten seconds before the basses were swapped.
    #[test]
    fn a_moment_without_a_kick_is_no_takeover() {
        let mut a = music(8, 1500);
        for (i, p) in a.iter_mut().enumerate() {
            p[..20].iter_mut().for_each(|v| *v = if (822..850).contains(&i) { 40 } else { v.saturating_add(60) });
        }
        let b = music(9, 1500);
        let pa = Picture::from_pictures(&a, 0.0);
        let heard = both(250, |i, k| a[600 + i][k] as f32, |i, k| b[i][k] as f32 + if k < 8 { 0.0 } else { 20.0 });
        let left = Left::of(&heard, &pa, at(849), Some(0.0)).unwrap();
        let (bass, all) = (left.sides(25, true), left.sides(25, false));
        assert!(bass.left > bass.held + OVER_DB && all.left > all.held, "what is left is louder just then: {bass:?} {all:?}");
        assert!(left.pausing && !left.has_taken_over());
        // Where the track itself has its kick, and another's is heard instead, it is.
        a.iter_mut().skip(820).for_each(|p| p[..20].iter_mut().for_each(|v| *v = 230));
        let pa = Picture::from_pictures(&a, 0.0);
        let heard = both(250, |i, k| if k < 20 && i > 200 { 0.0 } else { a[600 + i][k] as f32 }, |i, k| b[i][k] as f32 + if k < 20 { 60.0 } else { 20.0 });
        let left = Left::of(&heard, &pa, at(849), Some(0.0)).unwrap();
        assert!(!left.pausing && left.has_taken_over(), "{} {:?} {:?}", left.pausing, left.sides(25, true), left.sides(25, false));
    }

    /// From the recorded sets: a track that runs out has no kick either, and
    /// for up to nine seconds the lights stayed with one that had ended.
    /// In a pause the kick comes back, and the file says so.
    #[test]
    fn a_track_that_runs_out_is_not_pausing() {
        let mut a = music(8, 1500);
        for (i, p) in a.iter_mut().enumerate() {
            p[..20].iter_mut().for_each(|v| *v = if i >= 822 { 40 } else { v.saturating_add(60) });
        }
        let b = music(9, 1500);
        let heard = both(250, |i, k| a[600 + i][k] as f32, |i, k| b[i][k] as f32 + if k < 8 { 0.0 } else { 20.0 });
        for rows in [1500, 850] {
            // (Its last part has no kick; and its file ends.)
            let left = Left::of(&heard, &Picture::from_pictures(&a[..rows], 0.0), at(849), Some(0.0)).unwrap();
            assert!(!left.pausing && left.has_taken_over(), "{rows} rows");
        }
    }

    /// Kicks last less than the 40 ms between two pictures. Heard halfway
    /// between, a track taken out of itself with the ordinary picture leaves
    /// something that isn't there; with the fine one, nothing.
    #[test]
    fn heard_between_two_pictures_a_track_still_leaves_nothing_of_itself() {
        let fs = 48_000.0f32;
        let kicks: Vec<f32> = (0..(20.0 * fs) as usize)
            .map(|i| {
                let t = (i as f32 / fs) % 0.4;
                (std::f32::consts::TAU * 55.0 * t).sin() * (-t * 30.0).exp() + 0.2 * (i as f32 * 12.9898).sin() * (-t * 90.0).exp()
            })
            .collect();
        let (rows, first_s) = crate::soundprint::pictures_of(&kicks, fs);
        let off = (0.02 * fs) as usize;
        let (later, _) = crate::soundprint::pictures_of(&kicks[off..], fs);
        let heard: Vec<Row> = later[150..400].iter().map(row_of).collect();
        let there = Found { end_s: first_s + 399.0 / RATE + 0.02, speed: 1.0, score: 1.0, rival: 0.0 };
        let left = |p: &Picture| Left::of(&heard, p, there, None).unwrap().share(50);
        let (coarse, fine) = (left(&Picture::from_pictures(&rows, first_s)), left(&Picture::fine(&kicks, fs)));
        assert!(coarse > SOMETHING && fine < 0.02, "{coarse} and {fine}");
    }

    /// A track that has stopped is not taken to play on under what plays now.
    #[test]
    fn a_track_that_has_stopped_is_not_heard_in_the_next_one() {
        let (a, b) = (music(5, 1500), music(6, 1500));
        let pa = Picture::from_pictures(&a, 0.0);
        let heard = both(250, |i, k| if i < 100 { a[700 + i][k] as f32 } else { 0.0 }, |i, k| if i < 100 { 0.0 } else { b[i][k] as f32 });
        let left = Left::of(&heard, &pa, at(949), Some(0.0)).unwrap();
        assert!(left.share(50) > 0.6, "{}", left.share(50));
        assert!(left.has_taken_over());
    }

    /// The bass swap: whichever track has the bass has the lights, though
    /// the other still plays on above it as loud as before.
    #[test]
    fn the_lights_belong_to_the_track_with_the_bass() {
        // (Bass is the loudest part of hard dance, by far.)
        let loud_bass = |m: Vec<Pic>| -> Vec<Pic> { m.into_iter().map(|p| std::array::from_fn(|k| if k < 20 { p[k].saturating_add(50) } else { p[k] })).collect() };
        let (a, b) = (loud_bass(music(7, 1500)), loud_bass(music(8, 1500)));
        let pa = Picture::from_pictures(&a, 0.0);
        let cut = |yes: bool, k: usize| if yes && k < 20 { 90.0 } else { 0.0 };
        for swapped in [false, true] {
            let heard = both(250, |i, k| a[600 + i][k] as f32 - cut(swapped, k), |i, k| b[300 + i][k] as f32 - cut(!swapped, k));
            let left = Left::of(&heard, &pa, at(849), Some(0.0)).unwrap();
            assert_eq!(left.has_taken_over(), swapped, "bass {:?}, all {:?}", left.sides(25, true), left.sides(25, false));
        }
    }

    /// Played 6% faster without key lock a track sounds a third of a band
    /// higher too: it is taken out as well as one played 1% faster, and its
    /// place and speed are found.
    #[test]
    fn a_track_played_faster_is_taken_out_too() {
        let fs = 48_000.0;
        let mut seed = 77u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 40) as f32 / (1u64 << 24) as f32
        };
        // Bursts of a tone at uneven times over noise, which like music has something in every band.
        let mut song = vec![0.0f32; 40 * 48_000];
        let mut t = 0;
        while t < song.len() {
            let (hz, gain) = (60.0 * 150f32.powf(next()), 0.1 + 0.4 * next());
            for i in 0..5000.min(song.len() - t) {
                let s = i as f32 / fs;
                song[t + i] += gain * (0.3 * (2.0 * std::f32::consts::PI * hz * s).sin() + 2.0 * (next() - 0.5)) * (-s * 25.0).exp();
            }
            t += (fs * (0.05 + 0.15 * next())) as usize;
        }
        let left_at = |sp: f64| {
            let fast: Vec<f32> = (0..(song.len() as f32 / sp as f32) as usize - 1).map(|i| (i as f64 * sp, i)).map(|(x, _)| song[x as usize] * (1.0 - x.fract() as f32) + song[x as usize + 1] * x.fract() as f32).collect();
            let (file, first) = crate::soundprint::pictures_of(&song, fs);
            let (heard, _) = crate::soundprint::pictures_of(&fast, fs);
            let file = Picture::from_pictures(&file, first);
            let rows: Vec<Row> = heard[400..650].iter().map(row_of).collect();
            let place = (first + 649.0 / RATE) * sp as f32;
            let left = Left::of(&rows, &file, Found { end_s: place, speed: sp as f32, score: 1.0, rival: 0.0 }, None).unwrap();
            assert!((left.at.0 - place).abs() < 0.03 && (left.at.1 - sp as f32).abs() < 0.003, "{:?} for {place} at {sp}", left.at);
            left.share(50)
        };
        // (Bursts this short fall between two pictures at any speed but the file's own, and leave a third.)
        let (little, much) = (left_at(1.01), left_at(1.06));
        assert!(much < little + 0.1, "{much} left at 6%, {little} at 1%");
    }

    /// Where a track coming in is: in its opening, at about its own speed.
    /// Seen there, a smaller lead will do (Hard Beat led by 0.16, 16 s into a
    /// mix of 26 December); the same lead further in, or at another speed, is
    /// what any two tracks alike have.
    #[test]
    fn a_track_in_its_opening_needs_less_of_a_lead() {
        let f = |end_s: f32, speed: f32, score: f32, rival: f32| Found { end_s, speed, score, rival };
        let named = |best: Found| is_coming_in(&[("a".into(), best), ("b".into(), f(90.0, 1.0, 0.34, 0.3))]).map(|b| b.0.clone());
        assert_eq!(named(f(16.0, 1.0, 0.5, 0.33)).as_deref(), Some("a"));
        assert_eq!(named(f(116.0, 1.0, 0.5, 0.33)), None, "well into it");
        assert_eq!(named(f(16.0, 0.92, 0.5, 0.33)), None, "far from its own speed");
        assert_eq!(named(f(16.0, 1.0, 0.5, 0.42)), None, "as likely elsewhere in it");
        assert_eq!(named(f(16.0, 1.0, 0.43, 0.3)), None, "no lead to speak of");
    }

    /// A mix out of a quiet ending, 26 December: neither track had a kick, the
    /// new one was six decibels the louder, and the lights waited for ten.
    /// While the old one has its bass, that is worth waiting for.
    #[test]
    fn with_no_bass_in_either_the_louder_track_has_the_lights() {
        let s = |held: f32, left: f32| Sides { held, left };
        assert!(belongs_to_the_next(s(42.0, 40.0), s(62.0, 68.0)));
        assert!(!belongs_to_the_next(s(42.0, 40.0), s(65.0, 68.0)), "hardly louder");
        assert!(!belongs_to_the_next(s(61.0, 40.0), s(62.0, 68.0)), "the old one has the bass");
        assert!(belongs_to_the_next(s(61.0, 65.0), s(64.0, 66.0)), "the basses are swapped");
    }

    /// Mixxx keeps the old track at full past the middle of a mix, then fades
    /// it: that is when it goes. A DJ who only cuts its bass isn't fading it.
    #[test]
    fn a_track_faded_down_is_fading_and_one_without_its_bass_is_not() {
        let file = music(3, 600);
        let picture = Picture::from_pictures(&file, 0.0);
        let at = Found { end_s: 600.0 / RATE, speed: 1.0, score: 0.8, rival: 0.2 };
        let heard = |by: &dyn Fn(usize) -> f32| -> Left {
            let rows: Vec<Row> = file[350..].iter().map(|p| row_of(&std::array::from_fn(|b| (p[b] as f32 + by(b) / SPECTRUM_DB_STEP).max(0.0) as u8))).collect();
            Left::of(&rows, &picture, at, None).unwrap()
        };
        let alone = heard(&|_| 0.0).level_heard().expect("all of it at one level");
        assert!(alone.abs() < 0.6, "{alone}");
        assert!(!heard(&|_| 0.0).is_fading(alone) && !heard(&|_| -1.0).is_fading(alone));
        assert!(heard(&|_| -3.5).is_fading(alone));
        assert!(!heard(&|b| if b < 16 { -30.0 } else { 0.0 }).is_fading(alone), "its bass cut");
    }

    /// The same recording twice in a library is no other track; one as alike is.
    #[test]
    fn a_track_stands_out_only_when_no_other_comes_near() {
        let f = |id: &str, end_s: f32, score: f32, rival: f32| (id.to_string(), Found { end_s, speed: 1.0, score, rival });
        assert_eq!(stands_out(&[f("a", 9.0, 0.6, 0.3), f("b", 70.0, 0.35, 0.0)]).map(|r| r.0.as_str()), Some("a"));
        assert!(stands_out(&[f("a", 9.0, 0.6, 0.3), f("b", 70.0, 0.45, 0.0)]).is_none(), "another as alike");
        assert!(stands_out(&[f("a", 9.0, 0.6, 0.5), f("b", 70.0, 0.3, 0.0)]).is_none(), "a loop: a phrase out as alike");
        assert!(stands_out(&[f("a", 9.0, 0.35, 0.1)]).is_none(), "hardly alike");
        assert!(stands_out(&[f("a", 9.0, 0.6, 0.3), f("again", 9.1, 0.58, 0.0)]).is_some(), "the same recording twice");
    }

    /// A picture kept on disk is the same picture, 800 bytes a second of music.
    #[test]
    fn a_picture_saved_is_read_back_as_it_was() {
        let p = Picture::from_pictures(&music(9, 500), 0.085);
        let bytes = p.to_bytes();
        assert_eq!(bytes.len(), 8 + 500 * BANDS);
        assert_eq!(Picture::from_bytes(&bytes), Some(p));
        assert_eq!(Picture::from_bytes(&bytes[..bytes.len() - 5]), None, "cut short");
        assert_eq!(Picture::from_bytes(b"KPR1 is another thing"), None);
    }

    /// How long looking through a big library for what is left takes (run with --release --ignored --nocapture).
    #[test]
    #[ignore]
    fn time_a_search_of_what_is_left() {
        let (a, b) = (music(1, 1500), music(2, 6000));
        let pa = Picture::from_pictures(&a, 0.0);
        let rough = Picture::from_pictures(&b, 0.0).rough();
        let heard = both(250, |i, k| a[600 + i][k] as f32, |i, k| b[200 + i][k] as f32 - 10.0);
        let t = std::time::Instant::now();
        let left = Left::of(&heard, &pa, at(849), Some(0.0)).unwrap();
        println!("taking the held track out: {:?}", t.elapsed());
        for n in [100, 250] {
            let s = left.search(n).unwrap();
            let t = std::time::Instant::now();
            (0..50).for_each(|_| assert!(s.rough(&rough, &[1.0], false).is_some()));
            println!("one rough look through a four-minute track, {n} rows: {:?}", t.elapsed() / 50);
        }
    }
}
