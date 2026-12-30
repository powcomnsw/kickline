//! A drop landing: the dark just before it, and the hit when it comes.

use super::{DirectorSettings, Input};
use crate::choreography::BeforeDrop;
use crate::sections::Section;

/// Beats in which the lights go down before a drop, and come back if there is none.
const DARK_IN_BEATS: f32 = 0.15;
/// Beats a drop may be late before the lights come back without it: the part
/// the track says and the part shown change a few frames apart.
const DROP_LATE_BEATS: f64 = 1.0;

#[derive(Clone, Debug)]
pub(super) struct Landing {
    /// How dark it is before a drop (0 to 1), and the beat that drop is due on.
    pub dark: f32,
    due: Option<f64>,
    /// Everything hits hard until this beat, and how long that is in all.
    pub impact_until: f64,
    impact_beats: f64,
    /// A drop the sound just confirmed, until the next step takes it.
    pub heard: bool,
}

impl Default for Landing {
    fn default() -> Self {
        Landing::from(0.0)
    }
}

impl Landing {
    /// Nothing under way at this beat.
    fn from(beat: f64) -> Landing {
        Landing { dark: 0.0, due: None, impact_until: beat - 1.0, impact_beats: 4.0, heard: false }
    }

    /// The same, for the track coming in under this one.
    pub fn beside(&self, beat: f64) -> Landing {
        Landing { impact_beats: self.impact_beats, ..Landing::from(beat) }
    }

    /// The count of beats moves on by `by`.
    pub fn count_from(&mut self, by: f64) {
        self.impact_until += by;
        self.due = self.due.map(|d| d + by);
    }

    /// The lights are down for a drop that is due.
    pub fn waits(&self) -> bool {
        self.due.is_some()
    }

    /// Beats before a drop by which a build-up is up: all of the dark, when the lights go then.
    pub fn up_by(s: &DirectorSettings, inp: &Input, may: bool) -> f32 {
        if may && inp.drop_ahead.is_some() { s.before_drop_beats.max(1) as f32 } else { 1.0 }
    }

    /// The moment before a drop, `dbeat` beats on: from `before_drop_beats`
    /// ahead until it lands. `may`: the lights may go down for one now.
    /// `heard`: a hit was heard. True when that is a drop's own.
    pub fn wait(&mut self, s: &DirectorSettings, inp: &Input, may: bool, heard: bool, beat: f64, dbeat: f32) -> bool {
        // (One that is only noticed in the dark doesn't end it: in three
        // sets the lights flashed up between the dark and the drop.)
        if !may || inp.section == Section::Drop {
            self.due = None;
        } else if let Some(beats) = inp.drop_ahead {
            self.due = (beats <= s.before_drop_beats as f32).then_some(beat + beats as f64);
        }
        self.due = self.due.filter(|due| beat < due + DROP_LATE_BEATS);
        // (A hit heard in the gap, a last kick or a fill, isn't the drop: it would use up the drop's own.)
        let hit = heard && self.due.is_none_or(|due| due - beat < 0.25);
        self.dark = match self.due {
            _ if inp.section == Section::Drop || hit => 0.0,
            Some(_) => (self.dark + dbeat / DARK_IN_BEATS).min(1.0),
            None => (self.dark - dbeat / DARK_IN_BEATS).max(0.0),
        };
        hit
    }

    /// Everything hits for this many beats from here, unless it does already.
    pub fn hit(&mut self, beat: f64, beats: f64) {
        if beat >= self.impact_until {
            self.impact_beats = beats;
            self.impact_until = beat + beats;
        }
    }

    /// How hard everything hits, 1 easing down to 0. None: nothing has landed just now.
    pub fn impact(&self, beat: f64) -> Option<f32> {
        (beat < self.impact_until).then(|| ((self.impact_until - beat) / self.impact_beats).clamp(0.0, 1.0) as f32)
    }

    /// The moment before a drop goes by what the DJ chose for it.
    pub fn wanted(s: &DirectorSettings) -> bool {
        s.before_drop != BeforeDrop::Nothing
    }
}
