//! Where we are in a phrase and in the set.
//!
//! Dance music moves in 8 and 16 bar phrases that start on a "1": a drop, or
//! the groove coming back. `Phrase` counts bars from the last such line, so
//! looks can change on phrase lines and a build-up knows how far along it is.
//! `SetMemory` counts what has happened so far (drops, build-ups, tracks) so
//! the second drop doesn't have to look like the first.

use crate::sections::Section;

/// Bars in a phrase.
pub const PHRASE_BARS: u32 = 16;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Phrase {
    anchor_bar: i64,
    /// How far the bars lie off the count of beats, in bars.
    off: f64,
    /// The bar now, counted from the start of the clock.
    pub bar: i64,
    /// Bars since the last phrase line (0..PHRASE_BARS).
    pub bar_in_phrase: u32,
    /// Crossed onto a new bar this tick.
    pub new_bar: bool,
    /// Crossed onto a new phrase this tick.
    pub new_phrase: bool,
    /// Where in the bar we are (0..1), when known.
    pub in_bar: f32,
}

impl Phrase {
    /// Update from the analysis beat. `bar_pos` is the beats since the "1",
    /// if known; else bars are counted from beat zero.
    pub fn update(&mut self, beat: f64, bar_pos: Option<f64>, beats_per_bar: u32) {
        let k = beats_per_bar.clamp(2, 12) as f64;
        let start = beat - bar_pos.unwrap_or(beat.rem_euclid(k));
        // The bars needn't start where the count of beats says: a track's grid
        // can begin on any beat of a bar. How far off they are is kept, and
        // only a real move (a quarter of a bar: one beat in four) changes it.
        // Rounding afresh each time, bars exactly half a bar off flickered
        // between two numbers, with a "new bar" every few frames.
        let place = start / k;
        if (place - self.off - (place - self.off).round()).abs() > 0.2 {
            self.off = place - place.round();
        }
        let bar = (place - self.off).round() as i64;
        let prev = self.bar;
        self.new_bar = bar != prev;
        self.bar = bar;
        let before = self.bar_in_phrase;
        // (What is left of the bar before the one it counts from is part of that one.)
        let into = if bar + 1 == self.anchor_bar { 0 } else { bar - self.anchor_bar };
        self.bar_in_phrase = into.rem_euclid(PHRASE_BARS as i64) as u32;
        self.new_phrase = self.new_bar && self.bar_in_phrase < before;
        self.in_bar = (bar_pos.unwrap_or(beat.rem_euclid(k)) / k).clamp(0.0, 1.0) as f32;
    }

    /// A section that starts a phrase has begun here (a drop landed, the
    /// groove came back): count from this bar. One that lands a moment before
    /// the bar line counts from the bar it starts: from the one just ending,
    /// long drops turned after 15 bars.
    pub fn anchor(&mut self) {
        self.anchor_bar = self.bar + (self.in_bar > 0.875) as i64;
        self.bar_in_phrase = 0;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SetMemory {
    pub drops: u32,
    pub builds: u32,
    pub breakdowns: u32,
    /// Tracks heard so far (starts at 1 once there is music).
    pub tracks: u32,
    tempo: f64,
    off_since: f64,
}

impl SetMemory {
    /// A section began.
    pub fn section(&mut self, s: Section) {
        match s {
            Section::Drop => self.drops += 1,
            Section::BuildUp => self.builds += 1,
            Section::Melodic => self.breakdowns += 1,
            _ => {}
        }
    }

    /// Watch the tempo: a different tempo (not half or double) held for a
    /// while is a new track in the mix.
    pub fn tempo(&mut self, t_now: f64, bpm: f64, confident: bool) {
        if !confident || bpm <= 0.0 {
            return;
        }
        if self.tracks == 0 || self.tempo <= 0.0 {
            self.tracks = 1;
            self.tempo = bpm;
            return;
        }
        if crate::clock::same_tempo(bpm, self.tempo, 0.03) {
            self.tempo += 0.05 * (crate::clock::fold_to(bpm, self.tempo) - self.tempo);
            self.off_since = 0.0;
        } else {
            if self.off_since == 0.0 {
                self.off_since = t_now.max(1e-6);
            }
            if t_now - self.off_since > 12.0 {
                self.tracks += 1;
                self.tempo = bpm;
                self.off_since = 0.0;
                self.drops = 0;
                self.builds = 0;
                self.breakdowns = 0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_bars_in_a_phrase_and_wraps_at_sixteen() {
        let mut p = Phrase::default();
        let mut phrases = 0;
        for i in 0..(16 * 4 * 3) {
            p.update(i as f64 / 1.0, None, 4);
            phrases += p.new_phrase as u32;
        }
        assert_eq!(phrases, 2);
        assert!(p.bar_in_phrase < PHRASE_BARS);
    }

    /// 27 December: in 4 of 7 long drops the look turned after 15 bars. The
    /// drop had landed a frame before the bar line.
    #[test]
    fn a_drop_a_moment_before_the_bar_line_counts_from_that_line() {
        for early in [0.0, 0.01, 0.3] {
            let (mut p, mut anchored, mut line) = (Phrase::default(), false, 0.0);
            for i in 0..4000 {
                let beat = i as f64 * 0.05;
                p.update(beat, None, 4);
                if !anchored && beat >= 20.0 - early - 1e-9 {
                    p.anchor();
                    anchored = true;
                } else if anchored && line == 0.0 && p.new_bar && p.bar_in_phrase == 8 {
                    line = beat;
                }
            }
            assert!((line - 52.0).abs() < 0.06, "{early} early: {line}");
        }
    }

    #[test]
    fn anchoring_restarts_the_count() {
        let mut p = Phrase::default();
        for i in 0..(5 * 4) {
            p.update(i as f64, None, 4);
        }
        assert_eq!(p.bar_in_phrase, 4);
        p.anchor();
        assert_eq!(p.bar_in_phrase, 0);
        p.update(5.0 * 4.0, None, 4);
        assert_eq!(p.bar_in_phrase, 1);
    }

    #[test]
    fn uses_the_bar_position_when_known() {
        let mut p = Phrase::default();
        // Beat 10.5 with the "1" 2.5 beats ago: the bar began at beat 8.
        p.update(10.5, Some(2.5), 4);
        assert_eq!(p.bar, 2);
        assert!((p.in_bar - 0.625).abs() < 1e-6);
    }

    /// Awake Me in the set of 24 December: its beat grid starts on the third
    /// beat of a bar, so the bars began exactly half a bar off the count of
    /// beats. Which bar that is hung on the last digit of a sum, and it went
    /// to and fro 4,100 times in under four minutes, each a "new bar".
    #[test]
    fn bars_that_start_half_a_bar_off_the_beat_count_are_counted_once_each() {
        let mut p = Phrase::default();
        let (mut news, mut frames_at_line) = (0, 0);
        // 16 bars, 44 frames a second at 160 BPM; the sum a hair over or under by turns.
        for i in 0..1056 {
            let beat = 58.0 + i as f64 * (160.0 / 60.0 / 44.0);
            let hair = if i % 3 == 0 { 1e-9 } else { -1e-9 };
            p.update(beat, Some((beat - 2.0).rem_euclid(4.0) + hair), 4);
            news += p.new_bar as u32;
            frames_at_line += (p.new_bar && p.bar_in_phrase % 8 == 0) as u32;
        }
        assert_eq!(news, 16, "sixteen bars played, the first of them new too");
        assert!(frames_at_line <= 3, "an eight-bar line is crossed once each time, not {frames_at_line} times in all");
    }

    /// A bar put somewhere else (the "1" was found, or the next track's grid
    /// took over) is followed at once, and the count goes on from there.
    #[test]
    fn a_bar_line_that_moves_is_followed() {
        let mut p = Phrase::default();
        for i in 0..160 {
            p.update(i as f64 * 0.1, Some((i as f64 * 0.1).rem_euclid(4.0)), 4);
        }
        assert_eq!(p.bar, 3);
        for shift in [1.0, 2.0, 3.0, 0.0] {
            let mut lines = Vec::new();
            for i in 160..320 {
                let beat = i as f64 * 0.1;
                p.update(beat, Some((beat - shift).rem_euclid(4.0)), 4);
                if p.new_bar && i > 160 {
                    lines.push((beat - shift).rem_euclid(4.0));
                }
            }
            assert_eq!(lines.len(), if shift == 0.0 { 3 } else { 4 }, "the bars moved by {shift}");
            assert!(lines.iter().all(|at| *at < 0.11 || *at > 3.99), "on the 1: {lines:?}");
        }
    }

    #[test]
    fn counts_drops_and_notices_a_new_track() {
        let mut m = SetMemory::default();
        m.tempo(1.0, 128.0, true);
        m.section(Section::Drop);
        m.section(Section::Drop);
        m.section(Section::BuildUp);
        assert_eq!((m.drops, m.builds, m.tracks), (2, 1, 1));
        // Double time of the same track is not a new track.
        for i in 0..400 {
            m.tempo(2.0 + i as f64 * 0.1, 64.0, true);
        }
        assert_eq!(m.tracks, 1);
        // A different tempo held for a while is.
        for i in 0..400 {
            m.tempo(50.0 + i as f64 * 0.1, 140.0, true);
        }
        assert_eq!(m.tracks, 2);
        assert_eq!(m.drops, 0);
    }
}
