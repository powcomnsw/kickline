//! Song sections, worked out from the music as it plays.
//!
//! Kickline can't see the track ahead (rekordbox doesn't share its analysis
//! with other apps), so this listens: it keeps a few bars of history of
//! kick count, bass, highs, snares and loudness, and decides on every beat
//! whether the track is in its groove, a melodic breakdown, a build-up, the
//! pause before the drop, or the drop. It reacts within about a bar, except
//! for the pause and the drop, which it catches on the beat.
//!
//! Each section can have a "look": which clip every layer plays, which
//! palette, and how bright. With auto looks on, Kickline switches looks on
//! the beat when the section changes.

use crate::audio::{AudioBand, AudioBands};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Section {
    /// Kick running, not at full power: the body of the track.
    Groove,
    /// No kick, music still playing: breakdown, vocals, pads.
    Melodic,
    /// Energy and highs rising, snare rolls, bass pulled out.
    BuildUp,
    /// The moment of near-silence right before the drop.
    Pause,
    /// Kick and full bass back at full power.
    Drop,
}

impl Section {
    pub const ALL: [Section; 5] = [Section::Groove, Section::Melodic, Section::BuildUp, Section::Pause, Section::Drop];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            Section::Groove => "Groove",
            Section::Melodic => "Melodic",
            Section::BuildUp => "Build-up",
            Section::Pause => "Pause",
            Section::Drop => "Drop",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Section::Groove => "Kick running, not at full power",
            Section::Melodic => "No kick: breakdown, vocals, pads",
            Section::BuildUp => "Rising energy, snare rolls, bass pulled out",
            Section::Pause => "The silence just before the drop",
            Section::Drop => "Kick and full bass back",
        }
    }

    /// Display colour.
    pub fn color(self) -> [f32; 3] {
        match self {
            Section::Groove => [0.35, 0.65, 1.0],
            Section::Melodic => [0.6, 0.45, 1.0],
            Section::BuildUp => [1.0, 0.75, 0.2],
            Section::Pause => [0.75, 0.75, 0.75],
            Section::Drop => [1.0, 0.3, 0.25],
        }
    }
}

/// Bass (against the loudest part so far) that makes a kick after a build or a pause a drop.
const FAST_DROP_BASS: f32 = 0.55;
/// Level (against the loudest part so far) that counts as the music cutting out.
const FAST_PAUSE_LEVEL: f32 = 0.1;
/// How long (in beats) that near-silence must last, with no kick, to be a pause.
const FAST_PAUSE_BEATS: f64 = 0.25;
/// Styles judged on fullness: a beat of quiet while mixing (an EQ cut) isn't a pause.
const FULL_PAUSE_BEATS: f64 = 1.25;
/// Bars a part of the song lasts at least before an ordinary change (a drop
/// or a cut to silence can still land at once). Dance music moves in phrases
/// of eight bars or more.

// ---- By ear, from how full the low end is (styles with `full_low`) ----
//
// Worked out on six recorded sets of hard dance, against the parts the
// tracks' own files give (`trackparts`). The levelled sub that was used
// before read "drop" through two thirds of the builds, grooves and
// breakdowns: the leveller turns a long break back up. What tells the parts
// apart by ear is the un-levelled low end against the fullest bar of the
// last two minutes: full in a drop, out in a break, and coming back after a
// break when the drop lands.

/// The un-levelled loudness above which something is playing. In four
/// recorded sets breakdowns averaged 0.015 or more by the second; only stops
/// and the odd near-silent second were under this.
pub const MUSIC_LEVEL: f32 = 0.003;
/// Beats of music the yardsticks look back over: about two minutes of hard dance.
const HEARD_BEATS: usize = 320;
/// The yardstick is this share of the fullest bar heard (a drop's bars vary).
const HEARD_FULL: f32 = 0.8;
/// A beat's low end (against the yardstick) from which the kick and bass are in, full or not...
const LOW_IN: f32 = 0.45;
/// ...and under which they are out.
const LOW_OUT: f32 = 0.4;
/// Beats the low end is out for in a break.
const BREAK_BEATS: u32 = 8;
/// The low end over a break's last bar under which the kick was gone
/// altogether, not just lighter: only then is the low end back in, short of
/// full, a drop (a groove filling out a little is not).
const LOW_GONE: f32 = 0.25;
/// Beats after a break ends in which the low end back in is the drop.
const AFTER_BREAK_BEATS: u32 = 4;
/// Beats after a drop was left in which the low end back at full is that drop going on.
const JUST_LEFT_BEATS: u32 = 8;
/// The low end over the last bar that a drop holds at...
const DROP_HOLDS: f32 = 0.65;
/// ...or this share of what it came in at, for a drop that came in short of full.
const DROP_HOLDS_OF_ITS_OWN: f32 = 0.9;
/// Over its last four bars a drop's low end keeps to this much of the
/// yardstick, or it was a groove all along. (Two loud beats made a drop and
/// 0.6 of one held it: of the grooves in 32 of the DJ's tracks, played one
/// after another, 58% were shown as drops. Bar by bar three drops in four
/// are over 0.94 and three grooves in four under 0.76.)
const DROP_KEEPS: f32 = 0.8;
const DROP_KEEPS_BEATS: usize = 16;
/// Full beats that make a drop straight out of a groove or a breakdown that has its low end (two after a break).
const FULL_FROM_GROOVE: u32 = 4;
/// Beats after a drop was left in which only a landing after a break is another.
const LEFT_FOR_BEATS: u32 = 8;
/// A build-up by ear: the kick and bass are out (the last bar, against the
/// yardstick), and over two bars the highs and the mids are still up
/// (against their fullest bar). In those 32 tracks a drop followed within 16
/// bars 70% of the time; a third of the build-ups are heard so, where none
/// was, and a breakdown one time in six is taken for one.
const BUILD_LOW: f32 = 0.45;
const BUILD_HIGH: f32 = 0.5;
const BUILD_MID: f32 = 0.4;
const BUILD_BEATS: usize = 8;
/// Beats under that which end the drop (with the bar it is taken over: a bar and a half).
const DROP_ENDS_BEATS: u32 = 4;
/// Short of full, the highs over a bar (against their fullest) that make a groove over a light kick...
const GROOVE_HIGH: f32 = 0.6;
/// ...or the kick's swing in the low end (a beat's highest less its lowest, likewise).
const GROOVE_KICK: f32 = 0.3;
/// Bright highs make a groove only over at least this much of a kick: with
/// none it is a breakdown, however bright. (Eleven of the DJ's tracks, the
/// kick taken from each music file: where there was none, by ear said groove
/// 22% of the time before, 15% after; right overall 83% before, 87% after.)
const GROOVE_LIGHT_KICK: f32 = 0.2;
/// Bars a groove or a breakdown by ear lasts before it may swap for the
/// other: a look needs that long to be seen. (From a recorded mix: at two
/// bars, less the beats the part took to show, they swapped every two seconds.
/// A margin on the line between them was tried too: fewer swaps still, but
/// a third of the breakdowns it got right were then shown as grooves.)
const CALM_HOLD_BARS: u32 = 4;
/// How long (in beats) the low end stays at full, between beats, before it counts as landed...
const LANDED_BEATS: f64 = 0.1;
/// ...and how long it has to have been short of full before that.
const FRESH_BEATS: f64 = 3.0;
/// Beats after a drop called between beats was given up in which the next landings are hits only.
const GIVEN_UP_BEATS: f64 = 8.0;
/// Beats a drop called between beats has to hold (the low end in on each) to be kept.
const PROVE_BEATS: u32 = 2;
/// Beat ends after a landing that only hit in which one full beat makes the drop (two otherwise).
const VOUCHED_BEATS: u32 = 2;
/// Bars a build-up that wasn't heard as one (it can't be) stands by ear with the low end out.
const BUILD_UP_BARS: u32 = 8;

/// One beat against the yardsticks.
#[derive(Clone, Copy, Debug, Default)]
struct Heard {
    /// The low end over the beat (1.0: the yardstick, a drop's bar).
    low: f32,
    /// The kick is running or the highs are up: short of full, a groove.
    lively: bool,
}

/// How full the low end is, by ear: the un-levelled sub and bass, beat by
/// beat, against the fullest bar of the last two minutes of music.
#[derive(Clone, Debug, Default)]
struct LowEnd {
    /// The last four beats: low end, highs, the kick's swing.
    beats: VecDeque<[f32; 3]>,
    /// The same over a bar, at each beat of music of the last two minutes.
    bars: VecDeque<[f32; 3]>,
    /// The highs and the low mids: the last beats of music, and each bar of the last two minutes.
    rest: VecDeque<[f32; 2]>,
    rest_bars: VecDeque<[f32; 2]>,
    /// The yardsticks: `HEARD_FULL` of the fullest of `bars`.
    full: [f32; 3],
    /// The low end over the last four whole beats (not against the yardstick).
    last_bar: f32,
    /// Beats in a row the low end has been full, in, and out.
    full_run: u32,
    in_run: u32,
    out_run: u32,
    /// Beats left in which the low end back is the drop: a break has just
    /// ended. And whether the kick was gone altogether by the end of it.
    after_break: u32,
    was_gone: bool,
}

impl LowEnd {
    /// A beat has ended: its low end (over the beat, and its lowest and
    /// highest moments), its highs and its level. `full_low`: the low end
    /// from which a beat is full. `rest`: its highs and low mids.
    fn beat(&mut self, low: f32, (lowest, highest): (f32, f32), high: f32, level: f32, full_low: f32, rest: [f32; 2]) -> Heard {
        self.beats.push_back([low, high, highest - lowest]);
        while self.beats.len() > 4 {
            self.beats.pop_front();
        }
        let n = self.beats.len() as f32;
        let bar: [f32; 3] = std::array::from_fn(|k| self.beats.iter().map(|b| b[k]).sum::<f32>() / n);
        let bar_before = std::mem::replace(&mut self.last_bar, bar[0]);
        // (Two minutes of music: with nothing playing they don't run down.)
        let music = level > MUSIC_LEVEL;
        if music {
            self.bars.push_back(bar);
            while self.bars.len() > HEARD_BEATS {
                self.bars.pop_front();
            }
            self.rest.push_back(rest);
            while self.rest.len() > BUILD_BEATS {
                self.rest.pop_front();
            }
            self.rest_bars.push_back(std::array::from_fn(|k| self.rest.iter().rev().take(4).map(|v| v[k]).sum::<f32>() / 4.0));
            while self.rest_bars.len() > HEARD_BEATS {
                self.rest_bars.pop_front();
            }
        }
        self.full = std::array::from_fn(|k| HEARD_FULL * self.bars.iter().map(|b| b[k]).fold(0.0, f32::max));
        let against = |x: f32, k: usize| if self.full[k] > 1e-9 { x / self.full[k] } else { 0.0 };
        let heard = Heard { low: against(low, 0), lively: against(bar[2], 2) >= GROOVE_KICK || against(bar[1], 1) >= GROOVE_HIGH && against(bar[2], 2) >= GROOVE_LIGHT_KICK };
        if music {
            self.full_run = if heard.low >= full_low { self.full_run + 1 } else { 0 };
            self.in_run = if heard.low >= LOW_IN { self.in_run + 1 } else { 0 };
            if heard.low < LOW_OUT {
                self.out_run += 1;
            } else {
                if self.out_run >= BREAK_BEATS {
                    self.after_break = AFTER_BREAK_BEATS;
                    self.was_gone = bar_before < LOW_GONE * self.full[0];
                } else {
                    self.after_break = self.after_break.saturating_sub(1);
                }
                self.out_run = 0;
            }
        }
        heard
    }

    /// The low end over the last `beats` beats (four at most), against the yardstick.
    fn over(&self, beats: usize) -> f32 {
        let n = beats.clamp(1, self.beats.len().max(1));
        let sum: f32 = self.beats.iter().rev().take(n).map(|b| b[0]).sum();
        if self.full[0] > 1e-9 { sum / n as f32 / self.full[0] } else { 0.0 }
    }

    /// The low end over the last `DROP_KEEPS_BEATS` beats of music, against the yardstick (None: not heard so much yet).
    fn over_bars(&self) -> Option<f32> {
        let from = self.bars.len().checked_sub(DROP_KEEPS_BEATS)?;
        let (sum, n) = self.bars.range(from..).rev().step_by(4).fold((0.0, 0.0), |a, b| (a.0 + b[0], a.1 + 1.0));
        (self.full[0] > 1e-9).then(|| sum / n / self.full[0])
    }

    /// The kick and bass out, the rest still up: a build-up, as far as can be heard (see `BUILD_LOW`).
    fn building(&self) -> bool {
        if self.rest.len() < BUILD_BEATS || self.over(4) >= BUILD_LOW {
            return false;
        }
        let up = |k: usize| self.rest.iter().map(|v| v[k]).sum::<f32>() / BUILD_BEATS as f32 / self.rest_bars.iter().map(|v| v[k]).fold(1e-6, f32::max);
        up(0) > BUILD_HIGH && up(1) > BUILD_MID
    }

    /// A break is on, or has just ended.
    fn after_a_break(&self) -> bool {
        self.out_run >= BREAK_BEATS || self.after_break > 0
    }

    /// The kick and bass are back in, two beats now, after a break that had lost them altogether.
    fn back_in(&self) -> bool {
        self.after_break > 0 && self.was_gone && self.in_run >= 2
    }

    /// Right now, between beats: the low end at full.
    fn at_full(&self, low_now: f32, full_low: f32) -> bool {
        self.full[0] > 1e-9 && low_now >= full_low * self.full[0]
    }

    /// The bar before was without it.
    fn bar_was_out(&self) -> bool {
        self.last_bar < LOW_OUT * self.full[0]
    }

    /// Start from a full level kept from before: it counts as heard just
    /// now, and is gone in two minutes of music like anything else.
    fn remember(&mut self, full_level: f32) {
        if full_level.is_finite() && full_level > 0.0 {
            self.bars.push_back([full_level / HEARD_FULL, 0.0, 0.0]);
        }
    }
}

/// What was heard during one beat.
#[derive(Clone, Copy, Debug, Default)]
struct BeatSample {
    kicks: u32,
    snares: u32,
    low: f32,
    high: f32,
    level: f32,
    /// The analyser's own levelled bass (sub + bass) and highs, 0..1.
    vlow: f32,
    vhigh: f32,
}

/// The numbers behind the decision, for the UI.
#[derive(Clone, Copy, Debug, Default)]
pub struct Reading {
    /// Kicks in the last bar.
    pub kicks: u32,
    /// Snares / claps in the last bar.
    pub snares: u32,
    /// Bass now compared with the loudest recent bass (0..1+).
    pub bass: f32,
    /// Loudness now compared with the loudest recent part (0..1+).
    pub level: f32,
    /// How much the highs rose over the last two bars (1 = no change).
    pub rise: f32,
    /// How sure Kickline is of the current section (0..1): low right after a
    /// change or while a different section is being weighed up.
    pub confidence: f32,
}

/// How a genre's sections are judged. Everything that used to be a fixed
/// number in the detector lives here, so each style can be tuned on its own.
///
/// Kick and snare counts are per *felt* bar. Normally that is `beats_per_bar`
/// beats. With `half_time` the groove is felt at half the tempo (trap and
/// half-time hip-hop: the snare lands on beat 3), so the felt bar is twice as
/// many beats and the counts are taken over that longer window.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GenreProfile {
    /// Beats in a bar (4 for most dance music, 3 for waltz-time).
    pub beats_per_bar: u32,
    /// The groove is felt at half the tempo: judge over two bars of beats.
    pub half_time: bool,
    /// Kicks in the last felt bar for the track to count as in its groove.
    pub groove_kicks: u32,
    /// At most this many kicks in the last felt bar counts as "no kick" (melodic).
    pub melodic_kicks: u32,
    /// Beats a new section has to hold before Kickline believes it.
    pub settle_beats: u32,
    /// Snares in a felt bar that make a roll (a sign of a build-up).
    pub snare_roll: u32,
    /// Bass compared with the loudest recent bass needed for a drop (0..1).
    pub drop_bass: f32,
    /// Loudness compared with the loudest recent part needed for a drop (0..1).
    pub drop_level: f32,
    /// Rise of the highs over a felt bar that marks a build-up (1 = no change).
    pub build_rise: f32,
    /// Fullness: a drop is the bass and the highs both full (against the
    /// loudest recent), whatever the kick count. For loud, fast styles whose
    /// kicks run through every part and are often half missed. 0: not used
    /// (the kick count decides, as before).
    #[serde(default)]
    pub drop_high: f32,
    /// With fullness: bass below this (against the loudest recent) is a breakdown.
    #[serde(default)]
    pub melodic_bass: f32,
    /// With fullness: the low end (un-levelled sub and bass over a beat,
    /// against the fullest bar of the last two minutes of music) from which
    /// the music is at full: a drop. Worked out on six recorded sets of hard
    /// dance (see `LowEnd`). 0: judge on the levelled bass and highs instead.
    #[serde(default)]
    pub full_low: f32,
    /// Bars an ordinary part plays before it can change.
    #[serde(default = "eight")]
    pub hold_bars: u32,
}

fn eight() -> u32 {
    8
}

/// The old name, from before profiles carried more than kick counts.
pub type SectionTuning = GenreProfile;

impl Default for GenreProfile {
    /// The original behaviour: four beats, 3 kicks a bar is a groove.
    fn default() -> Self {
        GenreProfile {
            beats_per_bar: 4,
            half_time: false,
            groove_kicks: 3,
            melodic_kicks: 1,
            settle_beats: 4,
            snare_roll: 6,
            drop_bass: 0.72,
            drop_level: 0.6,
            build_rise: 1.2,
            drop_high: 0.0,
            melodic_bass: 0.0,
            full_low: 0.0,
            hold_bars: 8,
        }
    }
}

impl GenreProfile {
    /// Beats in one felt bar: the window every count is taken over.
    pub fn bar_beats(&self) -> u32 {
        self.beats_per_bar.clamp(2, 12) * if self.half_time { 2 } else { 1 }
    }

    /// The same profile with every number put in a sane range.
    pub fn sanitized(mut self) -> Self {
        self.beats_per_bar = self.beats_per_bar.clamp(2, 12);
        self.settle_beats = self.settle_beats.clamp(1, 64);
        self.groove_kicks = self.groove_kicks.max(1);
        self.melodic_kicks = self.melodic_kicks.min(self.groove_kicks - 1);
        self.snare_roll = self.snare_roll.max(1);
        self.drop_bass = self.drop_bass.clamp(0.1, 1.5);
        self.drop_level = self.drop_level.clamp(0.1, 1.5);
        self.build_rise = self.build_rise.clamp(1.02, 3.0);
        self
    }
}

/// What the playing track's own waveform shows around the start of a bar:
/// its low band over the two bars before and the two bars from it, and its
/// overall height over the two bars from it, each against the track's fullest bars.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ahead {
    pub before: f32,
    pub after: f32,
    pub wave_after: f32,
}

/// The bar of the track that is playing, counted from its first downbeat,
/// while the place in the track is known.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackBar {
    pub bar: i64,
    pub ahead: Option<Ahead>,
}

/// The track's phrases run in 4-bar lines.
const LINE_BARS: i64 = 4;
/// How far the track's low band has to move across a line to call the change before it is heard.
const AHEAD_STEP: f32 = 0.35;
/// The low band from which the track is in a drop.
const AHEAD_FULL: f32 = 0.6;
/// The overall height from which a part without bass is a build-up.
const AHEAD_BUILD: f32 = 0.5;

#[derive(Clone, Debug)]
pub struct SectionDetector {
    /// The highs and low mids over the beat so far.
    rest_acc: [f32; 2],
    /// What this drop's low end keeps to over four bars (`DROP_KEEPS`).
    keeps: f32,
    current: Section,
    candidate: Option<(Section, u32)>,
    history: VecDeque<BeatSample>,
    acc: BeatSample,
    acc_n: u32,
    beat_index: Option<i64>,
    seen: Option<(u64, u64)>,
    ref_low: f32,
    ref_high: f32,
    /// Beats since the lights actually changed part (not since it was first heard).
    shown_beats: u32,
    ref_level: f32,
    /// Beats since the section started.
    pub beats_in: u32,
    pub reading: Reading,
    pub profile: GenreProfile,
    /// Sections heard so far, oldest first, with their length in beats.
    pub past: VecDeque<(Section, u32)>,
    /// A section the DJ is calling by hand (the hold-to-drop button): what it
    /// is and how many beats it still lasts.
    forced: Option<(Section, u32)>,
    /// The part rekordbox's phrase analysis says is playing, while the place in the track is known.
    phrase: Option<Section>,
    /// The part playing by the track's own parts (`trackparts`), while they are known and believed.
    map: Option<Section>,
    /// The track's parts are followed in every style (`follow_map_in_every_style`).
    map_any_style: bool,
    /// The beat at which the music went near-silent, while it stays that way.
    quiet_from: Option<f64>,
    /// The bar of the track that is playing, while the place is known.
    track: Option<TrackBar>,
    /// The track's bar last acted on.
    track_bar_seen: Option<i64>,
    /// The beat at which the track last crossed a 4-bar line.
    line_beat: Option<f64>,
    /// Beats for which a change the waveform announced still stands unchallenged.
    ahead_left: u32,
    /// By ear, from the low end (styles with `full_low`).
    low_end: LowEnd,
    /// The last beat against the yardsticks.
    heard: Heard,
    /// The low end's lowest and highest so far in the beat that is playing,
    /// and over the beat that has just ended, until it is taken in.
    low_range: Option<(f32, f32)>,
    ended_range: Option<(f32, f32)>,
    /// Beats the drop's low end has been under what it holds at.
    under: u32,
    /// What the drop that is playing holds at.
    drop_floor: f32,
    /// Beats left for a drop called between beats to prove itself, and the low end of those so far.
    proving: u32,
    proved: f32,
    /// The beat at which the low end reached full, while it stays there;
    /// whether it had been short of full for `FRESH_BEATS` before that; and
    /// the last moment it was at full.
    full_from: Option<f64>,
    full_fresh: bool,
    full_last: Option<f64>,
    /// The landing of the run at full that is on has been taken.
    full_taken: bool,
    /// The beat at which a drop called between beats was last given up.
    given_up_at: Option<f64>,
    /// A landing not yet taken (`take_landed`).
    landed: bool,
    /// The drop called between beats has just been given up (until the beat is stamped on it).
    gave_up: bool,
    /// Beat ends left in which a landing that only hit vouches for a full beat.
    vouched: u32,
    /// A part known ahead of time was deciding at the last beat.
    was_known: bool,
}

impl Default for SectionDetector {
    fn default() -> Self {
        SectionDetector {
            current: Section::Groove,
            candidate: None,
            history: VecDeque::new(),
            acc: BeatSample::default(),
            acc_n: 0,
            beat_index: None,
            seen: None,
            ref_low: 0.0,
            ref_high: 0.0,
            shown_beats: 0,
            ref_level: 0.0,
            beats_in: 0,
            reading: Reading::default(),
            profile: GenreProfile::default(),
            past: VecDeque::new(),
            forced: None,
            phrase: None,
            map: None,
            map_any_style: false,
            quiet_from: None,
            track: None,
            track_bar_seen: None,
            line_beat: None,
            ahead_left: 0,
            low_end: LowEnd::default(),
            heard: Heard::default(),
            low_range: None,
            ended_range: None,
            under: 0,
            drop_floor: DROP_HOLDS,
            rest_acc: [0.0; 2],
            keeps: DROP_KEEPS,
            proving: 0,
            proved: 0.0,
            full_from: None,
            full_fresh: false,
            full_last: None,
            full_taken: false,
            given_up_at: None,
            landed: false,
            gave_up: false,
            vouched: 0,
            was_known: false,
        }
    }
}

impl SectionDetector {
    /// The part known ahead of time, when it decides. For styles judged on
    /// the low end (hard dance, where they were worked out): the track's own
    /// parts from its file. For styles not judged on fullness: rekordbox's
    /// phrase (in hard dance its phrases matched a DJ's own marks less often
    /// than the sound did).
    fn known_part(&self) -> Option<Section> {
        self.map.filter(|_| self.profile.full_low > 0.0 || self.map_any_style).or(self.phrase.filter(|_| self.profile.drop_high <= 0.0))
    }

    /// Judge music the way this genre profile says (deterministic: the same
    /// audio always gives the same sections).
    pub fn set_profile(&mut self, profile: GenreProfile) {
        self.profile = profile.sanitized();
    }

    pub fn current(&self) -> Section {
        self.forced.map_or(self.current, |(s, _)| s)
    }

    /// True while the DJ's own call (build or drop) overrides the listening.
    pub fn is_forced(&self) -> bool {
        self.forced.is_some()
    }

    /// Call a section by hand for `beats` beats (`u32::MAX` until released).
    pub fn force(&mut self, section: Section, beats: u32) {
        self.forced = Some((section, beats));
    }

    /// The part rekordbox's phrase says is playing (None: not known, listen).
    pub fn follow_phrase(&mut self, s: Option<Section>) {
        self.phrase = s;
    }

    /// The bar of the track that is playing (None when the place isn't known).
    pub fn follow_track(&mut self, bar: Option<TrackBar>) {
        self.track = bar;
    }

    /// The part playing by the track's own parts, worked out ahead of time
    /// from its file (None: not known or not to be believed, listen).
    pub fn follow_map(&mut self, part: Option<Section>) {
        self.map = part;
    }

    /// Start from how loud full was last time (the low end, as
    /// `trackparts::PlaceCheck::full_level` gives it), so the first track
    /// isn't judged against nothing but itself.
    pub fn remember_full(&mut self, full_level: f32) {
        self.low_end.remember(full_level);
    }

    /// The low end has just landed at full after a bar without it (by ear,
    /// between beats): true once per landing. For the lights' hit.
    pub fn take_landed(&mut self) -> bool {
        std::mem::take(&mut self.landed)
    }

    /// Following the track's own parts now.
    /// Follow the track's own parts whatever the style (`follow_map` alone
    /// does in the styles that go by the low end). For a style that was
    /// guessed: a guess doesn't overrule the track that is playing.
    pub fn follow_map_in_every_style(&mut self, on: bool) {
        self.map_any_style = on;
    }

    pub fn following_map(&self) -> bool {
        self.map.is_some() && (self.profile.full_low > 0.0 || self.map_any_style)
    }

    /// A drop has just landed, confirmed by the sound (`impact`). After a
    /// build-up or a pause that is the drop, now; from any other part the
    /// usual rules decide. Returns the change, if it made one.
    pub fn confirm_drop(&mut self) -> Option<Section> {
        if !self.listening() || self.known_part().is_some() || !matches!(self.current, Section::BuildUp | Section::Pause) {
            return None;
        }
        self.switch_to(Section::Drop);
        // The sound heard gets two bars to catch up, as with a change the waveform announced.
        self.ahead_left = 2 * self.profile.bar_beats();
        Some(Section::Drop)
    }

    /// The bar of the track being followed, if any.
    pub fn track(&self) -> Option<TrackBar> {
        self.track
    }

    pub fn following_phrase(&self) -> bool {
        self.known_part().is_some()
    }

    /// Hand the call back to the listening.
    pub fn release_force(&mut self) {
        self.forced = None;
    }

    /// True once enough music has been heard to judge.
    pub fn listening(&self) -> bool {
        self.ref_level > 1e-4 && self.history.len() >= 4
    }

    /// Feed the latest analysis. Returns the new section when it changes.
    /// Most changes are judged when a beat ends; the drop and the pause are
    /// caught the moment they happen, because a beat late is plainly late.
    pub fn update(&mut self, a: &AudioBands, beat: f64) -> Option<Section> {
        let (kicks, snares) = (a.hits[0], a.hits[1]);
        let mut new_kick = false;
        if let Some((k, s)) = self.seen {
            new_kick = kicks > k;
            self.acc.kicks += kicks.saturating_sub(k) as u32;
            self.acc.snares += snares.saturating_sub(s) as u32;
        }
        self.seen = Some((kicks, snares));
        let raw = |b: AudioBand| a.raw.get(b.index()).copied().unwrap_or(0.0);
        let low_now = raw(AudioBand::Sub) + raw(AudioBand::Bass);
        let level_now = raw(AudioBand::Level);
        // (This tick is the first of a new beat: the beat before ends without it.)
        if self.beat_index.is_some_and(|i| i != beat.floor() as i64) && self.ended_range.is_none() {
            self.ended_range = self.low_range.take();
        }
        self.low_range = Some(self.low_range.map_or((low_now, low_now), |(lo, hi)| (lo.min(low_now), hi.max(low_now))));
        self.acc.low += low_now;
        self.acc.high += raw(AudioBand::High) + raw(AudioBand::HighMid) * 0.5;
        self.acc.level += level_now;
        self.rest_acc[0] += raw(AudioBand::High);
        self.rest_acc[1] += raw(AudioBand::LowMid);
        let v = |b: AudioBand| a.values.get(b.index()).copied().unwrap_or(0.0);
        self.acc.vlow += (v(AudioBand::Sub) + v(AudioBand::Bass)) / 2.0;
        self.acc.vhigh += v(AudioBand::High);
        self.acc_n += 1;

        if let Some(s) = self.track_line(beat) {
            return Some(s);
        }
        let vlow_now = (v(AudioBand::Sub) + v(AudioBand::Bass)) / 2.0;
        if let Some(s) = self.fast_change(new_kick, low_now, vlow_now, level_now, beat) {
            return Some(s);
        }
        // The part known ahead of time, unless the music has really stopped.
        if let Some(p) = self.known_part() {
            let silent = self.current == Section::Pause && self.quiet_from.is_some();
            if p != self.current && !silent {
                self.switch_to(p);
                return Some(p);
            }
        }

        let idx = beat.floor() as i64;
        let prev = self.beat_index.replace(idx);
        if prev.is_none_or(|p| p == idx) {
            return None;
        }
        // A beat has ended.
        if let Some((sec, left)) = self.forced {
            if left != u32::MAX {
                self.forced = (left > 1).then_some((sec, left - 1));
            }
        }
        let n = self.acc_n.max(1) as f32;
        let sample = BeatSample { kicks: self.acc.kicks, snares: self.acc.snares, low: self.acc.low / n, high: self.acc.high / n, level: self.acc.level / n, vlow: self.acc.vlow / n, vhigh: self.acc.vhigh / n };
        self.acc = BeatSample::default();
        self.acc_n = 0;
        let range = self.ended_range.take().unwrap_or((sample.low, sample.low));
        let rest = std::mem::take(&mut self.rest_acc).map(|v| v / n);
        self.heard = self.low_end.beat(sample.low, range, sample.high, sample.level, if self.profile.full_low > 0.0 { self.profile.full_low } else { 1.0 }, rest);
        // What was heard while a part known ahead of time decided is no
        // head start when it lets go: the sound decides in its own time.
        let known = self.known_part().is_some();
        if self.was_known && !known {
            (self.low_end.full_run, self.low_end.in_run, self.under) = (0, 0, 0);
        }
        self.was_known = known;
        self.history.push_back(sample);
        let keep = (2 * self.profile.bar_beats() as usize).max(16);
        while self.history.len() > keep {
            self.history.pop_front();
        }
        self.beats_in += 1;
        self.shown_beats += 1;
        // The loudest recent part is the yardstick (forgotten over ~64 bars).
        self.ref_low = (self.ref_low * 0.996).max(sample.low);
        self.ref_high = (self.ref_high * 0.996).max(sample.high);
        self.ref_level = (self.ref_level * 0.996).max(sample.level);
        let guess = self.classify();
        if std::mem::take(&mut self.gave_up) {
            self.given_up_at = Some(beat);
        }
        // With the place in the track known, "the one" is the track's 4-bar line.
        let on_the_one = if self.lined() { self.line_beat.is_some_and(|b| (beat - b).abs() < 1.0) } else { idx.rem_euclid(self.profile.beats_per_bar.clamp(2, 12) as i64) == 0 };
        let announced = self.ahead_left > 0;
        self.ahead_left = self.ahead_left.saturating_sub(1);
        let changed = if self.known_part().is_some() {
            // (Nothing half-heard is left to tip the balance when it lets go.)
            self.candidate = None;
            None
        } else if announced {
            // The waveform called this part; the sound heard gets two bars to catch up.
            self.candidate = None;
            None
        } else if self.profile.full_low > 0.0 {
            self.decide_by_low(guess, on_the_one)
        } else {
            self.decide(guess, on_the_one)
        };
        let pending = if self.candidate.is_some() { 0.6 } else { 1.0 };
        let settled = (self.beats_in as f32 / self.profile.settle_beats.max(1) as f32).clamp(0.0, 1.0);
        self.reading.confidence = ((0.25 + 0.75 * settled) * pending).clamp(0.0, 1.0);
        changed
    }

    /// The drop (the first kick with full bass after a build or a pause) and
    /// the pause (the music cut to near-silence) between beat ends. Waiting for
    /// the beat to end put both a whole beat behind the music.
    /// Whether changes follow the playing track's 4-bar lines (styles judged
    /// on the low end, while the place in the track is known).
    fn lined(&self) -> bool {
        self.profile.full_low > 0.0 && self.track.is_some()
    }

    /// The track crossing a 4-bar line: remembered for changes that wait for
    /// it, and when the track's waveform shows the bass coming in or going out
    /// right there, the change is made on the line, before it is heard.
    fn track_line(&mut self, beat: f64) -> Option<Section> {
        let t = match self.track {
            Some(t) if self.profile.full_low > 0.0 => t,
            _ => {
                self.track_bar_seen = None;
                self.line_beat = None;
                return None;
            }
        };
        let before = self.track_bar_seen.replace(t.bar);
        if before.is_none() || before == Some(t.bar) || t.bar.rem_euclid(LINE_BARS) != 0 {
            return None;
        }
        self.line_beat = Some(beat);
        // (With the track's own parts known there is nothing to announce.)
        if !self.listening() || self.known_part().is_some() {
            return None;
        }
        let a = t.ahead?;
        let to = if a.after - a.before >= AHEAD_STEP && a.after >= AHEAD_FULL {
            Section::Drop
        } else if a.before - a.after >= AHEAD_STEP && a.after < AHEAD_FULL {
            if a.wave_after >= AHEAD_BUILD {
                Section::BuildUp
            } else {
                Section::Melodic
            }
        } else {
            return None;
        };
        if to == self.current {
            return None;
        }
        self.switch_to(to);
        self.ahead_left = 2 * self.profile.bar_beats();
        Some(to)
    }

    fn switch_to(&mut self, to: Section) {
        self.past.push_back((self.current, self.beats_in));
        while self.past.len() > 24 {
            self.past.pop_front();
        }
        self.current = to;
        self.candidate = None;
        self.beats_in = 0;
        self.shown_beats = 0;
        (self.under, self.proving, self.drop_floor, self.keeps) = (0, 0, DROP_HOLDS, DROP_KEEPS);
    }

    /// A pause that leads to a drop: after a build-up, or a bar or more of quiet.
    /// (A beat's gap in a groove, and the kick that follows it, are neither.)
    fn pause_before_a_drop(&self) -> bool {
        self.current == Section::Pause
            && (self.past.back().is_some_and(|p| p.0 == Section::BuildUp) || self.beats_in >= self.profile.beats_per_bar.clamp(2, 12))
    }

    fn fast_change(&mut self, new_kick: bool, low_now: f32, vlow_now: f32, level_now: f32, beat: f64) -> Option<Section> {
        if !self.listening() {
            return None;
        }
        let quiet = level_now / self.ref_level.max(1e-6) < FAST_PAUSE_LEVEL;
        self.quiet_from = match (quiet && !new_kick, self.quiet_from) {
            (true, Some(t)) => Some(t),
            (true, None) => Some(beat),
            (false, _) => None,
        };
        // (Styles judged on fullness: only after a build that lasted a bar, or a
        // blip of build-up flips straight back to the drop it came from.)
        let built = self.profile.drop_high <= 0.0 || self.shown_beats >= self.profile.bar_beats();
        let drop = if self.profile.full_low > 0.0 {
            self.landing(low_now, beat)
        } else {
            self.known_part().is_none() && self.ahead_left == 0 && new_kick && (self.current == Section::BuildUp && built || self.pause_before_a_drop()) && if self.profile.drop_high > 0.0 { vlow_now >= self.profile.drop_bass } else { low_now / self.ref_low.max(1e-6) > FAST_DROP_BASS }
        };
        // Two bars of the part before, so gaps in a roll can't bounce it in and out of pauses.
        let pause = matches!(self.current, Section::BuildUp | Section::Drop | Section::Groove)
            && self.beats_in >= 2 * self.profile.beats_per_bar.clamp(2, 12)
            && self.quiet_from.is_some_and(|t| {
                // (While the track's own parts are followed only a whole bar without music counts.)
                let least = if self.following_map() { self.profile.bar_beats() as f64 } else if self.profile.drop_high > 0.0 { FULL_PAUSE_BEATS } else { FAST_PAUSE_BEATS };
                beat - t >= least
            });
        let to = if drop {
            Section::Drop
        } else if pause {
            Section::Pause
        } else {
            return None;
        };
        self.past.push_back((self.current, self.beats_in));
        while self.past.len() > 24 {
            self.past.pop_front();
        }
        self.current = to;
        self.candidate = None;
        self.beats_in = 0;
        Some(to)
    }

    /// By ear, between beats: the low end has come to full and stayed a
    /// moment, after a bar without it and three beats with no moment at full
    /// (or after a pause). True when that is
    /// the drop, now: after a break, a build-up or the pause before a drop,
    /// or when a drop has only just been left. Otherwise the part is left to
    /// the beats and only the hit lands (`take_landed`). Nothing by ear
    /// while a part known ahead of time decides.
    fn landing(&mut self, low_now: f32, beat: f64) -> bool {
        if self.low_end.at_full(low_now, self.profile.full_low) {
            if self.full_from.is_none() {
                // (A kick alone, hitting as hard as a drop's, lands nothing new each time it comes round.)
                self.full_fresh = self.full_last.is_none_or(|last| (beat - last).abs() >= FRESH_BEATS);
                self.full_from = Some(beat);
                self.full_taken = false;
            }
            self.full_last = Some(beat);
        } else {
            self.full_from = None;
        }
        let stayed = self.full_from.is_some_and(|from| beat - from >= LANDED_BEATS);
        if !(stayed && (self.current == Section::Pause || (self.full_fresh && self.low_end.bar_was_out()))) {
            return false;
        }
        // (Once per coming to full: the run has to end before the next.)
        if std::mem::replace(&mut self.full_taken, true) || self.known_part().is_some() || self.ahead_left > 0 {
            return false;
        }
        let was_drop = self.past.back().is_some_and(|p| p.0 == Section::Drop);
        // (A drop just given up was a boom, and so is the next one.)
        let given_up = self.given_up_at.is_some_and(|at| (beat - at).abs() < GIVEN_UP_BEATS);
        let due = !given_up
            && match self.current {
                Section::Drop => false,
                Section::BuildUp => true,
                Section::Pause => was_drop || self.pause_before_a_drop() || self.low_end.after_a_break(),
                Section::Groove | Section::Melodic => self.low_end.after_a_break() || (was_drop && self.beats_in < JUST_LEFT_BEATS),
            };
        if due {
            // It has to prove itself: the beat it fell in, then `PROVE_BEATS` more.
            (self.proving, self.proved, self.under, self.drop_floor, self.keeps) = (PROVE_BEATS + 1, 0.0, 0, DROP_HOLDS, DROP_KEEPS);
        } else {
            (self.landed, self.vouched) = (true, VOUCHED_BEATS);
        }
        due
    }

    /// The part by ear from how full the low end is (styles with
    /// `full_low`), at the end of a beat. A drop: the low end full for two
    /// beats after a break (four otherwise), or back in for two after a break
    /// that had lost it. It holds while the last bar and the last four keep up, and ends a bar
    /// and a half after the low end goes. With the low end out and the rest
    /// still up it is a build-up. Short of full, a running kick or bright highs make a groove, and
    /// neither a breakdown.
    fn by_low(&mut self) -> Section {
        let h = self.heard;
        self.reading.bass = self.low_end.over(4);
        // (A build-up that led nowhere is a breakdown after all.)
        let too_long = self.current == Section::BuildUp && self.beats_in >= 2 * BUILD_UP_BARS * self.profile.bar_beats();
        let calm = if self.low_end.building() && !too_long {
            Section::BuildUp
        } else if h.lively {
            Section::Groove
        } else {
            Section::Melodic
        };
        if self.current != Section::Drop {
            (self.under, self.proving) = (0, 0);
            // (One full beat is enough right after a landing.)
            let after_a_break = self.low_end.after_a_break();
            let needed = if self.vouched > 0 { 1 } else if after_a_break { 2 } else { FULL_FROM_GROOVE };
            self.vouched = self.vouched.saturating_sub(1);
            if !after_a_break && self.beats_in < LEFT_FOR_BEATS && self.past.back().is_some_and(|p| p.0 == Section::Drop) {
                return calm;
            }
            let run = &self.low_end;
            if run.full_run >= needed || run.back_in() {
                // (Back in short of full, as a quieter track's is, it is held to its own level.)
                self.keeps = if run.full_run >= needed { DROP_KEEPS } else { DROP_KEEPS.min(DROP_HOLDS_OF_ITS_OWN * run.over(2)) };
                self.drop_floor = DROP_HOLDS.min(DROP_HOLDS_OF_ITS_OWN * run.over(2));
                return Section::Drop;
            }
            // A build-up (the track's waveform announced it, or the DJ called
            // it) stands while the low end is out: by ear that is all a
            // build-up and a breakdown have in common. For `BUILD_UP_BARS` at most.
            // (Less the beats the next part takes to settle, so it is there on the eighth bar's line.)
            if self.current == Section::BuildUp && h.low < LOW_IN && self.beats_in + self.profile.settle_beats < BUILD_UP_BARS * self.profile.bar_beats() {
                return Section::BuildUp;
            }
            return calm;
        }
        // A drop called between beats: kept if the low end stays in.
        if self.proving > PROVE_BEATS {
            self.proving -= 1;
        } else if self.proving > 0 {
            if h.low < LOW_IN {
                (self.proving, self.gave_up) = (0, true);
                return self.past.back().map(|p| p.0).filter(|p| matches!(p, Section::Groove | Section::Melodic)).unwrap_or(calm);
            }
            self.proved += h.low;
            self.proving -= 1;
            if self.proving == 0 {
                self.drop_floor = DROP_HOLDS.min(DROP_HOLDS_OF_ITS_OWN * self.proved / PROVE_BEATS as f32);
            }
        }
        if self.beats_in as usize >= DROP_KEEPS_BEATS && h.low < self.keeps && self.low_end.over_bars().is_some_and(|o| o < self.keeps) {
            return calm;
        }
        // (Over the beats of the drop so far, up to a bar.)
        let recent = self.low_end.over(self.beats_in.clamp(1, 4) as usize);
        self.under = if recent < self.drop_floor { self.under + 1 } else { 0 };
        // (Not on a beat that is itself back in, nor with the low end just
        // come to full this moment: that is the kick returning.)
        let returning = self.full_from.is_some() && self.full_fresh;
        if self.under >= DROP_ENDS_BEATS && h.low < self.drop_floor && !returning {
            return calm;
        }
        Section::Drop
    }

    /// When a part by ear from the low end (`by_low`) shows. The drop at
    /// once (it has already taken two beats, and landing late is what shows
    /// most), and so its end, a bar and a half after the low end went. Groove
    /// and breakdown swap after `settle_beats` and `hold_bars`. With the
    /// track's 4-bar lines known, all but the drop wait for the line.
    fn decide_by_low(&mut self, guess: Section, on_the_one: bool) -> Option<Section> {
        // The music back after a pause with the low end in: the drop goes on
        // if that is what was cut, or lands if the pause was the one before a drop.
        let guess = if self.current == Section::Pause && matches!(guess, Section::Groove | Section::Melodic) && self.heard.low >= LOW_IN && (self.past.back().is_some_and(|p| p.0 == Section::Drop) || self.pause_before_a_drop()) {
            self.drop_floor = DROP_HOLDS.min(DROP_HOLDS_OF_ITS_OWN * self.heard.low);
            Section::Drop
        } else {
            guess
        };
        if guess == self.current {
            self.candidate = None;
            return None;
        }
        let bar = self.profile.beats_per_bar.clamp(2, 12);
        let lined = self.lined();
        let at_once = match (self.current, guess) {
            (_, Section::Pause) => self.beats_in >= 2 * bar,
            (Section::Pause, _) | (_, Section::Drop) => true,
            (Section::Drop, _) => !lined || on_the_one,
            _ => false,
        };
        let held = match self.candidate {
            Some((s, k)) if s == guess => k + 1,
            _ => 1,
        };
        // (The first part heard needs no phrase behind it.)
        let first = self.past.is_empty();
        let settled = held >= self.profile.settle_beats.max(1) && (first || self.beats_in >= self.profile.hold_bars.clamp(CALM_HOLD_BARS, 32) * bar) && (!lined || on_the_one);
        if !(at_once || settled) {
            self.candidate = Some((guess, held));
            return None;
        }
        self.past.push_back((self.current, self.beats_in));
        while self.past.len() > 24 {
            self.past.pop_front();
        }
        self.current = guess;
        self.candidate = None;
        self.shown_beats = 0;
        (self.under, self.proving) = (0, 0);
        self.beats_in = if at_once { 0 } else { held - 1 };
        Some(guess)
    }

    fn classify(&mut self) -> Section {
        let p = self.profile.sanitized();
        let w = p.bar_beats() as usize;
        let h = &self.history;
        let n = h.len();
        let bar: Vec<&BeatSample> = h.iter().skip(n.saturating_sub(w)).collect();
        let last = *h.back().unwrap_or(&BeatSample::default());
        let kicks: u32 = bar.iter().map(|b| b.kicks).sum();
        let snares: u32 = bar.iter().map(|b| b.snares).sum();
        let avg = |f: fn(&BeatSample) -> f32, from: usize, to: usize| {
            let s: Vec<f32> = h.iter().skip(from).take(to - from).map(f).collect();
            if s.is_empty() { 0.0 } else { s.iter().sum::<f32>() / s.len() as f32 }
        };
        let low_bar = avg(|b| b.low, n.saturating_sub(w), n);
        let level_beat = last.level;
        let bass = low_bar / self.ref_low.max(1e-6);
        let level = level_beat / self.ref_level.max(1e-6);
        // Highs: the last bar against the bar before last.
        let high_now = avg(|b| b.high, n.saturating_sub(w), n);
        let high_before = avg(|b| b.high, n.saturating_sub(2 * w), n.saturating_sub(w));
        let rise = if high_before > 1e-6 { high_now / high_before } else { 1.0 };
        // Snare density rising (a roll speeding up).
        let snares_before: u32 = h.iter().skip(n.saturating_sub(2 * w)).take(w.min(n.saturating_sub(w))).map(|b| b.snares).sum();
        self.reading = Reading { kicks, snares, bass, level, rise, confidence: 0.0 };

        // A pause called mid-beat holds through the beat end that follows it
        // (whose average still has the loud part before the cut), and for as
        // long as it stays near-silent, unless a kick comes back.
        if self.current == Section::Pause && last.kicks == 0 && (self.beats_in <= 1 || self.quiet_from.is_some()) {
            return Section::Pause;
        }
        let prev_level = if n >= 2 { h[n - 2].level / self.ref_level.max(1e-6) } else { 0.0 };
        // A sudden drop to near-silence (a release tail can keep it above zero).
        // (A quiet start to a build after a breakdown is not a pause.)
        let loud_before = matches!(self.current, Section::BuildUp | Section::Drop | Section::Groove);
        // Styles judged on fullness: two quiet beats, not one.
        let quiet_before = p.drop_high <= 0.0 || self.current == Section::Pause || (n >= 2 && h[n - 2].level / self.ref_level.max(1e-6) < 0.25);
        if level < 0.25 && prev_level > 0.6 && loud_before && p.drop_high <= 0.0 {
            return Section::Pause;
        }
        if (level < 0.06 && quiet_before) || (self.current == Section::Pause && level < 0.15) {
            return Section::Pause;
        }
        // Styles judged on fullness have their own build-up test.
        if p.drop_high > 0.0 {
            if p.full_low > 0.0 {
                return self.by_low();
            }
            let vbass = avg(|b| b.vlow, n.saturating_sub(w), n);
            let vhigh = avg(|b| b.vhigh, n.saturating_sub(w), n);
            return self.by_fullness(&p, vbass, vhigh, kicks, snares, w);
        }
        let kick_last = last.kicks > 0;
        let bass_now = last.low / self.ref_low.max(1e-6);
        if matches!(self.current, Section::BuildUp | Section::Pause) && kick_last && bass_now > 0.55 {
            return Section::Drop;
        }
        let building = (rise > p.build_rise && bass < 0.6)
            || (snares >= p.snare_roll && snares > snares_before)
            || (rise > p.build_rise + 0.15 && kicks < p.groove_kicks);
        if building {
            return Section::BuildUp;
        }
        if kicks >= p.groove_kicks {
            return if bass >= p.drop_bass && level >= p.drop_level { Section::Drop } else { Section::Groove };
        }
        if kicks <= p.melodic_kicks {
            // Out of a drop or groove only when the bass goes too: on loud,
            // fast tracks the kick detector can lose the kick while the music
            // pounds on, and that's not a breakdown.
            if matches!(self.current, Section::Drop | Section::Groove) && bass >= p.drop_bass {
                return self.current;
            }
            return Section::Melodic;
        }
        self.current
    }

    /// The part from how full the sound is (styles with `drop_high`): from a
    /// recorded set the DJ marked, in loud hard dance the kicks run on through
    /// breakdowns and builds at the same rate as in drops; what sets a drop
    /// apart is the bass and the highs (hats, cymbals) both coming in.
    fn by_fullness(&self, p: &GenreProfile, bass: f32, highs: f32, kicks: u32, snares: u32, bar: usize) -> Section {
        // Once in a drop it takes a clear fall to leave it (a bar where the
        // bass sags a little is still the drop).
        let slack = if self.current == Section::Drop { 0.85 } else { 1.0 };
        // (No kick needed: on very fast tracks the kicks can go unheard.)
        let _ = kicks;
        if bass >= p.drop_bass * slack && highs >= p.drop_high * slack {
            return Section::Drop;
        }
        // Highs coming up with a snare roll while the bass is held back.
        if highs >= p.drop_high * 0.7 && bass < p.drop_bass && snares as usize >= bar / 2 {
            return Section::BuildUp;
        }
        if bass < p.melodic_bass {
            return Section::Melodic;
        }
        Section::Groove
    }

    fn decide(&mut self, guess: Section, on_the_one: bool) -> Option<Section> {
        // Music back after a short gap that wasn't before a drop: back to the part it was.
        let guess = if self.current == Section::Pause && guess == Section::Drop && !self.pause_before_a_drop() {
            self.past.back().map_or(Section::Groove, |p| p.0)
        } else {
            guess
        };
        if guess == self.current {
            self.candidate = None;
            return None;
        }
        let bar = self.profile.beats_per_bar.clamp(2, 12);
        // The pause (after at least a bar of the part before) and the drop
        // land at once, and a pause ends as soon as the music is back.
        let instant = (guess == Section::Pause && self.beats_in >= 2 * bar)
            || (guess == Section::Drop && ((self.current == Section::BuildUp && (self.profile.drop_high <= 0.0 || self.shown_beats >= bar)) || self.pause_before_a_drop()))
            || (self.current == Section::Pause && guess != Section::Pause && guess != Section::Drop);
        let held = match self.candidate {
            Some((s, k)) if s == guess => k + 1,
            _ => 1,
        };
        // Anything else: the new part has to hold for a moment, the old one
        // has had its phrase, and the change lands on the one.
        // (The first part heard needs no phrase behind it.)
        let first = self.past.is_empty();
        // A build-up rising out of a groove or breakdown needn't wait out the phrase:
        // two bars in is enough, or it shows only just before the drop.
        let hold = if guess == Section::BuildUp && matches!(self.current, Section::Groove | Section::Melodic) { 2 * bar } else { self.profile.hold_bars.clamp(1, 32) * bar };
        // Styles judged on fullness: leaving a drop takes two bars of the new
        // part (a bar's drum fill or one odd bar isn't a new part).
        let settle = if self.profile.drop_high > 0.0 && self.current == Section::Drop { (2 * bar).max(self.profile.settle_beats) } else { self.profile.settle_beats.max(1) };
        let ordinary = held >= settle && (first || self.beats_in >= hold && on_the_one);
        if instant || ordinary {
            self.past.push_back((self.current, self.beats_in));
            while self.past.len() > 24 {
                self.past.pop_front();
            }
            self.current = guess;
            self.candidate = None;
            self.shown_beats = 0;
            // A part that had to prove itself began when it was first heard.
            self.beats_in = if instant { 0 } else { held - 1 };
            Some(guess)
        } else {
            self.candidate = Some((guess, held));
            None
        }
    }
}

/// What one layer does in a section's look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayerLook {
    /// Leave it as it is.
    #[default]
    Keep,
    /// Play this clip (column).
    Play(usize),
    /// Stop the layer.
    Stop,
}

/// Per-section looks for the whole show (the layers keep their own part).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Looks {
    /// Switch looks automatically when the section changes.
    pub auto: bool,
    /// Palette for each section (None = keep).
    pub palette: [Option<usize>; 5],
    /// Brightness for each section, multiplied with the master.
    pub level: [f32; 5],
}

impl Default for Looks {
    fn default() -> Self {
        Looks { auto: false, palette: [None; 5], level: [0.8, 0.6, 0.85, 0.15, 1.0] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up track, beat by beat: what the analyser would report.
    fn beat_bands(kicks: u32, snares: u32, low: f32, high: f32, level: f32) -> impl Fn(&mut AudioBands) {
        move |a: &mut AudioBands| {
            a.hits[0] += kicks as u64;
            a.hits[1] += snares as u64;
            a.raw[AudioBand::Sub.index()] = low * 0.4;
            a.raw[AudioBand::Bass.index()] = low * 0.6;
            a.raw[AudioBand::High.index()] = high;
            a.raw[AudioBand::HighMid.index()] = 0.0;
            a.raw[AudioBand::Level.index()] = level;
        }
    }

    /// Run `beats` beats of a part through the detector (20 updates per beat)
    /// and return (beat, section) for every change.
    fn play(d: &mut SectionDetector, a: &mut AudioBands, beat: &mut f64, beats: u32, part: impl Fn(&mut AudioBands, u32)) -> Vec<(f64, Section)> {
        let mut out = Vec::new();
        for b in 0..beats {
            for k in 0..20 {
                if k == 0 {
                    part(a, b);
                }
                if let Some(s) = d.update(a, *beat) {
                    out.push((*beat, s));
                }
                *beat += 0.05;
            }
        }
        out
    }

    #[test]
    fn follows_a_track_through_its_sections() {
        let mut d = SectionDetector::default();
        let mut a = AudioBands::default();
        let mut beat = 0.0;
        // 16 bars of drop-level intro to learn what loud is, then the groove.
        let drop = |a: &mut AudioBands, _| beat_bands(1, 0, 1.0, 0.5, 1.0)(a);
        play(&mut d, &mut a, &mut beat, 32, drop);
        assert_eq!(d.current(), Section::Drop);
        let groove = |a: &mut AudioBands, _| beat_bands(1, 0, 0.5, 0.35, 0.65)(a);
        let ch = play(&mut d, &mut a, &mut beat, 32, groove);
        assert_eq!(d.current(), Section::Groove, "{ch:?}");
        // Breakdown: no kick, pads.
        let pads = |a: &mut AudioBands, b: u32| beat_bands(0, (b % 4 == 2) as u32, 0.12, 0.25, 0.4)(a);
        let ch = play(&mut d, &mut a, &mut beat, 32, pads);
        assert_eq!(d.current(), Section::Melodic, "{ch:?}");
        // Build: highs climb, snare roll speeds up.
        let build = |a: &mut AudioBands, b: u32| {
            let k = b as f32 / 32.0;
            beat_bands(0, 1 + b / 6, 0.1, 0.25 + 0.6 * k, 0.45 + 0.4 * k)(a)
        };
        let ch = play(&mut d, &mut a, &mut beat, 32, build);
        assert_eq!(d.current(), Section::BuildUp, "{ch:?}");
        // One beat of silence…
        let start = beat;
        let ch = play(&mut d, &mut a, &mut beat, 2, |a, _| beat_bands(0, 0, 0.01, 0.01, 0.01)(a));
        assert_eq!(d.current(), Section::Pause, "{ch:?}");
        assert!(ch[0].0 - start < 1.5, "pause caught late: {ch:?}");
        // …and the drop lands on its first beat.
        let start = beat;
        let ch = play(&mut d, &mut a, &mut beat, 8, drop);
        assert_eq!(d.current(), Section::Drop, "{ch:?}");
        assert!(ch[0].0 - start < 1.5, "drop caught late: {ch:?}");
    }

    /// From a live report: on loud hard techno only about half the kicks were
    /// heard, so some bars had just one, and the drop kept flipping to a
    /// breakdown and back though the bass never let up.
    #[test]
    fn a_drop_with_missed_kicks_stays_a_drop() {
        let mut d = SectionDetector::default();
        let mut a = AudioBands::default();
        let mut beat = 0.0;
        play(&mut d, &mut a, &mut beat, 32, |a, _| beat_bands(1, 0, 1.0, 0.5, 1.0)(a));
        assert_eq!(d.current(), Section::Drop);
        // 48 bars: each kick heard or missed at random, about half heard.
        let patchy = |a: &mut AudioBands, b: u32| {
            let k = ((b.wrapping_mul(2654435761) >> 16) & 1) as u32;
            beat_bands(k, 0, 1.0, 0.5, 1.0)(a)
        };
        let ch = play(&mut d, &mut a, &mut beat, 48 * 4, patchy);
        assert!(ch.is_empty(), "changed: {ch:?}");
        // Even 16 bars where no kick is heard at all, with the bass still
        // pounding, is the kick detector losing the kick, not a breakdown.
        let ch = play(&mut d, &mut a, &mut beat, 16 * 4, |a, _| beat_bands(0, 0, 1.0, 0.5, 1.0)(a));
        assert!(ch.is_empty(), "changed with the bass still full: {ch:?}");
        // A real breakdown (no kick, the bass gone) still shows.
        let ch = play(&mut d, &mut a, &mut beat, 48, |a, b| beat_bands(0, (b % 4 == 2) as u32, 0.12, 0.25, 0.4)(a));
        assert_eq!(d.current(), Section::Melodic, "{ch:?}");
    }

    // ---- Hard dance by ear: how full the low end is ----
    //
    // Worked out on six recorded sets, against the parts their tracks give
    // from their own files: the levelled sub read "drop" through two thirds
    // of the builds, grooves and breakdowns (the leveller turns a long break
    // back up). The un-levelled low end, against the fullest bar of the last
    // two minutes, does not.

    fn hard_dance() -> (SectionDetector, AudioBands, f64) {
        let mut d = SectionDetector::default();
        d.set_profile(crate::director::Genre::HardDance.profile());
        (d, AudioBands::default(), 0.0)
    }

    /// Hard dance as it is heard: `low` is the un-levelled sub and bass
    /// (1.0: a drop's kick and bass), the same all through the beat. Kicks
    /// are heard on half the beats, as on a loud master, and the levelled
    /// bands read full throughout, as the leveller has them in a long break.
    fn hd(low: f32, high: f32, level: f32) -> impl Fn(&mut AudioBands, u32) {
        move |a: &mut AudioBands, b: u32| {
            beat_bands((b % 2 == 0) as u32, 0, low, high, level)(a);
            a.values[AudioBand::Sub.index()] = 0.8;
            a.values[AudioBand::Bass.index()] = 0.8;
            a.values[AudioBand::High.index()] = 0.6;
        }
    }

    const DROP: (f32, f32, f32) = (1.0, 0.6, 1.0);
    /// No kick, no bass, soft highs.
    const BREAK: (f32, f32, f32) = (0.1, 0.2, 0.4);

    fn sound(p: (f32, f32, f32)) -> impl Fn(&mut AudioBands, u32) {
        hd(p.0, p.1, p.2)
    }

    /// Like `play`, with the sound shaped inside each beat:
    /// `part(bands, beat number, step 0..20)`.
    fn play_shaped(d: &mut SectionDetector, a: &mut AudioBands, beat: &mut f64, beats: u32, part: impl Fn(&mut AudioBands, u32, u32)) -> Vec<(f64, Section)> {
        let mut out = Vec::new();
        for b in 0..beats {
            for k in 0..20 {
                part(a, b, k);
                if let Some(s) = d.update(a, *beat) {
                    out.push((*beat, s));
                }
                *beat += 0.05;
            }
        }
        out
    }

    /// A kick on every beat: the low end at `peak` for the first quarter of
    /// the beat and `tail` for the rest.
    fn kicked(peak: f32, tail: f32, high: f32, level: f32) -> impl Fn(&mut AudioBands, u32, u32) {
        move |a: &mut AudioBands, _b: u32, k: u32| {
            if k == 0 {
                a.hits[0] += 1;
            }
            let low = if k < 5 { peak } else { tail };
            a.raw[AudioBand::Sub.index()] = low * 0.4;
            a.raw[AudioBand::Bass.index()] = low * 0.6;
            a.raw[AudioBand::High.index()] = high;
            a.raw[AudioBand::HighMid.index()] = 0.0;
            a.raw[AudioBand::Level.index()] = level;
        }
    }

    fn parts(changes: &[(f64, Section)]) -> Vec<Section> {
        changes.iter().map(|c| c.1).collect()
    }

    #[test]
    fn hard_dance_by_ear_goes_by_how_full_the_low_end_is() {
        let (mut d, mut a, mut beat) = hard_dance();
        play(&mut d, &mut a, &mut beat, 64, sound(DROP));
        assert_eq!(d.current(), Section::Drop);
        // The kick and bass go out and the highs soften: a breakdown, though
        // the levelled bands still read full.
        let ch = play(&mut d, &mut a, &mut beat, 32, sound(BREAK));
        assert_eq!(parts(&ch), [Section::Melodic], "{ch:?}");
        // They come back: the drop.
        let ch = play(&mut d, &mut a, &mut beat, 16, sound(DROP));
        assert_eq!(parts(&ch), [Section::Drop], "{ch:?}");
    }

    /// A drop's one-bar fill (the kick out for a bar) is still the drop; a
    /// bar and a half without the low end is not.
    #[test]
    fn the_drop_ends_a_bar_and_a_half_after_the_low_end_goes() {
        let (mut d, mut a, mut beat) = hard_dance();
        play(&mut d, &mut a, &mut beat, 64, sound(DROP));
        // (Six: the kick is back on the very beat the drop would have ended.)
        for gap in [4, 5, 6] {
            let ch = play(&mut d, &mut a, &mut beat, gap, hd(0.1, 0.6, 0.8));
            let back = play(&mut d, &mut a, &mut beat, 16, sound(DROP));
            assert!(ch.is_empty() && back.is_empty(), "{gap} beats without the kick changed the part: {ch:?} {back:?}");
        }
        // Two bars where it sags to two thirds are the drop still.
        let ch = play(&mut d, &mut a, &mut beat, 8, hd(0.65, 0.6, 0.9));
        let back = play(&mut d, &mut a, &mut beat, 16, sound(DROP));
        assert!(ch.is_empty() && back.is_empty(), "{ch:?} {back:?}");
        let start = beat;
        let ch = play(&mut d, &mut a, &mut beat, 16, sound(BREAK));
        assert_eq!(parts(&ch), [Section::Melodic], "{ch:?}");
        assert!((5.9..6.1).contains(&(ch[0].0 - start)), "left {:.2} beats in", ch[0].0 - start);
    }

    /// Groove: the kick running short of full, or the highs up without the
    /// bass (as the track's own parts have it). Breakdown: neither.
    #[test]
    fn short_of_full_a_running_kick_makes_a_groove_and_no_kick_a_breakdown() {
        let (mut d, mut a, mut beat) = hard_dance();
        play_shaped(&mut d, &mut a, &mut beat, 64, kicked(1.6, 0.8, 0.6, 1.0));
        assert_eq!(d.current(), Section::Drop);
        // The kick alone and dull: a third as much low end, still pumping.
        let ch = play_shaped(&mut d, &mut a, &mut beat, 32, kicked(1.0, 0.1, 0.1, 0.6));
        assert_eq!(parts(&ch), [Section::Groove], "{ch:?}");
        // As much low end held under soft pads, no kick.
        let ch = play(&mut d, &mut a, &mut beat, 32, hd(0.325, 0.1, 0.5));
        assert_eq!(parts(&ch), [Section::Melodic], "{ch:?}");
        // Hats and a bright riff over a light kick: the rhythm is running.
        let ch = play_shaped(&mut d, &mut a, &mut beat, 32, kicked(0.3, 0.1, 0.5, 0.6));
        assert_eq!(parts(&ch), [Section::Groove], "{ch:?}");
        // The same hats and riff with no kick at all are a breakdown, however
        // bright. (Measured against eleven of the DJ's tracks: with no kick in
        // the track, by ear said groove a fifth of the time, on the highs alone.)
        let ch = play(&mut d, &mut a, &mut beat, 32, hd(0.1, 0.5, 0.6));
        assert_eq!(parts(&ch), [Section::Melodic], "{ch:?}");
    }

    /// The moment that matters most. After a break the low end back at full
    /// is the drop within the beat, not a beat or two later.
    #[test]
    fn the_low_end_back_at_full_after_a_break_is_the_drop_within_the_beat() {
        let (mut d, mut a, mut beat) = hard_dance();
        play(&mut d, &mut a, &mut beat, 64, sound(DROP));
        play(&mut d, &mut a, &mut beat, 32, sound(BREAK));
        assert_eq!(d.current(), Section::Melodic);
        let start = beat;
        let ch = play(&mut d, &mut a, &mut beat, 8, sound(DROP));
        assert_eq!(parts(&ch), [Section::Drop], "{ch:?}");
        assert!(ch[0].0 - start < 0.25, "the drop came {:.2} beats late", ch[0].0 - start);
    }

    /// A track quieter than the one before: its drop doesn't reach what
    /// "full" was, but the kick and bass back after a break is a drop all the
    /// same (two beats in, to be sure), and it holds.
    #[test]
    fn a_quieter_tracks_low_end_back_after_a_break_is_still_a_drop() {
        let (mut d, mut a, mut beat) = hard_dance();
        play(&mut d, &mut a, &mut beat, 64, sound(DROP));
        play(&mut d, &mut a, &mut beat, 32, sound(BREAK));
        let start = beat;
        let ch = play(&mut d, &mut a, &mut beat, 64, hd(0.5, 0.6, 0.8));
        assert_eq!(parts(&ch), [Section::Drop], "{ch:?}");
        assert!((1.9..2.1).contains(&(ch[0].0 - start)), "{:.2} beats", ch[0].0 - start);
    }

    /// Without a break before it, as much low end is not a drop: a groove
    /// that fills out a little stays a groove.
    #[test]
    fn short_of_full_with_no_break_before_it_is_not_a_drop() {
        let (mut d, mut a, mut beat) = hard_dance();
        play_shaped(&mut d, &mut a, &mut beat, 64, kicked(1.6, 0.8, 0.6, 1.0));
        play_shaped(&mut d, &mut a, &mut beat, 32, kicked(1.0, 0.1, 0.4, 0.6));
        assert_eq!(d.current(), Section::Groove);
        let ch = play_shaped(&mut d, &mut a, &mut beat, 32, kicked(1.2, 0.3, 0.4, 0.7));
        assert!(ch.is_empty(), "{ch:?}");
    }

    /// One big hit in a break (a boom, a tom) is not the drop: the lights go
    /// to it and are back within two beats.
    #[test]
    fn a_lone_boom_in_a_break_is_not_kept_as_a_drop() {
        let (mut d, mut a, mut beat) = hard_dance();
        play(&mut d, &mut a, &mut beat, 64, sound(DROP));
        play(&mut d, &mut a, &mut beat, 32, sound(BREAK));
        let start = beat;
        let mut ch = play(&mut d, &mut a, &mut beat, 1, hd(1.0, 0.3, 0.8));
        ch.extend(play(&mut d, &mut a, &mut beat, 15, sound(BREAK)));
        assert_eq!(parts(&ch), [Section::Drop, Section::Melodic], "{ch:?}");
        assert!(ch[1].0 - start <= 2.05, "{:.2} beats as a drop", ch[1].0 - start);
    }

    /// The classic: the kick stops, one kick alone a bar later, a bar of
    /// nothing, then the drop. The lone kick is a hit; the drop lands within
    /// the beat all the same.
    #[test]
    fn a_kick_alone_a_bar_before_the_drop_does_not_hold_the_drop_up() {
        let (mut d, mut a, mut beat) = hard_dance();
        play(&mut d, &mut a, &mut beat, 64, sound(DROP));
        play(&mut d, &mut a, &mut beat, 4, sound(BREAK));
        d.take_landed();
        let ch = play(&mut d, &mut a, &mut beat, 1, hd(1.0, 0.3, 0.8));
        assert!(ch.is_empty() && d.take_landed(), "the lone kick: {ch:?}");
        play(&mut d, &mut a, &mut beat, 4, sound(BREAK));
        assert_ne!(d.current(), Section::Drop, "nine beats with one kick in them is not the drop going on");
        let start = beat;
        let ch = play(&mut d, &mut a, &mut beat, 8, sound(DROP));
        assert_eq!(parts(&ch), [Section::Drop], "{ch:?}");
        assert!(ch[0].0 - start < 0.25, "{:.2} beats late", ch[0].0 - start);
    }

    /// Music that really goes lively and calm every two bars still gets
    /// parts of four bars at least: a look needs that long to be seen.
    #[test]
    fn groove_and_breakdown_last_four_bars_at_least() {
        let (mut d, mut a, mut beat) = hard_dance();
        play(&mut d, &mut a, &mut beat, 64, sound(DROP));
        play(&mut d, &mut a, &mut beat, 32, hd(0.3, 0.4, 0.7));
        let mut ch = Vec::new();
        for _ in 0..8 {
            ch.extend(play(&mut d, &mut a, &mut beat, 8, hd(0.3, 0.05, 0.7)));
            ch.extend(play(&mut d, &mut a, &mut beat, 8, hd(0.3, 0.4, 0.7)));
        }
        let gaps: Vec<f64> = ch.windows(2).map(|w| w[1].0 - w[0].0).collect();
        assert!(gaps.iter().all(|g| *g >= 12.9), "beats between changes: {gaps:?}");
    }

    /// Booms a bar apart in a break: the first is taken for the drop and
    /// given up; the next ones are hits, not the part going back and forth.
    #[test]
    fn booms_a_bar_apart_in_a_break_do_not_flap_the_part() {
        let (mut d, mut a, mut beat) = hard_dance();
        play(&mut d, &mut a, &mut beat, 64, sound(DROP));
        play(&mut d, &mut a, &mut beat, 32, sound(BREAK));
        let mut ch = Vec::new();
        for _ in 0..4 {
            ch.extend(play(&mut d, &mut a, &mut beat, 1, hd(1.0, 0.3, 0.8)));
            ch.extend(play(&mut d, &mut a, &mut beat, 3, sound(BREAK)));
        }
        assert_eq!(parts(&ch)[..2], [Section::Drop, Section::Melodic], "{ch:?}");
        assert_eq!(ch.iter().filter(|c| c.1 == Section::Drop).count(), 1, "{ch:?}");
    }

    /// A gap of nearly two bars in a drop: the lights go calm for its last
    /// beats, and the drop is back within the beat (it has only just been left).
    #[test]
    fn a_drop_just_left_is_back_within_the_beat_when_the_low_end_returns() {
        let (mut d, mut a, mut beat) = hard_dance();
        play(&mut d, &mut a, &mut beat, 64, sound(DROP));
        let ch = play(&mut d, &mut a, &mut beat, 7, sound(BREAK));
        assert_eq!(parts(&ch), [Section::Melodic], "{ch:?}");
        let start = beat;
        let ch = play(&mut d, &mut a, &mut beat, 8, sound(DROP));
        assert_eq!(parts(&ch), [Section::Drop], "{ch:?}");
        assert!(ch[0].0 - start < 0.25, "{:.2} beats late", ch[0].0 - start);
    }

    /// The kick back after a bar without it, inside a drop, and full power
    /// arriving out of a groove: the hit lands at once (`take_landed`). In
    /// the drop the part stays; out of the groove it follows a beat on, once
    /// that beat has been full all through.
    #[test]
    fn the_low_end_landing_after_a_bar_without_it_is_a_hit_at_once() {
        let (mut d, mut a, mut beat) = hard_dance();
        play(&mut d, &mut a, &mut beat, 64, sound(DROP));
        assert!(!d.take_landed(), "a drop running on lands nothing");
        play(&mut d, &mut a, &mut beat, 4, hd(0.1, 0.6, 0.8));
        assert!(!d.take_landed());
        let ch = play(&mut d, &mut a, &mut beat, 1, sound(DROP));
        assert!(ch.is_empty() && d.take_landed(), "the kick back in the drop: {ch:?}");
        assert!(!d.take_landed(), "once per landing");
        // A groove with the low end half in, a bar's fill without it (too
        // short for a break), then full power.
        play(&mut d, &mut a, &mut beat, 31, sound(DROP));
        play(&mut d, &mut a, &mut beat, 32, hd(0.45, 0.5, 0.6));
        assert_eq!(d.current(), Section::Melodic);
        play(&mut d, &mut a, &mut beat, 4, hd(0.1, 0.5, 0.6));
        d.take_landed();
        let start = beat;
        let ch = play(&mut d, &mut a, &mut beat, 1, sound(DROP));
        assert!(ch.is_empty() && d.take_landed(), "full power out of a groove: {ch:?}");
        let ch = play(&mut d, &mut a, &mut beat, 3, sound(DROP));
        assert_eq!(parts(&ch), [Section::Drop], "{ch:?}");
        assert!((0.9..1.1).contains(&(ch[0].0 - start)), "{:.2}", ch[0].0 - start);
    }

    /// Without a landing to vouch for it, one full beat out of a groove is not
    /// yet a drop, nor are two or three: a bar is. (Two were, until it was
    /// counted: 58% of the grooves in 32 of the DJ's tracks were shown as drops.)
    #[test]
    fn one_full_beat_out_of_a_groove_is_not_a_drop() {
        let (mut d, mut a, mut beat) = hard_dance();
        play(&mut d, &mut a, &mut beat, 64, sound(DROP));
        play_shaped(&mut d, &mut a, &mut beat, 32, kicked(0.9, 0.3, 0.5, 0.6));
        assert_eq!(d.current(), Section::Groove);
        let mut ch = play(&mut d, &mut a, &mut beat, 1, sound(DROP));
        ch.extend(play_shaped(&mut d, &mut a, &mut beat, 8, kicked(0.9, 0.3, 0.5, 0.6)));
        assert!(ch.is_empty(), "{ch:?}");
        let start = beat;
        let ch = play(&mut d, &mut a, &mut beat, 6, sound(DROP));
        assert_eq!(parts(&ch), [Section::Drop], "{ch:?}");
        assert!((3.9..4.1).contains(&(ch[0].0 - start)), "{:.2}", ch[0].0 - start);
    }

    /// From a set by ear on 26 December: the grooves of Hard Beat and Part of
    /// Me were drops from end to end. A few loud beats set one off, and it
    /// held at two thirds of a drop's low end, where most grooves are. After four bars short of a drop it is a groove.
    #[test]
    fn a_groove_with_some_loud_beats_does_not_stay_a_drop() {
        let (mut d, mut a, mut beat) = hard_dance();
        play(&mut d, &mut a, &mut beat, 64, sound(DROP));
        play(&mut d, &mut a, &mut beat, 32, sound(BREAK));
        play(&mut d, &mut a, &mut beat, 4, sound(DROP));
        assert_eq!(d.current(), Section::Drop);
        // (The low end at three quarters of the yardstick, a kick on every beat.)
        let ch = play_shaped(&mut d, &mut a, &mut beat, 48, kicked(0.9, 0.5, 0.5, 0.6));
        assert_eq!(parts(&ch), [Section::Groove], "{ch:?}");
        // A drop goes on for as long as it is one.
        play(&mut d, &mut a, &mut beat, 32, sound(BREAK));
        let ch = play(&mut d, &mut a, &mut beat, 64, sound(DROP));
        assert_eq!(parts(&ch), [Section::Drop], "{ch:?}");
    }

    /// By ear there was no build-up at all: in that set they were shown as
    /// breakdowns. With the kick and bass out and the highs and mids still up
    /// it is one, for sixteen bars at most; with those down too, a breakdown.
    #[test]
    fn the_rest_still_up_without_the_kick_is_a_build_up_by_ear() {
        let (mut d, mut a, mut beat) = hard_dance();
        let with_mids = |low: f32, high: f32, mid: f32| {
            move |a: &mut AudioBands, b: u32| {
                hd(low, high, 0.6)(a, b);
                a.raw[AudioBand::LowMid.index()] = mid;
            }
        };
        play(&mut d, &mut a, &mut beat, 64, with_mids(1.0, 1.0, 1.0));
        assert_eq!(d.current(), Section::Drop);
        play(&mut d, &mut a, &mut beat, 32, with_mids(0.02, 0.8, 0.8));
        assert_eq!(d.current(), Section::BuildUp);
        play(&mut d, &mut a, &mut beat, 48, with_mids(0.02, 0.8, 0.8));
        assert_eq!(d.current(), Section::Melodic, "it led nowhere");
        play(&mut d, &mut a, &mut beat, 32, with_mids(1.0, 1.0, 1.0));
        play(&mut d, &mut a, &mut beat, 32, with_mids(0.02, 0.2, 0.2));
        assert_eq!(d.current(), Section::Melodic);
    }

    /// "Full" is the fullest bar of the last two minutes of music (320
    /// beats): a quieter track is judged against the louder one before it
    /// until that has gone by, then against itself.
    #[test]
    fn full_is_judged_against_the_last_two_minutes_of_music() {
        let (mut d, mut a, mut beat) = hard_dance();
        play(&mut d, &mut a, &mut beat, 64, sound(DROP));
        play(&mut d, &mut a, &mut beat, 200, hd(0.3, 0.5, 0.6));
        assert_eq!(d.current(), Section::Melodic, "a third of what full was");
        play(&mut d, &mut a, &mut beat, 150, hd(0.3, 0.5, 0.6));
        assert_eq!(d.current(), Section::Drop, "the loud track is two minutes gone: this is what full is now");
    }

    /// Silence between tracks doesn't run the two minutes down.
    #[test]
    fn silence_does_not_wear_down_what_full_is() {
        let (mut d, mut a, mut beat) = hard_dance();
        play(&mut d, &mut a, &mut beat, 64, sound(DROP));
        play(&mut d, &mut a, &mut beat, 400, |a, _| beat_bands(0, 0, 0.0, 0.0, 0.0)(a));
        let ch = play(&mut d, &mut a, &mut beat, 32, hd(0.3, 0.5, 0.6));
        assert_eq!(d.current(), Section::Melodic, "{ch:?}");
        assert!(!ch.iter().any(|c| c.1 == Section::Drop), "{ch:?}");
    }

    /// The first track after a start: with nothing heard it reads as full,
    /// whatever it is; with the full level kept from last time it is judged
    /// against that.
    #[test]
    fn a_full_level_kept_from_before_judges_the_first_track() {
        let (mut d, mut a, mut beat) = hard_dance();
        play(&mut d, &mut a, &mut beat, 32, hd(0.3, 0.5, 0.6));
        assert_eq!(d.current(), Section::Drop, "nothing to judge it against");
        let (mut d, mut a, mut beat) = hard_dance();
        // (As `PlaceCheck::full_level` gives it: 0.8 of the fullest heard.)
        d.remember_full(0.8);
        play(&mut d, &mut a, &mut beat, 32, hd(0.3, 0.5, 0.6));
        assert_eq!(d.current(), Section::Melodic);
    }

    /// The silence before a drop is a pause, and the low end landing after
    /// it is the drop within the beat.
    #[test]
    fn hard_dance_by_ear_a_bar_of_silence_then_the_low_end_is_the_drop_at_once() {
        let (mut d, mut a, mut beat) = hard_dance();
        play(&mut d, &mut a, &mut beat, 64, sound(DROP));
        let ch = play(&mut d, &mut a, &mut beat, 4, |a, _| beat_bands(0, 0, 0.0, 0.0, 0.0)(a));
        assert_eq!(parts(&ch), [Section::Pause], "{ch:?}");
        let start = beat;
        let ch = play(&mut d, &mut a, &mut beat, 8, sound(DROP));
        assert_eq!(parts(&ch), [Section::Drop], "{ch:?}");
        assert!(ch[0].0 - start < 0.25, "{:.2} beats late", ch[0].0 - start);
    }

    /// A beat or two of silence inside a drop (a cut): a pause, and the drop
    /// goes on when the music is back, with no other part in between.
    #[test]
    fn a_short_cut_in_a_drop_goes_back_to_the_drop() {
        let (mut d, mut a, mut beat) = hard_dance();
        play(&mut d, &mut a, &mut beat, 64, sound(DROP));
        let mut ch = play(&mut d, &mut a, &mut beat, 2, |a, _| beat_bands(0, 0, 0.0, 0.0, 0.0)(a));
        let start = beat;
        ch.extend(play(&mut d, &mut a, &mut beat, 8, sound(DROP)));
        assert_eq!(parts(&ch), [Section::Pause, Section::Drop], "{ch:?}");
        assert!(ch[1].0 - start <= 1.05, "back {:.2} beats after the music", ch[1].0 - start);
    }


    /// Like `play`, with the place in the track known: the bar number counts
    /// up from `*beat / 4`, and `ahead(bar)` is what the track's waveform
    /// says around that bar's first beat.
    fn play_in_track(d: &mut SectionDetector, a: &mut AudioBands, beat: &mut f64, beats: u32, part: impl Fn(&mut AudioBands, u32), ahead: impl Fn(i64) -> Option<Ahead>) -> Vec<(f64, Section)> {
        let mut out = Vec::new();
        for b in 0..beats {
            for k in 0..20 {
                if k == 0 {
                    part(a, b);
                }
                let bar = ((*beat + 1e-6) / 4.0).floor() as i64;
                d.follow_track(Some(TrackBar { bar, ahead: ahead(bar) }));
                if let Some(s) = d.update(a, *beat) {
                    out.push((*beat, s));
                }
                *beat += 0.05;
            }
        }
        out
    }

    /// From three recorded sets: with the place in the track known, the
    /// track's own waveform shows the bass coming in on a 4-bar line before it
    /// is heard, so the drop lands on that line and not a moment late.
    #[test]
    fn hard_dance_sees_the_drop_coming_on_the_tracks_line() {
        let (mut d, mut a, mut beat) = hard_dance();
        let flat = |_| Some(Ahead { before: 0.3, after: 0.3, wave_after: 0.7 });
        play_in_track(&mut d, &mut a, &mut beat, 8, sound(DROP), flat);
        play_in_track(&mut d, &mut a, &mut beat, 24, sound(BREAK), flat);
        assert_eq!(d.current(), Section::Melodic);
        // Bar 8: the track's bass comes in. The sound heard is still the break
        // (the analyser is a moment behind), and the lights are already on the drop.
        let ch = play_in_track(&mut d, &mut a, &mut beat, 1, sound(BREAK), |bar| Some(if bar == 8 { Ahead { before: 0.3, after: 0.9, wave_after: 0.9 } } else { Ahead { before: 0.9, after: 0.9, wave_after: 0.9 } }));
        assert!(matches!(ch[..], [(b, Section::Drop)] if (b - 32.0).abs() < 0.01), "the drop lands on the line: {ch:?}");
        // And it stays while the heard sound catches up over the next bar.
        let ch = play_in_track(&mut d, &mut a, &mut beat, 3, sound(BREAK), |_| Some(Ahead { before: 0.9, after: 0.9, wave_after: 0.9 }));
        assert_eq!(ch, vec![], "no flipping back before the sound has caught up");
        let ch = play_in_track(&mut d, &mut a, &mut beat, 28, sound(DROP), |_| Some(Ahead { before: 0.9, after: 0.9, wave_after: 0.9 }));
        assert_eq!(ch, vec![]);
        // The bass going out on a line is seen the same way.
        let ch = play_in_track(&mut d, &mut a, &mut beat, 1, sound(DROP), |bar| Some(if bar == 16 { Ahead { before: 0.9, after: 0.2, wave_after: 0.3 } } else { Ahead { before: 0.2, after: 0.2, wave_after: 0.3 } }));
        assert!(matches!(ch[..], [(b, Section::Melodic)] if (b - 64.0).abs() < 0.01), "{ch:?}");
    }

    /// A build-up the track's waveform announced on a line (the bass going
    /// out, the rest still loud) is not overruled by ear: with the low end
    /// out, a build-up and a breakdown sound the same. It holds until the
    /// drop lands, or for eight bars.
    #[test]
    fn hard_dance_a_build_up_the_track_announced_holds_while_the_low_end_is_out() {
        let going_out = |bar| Some(if bar == 4 { Ahead { before: 0.9, after: 0.2, wave_after: 0.7 } } else { Ahead { before: 0.2, after: 0.2, wave_after: 0.7 } });
        let (mut d, mut a, mut beat) = hard_dance();
        play_in_track(&mut d, &mut a, &mut beat, 16, sound(DROP), |_| Some(Ahead { before: 0.9, after: 0.9, wave_after: 0.9 }));
        let ch = play_in_track(&mut d, &mut a, &mut beat, 24, sound(BREAK), going_out);
        assert_eq!(parts(&ch), [Section::BuildUp], "{ch:?}");
        let start = beat;
        let ch = play_in_track(&mut d, &mut a, &mut beat, 4, sound(DROP), going_out);
        assert_eq!(parts(&ch), [Section::Drop], "{ch:?}");
        assert!(ch[0].0 - start < 0.25, "{:.2} beats late", ch[0].0 - start);
        // No drop comes: after eight bars it is a breakdown by ear after all.
        let (mut d, mut a, mut beat) = hard_dance();
        play_in_track(&mut d, &mut a, &mut beat, 16, sound(DROP), |_| Some(Ahead { before: 0.9, after: 0.9, wave_after: 0.9 }));
        let ch = play_in_track(&mut d, &mut a, &mut beat, 48, sound(BREAK), going_out);
        assert_eq!(parts(&ch), [Section::BuildUp, Section::Melodic], "{ch:?}");
        assert!((48.0..49.01).contains(&ch[1].0), "{ch:?}");
    }

    /// With the place in the track known, a drop the waveform didn't see
    /// ending is left on the track's next 4-bar line (it looked messy landing
    /// on any bar); without the place, a bar and a half after the low end went.
    #[test]
    fn hard_dance_leaving_a_drop_waits_for_the_tracks_four_bar_line() {
        let run = |in_track: bool| {
            let (mut d, mut a, mut beat) = hard_dance();
            let flat = |_| Some(Ahead { before: 0.8, after: 0.8, wave_after: 0.8 });
            let mut ch = Vec::new();
            // 3 bars of drop, then the low end goes out mid-phrase for good.
            for (beats, heard) in [(12, DROP), (52, BREAK)] {
                ch.extend(if in_track { play_in_track(&mut d, &mut a, &mut beat, beats, sound(heard), flat) } else { play(&mut d, &mut a, &mut beat, beats, sound(heard)) });
            }
            ch.into_iter().find(|c| c.1 == Section::Melodic).map(|c| c.0)
        };
        let free = run(false).expect("changes without the track");
        assert!((17.9..18.1).contains(&free), "without the place, a bar and a half in: {free}");
        let lined = run(true).expect("changes with the track");
        assert!((32.0..33.01).contains(&lined), "with the place it lands at bar 8's line: {lined}");
    }

    /// A track's parts worked out ahead of time (`trackparts`) rule while they
    /// are handed over: the sound can't pull the part elsewhere (on four
    /// recorded sets the live rules called three quarters of the DJ's
    /// build-ups drops), and the change lands when the track's bar does.
    #[test]
    fn hard_dance_follows_the_tracks_own_parts_while_they_are_known() {
        let mut d = SectionDetector::default();
        d.set_profile(crate::director::Genre::HardDance.profile());
        let (mut a, mut beat) = (AudioBands::default(), 0.0);
        // Heard all along: the low end full, a drop to the live rules.
        let full = sound(DROP);
        play(&mut d, &mut a, &mut beat, 32, &full);
        assert_eq!(d.current(), Section::Drop);
        assert!(!d.following_map());
        // The track says this is its build-up.
        d.follow_map(Some(Section::BuildUp));
        assert!(d.following_map());
        let ch = play(&mut d, &mut a, &mut beat, 1, &full);
        assert_eq!(ch.first().map(|c| c.1), Some(Section::BuildUp), "{ch:?}");
        let ch = play(&mut d, &mut a, &mut beat, 30, &full);
        assert!(ch.is_empty(), "the sound pulled it away: {ch:?}");
        // Neither the waveform's look-ahead nor a drop the sound confirmed moves it.
        let ch = play_in_track(&mut d, &mut a, &mut beat, 1, &full, |bar| Some(if bar == 16 { Ahead { before: 0.2, after: 0.9, wave_after: 0.9 } } else { Ahead { before: 0.9, after: 0.9, wave_after: 0.9 } }));
        assert!(ch.is_empty(), "{ch:?}");
        d.follow_track(None);
        assert_eq!(d.confirm_drop(), None);
        assert_eq!(d.current(), Section::BuildUp);
        // The track's drop starts: at once, not when a beat ends.
        beat += 0.3;
        d.follow_map(Some(Section::Drop));
        let at = beat;
        let ch = play(&mut d, &mut a, &mut beat, 1, &full);
        assert!(matches!(ch[..], [(b, Section::Drop)] if (b - at).abs() < 0.01), "{ch:?}");
        // A groove, with the low end full all the while.
        d.follow_map(Some(Section::Groove));
        let ch = play(&mut d, &mut a, &mut beat, 16, &full);
        assert_eq!(ch.iter().map(|c| c.1).collect::<Vec<_>>(), [Section::Groove]);
        // A gap of three beats in the track is part of the music: from the
        // recordings, 8 of 9 pauses called there were over within a beat or
        // so, one after 20 ms, and changed the look twice each.
        let ch = play(&mut d, &mut a, &mut beat, 3, |a, _| beat_bands(0, 0, 0.0, 0.0, 0.0)(a));
        assert!(ch.is_empty(), "{ch:?}");
        let ch = play(&mut d, &mut a, &mut beat, 8, &full);
        assert!(ch.is_empty(), "{ch:?}");
        // Real silence is still a pause, and when the music is back, the track's part again.
        let ch = play(&mut d, &mut a, &mut beat, 6, |a, _| beat_bands(0, 0, 0.0, 0.0, 0.0)(a));
        assert_eq!(ch.iter().map(|c| c.1).collect::<Vec<_>>(), [Section::Pause], "{ch:?}");
        let ch = play(&mut d, &mut a, &mut beat, 2, &full);
        assert_eq!(ch.first().map(|c| c.1), Some(Section::Groove), "{ch:?}");
        // The parts no longer known (the place lost, or not believed): the
        // sound decides again, in its own time, from where things stand.
        d.follow_map(None);
        let ch = play(&mut d, &mut a, &mut beat, 1, &full);
        assert!(ch.is_empty(), "no jump the moment it lets go: {ch:?}");
        let ch = play(&mut d, &mut a, &mut beat, 47, &full);
        assert_eq!(ch.last().map(|c| c.1), Some(Section::Drop), "{ch:?}");
    }

    /// Worked out on hard dance tracks, the parts from a track's file are for
    /// that style only: other styles go on as they were.
    #[test]
    fn other_styles_do_not_follow_parts_worked_out_from_the_file() {
        let mut d = SectionDetector::default();
        let (mut a, mut beat) = (AudioBands::default(), 0.0);
        let drop = |a: &mut AudioBands, _| beat_bands(1, 0, 1.0, 0.5, 1.0)(a);
        play(&mut d, &mut a, &mut beat, 32, drop);
        assert_eq!(d.current(), Section::Drop);
        d.follow_map(Some(Section::Melodic));
        assert!(!d.following_map());
        let ch = play(&mut d, &mut a, &mut beat, 16, drop);
        assert!(ch.is_empty(), "{ch:?}");
    }

    /// From a recording: style auto-detect took a 128 BPM track for EDM and
    /// stayed there for two more hard dance tracks, whose parts then went
    /// unfollowed though each was recognised. A style Kickline guessed
    /// doesn't overrule the playing track's own parts.
    #[test]
    fn a_guessed_style_still_follows_the_tracks_own_parts() {
        let mut d = SectionDetector::default();
        let (mut a, mut beat) = (AudioBands::default(), 0.0);
        let drop = |a: &mut AudioBands, _| beat_bands(1, 0, 1.0, 0.5, 1.0)(a);
        play(&mut d, &mut a, &mut beat, 32, drop);
        d.follow_map_in_every_style(true);
        d.follow_map(Some(Section::Melodic));
        assert!(d.following_map());
        let ch = play(&mut d, &mut a, &mut beat, 4, drop);
        assert_eq!(ch.iter().map(|c| c.1).collect::<Vec<_>>(), [Section::Melodic], "{ch:?}");
    }

    /// A drop the sound confirmed ends a build-up or a pause at once (that is
    /// what a drop follows). From a groove or a breakdown it is left to the
    /// usual rules: the hit still shows, the part isn't forced.
    #[test]
    fn a_confirmed_drop_ends_a_build_at_once() {
        let (mut d, mut a, mut beat) = hard_dance();
        // (By ear a build-up can't be told: this one is the track's waveform
        // showing the bass going out on a line with the rest still loud.)
        play_in_track(&mut d, &mut a, &mut beat, 16, sound(DROP), |_| Some(Ahead { before: 0.9, after: 0.9, wave_after: 0.9 }));
        play_in_track(&mut d, &mut a, &mut beat, 8, sound(BREAK), |bar| Some(if bar == 4 { Ahead { before: 0.9, after: 0.2, wave_after: 0.7 } } else { Ahead { before: 0.2, after: 0.2, wave_after: 0.7 } }));
        assert_eq!(d.current(), Section::BuildUp);
        assert_eq!(d.confirm_drop(), Some(Section::Drop));
        assert_eq!((d.current(), d.beats_in), (Section::Drop, 0));
        assert_eq!(d.confirm_drop(), None, "already there");
        // The sound heard is still the build for a moment: no flipping straight back.
        let ch = play(&mut d, &mut a, &mut beat, 4, sound(BREAK));
        assert_eq!(ch, vec![], "{ch:?}");
        let (mut d, mut a, mut beat) = hard_dance();
        play(&mut d, &mut a, &mut beat, 16, sound(DROP));
        play(&mut d, &mut a, &mut beat, 32, sound(BREAK));
        assert_eq!(d.current(), Section::Melodic);
        assert_eq!(d.confirm_drop(), None);
        assert_eq!(d.current(), Section::Melodic);
    }

    /// One quiet beat (an EQ cut while mixing) is not a pause.
    #[test]
    fn hard_dance_one_quiet_beat_is_not_a_pause() {
        let (mut d, mut a, mut beat) = hard_dance();
        play(&mut d, &mut a, &mut beat, 64, sound(DROP));
        let ch = play(&mut d, &mut a, &mut beat, 1, |a, _| beat_bands(0, 0, 0.0, 0.0, 0.0)(a));
        let back = play(&mut d, &mut a, &mut beat, 16, sound(DROP));
        assert!(ch.is_empty() && back.is_empty(), "{ch:?} {back:?}");
    }

    /// Real songs move in phrases: a part lasts at least eight bars, and
    /// ordinary changes land on the first beat of a bar. (The report from a
    /// drum & bass set showed a change every five seconds.)
    #[test]
    fn parts_last_at_least_eight_bars_and_change_on_the_one() {
        let mut d = SectionDetector::default();
        let mut a = AudioBands::default();
        let mut beat = 0.0;
        play(&mut d, &mut a, &mut beat, 32, |a, _| beat_bands(1, 0, 1.0, 0.5, 1.0)(a));
        // Music that flips between groove and breakdown every two bars.
        let ch = play(&mut d, &mut a, &mut beat, 160, |a, b| {
            if (b / 8) % 2 == 0 { beat_bands(1, 0, 0.5, 0.35, 0.65)(a) } else { beat_bands(0, (b % 4 == 2) as u32, 0.12, 0.25, 0.4)(a) }
        });
        assert!(!ch.is_empty());
        for w in ch.windows(2) {
            assert!(w[1].0 - w[0].0 >= 31.9, "changed after {:.1} beats: {ch:?}", w[1].0 - w[0].0);
        }
        for c in &ch {
            assert_eq!((c.0.floor() as i64).rem_euclid(4), 0, "not on the one: {ch:?}");
        }
    }

    /// After the drop lands, a build-up sound a bar later doesn't take it straight back.
    #[test]
    fn a_drop_holds_its_phrase() {
        let mut d = SectionDetector::default();
        let mut a = AudioBands::default();
        let mut beat = 0.0;
        let drop = |a: &mut AudioBands, _| beat_bands(1, 0, 1.0, 0.5, 1.0)(a);
        play(&mut d, &mut a, &mut beat, 32, drop);
        let build = |a: &mut AudioBands, b: u32| {
            let k = b as f32 / 32.0;
            beat_bands(0, 1 + b / 6, 0.1, 0.25 + 0.6 * k, 0.45 + 0.4 * k)(a)
        };
        play(&mut d, &mut a, &mut beat, 40, build);
        assert_eq!(d.current(), Section::BuildUp);
        let ch = play(&mut d, &mut a, &mut beat, 4, drop);
        assert_eq!(ch.last().map(|c| c.1), Some(Section::Drop));
        let ch = play(&mut d, &mut a, &mut beat, 16, build);
        assert!(ch.is_empty(), "{ch:?}");
        assert_eq!(d.current(), Section::Drop);
    }

    /// Gaps in a snare roll aren't pauses: the report showed Pause and
    /// Build-up swapping every second or two while a track was mixed in.
    #[test]
    fn gaps_in_a_build_dont_ping_pong_with_pauses() {
        let mut d = SectionDetector::default();
        let mut a = AudioBands::default();
        let mut beat = 0.0;
        play(&mut d, &mut a, &mut beat, 32, |a, _| beat_bands(1, 0, 1.0, 0.5, 1.0)(a));
        let groove = |a: &mut AudioBands, _| beat_bands(1, 0, 0.5, 0.35, 0.65)(a);
        play(&mut d, &mut a, &mut beat, 40, groove);
        assert_eq!(d.current(), Section::Groove);
        // A beat of near-silence every six beats.
        let ch = play(&mut d, &mut a, &mut beat, 48, |a, b| if b % 6 == 5 { beat_bands(0, 0, 0.01, 0.01, 0.01)(a) } else { groove(a, b) });
        let pauses = ch.iter().filter(|c| c.1 == Section::Pause).count();
        assert!((1..=4).contains(&pauses), "{pauses} pauses in twelve bars: {ch:?}");
        for w in ch.windows(2).filter(|w| w[1].1 == Section::Pause) {
            assert!(w[1].0 - w[0].0 >= 7.9, "a pause less than two bars into the part before: {ch:?}");
        }
        assert!(!ch.iter().any(|c| c.1 == Section::Drop), "a beat's gap in a groove made a drop: {ch:?}");
        play(&mut d, &mut a, &mut beat, 4, groove);
        assert_eq!(d.current(), Section::Groove, "stuck after the gaps: {ch:?}");
    }

    /// A build-up that starts four bars into a breakdown shows within a couple
    /// of bars, not at the next eight-bar line just before the drop.
    #[test]
    fn a_build_up_shows_soon_after_it_starts() {
        let mut d = SectionDetector::default();
        let mut a = AudioBands::default();
        let mut beat = 0.0;
        play(&mut d, &mut a, &mut beat, 32, |a, _| beat_bands(1, 0, 1.0, 0.5, 1.0)(a));
        play(&mut d, &mut a, &mut beat, 40, |a, b| beat_bands(1, (b % 4 == 2) as u32, 0.5, 0.35, 0.65)(a));
        // Only four bars of breakdown before the build starts.
        let ch = play(&mut d, &mut a, &mut beat, 16, |a, b| beat_bands(0, (b % 4 == 2) as u32, 0.12, 0.25, 0.4)(a));
        assert_eq!(ch.last().map(|c| c.1), Some(Section::Melodic), "{ch:?}");
        let start = beat;
        let ch = play(&mut d, &mut a, &mut beat, 32, |a, b| {
            let k = b as f32 / 32.0;
            beat_bands(0, 1 + b / 6, 0.1, 0.25 + 0.6 * k, 0.45 + 0.4 * k)(a)
        });
        let at = ch.iter().find(|c| c.1 == Section::BuildUp).map(|c| c.0 - start).expect("no build-up");
        assert!(at <= 16.5, "build-up after {at:.1} beats: {ch:?}");
    }

    /// With rekordbox's phrases known, the part of the song is theirs: the
    /// sound can't pull it elsewhere, except that real silence is still a pause.
    #[test]
    fn rekordboxs_phrase_decides_the_part_while_it_is_known() {
        let mut d = SectionDetector::default();
        let mut a = AudioBands::default();
        let mut beat = 0.0;
        let drop = |a: &mut AudioBands, _| beat_bands(1, 0, 1.0, 0.5, 1.0)(a);
        play(&mut d, &mut a, &mut beat, 32, drop);
        assert_eq!(d.current(), Section::Drop);
        // The phrase says groove although it still sounds like a drop.
        d.follow_phrase(Some(Section::Groove));
        let ch = play(&mut d, &mut a, &mut beat, 1, drop);
        assert_eq!(ch.first().map(|c| c.1), Some(Section::Groove), "{ch:?}");
        let ch = play(&mut d, &mut a, &mut beat, 40, drop);
        assert!(ch.is_empty(), "the sound pulled it away: {ch:?}");
        // Silence is still a pause.
        let ch = play(&mut d, &mut a, &mut beat, 2, |a, _| beat_bands(0, 0, 0.01, 0.01, 0.01)(a));
        assert_eq!(ch.first().map(|c| c.1), Some(Section::Pause), "{ch:?}");
        // Music back: the phrase again.
        let ch = play(&mut d, &mut a, &mut beat, 2, drop);
        assert_eq!(ch.first().map(|c| c.1), Some(Section::Groove), "{ch:?}");
        // Phrase unknown: listening decides again (eventually a drop).
        d.follow_phrase(None);
        let ch = play(&mut d, &mut a, &mut beat, 40, drop);
        assert_eq!(ch.last().map(|c| c.1), Some(Section::Drop), "{ch:?}");
    }

    /// The drop and the pause must not wait for the beat to end.
    #[test]
    fn drop_and_pause_are_caught_within_the_beat() {
        let mut d = SectionDetector::default();
        let mut a = AudioBands::default();
        let mut beat = 0.0;
        let drop = |a: &mut AudioBands, _| beat_bands(1, 0, 1.0, 0.5, 1.0)(a);
        play(&mut d, &mut a, &mut beat, 32, drop);
        let build = |a: &mut AudioBands, b: u32| {
            let k = b as f32 / 32.0;
            beat_bands(0, 1 + b / 6, 0.1, 0.25 + 0.6 * k, 0.45 + 0.4 * k)(a)
        };
        play(&mut d, &mut a, &mut beat, 32, build);
        assert_eq!(d.current(), Section::BuildUp);
        // The music cuts out: a pause within a third of a beat, not at the beat's end.
        let start = beat;
        let ch = play(&mut d, &mut a, &mut beat, 2, |a, _| beat_bands(0, 0, 0.01, 0.01, 0.01)(a));
        assert_eq!(ch.first().map(|c| c.1), Some(Section::Pause), "{ch:?}");
        assert!(ch[0].0 - start < 0.35, "pause {:.2} beats late", ch[0].0 - start);
        // The first kick of the drop is the drop.
        let start = beat;
        let ch = play(&mut d, &mut a, &mut beat, 4, drop);
        assert_eq!(ch.first().map(|c| c.1), Some(Section::Drop), "{ch:?}");
        assert!(ch[0].0 - start < 0.06, "drop {:.2} beats late", ch[0].0 - start);
    }

    /// A groove whose level dips between kicks is not a pause.
    #[test]
    fn dips_between_kicks_are_not_a_pause() {
        let mut d = SectionDetector::default();
        let mut a = AudioBands::default();
        let mut beat = 0.0;
        play(&mut d, &mut a, &mut beat, 32, |a, _| beat_bands(1, 0, 1.0, 0.5, 1.0)(a));
        let mut changes = Vec::new();
        for _ in 0..64 {
            for k in 0..20 {
                if k == 0 {
                    beat_bands(1, 0, 0.5, 0.35, 0.65)(&mut a);
                } else if k == 10 {
                    // Half way to the next kick only a quiet bass tail is left.
                    a.raw[AudioBand::Level.index()] = 0.15;
                }
                if let Some(s) = d.update(&a, beat) {
                    changes.push((beat, s));
                }
                beat += 0.05;
            }
        }
        assert!(changes.iter().all(|c| c.1 != Section::Pause), "{changes:?}");
    }

    #[test]
    fn steady_groove_does_not_flicker() {
        let mut d = SectionDetector::default();
        let mut a = AudioBands::default();
        let mut beat = 0.0;
        // Loud reference first.
        play(&mut d, &mut a, &mut beat, 16, |a, _| beat_bands(1, 0, 1.0, 0.5, 1.0)(a));
        // A groove with the odd missed kick and a snare on 2 and 4.
        let ch = play(&mut d, &mut a, &mut beat, 64, |a, b| beat_bands((b % 7 != 3) as u32, (b % 2 == 1) as u32, 0.5, 0.3, 0.6)(a));
        assert_eq!(ch.len(), 1, "{ch:?}");
        assert_eq!(ch[0].1, Section::Groove);
    }

    #[test]
    fn silence_alone_is_a_pause() {
        let mut d = SectionDetector::default();
        let mut a = AudioBands::default();
        let mut beat = 0.0;
        play(&mut d, &mut a, &mut beat, 16, |a, _| beat_bands(1, 0, 1.0, 0.5, 1.0)(a));
        play(&mut d, &mut a, &mut beat, 2, |a, _| beat_bands(0, 0, 0.0, 0.0, 0.0)(a));
        assert_eq!(d.current(), Section::Pause);
    }

    #[test]
    fn drum_and_bass_has_two_kicks_a_bar() {
        let tuned = GenreProfile { groove_kicks: 2, melodic_kicks: 0, ..GenreProfile::default() };
        let run = |profile: GenreProfile| {
            let mut d = SectionDetector { profile, ..Default::default() };
            let mut a = AudioBands::default();
            let mut beat = 0.0;
            // Kick on 1 and 3 only. A loud part, a breakdown, then the groove.
            play(&mut d, &mut a, &mut beat, 32, |a, b| beat_bands((b % 2 == 0) as u32, (b % 2 == 1) as u32, 1.0, 0.5, 1.0)(a));
            play(&mut d, &mut a, &mut beat, 32, |a, _| beat_bands(0, 0, 0.12, 0.25, 0.4)(a));
            let breakdown = d.current();
            play(&mut d, &mut a, &mut beat, 32, |a, b| beat_bands((b % 2 == 0) as u32, (b % 2 == 1) as u32, 0.5, 0.35, 0.65)(a));
            (breakdown, d.current())
        };
        // With the genre's own counts the kicks bring the groove back.
        assert_eq!(run(tuned), (Section::Melodic, Section::Groove));
        // With four-on-the-floor counts two kicks a bar never counts as a groove.
        assert_ne!(run(GenreProfile::default()).1, Section::Groove);
    }

    #[test]
    fn confidence_grows_while_a_section_holds() {
        let mut d = SectionDetector::default();
        let mut a = AudioBands::default();
        let mut beat = 0.0;
        play(&mut d, &mut a, &mut beat, 24, |a, _| beat_bands(1, 0, 1.0, 0.5, 1.0)(a));
        assert!(d.reading.confidence > 0.9, "{:?}", d.reading);
        // Just after a change it is low.
        play(&mut d, &mut a, &mut beat, 2, |a, _| beat_bands(0, 0, 0.0, 0.0, 0.0)(a));
        assert!(d.reading.confidence < 0.6, "{:?}", d.reading);
    }

    /// Run a loud part, a breakdown and a groove built from `kick`/`snare`
    /// patterns (functions of the beat number) under a profile.
    fn three_parts(profile: GenreProfile, kick: fn(u32) -> u32, snare: fn(u32) -> u32) -> (Section, Section) {
        let mut d = SectionDetector::default();
        d.set_profile(profile);
        let mut a = AudioBands::default();
        let mut beat = 0.0;
        play(&mut d, &mut a, &mut beat, 32, |a, b| beat_bands(kick(b), snare(b), 1.0, 0.5, 1.0)(a));
        play(&mut d, &mut a, &mut beat, 32, |a, _| beat_bands(0, 0, 0.12, 0.25, 0.4)(a));
        let breakdown = d.current();
        play(&mut d, &mut a, &mut beat, 32, |a, b| beat_bands(kick(b), snare(b), 0.5, 0.35, 0.65)(a));
        (breakdown, d.current())
    }

    #[test]
    fn default_profile_is_the_original_behaviour() {
        let p = GenreProfile::default();
        assert_eq!((p.beats_per_bar, p.half_time, p.groove_kicks, p.melodic_kicks, p.settle_beats), (4, false, 3, 1, 4));
        assert_eq!(p.bar_beats(), 4);
        assert_eq!(SectionDetector::default().profile, p);
    }

    #[test]
    fn half_time_hip_hop_reads_a_sparse_groove() {
        // Kick on beats 1 and 3 of every 8, snare on beat 5: one felt bar is 8 beats.
        let kick: fn(u32) -> u32 = |b| (b % 8 == 0 || b % 8 == 3) as u32;
        let snare: fn(u32) -> u32 = |b| (b % 8 == 4) as u32;
        let hip_hop = GenreProfile { half_time: true, groove_kicks: 2, melodic_kicks: 0, settle_beats: 8, snare_roll: 12, ..Default::default() };
        assert_eq!(hip_hop.bar_beats(), 8);
        assert_eq!(three_parts(hip_hop, kick, snare), (Section::Melodic, Section::Groove));
    }

    #[test]
    fn three_beat_bars_are_supported() {
        let waltz = GenreProfile { beats_per_bar: 3, groove_kicks: 1, melodic_kicks: 0, ..Default::default() };
        assert_eq!(waltz.bar_beats(), 3);
        // Kick on the one only.
        let r = three_parts(waltz, |b| (b % 3 == 0) as u32, |b| (b % 3 == 2) as u32);
        assert_eq!(r, (Section::Melodic, Section::Groove));
    }

    #[test]
    fn slower_settle_waits_longer_to_change() {
        let first_change = |settle: u32| {
            let mut d = SectionDetector::default();
            d.set_profile(GenreProfile { settle_beats: settle, ..Default::default() });
            let mut a = AudioBands::default();
            let mut beat = 0.0;
            // A full phrase of groove first: a part holds at least eight bars.
            play(&mut d, &mut a, &mut beat, 40, |a, _| beat_bands(1, 0, 0.5, 0.3, 0.6)(a));
            let start = beat;
            let ch = play(&mut d, &mut a, &mut beat, 32, |a, _| beat_bands(0, 0, 0.12, 0.25, 0.4)(a));
            ch.first().map(|c| c.0 - start).expect("melodic never arrived")
        };
        assert!(first_change(8) > first_change(2) + 3.0);
    }

    #[test]
    fn every_genre_profile_is_sane_and_confidence_stays_in_range() {
        use crate::director::Genre;
        for g in Genre::ALL {
            let p = g.profile();
            assert_eq!(p, p.sanitized(), "{}", g.name());
            let mut d = SectionDetector::default();
            d.set_profile(p);
            let (mut a, mut beat) = (AudioBands::default(), 0.0);
            play(&mut d, &mut a, &mut beat, 64, |a, b| beat_bands((b % 2 == 0) as u32, (b % 4 == 2) as u32, 0.6, 0.3, 0.7)(a));
            assert!((0.0..=1.0).contains(&d.reading.confidence), "{} {}", g.name(), d.reading.confidence);
        }
        // Nonsense settings are tamed rather than crashing.
        let wild = GenreProfile { beats_per_bar: 0, settle_beats: 0, groove_kicks: 0, melodic_kicks: 9, ..Default::default() }.sanitized();
        assert!(wild.beats_per_bar >= 2 && wild.settle_beats >= 1 && wild.melodic_kicks < wild.groove_kicks);
    }

    #[test]
    fn same_audio_gives_the_same_sections() {
        let run = || {
            let mut d = SectionDetector::default();
            d.set_profile(GenreProfile { half_time: true, groove_kicks: 2, ..Default::default() });
            let (mut a, mut beat) = (AudioBands::default(), 0.0);
            play(&mut d, &mut a, &mut beat, 96, |a, b| beat_bands((b % 5 == 0) as u32, (b % 3 == 0) as u32, 0.4 + (b % 7) as f32 * 0.05, 0.3, 0.6)(a))
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn a_called_section_overrides_the_listening_until_released_or_timed_out() {
        let mut d = SectionDetector::default();
        let heard = d.current();
        d.force(Section::BuildUp, u32::MAX);
        assert!(d.is_forced());
        assert_eq!(d.current(), Section::BuildUp);
        let a = AudioBands::default();
        for b in 0..40 {
            d.update(&a, b as f64 + 0.5);
        }
        assert_eq!(d.current(), Section::BuildUp, "a held build never times out");
        d.force(Section::Drop, 3);
        for b in 40..43 {
            d.update(&a, b as f64 + 0.5);
        }
        assert!(!d.is_forced(), "a called drop lasts its beats, then hands back");
        assert_ne!(d.current(), Section::Drop);
        let _ = heard;
        d.force(Section::Drop, 100);
        d.release_force();
        assert!(!d.is_forced());
    }
}
