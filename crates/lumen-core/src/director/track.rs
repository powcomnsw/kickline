//! What a track keeps from its first bar to its last: a theme for its looks,
//! and the colours each of its parts had.

use super::pick::Dice;
use super::{DirectorSettings, Input};
use crate::choreography::Theme;
use crate::palette::Palettes;
use crate::scenes;
use crate::sections::Section;

/// Beats the colours stay in a long part: sixteen bars, a hair less so that they
/// change with the look on the eight-bar line, and not a bar after it.
pub(super) const COLOURS_BEATS: f64 = 63.0;

#[derive(Clone, Debug)]
pub(super) struct Track {
    pub theme: Option<Theme>,
    /// The palette each part had in it.
    colours: [Option<String>; 5],
    /// The themes still to come.
    to_come: Vec<Theme>,
    seen_drops: u32,
    /// The beat the colours last changed on.
    pub coloured_at: f64,
}

impl Default for Track {
    fn default() -> Self {
        Track { theme: None, colours: Default::default(), to_come: Vec::new(), seen_drops: 0, coloured_at: -1e9 }
    }
}

/// When the colours change.
pub(super) struct Change {
    /// The energy they are for.
    pub energy: f32,
    /// The part that starts now, if one does. In a track with a theme it has
    /// the colours it had before; within a part they change among the track's own.
    pub part: Option<Section>,
    pub beat: f64,
    /// Beats they melt over. None: as the palettes are set.
    pub over: Option<f32>,
}

impl Track {
    /// The next one, coming in under this one: no theme yet.
    pub fn beside(&self, beat: f64) -> Track {
        Track { theme: None, seen_drops: 0, coloured_at: beat - 64.0, ..self.clone() }
    }

    /// A track of its own has a theme of its own. `another`: another track
    /// has begun. (By ear the count of drops starting again tells it.)
    pub fn follow(&mut self, s: &DirectorSettings, inp: &Input, another: bool, dice: &mut Dice) {
        if s.track_theme {
            let by_ear = inp.drops < self.seen_drops && inp.part_ahead.is_none();
            if self.theme.is_none() || another || by_ear {
                self.begin(dice);
            }
        } else {
            self.theme = None;
        }
        self.seen_drops = inp.drops;
    }

    /// Another track: a theme it hasn't had lately, and no colours yet.
    fn begin(&mut self, dice: &mut Dice) {
        self.colours = Default::default();
        if self.to_come.is_empty() {
            self.to_come = Theme::ALL.to_vec();
            for i in (1..self.to_come.len()).rev() {
                let j = (dice.throw() * (i + 1) as f32) as usize % (i + 1);
                self.to_come.swap(i, j);
            }
            // (Not the same one for two tracks running.)
            if self.to_come.last().copied() == self.theme {
                self.to_come.rotate_right(1);
            }
        }
        self.theme = self.to_come.pop();
    }

    /// Other colours. The name of the palette, if there was one to take.
    pub fn recolour(&mut self, s: &DirectorSettings, palettes: &mut Palettes, c: &Change, dice: &mut Dice) -> Option<String> {
        let themed = s.track_theme && self.theme.is_some();
        let there = |n: &String| palettes.list.iter().position(|p| p.name == *n).filter(|_| !s.off_palettes.contains(n));
        if let Some(i) = c.part.filter(|_| themed).and_then(|p| self.colours[p.index()].as_ref()).and_then(there) {
            if i != palettes.active {
                palettes.select_over(i, c.beat, c.over);
            }
            return Some(palettes.list[i].name.clone());
        }
        let own: Vec<usize> = self.colours.iter().flatten().filter_map(there).filter(|i| *i != palettes.active).collect();
        let among = |i: usize| !themed || c.part.is_some() || own.is_empty() || own.contains(&i);
        let weights: Vec<f32> = palettes
            .list
            .iter()
            .enumerate()
            .map(|(i, p)| if s.off_palettes.contains(&p.name) || !among(i) { 0.0 } else { fit(scenes::palette_energy(&p.name), c.energy) * if i == palettes.active { 0.1 } else { 1.0 } })
            .collect();
        let i = dice.weighted(&weights)?;
        palettes.select_over(i, c.beat, c.over);
        let name = palettes.list[i].name.clone();
        if let Some(p) = c.part {
            self.colours[p.index()] = Some(name.clone());
        }
        Some(name)
    }
}

/// How well `e` fits a range: 1 inside, falling off outside.
fn fit(range: (f32, f32), e: f32) -> f32 {
    let d = if e < range.0 {
        range.0 - e
    } else if e > range.1 {
        e - range.1
    } else {
        0.0
    };
    1.0 / (1.0 + 8.0 * d)
}
