//! The music style found by itself: listen to each track's grooves and drops
//! (and read its genre tag), and set the style once a track, when the clues
//! have agreed on it for a while. With no track known, look again every 64 bars.
//!
//! A track goes through these: it `begin`s, is `listen`ed to, is held against
//! the style that is on `at_once` (a tempo never played in it), and `settle`s.

use crate::log;
use lumen_core::style::{self, Evidence, Settled};
use lumen_core::{ClockOut, Genre, Section};

/// A track as far as its style goes: its name, tempo and genre tag.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Known {
    pub label: String,
    pub bpm: Option<f64>,
    pub genre: String,
}

/// Beats after which a stretch with no track known is looked at again: 64 bars.
const AGAIN_BEATS: f32 = 256.0;

#[derive(Default)]
pub struct StyleWatch {
    /// What has been heard of this track, and which that is.
    heard: Evidence,
    about: Option<String>,
    /// The track the style was set for, and the one whose tempo it was held against.
    decided: Option<String>,
    held_against: Option<String>,
    settled: Settled,
    /// The beat and the kicks counted at the last tick.
    seen: (f64, u64),
    /// Why the style is what it is, in words.
    pub why: Option<String>,
}

/// What is heard at this tick.
pub(super) struct Now<'a> {
    pub clock: &'a ClockOut,
    pub part: Section,
    pub kicks: u64,
    /// How long ago the newest kick really played (s).
    pub kick_age_s: &'a dyn Fn() -> f64,
}

impl StyleWatch {
    /// The DJ sets the style himself.
    pub(super) fn rest(&mut self) {
        self.why = None;
        self.settled = Default::default();
    }

    /// The style to go over to, if it is time to. `on`: the one that is on.
    pub(super) fn watch(&mut self, on: Genre, track: Known, now: &Now) -> Option<Genre> {
        if self.about.as_deref() != Some(track.label.as_str()) {
            self.begin(&track);
        }
        // (A tempo that can't be the logged track's says nothing of its style: it is
        // the next track already, or a stretch where this one slows down.)
        let own = style::own_tempo(now.clock.tempo, track.bpm);
        let beats = self.listen(now, own);
        if let Some((style, why)) = self.at_once(on, &track, now, own) {
            self.settled = Default::default();
            // (And it still has to be decided what it is. That goes by the new one.)
            self.say(on, style, why);
            return Some(self.settle(style, &track, own, beats).unwrap_or(style));
        }
        self.settle(on, &track, own, beats)
    }

    fn begin(&mut self, track: &Known) {
        self.heard = Evidence {
            tag: (!track.genre.is_empty()).then(|| track.genre.clone()),
            title: (!track.label.is_empty()).then(|| track.label.clone()),
            ..Default::default()
        };
        self.about = Some(track.label.clone());
    }

    /// Count the kicks, on the beat and off it. The beats that went by with a sure clock.
    fn listen(&mut self, now: &Now, own: bool) -> f32 {
        let (last_beat, last_kicks) = self.seen;
        let beat = now.clock.analysis_beat;
        self.seen = (beat, now.kicks);
        self.heard.tempo = now.clock.tempo;
        let step = beat - last_beat;
        if !(0.0..1.0).contains(&step) || !now.clock.steady {
            return 0.0;
        }
        if own && matches!(now.part, Section::Groove | Section::Drop) {
            self.heard.beats += step as f32;
            let new_kicks = now.kicks.saturating_sub(last_kicks);
            self.heard.kicks += new_kicks as f32;
            if new_kicks > 0 {
                // Where in the beat the kick played (it was heard a moment ago).
                let frac = (beat - (now.kick_age_s)() * now.clock.tempo / 60.0).rem_euclid(1.0);
                if frac.min(1.0 - frac) < 0.2 {
                    self.heard.on_beat += 1.0;
                } else if (frac - 0.5).abs() < 0.2 {
                    self.heard.off_beat += 1.0;
                }
            }
        }
        step as f32
    }

    /// A track that has just started, and is never played in the style that is on.
    fn at_once(&mut self, on: Genre, track: &Known, now: &Now, own: bool) -> Option<(Genre, String)> {
        if !own || track.bpm.is_none() || !now.clock.steady || self.held_against.as_deref() == Some(track.label.as_str()) {
            return None;
        }
        self.held_against = Some(track.label.clone());
        style::at_once(on, &self.heard)
    }

    /// Once a track; without one known, every 64 bars.
    fn settle(&mut self, on: Genre, track: &Known, own: bool, beats: f32) -> Option<Genre> {
        let again = track.label.is_empty() && self.heard.beats >= AGAIN_BEATS;
        if self.decided.as_deref() == Some(track.label.as_str()) && !again {
            return None;
        }
        // The DJ's own genre tag is taken at its word; anything worked out has to hold for a while.
        let tagged = self.heard.tag.as_deref().is_some_and(|t| style::from_tag(t).is_some());
        let (style, why) = style::guess_from(on, &self.heard).filter(|_| own || tagged)?;
        if !tagged && !self.settled.hear(on, style, beats) {
            return None;
        }
        self.say(on, style, why);
        self.decided = Some(track.label.clone());
        self.settled = Default::default();
        if again {
            self.heard = Evidence::default();
        }
        Some(style)
    }

    fn say(&mut self, on: Genre, style: Genre, why: String) {
        if style != on {
            log::info("auto", format!("style: {} ({why})", style.name()));
        }
        self.why = Some(why);
    }
}
