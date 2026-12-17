//! One place decides what time it is in the music.
//!
//! Three things can say where the beat is: the beat tracker (from the audio),
//! Ableton Link, and the typed or tapped BPM. This picks one by fixed rules,
//! and hands out two beats:
//!
//! * the **analysis beat**, aligned to the audio as it arrives. Section
//!   detection and the playbook use it.
//! * the **render beat**, the analysis beat moved earlier by the output
//!   lookahead, so the lights land on the sound. Generators and the Beat and
//!   Bar pulses use it.
//!
//! The rules:
//! 1. When the DJ software is on Ableton Link, Link leads: its tempo, its
//!    beat and its bar (the beat's place in Link's 4-beat cycle). That is
//!    rekordbox's own analysed grid, steadier and better placed than anything
//!    heard from the audio. Kickline's beat count carries on from where it
//!    was (in whole bars) so nothing jumps when Link takes over.
//! 2. If the music sounds like another tempo for more than a few bars, `note`
//!    says so in plain words, but Link still leads.
//! 3. Without Link, the beat tracker decides while it is locked (or still
//!    counting through a breakdown).
//! 4. With nothing, the clock free-runs on the last tempo and `steady` is
//!    false, so the playbook sticks to looks that don't need the beat.

/// The beat from rekordbox's grid at the matched place in the playing track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackClock {
    pub tempo: f64,
    /// The grid's beat number (fractional).
    pub beat: f64,
    /// Where in the bar, when the "1" is known.
    pub bar_pos: Option<f64>,
}

/// What the beat tracker says (a copy of lumen_audio's reading).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AudioClock {
    pub tempo: f64,
    pub beat: f64,
    /// Beats since the last "1".
    pub bar_pos: f64,
    pub tempo_conf: f32,
    pub bar_conf: f32,
    pub locked: bool,
    /// Beats in a bar (0 means 4).
    pub bar_len: f64,
}

/// What Ableton Link says (the raw beat, with no lookahead).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LinkClock {
    pub peers: u64,
    pub tempo: f64,
    pub beat: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ClockSource {
    /// Beat from the audio.
    Audio,
    /// Beat from Ableton Link.
    Link,
    /// Beat from rekordbox's grid, at the place in the track Kickline matched.
    Track,
    /// Counting on the typed or tapped BPM.
    #[default]
    Manual,
}

impl ClockSource {
    pub fn name(self) -> &'static str {
        match self {
            ClockSource::Audio => "AUDIO",
            ClockSource::Link => "LINK",
            ClockSource::Track => "TRACK",
            ClockSource::Manual => "MANUAL",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClockOut {
    pub analysis_beat: f64,
    pub render_beat: f64,
    pub tempo: f64,
    pub source: ClockSource,
    /// Beat position in the bar, when known.
    pub bar_pos: Option<f64>,
    /// The beat can be trusted: looks that need it may play.
    pub steady: bool,
    /// The beat is Link's grid (the audio still decides the tempo and bar).
    pub link_phase: bool,
    /// A sentence for the UI when something is off.
    pub note: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Clock {
    free_beat: f64,
    /// Seconds Link and the audio have disagreed.
    disagree_s: f64,
    /// Link agreed with the audio the last time both were there.
    link_agreed: bool,
    last_tempo: f64,
    /// How long Link has agreed with the music, and whether it's being ignored for disagreeing.
    agree_s: f64,
    link_ignored: bool,
    /// While Link leads: added to Link's beat to keep Kickline's count (a whole number of bars).
    link_offset: Option<f64>,
    /// The last beat handed out, to carry the count across a change of source.
    last_beat: Option<f64>,
    /// The beat from the matched track, when there is one (set each tick).
    track: Option<TrackClock>,
    track_offset: Option<f64>,
    /// The tracker has had the beat in this session (so an unsure
    /// tracker's tempo is the music's, not a guess).
    tracked: bool,
}

/// Is `a` the same tempo as `b`, or its half or double, within `tol`?
pub fn same_tempo(a: f64, b: f64, tol: f64) -> bool {
    a > 0.0 && b > 0.0 && [1.0, 2.0, 0.5].iter().any(|k| (a * k / b - 1.0).abs() < tol)
}

/// Move `t` by doubling or halving to the octave nearest `to`.
pub fn fold_to(t: f64, to: f64) -> f64 {
    let mut x = t;
    while x > to * 1.41 {
        x /= 2.0;
    }
    while x < to / 1.41 {
        x *= 2.0;
    }
    x
}

impl Clock {
    /// Advance by `dt` seconds and decide. `lookahead_s` is how early the
    /// lights should fire; `manual_bpm` is the typed or tapped tempo.
    /// Link is being followed (it's there and agrees with the music, or there's nothing to compare).
    pub fn following_link(&self) -> bool {
        !self.link_ignored
    }

    /// The beat at the matched place in the playing track (None: no match).
    /// Without Link it leads; Link still comes first.
    pub fn set_track(&mut self, t: Option<TrackClock>) {
        self.track = t.filter(|t| t.tempo > 20.0 && t.beat.is_finite());
    }

    pub fn step(&mut self, dt: f64, audio: Option<&AudioClock>, link: Option<&LinkClock>, manual_bpm: f64, lookahead_s: f64) -> ClockOut {
        let link = link.filter(|l| l.peers > 0 && l.tempo > 0.0);
        let mut note = None;
        let mut out = ClockOut::default();

        // Does Link agree with the music? The music's tempo is the matched
        // track's, else the tracker's while it's locked. (rekordbox can have
        // Link on with its decks off it: Link then holds an old tempo.)
        let music = self.track.map(|t| t.tempo).or(audio.filter(|a| a.locked).map(|a| a.tempo));
        match (music, link) {
            (Some(m), Some(l)) if !same_tempo(m, l.tempo, 0.015) => {
                self.disagree_s += dt;
                self.agree_s = 0.0;
            }
            (Some(_), Some(_)) => {
                self.agree_s += dt;
                self.disagree_s = 0.0;
            }
            _ => {
                self.disagree_s = 0.0;
                self.agree_s = 0.0;
            }
        }
        // Stop following Link after a few seconds of disagreeing; follow it
        // again after a couple of seconds of agreeing (or when there's nothing to compare).
        if self.disagree_s > 4.0 {
            self.link_ignored = true;
        } else if self.agree_s > 2.0 || music.is_none() || link.is_none() {
            self.link_ignored = false;
        }
        self.link_agreed = !self.link_ignored;
        if self.link_ignored {
            if let (Some(m), Some(l)) = (music, link) {
                note = Some(format!("Link says {:.1} BPM but the music is {:.1}: not following Link. In rekordbox, turn on LINK on the decks, or turn Link off here.", l.tempo, m));
            }
        }
        let link = link.filter(|_| !self.link_ignored);

        let tracking = audio.filter(|a| a.locked || a.tempo_conf > 0.1);
        if tracking.is_some() {
            self.tracked = true;
        }
        // Unsure but it had the beat: carry on with the tracker's own tempo
        // and beat (it keeps counting at the last tempo it found) rather than
        // dropping to a typed tempo that may be miles off.
        let holding = audio.filter(|a| tracking.is_none() && self.tracked && a.tempo > 20.0);
        if link.is_none() {
            if let Some(t) = self.track {
                self.link_offset = None;
                let off = *self.track_offset.get_or_insert_with(|| match self.last_beat {
                    // Whole bars from where the count was, so the bar carries on.
                    Some(prev) => ((prev - t.beat) / 4.0).round() * 4.0,
                    None => 0.0,
                });
                out.analysis_beat = t.beat + off;
                out.tempo = t.tempo;
                out.source = ClockSource::Track;
                out.bar_pos = t.bar_pos.or_else(|| tracking.filter(|a| a.bar_conf > 0.2).map(|a| a.bar_pos));
                out.steady = true;
                self.last_beat = Some(out.analysis_beat);
                return self.finish(out, note, lookahead_s);
            }
        }
        self.track_offset = None;
        match (link, tracking) {
            (Some(l), _) => {
                // Carry on counting from where we were, a whole number of bars away.
                let off = *self.link_offset.get_or_insert_with(|| match self.last_beat {
                    Some(prev) => ((prev - l.beat) / 4.0).round() * 4.0,
                    None => 0.0,
                });
                out.analysis_beat = l.beat + off;
                out.tempo = l.tempo;
                out.source = ClockSource::Link;
                out.bar_pos = Some(l.beat.rem_euclid(4.0));
                out.link_phase = true;
                out.steady = true;
            }
            (None, Some(a)) => {
                self.link_offset = None;
                out.analysis_beat = a.beat;
                out.tempo = a.tempo;
                out.source = ClockSource::Audio;
                out.bar_pos = (a.bar_conf > 0.2).then_some(a.bar_pos);
                out.steady = a.locked || a.tempo_conf > 0.1;
            }
            (None, None) if holding.is_some() => {
                let a = holding.unwrap();
                self.link_offset = None;
                out.analysis_beat = a.beat;
                out.tempo = a.tempo;
                out.source = ClockSource::Audio;
                out.bar_pos = (a.bar_conf > 0.2).then_some(a.bar_pos);
                out.steady = false;
            }
            (None, None) => {
                self.link_offset = None;
                self.free_beat += dt * manual_bpm / 60.0;
                out.analysis_beat = self.free_beat;
                out.tempo = manual_bpm;
                out.source = ClockSource::Manual;
                out.steady = false;
            }
        }
        self.last_beat = Some(out.analysis_beat);
        self.finish(out, note, lookahead_s)
    }

    fn finish(&mut self, mut out: ClockOut, note: Option<String>, lookahead_s: f64) -> ClockOut {
        // Keep the free-running beat in step so a switch to Manual doesn't jump.
        if out.source != ClockSource::Manual {
            self.free_beat = out.analysis_beat;
        }
        self.last_tempo = out.tempo;
        // The lookahead cancels output delay; a free-running clock has none to cancel.
        let la = if out.source == ClockSource::Manual { 0.0 } else { lookahead_s.max(0.0) };
        out.render_beat = out.analysis_beat + la * out.tempo / 60.0;
        out.note = note;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn locked(tempo: f64, beat: f64) -> AudioClock {
        AudioClock { tempo, beat, bar_pos: 0.0, tempo_conf: 0.9, bar_conf: 0.0, locked: true, bar_len: 4.0 }
    }

    #[test]
    fn the_matched_track_leads_without_link_and_link_still_comes_first() {
        let mut c = Clock::default();
        let o = c.step(0.02, Some(&locked(150.0, 20.3)), None, 120.0, 0.0);
        assert_eq!(o.source, ClockSource::Audio);
        c.set_track(Some(TrackClock { tempo: 156.0, beat: 401.25, bar_pos: Some(1.25) }));
        let o = c.step(0.02, Some(&locked(150.0, 20.35)), None, 120.0, 0.0);
        assert_eq!((o.source, o.tempo, o.bar_pos), (ClockSource::Track, 156.0, Some(1.25)));
        assert!((o.analysis_beat.rem_euclid(1.0) - 0.25).abs() < 1e-9);
        assert!((o.analysis_beat - 20.35).abs() <= 2.0, "no big jump: {}", o.analysis_beat);
        assert!((o.analysis_beat.rem_euclid(4.0) - 1.25).abs() < 1e-9, "the count and the bar agree");
        // The "1" not known: the tracker's bar if it has one, else none.
        c.set_track(Some(TrackClock { tempo: 156.0, beat: 401.5, bar_pos: None }));
        assert_eq!(c.step(0.02, Some(&locked(150.0, 20.6)), None, 120.0, 0.0).bar_pos, None);
        // Link comes first.
        let o = c.step(0.02, Some(&locked(150.0, 20.6)), Some(&LinkClock { peers: 1, tempo: 156.0, beat: 9.0 }), 120.0, 0.0);
        assert_eq!(o.source, ClockSource::Link);
        // Match lost: the tracker again.
        c.set_track(None);
        assert_eq!(c.step(0.02, Some(&locked(150.0, 20.7)), None, 120.0, 0.0).source, ClockSource::Audio);
    }

    /// From a live report: whenever the tracker was unsure, the clock fell back
    /// to a typed 165 BPM while the music (and the tracker) said 175.
    #[test]
    fn an_unsure_tracker_keeps_the_music_tempo_not_the_typed_one() {
        let mut c = Clock::default();
        let mut beat = 0.0;
        for _ in 0..200 {
            beat += 0.02 * 175.0 / 60.0;
            c.step(0.02, Some(&locked(175.0, beat)), None, 165.0, 0.0);
        }
        let unsure = |beat: f64| AudioClock { tempo: 175.2, beat, bar_pos: 0.0, tempo_conf: 0.05, bar_conf: 0.0, locked: false, bar_len: 4.0 };
        let mut o = c.step(0.02, Some(&unsure(beat)), None, 165.0, 0.0);
        for _ in 0..(20 * 50) {
            beat += 0.02 * 175.2 / 60.0;
            o = c.step(0.02, Some(&unsure(beat)), None, 165.0, 0.0);
        }
        assert_eq!(o.source, ClockSource::Audio, "{o:?}");
        assert!((o.tempo - 175.2).abs() < 0.01 && !o.steady, "{o:?}");
        assert!((o.analysis_beat - beat).abs() < 1e-9, "follows the tracker's own beat");
        // Audio gone (or never tracked): the typed tempo.
        assert_eq!(c.step(0.02, None, None, 165.0, 0.0).source, ClockSource::Manual);
        let mut fresh = Clock::default();
        assert_eq!(fresh.step(0.02, Some(&unsure(1.0)), None, 165.0, 0.0).source, ClockSource::Manual);
    }

    /// From a live report: rekordbox had Link on but its decks weren't on Link,
    /// so Link sat at 168.2 BPM while the music played at 156.6.
    #[test]
    fn a_link_tempo_the_music_doesnt_match_is_ignored_until_it_does() {
        let stale = |beat: f64| LinkClock { peers: 1, tempo: 168.2, beat };
        // The track lock knows the real tempo.
        let mut c = Clock::default();
        c.set_track(Some(TrackClock { tempo: 156.6, beat: 100.0, bar_pos: Some(0.0) }));
        let first = c.step(0.02, None, Some(&stale(1.0)), 120.0, 0.0);
        assert_eq!(first.source, ClockSource::Link, "a moment's disagreement isn't enough");
        let mut o = first;
        for k in 0..(5 * 50) {
            o = c.step(0.02, None, Some(&stale(1.0 + k as f64 * 0.056)), 120.0, 0.0);
        }
        assert_eq!((o.source, o.tempo), (ClockSource::Track, 156.6), "{o:?}");
        let note = o.note.clone().expect("should say why");
        assert!(note.contains("168.2") && note.contains("156.6") && note.contains("Link"), "{note}");
        // The guided tracker knows it too (no track lock).
        let mut c = Clock::default();
        let mut o = c.step(0.02, Some(&locked(156.6, 3.0)), Some(&stale(1.0)), 120.0, 0.0);
        for _ in 0..(5 * 50) {
            o = c.step(0.02, Some(&locked(156.6, 3.0)), Some(&stale(1.0)), 120.0, 0.0);
        }
        assert_eq!(o.source, ClockSource::Audio, "{o:?}");
        // The DJ puts the decks on Link: it agrees again, and leads again.
        for _ in 0..(3 * 50) {
            o = c.step(0.02, Some(&locked(156.6, 3.0)), Some(&LinkClock { peers: 1, tempo: 156.6, beat: 7.0 }), 120.0, 0.0);
        }
        assert_eq!(o.source, ClockSource::Link, "{o:?}");
        // Nothing to compare with (no lock, tracker unsure): Link is trusted.
        let mut c = Clock::default();
        for _ in 0..(10 * 50) {
            o = c.step(0.02, None, Some(&stale(1.0)), 120.0, 0.0);
        }
        assert_eq!(o.source, ClockSource::Link);
    }

    #[test]
    fn rekordbox_on_link_leads_the_beat_the_tempo_and_the_bar() {
        let mut c = Clock::default();
        // The tracker hears the beat a quarter late; Link (rekordbox's grid) is right.
        let link = LinkClock { peers: 1, tempo: 128.0, beat: 500.7 };
        let o = c.step(0.02, Some(&locked(128.0, 10.45)), Some(&link), 120.0, 0.0);
        assert_eq!(o.source, ClockSource::Link);
        assert_eq!(o.tempo, 128.0);
        assert!((o.analysis_beat.rem_euclid(1.0) - 0.7).abs() < 1e-9, "{}", o.analysis_beat);
        assert!((o.bar_pos.unwrap() - 0.7).abs() < 1e-9, "rekordbox's bar: Link's beat in its 4-beat cycle");
        assert!(o.link_phase && o.steady);
    }

    #[test]
    fn taking_over_keeps_the_count_close_and_on_the_same_bar() {
        let mut c = Clock::default();
        let o = c.step(0.02, Some(&locked(120.0, 10.25)), None, 120.0, 0.0);
        assert_eq!((o.source, o.analysis_beat), (ClockSource::Audio, 10.25));
        let o = c.step(0.02, Some(&locked(120.0, 10.29)), Some(&LinkClock { peers: 1, tempo: 120.0, beat: 500.3 }), 120.0, 0.0);
        assert!((o.analysis_beat - 10.25).abs() <= 2.0, "no big jump: {}", o.analysis_beat);
        assert!((o.analysis_beat.rem_euclid(4.0) - o.bar_pos.unwrap()).abs() < 1e-9, "the count and the bar agree");
        // It then counts with Link.
        let o2 = c.step(0.25, Some(&locked(120.0, 10.79)), Some(&LinkClock { peers: 1, tempo: 120.0, beat: 500.8 }), 120.0, 0.0);
        assert!((o2.analysis_beat - o.analysis_beat - 0.5).abs() < 1e-9);
        // Link gone: the audio takes over again.
        let o3 = c.step(0.02, Some(&locked(120.0, 10.85)), None, 120.0, 0.0);
        assert_eq!(o3.source, ClockSource::Audio);
    }

    #[test]
    fn link_is_the_beat_until_the_audio_locks() {
        let mut c = Clock::default();
        let link = LinkClock { peers: 2, tempo: 126.0, beat: 40.5 };
        let o = c.step(0.02, None, Some(&link), 120.0, 0.0);
        assert_eq!((o.source, o.analysis_beat, o.tempo), (ClockSource::Link, 40.5, 126.0));
        // Link with nobody else in the session is no clock at all.
        let alone = LinkClock { peers: 0, ..link };
        let o = c.step(0.02, None, Some(&alone), 120.0, 0.0);
        assert_eq!(o.source, ClockSource::Manual);
    }

    #[test]
    fn with_nothing_it_free_runs_and_says_it_is_not_steady() {
        let mut c = Clock::default();
        let mut o = ClockOut::default();
        for _ in 0..100 {
            o = c.step(0.01, None, None, 120.0, 0.0);
        }
        assert!((o.analysis_beat - 2.0).abs() < 1e-9);
        assert!(!o.steady);
        assert_eq!(o.source, ClockSource::Manual);
    }

    #[test]
    fn render_beat_is_the_analysis_beat_moved_earlier_by_the_lookahead() {
        let mut c = Clock::default();
        let o = c.step(0.02, Some(&locked(120.0, 8.0)), None, 120.0, 0.05);
        assert!((o.render_beat - o.analysis_beat - 0.1).abs() < 1e-9);
    }

    #[test]
    fn an_unlocked_tracker_that_still_counts_carries_a_breakdown() {
        let mut c = Clock::default();
        let a = AudioClock { tempo: 126.0, beat: 77.0, tempo_conf: 0.3, locked: false, ..Default::default() };
        let o = c.step(0.02, Some(&a), None, 120.0, 0.0);
        assert_eq!(o.source, ClockSource::Audio);
        assert_eq!(o.analysis_beat, 77.0);
    }
}
