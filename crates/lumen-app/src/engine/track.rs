//! The track that is playing: what the DJ app says it is, what its sound says,
//! where in it we are, and the part of the song that makes it.

use super::style::Known;
use crate::ahead::{Ahead, Sight};
use crate::rekordbox::{Lock, Played, Status, LOCK_CARRY_S};
use lumen_core::trackparts::{Claim, PlaceCheck, TrackParts};
use lumen_core::{tracklock, Section, TrackBar, TrackClock};
use std::sync::Arc;
use std::time::Instant;

pub struct Track {
    /// The one the DJ app's history says is newest, and which app shows it.
    pub name: String,
    pub shown_by: &'static str,
    /// Its own tempo from the app's analysis: it guides the beat tracker when Link is off.
    pub bpm: Option<f64>,
    /// Its genre tag there (empty if none).
    pub genre: String,
    /// The track last known by its sound, and the one the app had logged then.
    known: Option<(Known, String)>,
    /// Which rule recognised it by its sound, and whether it is sure yet: its id, for a recording's events.
    pub(super) named_by: Option<(String, &'static str, bool)>,
    /// Where in it Kickline found the DJ (from the rekordbox matcher, or Mixxx).
    pub lock: Option<Lock>,
    /// Checks the place claimed there against how full the low end sounds.
    check: PlaceCheck,
    /// Whether that place is believed.
    pub place_ok: bool,
    /// The part playing by the track's own parts, while they are followed.
    pub part: Option<Section>,
    /// What comes: read off the track's parts at each tick.
    pub(super) next: Coming,
}

/// What a track's own parts say of the moment.
#[derive(Clone, Copy, Default)]
pub(super) struct Coming {
    /// Seconds until another part starts, and until a drop, when that is the next.
    pub part_in_s: Option<f64>,
    pub drop_in_s: Option<f64>,
    /// How big the drop playing is, beside the track's others.
    pub drop_size: Option<f32>,
}

/// What is heard of it at this tick, and when the lights for it are seen.
pub(super) struct Now {
    pub at: Instant,
    pub dt: f64,
    /// The input's delay (s).
    pub latency_s: f32,
    /// The lights fire early to make up for the output's delay (s).
    pub fire_early_s: f64,
    /// How loud the low end is, and whether there is music at all.
    pub low: f64,
    pub music: bool,
}

/// The beat, the phrase and the bar at the place in a track.
pub(super) type Place = (TrackClock, Option<Section>, Option<TrackBar>);

impl Default for Track {
    fn default() -> Self {
        Track { name: String::new(), shown_by: "rekordbox", bpm: None, genre: String::new(), known: None, named_by: None, lock: None, check: PlaceCheck::default(), place_ok: false, part: None, next: Coming::default() }
    }
}

impl Track {
    /// What rekordbox's watcher and Mixxx have found out.
    pub(super) fn read(&mut self, rb: &Status) {
        let of = |p: &Played| Known { label: p.label(), bpm: Some(p.bpm as f64).filter(|b| *b > 20.0), genre: p.genre.clone() };
        let newest = rb.now().map(of).unwrap_or_default();
        (self.name, self.bpm, self.genre) = (newest.label, newest.bpm, newest.genre);
        self.shown_by = rb.now().map_or("rekordbox", |p| p.played_in());
        self.lock = rb.lock.clone();
        let by_deck = rb.lock.as_ref().filter(|l| l.from_deck).map(|l| l.track.content_id.clone());
        let sure = by_deck.clone().or_else(|| rb.sound.as_ref().filter(|r| r.sure()).map(|r| r.id.clone()));
        self.know(sure.and_then(|id| rb.recent.iter().find(|p| p.content_id == id).map(of).or_else(|| rb.library.lock().ok()?.tracks.get(&id).map(of))));
        self.named_by = by_deck.map(|id| (id, "mixxx", true)).or_else(|| rb.sound.as_ref().map(|r| (r.id.clone(), r.how.name(), r.sure())));
    }

    /// The track known by its sound just now, if any is, for the style to go by.
    pub(super) fn know(&mut self, track: Option<Known>) {
        if let Some(k) = track {
            self.known = Some((k, self.name.clone()));
        }
    }

    /// The track that is playing: the one last known by its sound, until
    /// rekordbox logs another with nothing recognised since. (It logs a track
    /// about a minute after it starts.)
    pub(super) fn playing(&self) -> Known {
        match &self.known {
            Some((k, logged)) if *logged == self.name => k.clone(),
            _ => Known { label: self.name.clone(), bpm: self.bpm, genre: self.genre.clone() },
        }
    }

    /// The very place in it is known.
    pub fn placed(&self) -> Option<&Lock> {
        self.lock.as_ref().filter(|l| l.place_known)
    }

    /// The beat (and bar, and phrase, as far as they're known) at the matched place in it.
    pub(super) fn place(&self, now: &Now) -> Option<Place> {
        let l = self.lock.as_ref().filter(|l| fresh(l, now.at))?;
        let pos_ms = l.pos_s(now.at, now.latency_s) as f64 * 1000.0;
        let (beat, bar, bpm) = tracklock::grid_at(&l.track.analysis.grid, pos_ms)?;
        let clock = TrackClock { tempo: bpm as f64 * l.pitch as f64, beat, bar_pos: l.bar_known.then_some(bar) };
        if !l.place_known {
            return Some((clock, None, None));
        }
        let phrase = l.track.analysis.phrases.as_ref().and_then(|p| p.at(beat.floor() as u16 + 1)).map(|(ph, _)| ph.kind.section());
        // The bar of the track and what its waveform shows there.
        Some((clock, phrase, l.track.bars.as_ref().and_then(|b| b.at(pos_ms))))
    }

    /// The part playing by the track's own parts (worked out from its
    /// file), while the place the lock claims in it is believed: while what
    /// is heard is as full as the track is there (`PlaceCheck`). The lock
    /// matches the pattern of the hits, and has claimed places in a track
    /// that was no longer playing.
    pub(super) fn follow(&mut self, now: &Now) -> Option<Section> {
        let claimed = self.placed().filter(|l| fresh(l, now.at)).and_then(|l| {
            let (pos_s, pitch) = (l.pos_s(now.at, now.latency_s) as f64, l.pitch as f64);
            let claim = Claim { track: super::track_number(&l.track.content_id), pos_s, full: l.track.full_before(pos_s, pitch)?, newest: l.by_sound || l.track.label == self.name, by_sound: l.by_sound };
            // (The part is the one due by the time the lights are seen.)
            let seen_s = pos_s + now.fire_early_s * pitch;
            let parts = l.track.parts.get();
            let coming = parts.as_ref().map_or(Coming::default(), |p| Coming {
                part_in_s: p.until_change(seen_s).map(|s| s / pitch.max(0.1)),
                drop_in_s: p.until_drop(seen_s).map(|s| s / pitch.max(0.1)),
                drop_size: p.drop_at(seen_s),
            });
            Some((claim, parts.and_then(|p| p.at(seen_s)), coming, l.from_deck))
        });
        self.next = claimed.map(|c| c.2).unwrap_or_default();
        self.place_ok = self.check.tick(now.dt, now.low, now.music, claimed.map(|c| c.0));
        // (Mixxx knows where its own deck is.)
        self.place_ok |= claimed.is_some_and(|c| c.3);
        claimed.and_then(|c| c.1).filter(|_| self.place_ok)
    }

    /// How loud the low end is when the music is full, as far as it has been heard.
    pub(super) fn full_level(&self) -> Option<f64> {
        self.check.full_level()
    }

    pub(super) fn remember_full(&mut self, level: f64) {
        self.check.remember(level);
    }

    /// Its name, and how far into it, in words. With none recognised: the one the DJ app shows.
    pub(super) fn words(&self, now: Instant, latency_s: f32) -> Option<String> {
        let Some(l) = &self.lock else {
            return (!self.name.is_empty()).then(|| format!("{} shows {}: not heard yet", self.shown_by, self.name));
        };
        let at = l.place_known.then(|| l.pos_s(now, latency_s).max(0.0) as u32);
        Some(format!("Now playing: {}{}", l.track.label, at.map_or(String::new(), |s| format!("  ·  {}:{:02}", s / 60, s % 60))))
    }

    /// What is to come of it, while the lights follow its parts.
    pub(super) fn sight(&self, now: Instant, latency_s: f32) -> Sight {
        let Some(l) = self.placed() else { return Sight::ByEar };
        match (self.part, l.track.parts.get()) {
            (Some(_), Some(parts)) => Sight::Track(ahead_of(l, parts, now, latency_s)),
            _ => Sight::Checking,
        }
    }

    /// Where the song's parts come from right now, in a few words, while the
    /// place in it is known (None otherwise: from listening).
    pub(super) fn parts_note(&self) -> Option<String> {
        let l = self.placed()?;
        Some(match (l.track.map.get(), l.track.parts.get(), self.part) {
            (_, _, Some(part)) => format!("parts from the track: {}", part.name()),
            (None, ..) => "measuring the music file".into(),
            (Some(Err(_)), ..) => "music file not read".into(),
            (Some(Ok(_)), None, _) => "no parts found in the music file".into(),
            (Some(Ok(_)), Some(_), None) if self.place_ok => "place confirmed".into(),
            (Some(Ok(_)), Some(_), None) => "checking the place against the sound".into(),
        })
    }
}

/// It was found lately enough to go by.
fn fresh(l: &Lock, now: Instant) -> bool {
    now.saturating_duration_since(l.confirmed).as_secs_f32() <= LOCK_CARRY_S
}

/// A track from where it is on.
pub(super) fn ahead_of(l: &Lock, parts: Arc<TrackParts>, now: Instant, latency_s: f32) -> Ahead {
    Ahead { pos_s: l.pos_s(now, latency_s) as f64, pitch: l.pitch as f64, parts, outline: l.track.outline.get().cloned(), grid: l.track.analysis.clone() }
}
