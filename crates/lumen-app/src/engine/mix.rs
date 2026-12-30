//! From one track to the next: the one coming in, Mixxx's two decks, and when
//! the lights go over.

use crate::decks::Other;
use crate::rekordbox::{Lock, Status};
use lumen_core::trackparts::Handover;
use lumen_core::{tracklock, OtherTrack, Section};
use std::time::Instant;

#[derive(Default)]
pub struct Mix {
    /// The track heard coming in under the one playing, and where it is.
    pub next_up: Option<Lock>,
    /// The track ready on Mixxx's other deck, not to be heard yet.
    pub next_waits: Option<String>,
    /// The other track in a mix, by Mixxx's decks.
    other: Option<Other>,
    /// One of Mixxx's decks plays.
    pub(super) decks_play: bool,
    /// Mixxx is there, and none of its decks plays.
    pub(super) decks_stopped: bool,
    /// How much of the bass Mixxx has up, while the lights go by its decks.
    pub(super) decks_bass: Option<f32>,
    /// The track followed last (its content id), and the part kept from it into the next.
    followed: Option<String>,
    handover: Handover,
    takes_over: TakesOver,
}

impl Mix {
    /// What rekordbox's watcher and Mixxx have found out.
    pub(super) fn read(&mut self, rb: &Status) {
        self.next_up = rb.next_lock.clone();
        self.next_waits = rb.decks.waiting.clone();
        self.other = rb.deck_other.clone();
        let plays = rb.decks.decks.iter().any(|(_, plays, _)| *plays);
        (self.decks_play, self.decks_stopped) = (rb.decks.there && plays, rb.decks.there && !plays);
        self.decks_bass = rb.decks.led.then_some(rb.decks.bass);
    }

    /// The part to show. Between two tracks it stays until the next one is recognised.
    /// `playing`: the track known now, and `part` what its own parts say, while they are followed.
    pub(super) fn part(&mut self, dt: f64, playing: Option<&Lock>, part: Option<Section>) -> Option<Section> {
        let id = playing.map(|l| &l.track.content_id);
        if part.is_some() && self.followed.as_ref() != id {
            self.followed = id.cloned();
        }
        self.handover.tick(dt, part, id.is_some() && self.followed.as_ref() == id)
    }

    /// The next track has taken over: true once. Until then the look stays.
    /// `followed`: the track whose parts are followed now.
    pub(super) fn takes_over(&mut self, dt: f64, followed: Option<&Lock>) -> bool {
        self.takes_over.tick(dt, followed.map(|l| l.track.content_id.as_str()))
    }

    /// Where the other track in a mix is, for its look: None until its parts
    /// are known. `early_s`: the lights fire this much before they are seen.
    pub(super) fn other_track(&self, now: Instant, latency_s: f32, early_s: f64, bar_beats: f64) -> Option<OtherTrack> {
        let o = self.other.as_ref()?;
        let l = &o.lock;
        let pos_s = l.pos_s(now, latency_s) as f64 + early_s * l.pitch as f64;
        let parts = l.track.parts.get()?;
        let (beat, bar, bpm) = tracklock::grid_at(&l.track.analysis.grid, pos_s * 1000.0)?;
        let beats = |s: f64| s * bpm as f64 / 60.0;
        Some(OtherTrack {
            id: super::track_number(&l.track.content_id),
            leaving: o.leaving,
            share: o.share,
            beat,
            bar_pos: Some(bar),
            section: parts.at(pos_s)?,
            beats_in: beats(parts.since_change(pos_s)?) as u32,
            part_ahead: parts.until_change(pos_s).map(|s| (beats(s) / bar_beats) as f32),
            drop: parts.drop_at(pos_s),
            drop_ahead: parts.until_drop(pos_s).map(|s| beats(s) as f32),
        })
    }
}

/// Tells one track taking over from another.
#[derive(Debug, Default)]
pub(super) struct TakesOver {
    last: Option<String>,
    since_s: f64,
}

/// The most seconds between two tracks for the second to have followed on
/// from the first. (In the recorded sets the next one was known within 10 s
/// of the one before being let go, or it took minutes.)
const FOLLOWS_ON_S: f64 = 12.0;

impl TakesOver {
    /// `playing`: the track whose parts are followed now. True when it has just taken over from another.
    pub fn tick(&mut self, dt: f64, playing: Option<&str>) -> bool {
        self.since_s += dt;
        let Some(id) = playing else { return false };
        let another = self.last.as_deref().is_some_and(|l| l != id) && self.since_s < FOLLOWS_ON_S;
        if self.last.as_deref() != Some(id) {
            self.last = Some(id.to_string());
        }
        self.since_s = 0.0;
        another
    }
}

/// Beats from now until a look coming in lands on the new track's own bar
/// line: the second one to come, so that it takes a bar at least and two at most.
pub(super) fn beats_to_land(l: &Lock, now: Instant) -> f32 {
    let pos = l.pos_s(now, 0.0) as f64;
    let bar = crate::ahead::beats(&l.track.analysis.grid, pos + 0.02, pos + 20.0).filter(|b| b.1).nth(1);
    let beats = bar.map_or(4.0, |(at, _)| (at - pos) * l.track.bpm_at(l.pos_s(now, 0.0)) as f64 / 60.0);
    beats.clamp(4.0, 8.0) as f32
}
