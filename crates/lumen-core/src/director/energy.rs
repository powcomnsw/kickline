//! How much light the music calls for: by the part of the song, how far a
//! build-up has climbed, and how loud it is.

use super::{DirectorSettings, Input};
use crate::audio::AudioBand;
use crate::sections::Section;

/// Beats a build-up climbs for when nothing says how long it is.
pub(super) const CLIMB_BEATS: f32 = 32.0;
/// The most of a climb done in a beat, unless it would miss the drop: when the
/// place in a track is found half way up, the lights catch up and don't jump.
const CLIMB_A_BEAT: f32 = 0.125;

#[derive(Clone, Debug)]
pub(super) struct Energy {
    /// How energetic the music is right now (0..1).
    pub now: f32,
    /// Where it is heading (what the part calls for): effects and palettes
    /// are chosen for this, not for the energy still catching up.
    pub goal: f32,
    /// How far a build-up has climbed (0 to 1): it sets how fast and how bright.
    pub climb: f32,
    /// How loud it has been lately.
    live: f32,
    /// How far Auto steps back under a layer of the DJ's own.
    pub duck: f32,
}

impl Default for Energy {
    fn default() -> Self {
        Energy { now: 0.0, goal: 0.0, climb: 0.0, live: 0.0, duck: 1.0 }
    }
}

impl Energy {
    /// The same, but starting from no higher than this.
    pub fn no_more_than(&self, most: f32) -> Energy {
        Energy { now: self.now.min(most), ..self.clone() }
    }

    /// `dbeat` beats on. `changed`: the part has just begun. `up_by`: the
    /// beats before a drop by which a build-up is all the way up.
    pub fn step(&mut self, s: &DirectorSettings, inp: &Input, changed: bool, up_by: f32, dbeat: f32) {
        self.climb = climb(if changed { 0.0 } else { self.climb }, inp, up_by, dbeat);
        self.live += (inp.audio.get(AudioBand::Level) - self.live) * (dbeat * 0.5).min(1.0);
        let shift = (s.energy - 0.5) * 0.5 + s.genre.energy_shift();
        // The pause is dark whatever the (still fading) level says.
        self.goal = if inp.idle { 0.4 } else if inp.section == Section::Pause { 0.04 } else { (0.7 * base(inp, self.climb) + 0.3 * self.live + shift).clamp(0.0, 1.0) };
        if changed && matches!(inp.section, Section::Pause | Section::Drop) {
            self.now = self.goal;
        } else {
            self.now += (self.goal - self.now) * dbeat;
        }
        let duck = if inp.user_playing { s.under_manual.clamp(0.0, 1.0) } else { 1.0 };
        self.duck += (duck - self.duck) * dbeat.min(1.0);
    }
}

/// How far through its climb a build-up is, 0 to 1: all the way up on the last
/// beat before the drop where the track's own parts say when that comes, else
/// after eight bars.
/// `early`: the beats before the drop it is up by, when the lights go then.
pub(super) fn way_up(inp: &Input, early: f32) -> f32 {
    let gone = inp.beats_in as f32;
    match inp.part_ahead {
        Some(bars) if inp.section == Section::BuildUp => {
            let left = (bars * 4.0 - early).max(0.0);
            if left <= 0.0 { 1.0 } else { gone / (gone + left) }
        }
        _ => (gone / CLIMB_BEATS).min(1.0),
    }
}

/// The climb `dbeat` beats on from `was`: it follows `way_up`, never steps
/// back, and has no jumps.
fn climb(was: f32, inp: &Input, early: f32, dbeat: f32) -> f32 {
    let left = inp.part_ahead.map_or(f32::INFINITY, |bars| (bars * 4.0 - early).max(0.25));
    let most = CLIMB_A_BEAT.max((1.0 - was) / left) * dbeat;
    way_up(inp, early).clamp(was, was + most)
}

fn base(inp: &Input, climb: f32) -> f32 {
    match inp.section {
        Section::Groove => 0.55,
        Section::Melodic => 0.25,
        // (By ear it is up after four bars: the drop could come at any time from there.)
        Section::BuildUp if inp.part_ahead.is_some() => 0.55 + 0.4 * climb,
        Section::BuildUp => 0.55 + 0.025 * inp.beats_in.min(16) as f32,
        Section::Pause => 0.04,
        Section::Drop => 1.0,
    }
}
