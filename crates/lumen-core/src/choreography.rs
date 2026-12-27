//! How looks develop over a track, rather than one after another.
//!
//! Three things, each with a switch of its own (`DirectorSettings`):
//! * **Before a drop** the lights go: all dark, or only the eyes. A build-up
//!   peaks on the drop, so without this the drop has little to jump from.
//! * **A long drop develops**: its look turns round and then changes colours
//!   before another takes its place.
//! * **A track has a theme**: one kind of movement that opens its parts, and
//!   the colours each part had come back with it.

use crate::generator::Generator;
use crate::palette::Paint;
use crate::playbook::Look;
use crate::strip::StripEffect;
use serde::{Deserialize, Serialize};

/// What the lights do in the last beats before a drop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BeforeDrop {
    /// Play on, up to the drop.
    Nothing,
    Dark,
    /// Only the stage's eyes, white. (Dark on a stage without any.)
    #[default]
    Eyes,
}

impl BeforeDrop {
    pub const ALL: [BeforeDrop; 3] = [BeforeDrop::Nothing, BeforeDrop::Dark, BeforeDrop::Eyes];
    /// The beats it can take.
    pub const BEATS: [u32; 3] = [1, 2, 4];

    pub fn name(self) -> &'static str {
        match self {
            BeforeDrop::Nothing => "Play on",
            BeforeDrop::Dark => "Go dark",
            BeforeDrop::Eyes => "Only the eyes",
        }
    }
}

/// A kind of movement that a track keeps to. Every one has looks in every
/// part of a song but the pause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    /// Things running along the strips.
    Runners,
    /// From side to side, and from the middle out.
    Sweeps,
    /// Turning, and rings from the middle.
    Rings,
    /// Bars, blocks and levels.
    Blocks,
}

impl Theme {
    pub const ALL: [Theme; 4] = [Theme::Runners, Theme::Sweeps, Theme::Rings, Theme::Blocks];

    pub fn name(self) -> &'static str {
        match self {
            Theme::Runners => "runners",
            Theme::Sweeps => "sweeps",
            Theme::Rings => "rings",
            Theme::Blocks => "blocks",
        }
    }

    fn moves(self) -> &'static [&'static str] {
        match self {
            Theme::Runners => &["Meteor", "Meteor bounce", "Wave across strips", "Chase", "Dashes"],
            Theme::Sweeps => &["Left ↔ right", "Sweep in", "Sweep out", "Wipe", "Chase"],
            Theme::Rings => &["Radar", "Burst", "Bass bloom"],
            Theme::Blocks => &["Bass meter", "Up ↕ down", "Checker swap", "Fill to the bar", "Bands", "Dashes"],
        }
    }

    /// Does this look move the way the theme does?
    pub fn has(self, l: &Look) -> bool {
        l.moves().any(|m| self.moves().contains(&m.effect))
    }
}

/// An effect the other way round: the effect to play, whether it is drawn
/// mirrored from how it was, and the beats it moves on by.
pub struct Turned {
    pub generator: Generator,
    pub mirror: bool,
    pub shift: f64,
}

/// The other way round, or None for an effect that has no way round (a flash,
/// a ring from the middle), which would look just as it did.
pub fn turned(g: &Generator) -> Option<Turned> {
    let as_it_is = || Turned { generator: g.clone(), mirror: true, shift: 0.0 };
    match g {
        Generator::Chase { .. } | Generator::Wipe { .. } | Generator::Radar { .. } | Generator::LeftRight { .. } | Generator::Rainbow { .. } | Generator::PaletteWash { .. } | Generator::Plasma { .. } | Generator::Library(_) => Some(as_it_is()),
        Generator::Sweep { color, beats, width, inward } => Some(Turned { generator: Generator::Sweep { color: *color, beats: *beats, width: *width, inward: !inward }, mirror: false, shift: 0.0 }),
        // (Up and down in one go: half of it on, it is up where it was down.)
        Generator::Scanner { beats, .. } => Some(Turned { mirror: false, shift: *beats as f64 / 2.0, ..as_it_is() }),
        Generator::Strip(c) => {
            let mut c = *c;
            match c.effect {
                // (These go both ways already, or stand still: from the middle instead of an end, or from an end.)
                StripEffect::Meteor { bounce: true, .. } | StripEffect::Meter { .. } => c.mirror = !c.mirror,
                StripEffect::Meteor { .. } | StripEffect::Fill { .. } | StripEffect::Dashes { .. } => {
                    if c.mirror { c.mirror = false } else { c.reverse = !c.reverse }
                    c.stagger = -c.stagger;
                }
                _ => return None,
            }
            Some(Turned { generator: Generator::Strip(c), mirror: false, shift: 0.0 })
        }
        _ => None,
    }
}

/// The same effect in the next of the palette's colours. None when it has a
/// colour of its own, or none.
pub fn recoloured(g: &Generator) -> Option<Generator> {
    let mut g = g.clone();
    match g.paint_mut() {
        Some(p @ Paint::Slot(_)) => {
            let Paint::Slot(n) = *p else { return None };
            *p = Paint::Slot((n + 1) % 4);
        }
        _ => return None,
    }
    Some(g)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playbook::{looks_for, LOOKS};
    use crate::sections::Section;

    /// A theme with nothing for a part would not come back in it.
    #[test]
    fn every_theme_has_looks_in_every_part_but_the_pause() {
        for t in Theme::ALL {
            for s in [Section::Groove, Section::Melodic, Section::BuildUp, Section::Drop] {
                assert!(looks_for(s).any(|l| t.has(l) && !l.strobe()), "{} has nothing for {}", t.name(), s.name());
            }
            for m in t.moves() {
                assert!(LOOKS.iter().any(|l| l.uses(m)), "no look has {m}");
            }
        }
    }

    /// What is turned round is seen to be: the picture is another one.
    #[test]
    fn an_effect_turned_round_looks_different() {
        use crate::audio::{AudioBand, AudioBands};
        use crate::strip::StripPixel;
        let mut audio = AudioBands::default();
        audio.set(AudioBand::Bass, 0.4);
        let colours = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 1.0, 1.0]];
        for l in looks_for(Section::Drop) {
            let Some(m) = l.motion else { continue };
            let g = crate::playbook::generator_for(&m, 0, Section::Drop).unwrap();
            let Some(t) = turned(&g) else {
                assert!(recoloured(&g).is_some(), "{}: neither turns nor changes colour", l.id);
                continue;
            };
            let row = |g: &Generator, beat: f64, mirror: bool| -> Vec<f32> {
                let mut v: Vec<f32> = match g {
                    Generator::Strip(c) => (0..40).map(|i| c.shade(StripPixel { fixture: 1, fixtures: 4, index: i, count: 40, x: i as f32 / 39.0, y: 0.0 }, beat, &audio, &colours).a).collect(),
                    _ => {
                        let mut f = crate::frame::Frame::transparent(40, 1);
                        g.render(&mut f, beat, &audio, &colours);
                        f.pixels.iter().map(|p| p.r + p.g + p.b).collect()
                    }
                };
                if mirror {
                    v.reverse();
                }
                v
            };
            // (Over a few beats: at one moment the two can meet.)
            let off: f32 = (0..16).map(|k| k as f64 * 0.23).flat_map(|b| row(&g, b, false).into_iter().zip(row(&t.generator, b + t.shift, t.mirror)).map(|(a, b)| (a - b).abs()).collect::<Vec<_>>()).sum();
            assert!(off > 20.0, "{}: {} the same turned round ({off})", l.id, m.effect);
        }
    }
}
