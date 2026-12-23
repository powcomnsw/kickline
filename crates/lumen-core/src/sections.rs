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
    vsub: f32,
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
    /// With fullness: the sub (the very lowest bass, levelled) a drop needs.
    /// From three recorded sets the DJ marked: hardstyle builds filter the
    /// sub out while the highs stay full, so the sub, not bass-and-highs,
    /// tells a build from a drop. 0: judge on bass and highs instead.
    #[serde(default)]
    pub drop_sub: f32,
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
            drop_sub: 0.0,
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
            quiet_from: None,
            track: None,
            track_bar_seen: None,
            line_beat: None,
            ahead_left: 0,
        }
    }
}

impl SectionDetector {
    /// The part known ahead of time, when it decides. For styles judged on
    /// the sub (hard dance, where they were worked out): the track's own
    /// parts from its file. For styles not judged on fullness: rekordbox's
    /// phrase (in hard dance its phrases matched a DJ's own marks less often
    /// than the sound did).
    fn known_part(&self) -> Option<Section> {
        self.map.filter(|_| self.profile.drop_sub > 0.0).or(self.phrase.filter(|_| self.profile.drop_high <= 0.0))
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

    /// Following the track's own parts now.
    pub fn following_map(&self) -> bool {
        self.map.is_some() && self.profile.drop_sub > 0.0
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
        self.acc.low += low_now;
        self.acc.high += raw(AudioBand::High) + raw(AudioBand::HighMid) * 0.5;
        self.acc.level += level_now;
        let v = |b: AudioBand| a.values.get(b.index()).copied().unwrap_or(0.0);
        self.acc.vlow += (v(AudioBand::Sub) + v(AudioBand::Bass)) / 2.0;
        self.acc.vhigh += v(AudioBand::High);
        self.acc.vsub += v(AudioBand::Sub);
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
        let sample = BeatSample { kicks: self.acc.kicks, snares: self.acc.snares, low: self.acc.low / n, high: self.acc.high / n, level: self.acc.level / n, vlow: self.acc.vlow / n, vhigh: self.acc.vhigh / n, vsub: self.acc.vsub / n };
        self.acc = BeatSample::default();
        self.acc_n = 0;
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
    /// on the sub, while the place in the track is known).
    fn lined(&self) -> bool {
        self.profile.drop_sub > 0.0 && self.track.is_some()
    }

    /// The track crossing a 4-bar line: remembered for changes that wait for
    /// it, and when the track's waveform shows the bass coming in or going out
    /// right there, the change is made on the line, before it is heard.
    fn track_line(&mut self, beat: f64) -> Option<Section> {
        let t = match self.track {
            Some(t) if self.profile.drop_sub > 0.0 => t,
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
        let drop = self.known_part().is_none() && self.ahead_left == 0 && new_kick && (self.current == Section::BuildUp && built || self.pause_before_a_drop()) && if self.profile.drop_high > 0.0 { vlow_now >= self.profile.drop_bass } else { low_now / self.ref_low.max(1e-6) > FAST_DROP_BASS };
        // Two bars of the part before, so gaps in a roll can't bounce it in and out of pauses.
        let pause = matches!(self.current, Section::BuildUp | Section::Drop | Section::Groove)
            && self.beats_in >= 2 * self.profile.beats_per_bar.clamp(2, 12)
            && self.quiet_from.is_some_and(|t| beat - t >= if self.profile.drop_high > 0.0 { FULL_PAUSE_BEATS } else { FAST_PAUSE_BEATS });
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
            let vbass = avg(|b| b.vlow, n.saturating_sub(w), n);
            let vhigh = avg(|b| b.vhigh, n.saturating_sub(w), n);
            if p.drop_sub > 0.0 {
                return self.by_sub(&p, avg(|b| b.vsub, n.saturating_sub(w), n), vhigh);
            }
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

    /// The part from the sub: a drop has it; without it, full highs are a
    /// build (a riser, a filtered kick roll) and the rest a breakdown.
    fn by_sub(&self, p: &GenreProfile, sub: f32, highs: f32) -> Section {
        let slack = if self.current == Section::Drop { 0.85 } else { 1.0 };
        if sub >= p.drop_sub * slack {
            Section::Drop
        } else if highs >= p.drop_high {
            Section::BuildUp
        } else {
            Section::Melodic
        }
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

    /// From three recorded sets a DJ marked: in loud hard dance the kicks run
    /// at the same rate through breakdowns, builds and drops (and many go
    /// unheard). A drop has the sub; a build filters the sub out with the
    /// highs full; a breakdown has neither. And no part flickers within a bar.
    #[test]
    fn hard_dance_parts_come_from_how_full_the_sound_is() {
        let mut d = SectionDetector::default();
        d.set_profile(crate::director::Genre::HardDance.profile());
        let mut a = AudioBands::default();
        let mut beat = 0.0;
        // Kicks on half the beats throughout (as heard on a loud master).
        let part = |sub: f32, high: f32, snares: u32| {
            move |a: &mut AudioBands, b: u32| {
                beat_bands((b % 2 == 0) as u32, snares, 0.8, 0.5, 0.9)(a);
                a.values[AudioBand::Sub.index()] = sub;
                a.values[AudioBand::Bass.index()] = 0.65;
                a.values[AudioBand::High.index()] = high;
            }
        };
        let mut changes = Vec::new();
        changes.extend(play(&mut d, &mut a, &mut beat, 32, part(0.75, 0.6, 0)));
        assert_eq!(d.current(), Section::Drop, "the sub in: {changes:?}");
        changes.extend(play(&mut d, &mut a, &mut beat, 32, part(0.25, 0.35, 0)));
        assert_eq!(d.current(), Section::Melodic, "the sub and highs gone, kicks still going: {changes:?}");
        changes.extend(play(&mut d, &mut a, &mut beat, 16, part(0.3, 0.75, 1)));
        assert_eq!(d.current(), Section::BuildUp, "highs full, the sub filtered out: {changes:?}");
        changes.extend(play(&mut d, &mut a, &mut beat, 32, part(0.75, 0.6, 0)));
        assert_eq!(d.current(), Section::Drop, "{changes:?}");
        // A bar where the drop's sub sags a little is still the drop.
        let ch = play(&mut d, &mut a, &mut beat, 4, part(0.42, 0.6, 0));
        assert!(ch.is_empty(), "{ch:?}");
        // Nothing shown for less than a bar.
        let mut all = changes.clone();
        all.sort_by(|x, y| x.0.total_cmp(&y.0));
        for w in all.windows(2) {
            assert!(w[1].0 - w[0].0 >= 4.0, "{:?} lasted under a bar: {all:?}", w[0]);
        }
    }

    /// From a second recorded set: in hard dance a drop's one-bar drum fill
    /// showed as a build-up for a bar and flicked back, and a beat of near
    /// silence while mixing flashed a pause. Neither shows now; a real build
    /// (two bars or more) and a real pause (a beat or more) still do.
    /// Hard dance audio for the track-line tests: kicks on half the beats, the
    /// sub and highs as given.
    fn hd_part(sub: f32, high: f32) -> impl Fn(&mut AudioBands, u32) {
        move |a: &mut AudioBands, b: u32| {
            beat_bands((b % 2 == 0) as u32, 0, 0.8, 0.5, 0.9)(a);
            a.values[AudioBand::Sub.index()] = sub;
            a.values[AudioBand::Bass.index()] = 0.65;
            a.values[AudioBand::High.index()] = high;
        }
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
    /// is heard, so the drop lands on that line and not a bar or two late.
    #[test]
    fn hard_dance_sees_the_drop_coming_on_the_tracks_line() {
        let mut d = SectionDetector::default();
        d.set_profile(crate::director::Genre::HardDance.profile());
        let (mut a, mut beat) = (AudioBands::default(), 0.0);
        let flat = |_| Some(Ahead { before: 0.3, after: 0.3, wave_after: 0.7 });
        play_in_track(&mut d, &mut a, &mut beat, 32, hd_part(0.3, 0.75), flat);
        assert_eq!(d.current(), Section::BuildUp);
        // Bar 8: the track's bass comes in. The sound heard is still the build
        // (the analyser is a moment behind), and the lights are already on the drop.
        let ch = play_in_track(&mut d, &mut a, &mut beat, 1, hd_part(0.3, 0.75), |bar| Some(if bar == 8 { Ahead { before: 0.3, after: 0.9, wave_after: 0.9 } } else { Ahead { before: 0.9, after: 0.9, wave_after: 0.9 } }));
        assert!(matches!(ch[..], [(b, Section::Drop)] if (b - 32.0).abs() < 0.01), "the drop lands on the line: {ch:?}");
        // And it stays while the heard sound catches up over the next bar.
        let ch = play_in_track(&mut d, &mut a, &mut beat, 3, hd_part(0.3, 0.75), |_| Some(Ahead { before: 0.9, after: 0.9, wave_after: 0.9 }));
        assert_eq!(ch, vec![], "no flipping back before the sound has caught up");
        let ch = play_in_track(&mut d, &mut a, &mut beat, 28, hd_part(0.75, 0.6), |_| Some(Ahead { before: 0.9, after: 0.9, wave_after: 0.9 }));
        assert_eq!(ch, vec![]);
        // The bass going out on a line is seen the same way.
        let ch = play_in_track(&mut d, &mut a, &mut beat, 1, hd_part(0.75, 0.6), |bar| Some(if bar == 16 { Ahead { before: 0.9, after: 0.2, wave_after: 0.3 } } else { Ahead { before: 0.2, after: 0.2, wave_after: 0.3 } }));
        assert!(matches!(ch[..], [(b, Section::Melodic)] if (b - 64.0).abs() < 0.01), "{ch:?}");
    }

    /// With the place in the track known, a change the waveform didn't
    /// announce waits for the track's next 4-bar line (it looked messy landing
    /// on any bar); without the place it lands as before.
    #[test]
    fn hard_dance_changes_wait_for_the_tracks_four_bar_line() {
        let run = |in_track: bool| {
            let mut d = SectionDetector::default();
            d.set_profile(crate::director::Genre::HardDance.profile());
            let (mut a, mut beat) = (AudioBands::default(), 0.0);
            let flat = |_| Some(Ahead { before: 0.8, after: 0.8, wave_after: 0.8 });
            let mut ch = Vec::new();
            // 3 bars of drop, then the sub goes out mid-phrase for good.
            for (beats, sub, high) in [(12, 0.75, 0.6), (52, 0.25, 0.35)] {
                ch.extend(if in_track { play_in_track(&mut d, &mut a, &mut beat, beats, hd_part(sub, high), flat) } else { play(&mut d, &mut a, &mut beat, beats, hd_part(sub, high)) });
            }
            ch.into_iter().find(|c| c.1 == Section::Melodic).map(|c| c.0)
        };
        let free = run(false).expect("changes without the track");
        assert!(free < 32.0, "without the place it changes within a few bars: {free}");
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
        // Heard all along: the sub in and the highs up, a drop to the live rules.
        let full = hd_part(0.75, 0.6);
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
        // A groove, which the live rules for this style never show.
        d.follow_map(Some(Section::Groove));
        let ch = play(&mut d, &mut a, &mut beat, 16, &full);
        assert_eq!(ch.iter().map(|c| c.1).collect::<Vec<_>>(), [Section::Groove]);
        // Real silence is still a pause, and when the music is back, the track's part again.
        let ch = play(&mut d, &mut a, &mut beat, 3, |a, _| beat_bands(0, 0, 0.0, 0.0, 0.0)(a));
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

    /// A drop the sound confirmed ends a build-up or a pause at once (that is
    /// what a drop follows). From a groove or a breakdown it is left to the
    /// usual rules: the hit still shows, the part isn't forced.
    #[test]
    fn a_confirmed_drop_ends_a_build_at_once() {
        let mut d = SectionDetector::default();
        d.set_profile(crate::director::Genre::HardDance.profile());
        let (mut a, mut beat) = (AudioBands::default(), 0.0);
        play(&mut d, &mut a, &mut beat, 32, hd_part(0.3, 0.75));
        assert_eq!(d.current(), Section::BuildUp);
        assert_eq!(d.confirm_drop(), Some(Section::Drop));
        assert_eq!((d.current(), d.beats_in), (Section::Drop, 0));
        assert_eq!(d.confirm_drop(), None, "already there");
        // The sound heard is still the build for a moment: no flipping straight back.
        let ch = play(&mut d, &mut a, &mut beat, 4, hd_part(0.3, 0.75));
        assert_eq!(ch, vec![], "{ch:?}");
        let mut d = SectionDetector::default();
        d.set_profile(crate::director::Genre::HardDance.profile());
        play(&mut d, &mut a, &mut beat, 32, hd_part(0.25, 0.35));
        assert_eq!(d.current(), Section::Melodic);
        assert_eq!(d.confirm_drop(), None);
        assert_eq!(d.current(), Section::Melodic);
    }

    #[test]
    fn hard_dance_fills_and_one_beat_gaps_dont_flicker() {
        let mut d = SectionDetector::default();
        d.set_profile(crate::director::Genre::HardDance.profile());
        let mut a = AudioBands::default();
        let mut beat = 0.0;
        let part = |bass: f32, high: f32, snares: u32, level: f32| {
            move |a: &mut AudioBands, b: u32| {
                beat_bands((b % 2 == 0) as u32, snares, 0.8, 0.5, level)(a);
                a.values[AudioBand::Sub.index()] = bass;
                a.values[AudioBand::Bass.index()] = bass;
                a.values[AudioBand::High.index()] = high;
            }
        };
        play(&mut d, &mut a, &mut beat, 48, part(0.85, 0.65, 0, 0.9));
        assert_eq!(d.current(), Section::Drop);
        // A fill of a bar and a half (as heard): bass held back, highs and a roll.
        let ch = play(&mut d, &mut a, &mut beat, 6, part(0.3, 0.75, 1, 0.9));
        let back = play(&mut d, &mut a, &mut beat, 16, part(0.85, 0.65, 0, 0.9));
        assert!(ch.is_empty() && back.is_empty(), "a fill showed: {ch:?} {back:?}");
        // One beat where the bass dips hard, with a snare on every beat (from
        // the second recording: that pulled the bar's average under the drop).
        let dip = |a: &mut AudioBands, b: u32| {
            let bass = if b == 1 { 0.2 } else { 0.76 };
            beat_bands(1, 1, 0.8, 0.5, 0.9)(a);
            a.values[AudioBand::Sub.index()] = bass;
            a.values[AudioBand::Bass.index()] = bass;
            a.values[AudioBand::High.index()] = 0.55;
        };
        let ch = play(&mut d, &mut a, &mut beat, 8, dip);
        let back = play(&mut d, &mut a, &mut beat, 16, part(0.85, 0.65, 0, 0.9));
        assert!(ch.is_empty() && back.is_empty(), "one dipped beat changed the part: {ch:?} {back:?}");
        // A single quiet beat (an EQ cut while mixing).
        let ch = play(&mut d, &mut a, &mut beat, 1, |a, _| beat_bands(0, 0, 0.0, 0.0, 0.0)(a));
        let back = play(&mut d, &mut a, &mut beat, 16, part(0.85, 0.65, 0, 0.9));
        assert!(!ch.iter().chain(&back).any(|c| c.1 == Section::Pause), "a one-beat gap flashed a pause: {ch:?} {back:?}");
        // A real build of four bars still shows.
        let ch = play(&mut d, &mut a, &mut beat, 16, part(0.3, 0.75, 1, 0.9));
        assert!(ch.iter().any(|c| c.1 == Section::BuildUp), "{ch:?}");
        // And a real pause (two beats and more of silence) still shows.
        play(&mut d, &mut a, &mut beat, 16, part(0.85, 0.65, 0, 0.9));
        let ch = play(&mut d, &mut a, &mut beat, 4, |a, _| beat_bands(0, 0, 0.0, 0.0, 0.0)(a));
        assert!(ch.iter().any(|c| c.1 == Section::Pause), "{ch:?}");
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
