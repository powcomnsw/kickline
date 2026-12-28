//! The playbook: what Auto plays in each part of a song.
//!
//! A **move** is one effect with its settings. A **look** is up to three
//! moves that play together (a wash under everything, motion, and accents on
//! the drums), written for one song section. The playbook holds a list of
//! looks per section, and `Bag` plays them in a seeded shuffled order: every
//! look is used once before any is used again, and a new round never starts
//! with the look just played. So the second drop doesn't look like the first.
//!
//! Families, by rule:
//! * Groove: steady motion on the beat: sweeps, meteors, dashes, alternates.
//! * Melodic: slow and soft: breathing washes, slow motion, twinkle.
//! * Build-up: chases and fills that speed up and brighten as it goes.
//! * Pause: dark; one small element at most.
//! * Drop: strobes, flashes and bursts on the kick, and effects driven by
//!   the bass. The whole rig, high contrast.

use crate::generator::Generator;
use crate::palette::Paint;
use crate::scenes;
use crate::sections::Section;
use crate::strip::StripEffect;

/// A setting that moves with how far through the section the music is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ramp {
    /// Brightness multiplier at the start and at the end.
    pub level: (f32, f32),
    /// Speed multiplier at the start and at the end (2 = twice as fast).
    pub speed: (f32, f32),
}

impl Ramp {
    pub const BUILD: Ramp = Ramp { level: (0.35, 1.0), speed: (0.6, 2.4) };
    pub const NONE: Ramp = Ramp { level: (1.0, 1.0), speed: (1.0, 1.0) };

    pub fn level_at(&self, p: f32) -> f32 {
        self.level.0 + (self.level.1 - self.level.0) * p.clamp(0.0, 1.0)
    }
    pub fn speed_at(&self, p: f32) -> f32 {
        self.speed.0 + (self.speed.1 - self.speed.0) * p.clamp(0.0, 1.0)
    }
    pub fn is_none(&self) -> bool {
        *self == Ramp::NONE
    }
}

/// One effect aimed at one part of the show.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    /// The effect's name in the effect browser.
    pub effect: &'static str,
    /// Which of the palette's four colours it paints with.
    pub slot: u8,
    /// How bright, compared with its role's usual level (0..1).
    pub level: f32,
    pub ramp: Ramp,
}

const fn mv(effect: &'static str, slot: u8, level: f32) -> Move {
    Move { effect, slot, level, ramp: Ramp::NONE }
}

const fn ramped(effect: &'static str, slot: u8, level: f32, ramp: Ramp) -> Move {
    Move { effect, slot, level, ramp }
}

/// The most energy something calm has.
const CALM_ENERGY: f32 = 0.55;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Stable name, saved when a look is switched off.
    pub id: &'static str,
    pub section: Section,
    pub wash: Option<Move>,
    pub motion: Option<Move>,
    pub accent: Option<Move>,
}

impl Look {
    pub fn moves(&self) -> impl Iterator<Item = &Move> {
        [&self.wash, &self.motion, &self.accent].into_iter().flatten()
    }

    /// Flashes hard (a strobe).
    pub fn strobe(&self) -> bool {
        self.moves().any(|m| scenes::tags_for(m.effect).strobe)
    }

    /// Needs a steady beat to make sense.
    pub fn needs_beat(&self) -> bool {
        self.moves().any(|m| effect_needs_beat(m.effect))
    }

    /// How energetic the look is (0 calm, 1 full power): the middle of its
    /// effects' energy ranges, on average. A dark look is 0.
    pub fn energy(&self) -> f32 {
        let (sum, n) = self.moves().fold((0.0, 0), |(s, n), m| {
            let e = scenes::tags_for(m.effect).energy;
            (s + (e.0 + e.1) / 2.0, n + 1)
        });
        if n == 0 { 0.0 } else { sum / n as f32 }
    }

    /// Gentle: no strobe and no more than middling energy.
    pub fn calm(&self) -> bool {
        !self.strobe() && self.energy() <= CALM_ENERGY
    }

    /// One of the strongest of its part: a strobe, or as much energy as those
    /// have. (Of the ten for a drop: the two strobes, sweep, bloom and ring.)
    pub fn strongest(&self) -> bool {
        self.strobe() || self.energy() >= 0.665
    }

    pub fn uses(&self, effect: &str) -> bool {
        self.moves().any(|m| m.effect == effect)
    }
}

/// Does this effect only make sense on a steady beat? Washes, twinkles and
/// the drum-driven ones follow the music itself, not the beat grid.
pub fn effect_needs_beat(effect: &str) -> bool {
    !matches!(effect, "Solid" | "Palette wash" | "Rainbow" | "Plasma" | "Twinkle" | "Bands" | "Bass meter" | "Breathe" | "Bass throb" | "Bass bloom" | "Hi-hat sparkle" | "Kick flash" | "Kick burst" | "Kick alternate" | "Snare segments")
}

/// Is this effect dark, or stuck, without any music?
fn effect_needs_sound(effect: &str) -> bool {
    matches!(effect, "Bands" | "Bass meter" | "Bass throb" | "Bass bloom" | "Hi-hat sparkle" | "Kick flash" | "Kick burst" | "Kick alternate" | "Snare segments")
}

/// Which stage role an effect was written for: travelling effects run on a
/// path, sweeps between halves on a pair, and the rest in the middle.
pub fn lead_for(effect: &str) -> crate::roles::StageRole {
    use crate::roles::StageRole::*;
    match effect {
        "Meteor" | "Meteor bounce" | "Dashes" | "Chase" | "Fill to the bar" | "Wave across strips" => Path,
        "Left ↔ right" | "Sweep in" | "Sweep out" | "Wipe" => Left,
        "Radar" | "Up ↕ down" | "Bass meter" | "Bands" | "Bass bloom" | "Burst" => Centre,
        _ => Fill,
    }
}

const fn look(id: &'static str, section: Section, wash: Option<Move>, motion: Option<Move>, accent: Option<Move>) -> Look {
    Look { id, section, wash, motion, accent }
}

use Section::{BuildUp, Drop, Groove, Melodic, Pause};

/// What plays when the music has stopped for good: a slow, dim breathing
/// wash, so the room never goes dark and never freezes. Not in `LOOKS`: no part
/// of a song picks it. Others can be chosen beside it (`calm_looks`).
pub const IDLE: Look = look("idle", Pause, Some(mv("Breathe", 0, 0.8)), None, None);

/// A look with nothing of its own, one for each part: what shows while an
/// effect file plays by itself (`Director::apply_file`).
pub const FILE_ONLY: [Look; 5] = [look("fx", Groove, None, None, None), look("fx", Melodic, None, None, None), look("fx", BuildUp, None, None, None), look("fx", Pause, None, None, None), look("fx", Drop, None, None, None)];

/// The built-in looks (compiled in; a show stores only what the user changed).
pub const LOOKS: &[Look] = &[
    // ---- Groove: steady motion on the beat.
    look("groove-sweep", Groove, Some(mv("Palette wash", 0, 0.5)), Some(mv("Left ↔ right", 1, 1.0)), Some(mv("Beat pulse", 2, 0.8))),
    look("groove-meteors", Groove, Some(mv("Solid", 3, 0.3)), Some(mv("Meteor", 0, 1.0)), Some(mv("Kick burst", 3, 0.8))),
    look("groove-dashes", Groove, Some(mv("Palette wash", 1, 0.45)), Some(mv("Dashes", 2, 1.0)), Some(mv("Kick alternate", 0, 0.9))),
    look("groove-waves", Groove, Some(mv("Plasma", 0, 0.5)), Some(mv("Wave across strips", 2, 1.0)), Some(mv("Beat pulse", 3, 0.7))),
    look("groove-radar", Groove, Some(mv("Solid", 1, 0.25)), Some(mv("Radar", 0, 1.0)), Some(mv("Hi-hat sparkle", 3, 0.8))),
    look("groove-bounce", Groove, Some(mv("Palette wash", 2, 0.45)), Some(mv("Meteor bounce", 1, 1.0)), Some(mv("Snare segments", 3, 0.9))),
    look("groove-updown", Groove, Some(mv("Solid", 2, 0.3)), Some(mv("Up ↕ down", 0, 1.0)), Some(mv("Kick flash", 3, 0.7))),
    look("groove-bass", Groove, Some(mv("Plasma", 1, 0.45)), Some(mv("Bass meter", 0, 1.0)), Some(mv("Kick alternate", 2, 0.8))),
    look("groove-bass-sparkle", Groove, Some(mv("Plasma", 2, 0.45)), Some(mv("Bass meter", 1, 1.0)), Some(mv("Hi-hat sparkle", 3, 0.8))),
    look("groove-bass-wash", Groove, Some(mv("Palette wash", 3, 0.5)), Some(mv("Bass meter", 2, 1.0)), Some(mv("Kick burst", 0, 0.8))),
    look("groove-bloom", Groove, Some(mv("Plasma", 3, 0.45)), Some(mv("Bass bloom", 0, 1.0)), Some(mv("Hi-hat sparkle", 2, 0.8))),
    look("groove-burst", Groove, Some(mv("Palette wash", 0, 0.45)), Some(mv("Burst", 1, 1.0)), Some(mv("Kick alternate", 3, 0.8))),
    look("groove-checker", Groove, Some(mv("Solid", 0, 0.25)), Some(mv("Checker swap", 2, 0.9)), Some(mv("Kick burst", 1, 0.8))),
    // ---- Melodic: slow and soft.
    look("melodic-breathe", Melodic, Some(mv("Palette wash", 0, 0.55)), None, Some(mv("Twinkle", 3, 0.5))),
    look("melodic-plasma", Melodic, Some(mv("Plasma", 1, 0.5)), None, Some(mv("Twinkle", 2, 0.4))),
    look("melodic-radar", Melodic, Some(mv("Solid", 0, 0.3)), Some(ramped("Radar", 1, 0.6, Ramp { level: (1.0, 1.0), speed: (0.4, 0.4) })), None),
    look("melodic-drift", Melodic, Some(mv("Palette wash", 2, 0.5)), Some(ramped("Wipe", 0, 0.5, Ramp { level: (1.0, 1.0), speed: (0.5, 0.5) })), Some(mv("Twinkle", 3, 0.4))),
    look("melodic-bands", Melodic, Some(mv("Solid", 1, 0.25)), None, Some(mv("Bands", 0, 0.6))),
    look("melodic-meteor", Melodic, Some(mv("Plasma", 2, 0.4)), Some(ramped("Meteor", 1, 0.55, Ramp { level: (1.0, 1.0), speed: (0.5, 0.5) })), None),
    look("melodic-sparkle", Melodic, Some(mv("Palette wash", 1, 0.4)), None, Some(mv("Hi-hat sparkle", 3, 0.5))),
    look("melodic-updown", Melodic, Some(mv("Solid", 2, 0.3)), Some(ramped("Up ↕ down", 0, 0.5, Ramp { level: (1.0, 1.0), speed: (0.5, 0.5) })), Some(mv("Twinkle", 1, 0.4))),
    look("melodic-breath", Melodic, Some(mv("Breathe", 0, 0.5)), None, Some(mv("Twinkle", 3, 0.4))),
    look("melodic-glow", Melodic, Some(mv("Breathe", 1, 0.45)), Some(ramped("Radar", 2, 0.5, Ramp { level: (1.0, 1.0), speed: (0.4, 0.4) })), None),
    // ---- Build-up: chases and fills that speed up and tighten.
    look("build-fill", BuildUp, Some(ramped("Palette wash", 0, 0.5, Ramp::BUILD)), Some(ramped("Fill to the bar", 2, 1.0, Ramp::BUILD)), Some(ramped("Snare segments", 3, 0.9, Ramp::BUILD))),
    look("build-chase", BuildUp, Some(ramped("Solid", 1, 0.4, Ramp::BUILD)), Some(ramped("Chase", 0, 1.0, Ramp::BUILD)), Some(ramped("Beat pulse", 3, 0.8, Ramp::BUILD))),
    look("build-sweep", BuildUp, Some(ramped("Plasma", 2, 0.5, Ramp::BUILD)), Some(ramped("Sweep in", 0, 1.0, Ramp::BUILD)), Some(ramped("Snare segments", 3, 0.9, Ramp::BUILD))),
    look("build-dashes", BuildUp, Some(ramped("Palette wash", 1, 0.5, Ramp::BUILD)), Some(ramped("Dashes", 2, 1.0, Ramp::BUILD)), Some(ramped("Beat pulse", 0, 0.8, Ramp::BUILD))),
    look("build-bounce", BuildUp, Some(ramped("Solid", 2, 0.4, Ramp::BUILD)), Some(ramped("Meteor bounce", 0, 1.0, Ramp::BUILD)), Some(ramped("Hi-hat sparkle", 3, 0.9, Ramp::BUILD))),
    look("build-radar", BuildUp, Some(ramped("Palette wash", 0, 0.45, Ramp::BUILD)), Some(ramped("Radar", 1, 1.0, Ramp::BUILD)), Some(ramped("Snare segments", 2, 0.9, Ramp::BUILD))),
    look("build-wipe", BuildUp, Some(ramped("Plasma", 1, 0.5, Ramp::BUILD)), Some(ramped("Wipe", 2, 1.0, Ramp::BUILD)), Some(ramped("Beat pulse", 3, 0.8, Ramp::BUILD))),
    look("build-burst", BuildUp, Some(ramped("Palette wash", 2, 0.45, Ramp::BUILD)), Some(ramped("Burst", 0, 1.0, Ramp::BUILD)), Some(ramped("Beat pulse", 3, 0.8, Ramp::BUILD))),
    look("build-checker", BuildUp, Some(ramped("Solid", 0, 0.4, Ramp::BUILD)), Some(ramped("Checker swap", 2, 0.9, Ramp::BUILD)), Some(ramped("Snare segments", 3, 0.9, Ramp::BUILD))),
    look("build-strobe", BuildUp, Some(ramped("Solid", 0, 0.4, Ramp::BUILD)), Some(ramped("Chase", 2, 1.0, Ramp::BUILD)), Some(ramped("Strobe", 3, 0.9, Ramp { level: (0.2, 1.0), speed: (1.0, 1.0) }))),
    // ---- Pause: dark, one small element at most.
    look("pause-dark", Pause, None, None, None),
    look("pause-twinkle", Pause, None, None, Some(mv("Twinkle", 3, 0.5))),
    look("pause-pulse", Pause, None, None, Some(mv("Beat pulse", 0, 0.5))),
    look("pause-bands", Pause, None, None, Some(mv("Bands", 1, 0.5))),
    look("pause-breathe", Pause, None, None, Some(mv("Breathe", 1, 0.35))),
    look("pause-throb", Pause, None, None, Some(mv("Bass throb", 2, 0.3))),
    look("pause-bloom", Pause, None, None, Some(mv("Bass bloom", 0, 0.35))),
    look("pause-sparkle", Pause, None, None, Some(mv("Hi-hat sparkle", 3, 0.4))),
    look("pause-radar", Pause, None, Some(ramped("Radar", 1, 0.3, Ramp { level: (1.0, 1.0), speed: (0.3, 0.3) })), None),
    look("pause-wipe", Pause, None, Some(ramped("Wipe", 2, 0.3, Ramp { level: (1.0, 1.0), speed: (0.3, 0.3) })), None),
    // ---- Drop: the whole rig, high contrast.
    look("drop-strobe", Drop, Some(mv("Solid", 3, 0.5)), Some(mv("Chase", 0, 1.0)), Some(mv("Strobe", 3, 1.0))),
    look("drop-strobe-rainbow", Drop, Some(mv("Rainbow", 0, 0.8)), Some(mv("Sweep out", 1, 1.0)), Some(mv("Strobe", 3, 1.0))),
    look("drop-flash", Drop, Some(mv("Rainbow", 0, 0.7)), Some(mv("Meteor", 2, 1.0)), Some(mv("Kick flash", 3, 1.0))),
    look("drop-burst", Drop, Some(mv("Plasma", 0, 0.7)), Some(mv("Wave across strips", 1, 1.0)), Some(mv("Kick burst", 3, 1.0))),
    look("drop-bass-meter", Drop, Some(mv("Plasma", 1, 0.8)), Some(mv("Bass meter", 0, 1.0)), Some(mv("Kick alternate", 3, 0.9))),
    look("drop-bass-sweep", Drop, Some(mv("Rainbow", 2, 0.6)), Some(mv("Sweep out", 0, 1.0)), Some(mv("Kick burst", 3, 0.9))),
    look("drop-chase", Drop, Some(mv("Solid", 1, 0.5)), Some(mv("Chase", 2, 1.0)), Some(mv("Kick flash", 3, 1.0))),
    look("drop-bounce", Drop, Some(mv("Plasma", 2, 0.7)), Some(mv("Meteor bounce", 0, 1.0)), Some(mv("Hi-hat sparkle", 3, 0.9))),
    look("drop-bloom", Drop, Some(mv("Bass throb", 1, 0.6)), Some(mv("Bass bloom", 0, 1.0)), Some(mv("Kick flash", 3, 1.0))),
    look("drop-ring", Drop, Some(mv("Rainbow", 1, 0.6)), Some(mv("Burst", 0, 1.0)), Some(mv("Kick burst", 3, 0.9))),
];

/// The built-in looks for a section.
pub fn looks_for(s: Section) -> impl Iterator<Item = &'static Look> {
    LOOKS.iter().filter(move |l| l.section == s)
}

pub fn find(id: &str) -> Option<&'static Look> {
    LOOKS.iter().find(|l| l.id == id)
}

/// The same, and Slow breathe with them.
pub fn find_any(id: &str) -> Option<&'static Look> {
    if id == IDLE.id { Some(&IDLE) } else { find(id) }
}

/// The looks that may be chosen for between tracks: Slow breathe, and the
/// calm ones that need neither a beat nor any sound to show.
pub fn calm_looks() -> impl Iterator<Item = &'static Look> {
    std::iter::once(&IDLE).chain(LOOKS.iter().filter(|l| l.moves().next().is_some() && l.calm() && !l.needs_beat() && !l.moves().any(|m| effect_needs_sound(m.effect))))
}

/// May this effect file be chosen for between tracks? It says it suits a
/// quiet part and is calm, it doesn't strobe, and it shows without music.
pub fn calm_file(e: &crate::fx::EffectFile) -> bool {
    !e.tags.strobe && (e.tags.energy.0 + e.tags.energy.1) / 2.0 <= CALM_ENERGY && (e.tags.suits(Melodic) || e.tags.suits(Pause)) && e.shows_in_silence()
}

/// The effect for a move, painted with its colour slot.
pub fn generator_for(m: &Move, drops: u32, section: Section) -> Option<Generator> {
    let sc = scenes::bank().iter().find(|s| s.name == m.effect)?;
    let mut g = sc.generator.clone();
    if let Some(p) = g.paint_mut() {
        // The second drop paints with a different colour from the first.
        let shift = if section == Section::Drop { drops as u8 } else { 0 };
        *p = Paint::Slot((m.slot + shift) % 4);
    }
    Some(g)
}

/// The effect running `f` times as fast (2 = twice).
pub fn scale_speed(g: &Generator, f: f32) -> Generator {
    let f = f.max(0.05);
    let mut g = g.clone();
    match &mut g {
        Generator::Chase { beats_per_cycle, .. } | Generator::Rainbow { beats_per_cycle, .. } | Generator::PaletteWash { beats_per_cycle } => *beats_per_cycle /= f,
        Generator::Radar { beats_per_turn, .. } => *beats_per_turn /= f,
        Generator::LeftRight { beats, .. } | Generator::Scanner { beats, .. } | Generator::Sweep { beats, .. } | Generator::Wipe { beats, .. } => *beats /= f,
        Generator::Strobe { per_beat, .. } | Generator::BeatPulse { per_beat, .. } | Generator::Twinkle { per_beat, .. } | Generator::Burst { per_beat, .. } => *per_beat *= f,
        Generator::Breathe { beats, .. } | Generator::Checker { beats, .. } => *beats /= f,
        Generator::Plasma { speed, .. } => *speed *= f,
        Generator::Library(c) => c.rate *= f,
        Generator::Strip(sc) => match &mut sc.effect {
            StripEffect::Meteor { beats, .. } | StripEffect::Fill { beats, .. } | StripEffect::Dashes { beats, .. } => *beats /= f,
            _ => {}
        },
        _ => {}
    }
    g
}

/// How often Auto plays a look, of the ones for its part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Often {
    /// Half as often as the others.
    Less,
    #[default]
    Normal,
    /// Twice as often.
    More,
}

/// Which of a track's drops a drop look is for. (Where they are known: by ear
/// there is no telling which will be the biggest, and any may play.)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Drops {
    #[default]
    Any,
    NotBiggest,
    OnlyBiggest,
}

impl Drops {
    /// Is it for this one? `size`: 1 is the track's biggest; None: not known.
    pub fn suit(self, size: Option<f32>) -> bool {
        match (self, size) {
            (Drops::Any, _) | (_, None) => true,
            (Drops::OnlyBiggest, Some(s)) => s >= 1.0,
            (Drops::NotBiggest, Some(s)) => s < 1.0,
        }
    }

    pub fn is_any(&self) -> bool {
        *self == Drops::Any
    }
}

/// Plays a section's looks in a seeded shuffled order.
#[derive(Clone, Debug, Default)]
pub struct Bag {
    /// Looks still to come this round (next at the end).
    pending: Vec<&'static str>,
    last: Option<&'static str>,
    /// Rounds dealt: those played less are left out of every other one.
    rounds: u32,
}

impl Bag {
    /// The next look. `ok` says which looks may play now (switched off,
    /// strobing with flash-safe on, needing a beat that isn't there). `rand`
    /// gives numbers in 0..1.
    pub fn next(&mut self, section: Section, ok: impl Fn(&Look) -> bool, rand: impl FnMut() -> f32) -> Option<&'static Look> {
        self.next_by(section, ok, |_| Often::Normal, rand)
    }

    /// The same, with those to play more in each round twice, and those to
    /// play less in every other round; and still none twice running.
    pub fn next_by(&mut self, section: Section, ok: impl Fn(&Look) -> bool, often: impl Fn(&Look) -> Often, mut rand: impl FnMut() -> f32) -> Option<&'static Look> {
        let allowed: Vec<&'static Look> = looks_for(section).filter(|l| ok(l)).collect();
        if allowed.is_empty() {
            return None;
        }
        self.pending.retain(|id| allowed.iter().any(|l| l.id == *id));
        if self.pending.is_empty() {
            self.rounds += 1;
            // (With nothing but those, they are the others.)
            let without = self.rounds.is_multiple_of(2) && allowed.iter().any(|l| often(l) != Often::Less);
            let mut round: Vec<&'static str> = allowed.iter().filter(|l| !(without && often(l) == Often::Less)).map(|l| l.id).collect();
            round.extend(allowed.iter().filter(|l| often(l) == Often::More).map(|l| l.id));
            // Fisher-Yates.
            for i in (1..round.len()).rev() {
                let j = (rand() * (i + 1) as f32) as usize % (i + 1);
                round.swap(i, j);
            }
            self.pending = round;
        }
        // The next look is the nearest the end that isn't the one just played.
        let i = self.pending.iter().rposition(|id| Some(*id) != self.last).unwrap_or(self.pending.len() - 1);
        let id = self.pending.remove(i);
        self.last = Some(id);
        find(id)
    }

    /// The next look that is `within` those wanted, not `not`: one still to
    /// come this round if there is, else one that has had its turn. None when
    /// there is none: then the round goes on as it would. Those to play less
    /// only when it is their turn.
    pub fn next_within(&mut self, section: Section, ok: impl Fn(&Look) -> bool, within: impl Fn(&Look) -> bool, often: impl Fn(&Look) -> Often, not: Option<&str>, mut rand: impl FnMut() -> f32) -> Option<&'static Look> {
        let may = |l: &Look| ok(l) && within(l) && Some(l.id) != not && Some(l.id) != self.last;
        let id = match self.pending.iter().rposition(|id| find(id).is_some_and(&may)) {
            Some(i) => self.pending.remove(i),
            None => {
                let had: Vec<&'static Look> = looks_for(section).filter(|l| may(l) && often(l) != Often::Less).collect();
                had.get((rand() * had.len() as f32) as usize)?.id
            }
        };
        self.last = Some(id);
        find(id)
    }

    pub fn last(&self) -> Option<&'static str> {
        self.last
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_rate_their_energy_so_auto_can_be_kept_calm() {
        for s in Section::ALL {
            for l in looks_for(s) {
                let e = l.energy();
                assert!((0.0..=1.0).contains(&e), "{} {e}", l.id);
                if l.strobe() {
                    assert!(!l.calm(), "{} strobes but counts as calm", l.id);
                }
            }
        }
        // Pauses are gentler than drops on average.
        let avg = |s: Section| {
            let ls: Vec<_> = looks_for(s).collect();
            ls.iter().map(|l| l.energy()).sum::<f32>() / ls.len() as f32
        };
        assert!(avg(Section::Pause) < avg(Section::Drop), "pause {} drop {}", avg(Section::Pause), avg(Section::Drop));
        assert!(looks_for(Section::Pause).any(|l| l.calm()));
    }

    fn rng() -> impl FnMut() -> f32 {
        let mut x = 0x1234_5678_9ABC_DEF1u64;
        move || {
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            ((x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32) / (1u64 << 24) as f32
        }
    }

    #[test]
    fn every_move_names_a_real_effect_and_ids_are_unique() {
        for l in LOOKS {
            for m in l.moves() {
                assert!(scenes::bank().iter().any(|s| s.name == m.effect), "{}: no effect {}", l.id, m.effect);
                assert!((0.0..=1.0).contains(&m.level), "{}", l.id);
            }
            assert_eq!(LOOKS.iter().filter(|o| o.id == l.id).count(), 1, "duplicate id {}", l.id);
        }
    }

    #[test]
    fn every_section_has_looks_and_the_families_hold() {
        for s in Section::ALL {
            assert!(looks_for(s).count() >= 4, "{s:?}");
        }
        // Build-ups only get the build-up family: moves that ramp.
        for l in looks_for(BuildUp) {
            assert!(l.moves().any(|m| !m.ramp.is_none()), "{} does not build", l.id);
            assert!(l.moves().all(|m| !matches!(m.effect, "Twinkle" | "Bands" | "Kick burst" | "Kick flash")), "{}", l.id);
        }
        // Pauses are dark: at most one small element.
        for l in looks_for(Pause) {
            assert!(l.moves().count() <= 1 && l.moves().all(|m| m.level <= 0.5), "{}", l.id);
        }
        // Melodic is soft: nothing hits hard.
        for l in looks_for(Melodic) {
            assert!(l.moves().all(|m| !matches!(m.effect, "Strobe" | "Kick flash" | "Kick burst" | "Kick alternate" | "Snare segments")), "{}", l.id);
        }
        // Drops have real strobes and bass-driven looks, and enough that are safe.
        assert!(looks_for(Drop).filter(|l| l.strobe()).count() >= 2);
        assert!(looks_for(Drop).filter(|l| l.uses("Bass meter") || l.id.contains("bass")).count() >= 2);
        assert!(looks_for(Drop).filter(|l| !l.strobe()).count() >= 6);
        // Bass-driven looks belong in Groove too.
        assert!(looks_for(Groove).any(|l| l.uses("Bass meter")));
    }

    #[test]
    fn every_look_is_used_before_any_repeats_and_never_twice_running() {
        for s in Section::ALL {
            let n = looks_for(s).count();
            let mut bag = Bag::default();
            let mut r = rng();
            let mut seq = Vec::new();
            for _ in 0..(n * 6) {
                seq.push(bag.next(s, |_| true, &mut r).unwrap().id);
            }
            for w in seq.windows(2) {
                assert_ne!(w[0], w[1], "{s:?}: same look twice running");
            }
            // Within every round of n, each look appears exactly once.
            for round in seq.chunks(n) {
                let mut ids = round.to_vec();
                ids.sort();
                ids.dedup();
                assert_eq!(ids.len(), n, "{s:?}: {round:?}");
            }
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_order_and_another_seed_another() {
        let run = |seed: u64| {
            let mut x = seed | 1;
            let mut bag = Bag::default();
            (0..16)
                .map(|_| {
                    bag.next(Drop, |_| true, || {
                        x ^= x >> 12;
                        x ^= x << 25;
                        x ^= x >> 27;
                        ((x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32) / (1u64 << 24) as f32
                    })
                    .unwrap()
                    .id
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(run(5), run(5));
        assert_ne!(run(5), run(99));
    }

    #[test]
    fn switched_off_looks_are_skipped_and_the_bag_copes_with_one_left() {
        let mut bag = Bag::default();
        let mut r = rng();
        for _ in 0..20 {
            let l = bag.next(Drop, |l| !l.strobe(), &mut r).unwrap();
            assert!(!l.strobe());
        }
        for _ in 0..5 {
            assert_eq!(bag.next(Drop, |l| l.id == "drop-chase", &mut r).unwrap().id, "drop-chase");
        }
        assert!(bag.next(Drop, |_| false, &mut r).is_none());
    }

    #[test]
    fn speeding_up_shortens_the_cycle() {
        let g = Generator::Chase { color: Paint::Slot(0), width: 0.2, beats_per_cycle: 4.0 };
        match scale_speed(&g, 2.0) {
            Generator::Chase { beats_per_cycle, .. } => assert_eq!(beats_per_cycle, 2.0),
            _ => panic!(),
        }
    }

    #[test]
    fn needs_beat_is_false_for_washes_and_drum_driven_effects() {
        assert!(!effect_needs_beat("Plasma"));
        assert!(!effect_needs_beat("Kick burst"));
        assert!(effect_needs_beat("Chase"));
        assert!(!look("x", Groove, Some(mv("Plasma", 0, 1.0)), None, Some(mv("Kick burst", 0, 1.0))).needs_beat());
    }

    #[test]
    fn each_section_has_about_ten_looks_and_drops_keep_enough_without_strobes() {
        for s in Section::ALL {
            assert!(looks_for(s).count() >= 10, "{s:?} has {}", looks_for(s).count());
        }
        let drops: Vec<_> = looks_for(Drop).collect();
        assert!(drops.iter().filter(|l| l.strobe()).count() >= 2, "real strobes");
        assert!(drops.iter().filter(|l| !l.strobe()).count() >= 6, "flash-safe drops");
        let bass = |l: &&&Look| l.moves().any(|m| matches!(m.effect, "Bass meter" | "Bass throb" | "Bass bloom"));
        assert!(drops.iter().filter(bass).count() >= 2, "bass-driven drops");
        assert!(looks_for(Groove).collect::<Vec<_>>().iter().filter(bass).count() >= 2, "bass-driven grooves");
    }

    #[test]
    fn every_look_draws_something_when_played() {
        use crate::audio::{AudioBand, AudioBands};
        use crate::frame::Frame;
        let pal = [[1.0, 0.2, 0.2], [0.2, 1.0, 0.2], [0.2, 0.2, 1.0], [1.0, 1.0, 1.0]];
        let mut a = AudioBands::default();
        for b in [AudioBand::Level, AudioBand::Sub, AudioBand::Bass, AudioBand::Kick, AudioBand::Snare, AudioBand::HiHat, AudioBand::Beat, AudioBand::LowMid, AudioBand::HighMid, AudioBand::High] {
            a.set(b, 0.8);
        }
        for l in LOOKS.iter().filter(|l| l.moves().count() > 0) {
            for m in l.moves() {
                let g = generator_for(m, 0, l.section).expect("effect");
                let mut seen = 0.0f32;
                for k in 0..24 {
                    let beat = 1.0 + k as f64 * 0.17;
                    for h in a.hits.iter_mut() {
                        *h = k as _;
                    }
                    match &g {
                        Generator::Strip(sc) => {
                            for x in 0..30 {
                                let p = crate::strip::StripPixel { fixture: 1, fixtures: 3, index: x, count: 30, x: x as f32 / 29.0, y: 0.5 };
                                seen = seen.max(sc.shade(p, beat, &a, &pal).a);
                            }
                        }
                        g => {
                            let mut f = Frame::transparent(16, 16);
                            g.render(&mut f, beat, &a, &pal);
                            seen = f.pixels.iter().fold(seen, |m, p| m.max(p.a));
                        }
                    }
                }
                assert!(seen > 0.05, "{}: {} draws nothing", l.id, m.effect);
            }
        }
    }

    /// Between tracks there is no music: whatever may play there has to show
    /// something in silence, and none of it may flash.
    #[test]
    fn every_look_offered_between_tracks_glows_in_silence() {
        use crate::audio::AudioBands;
        use crate::frame::Frame;
        let pal = [[1.0, 0.2, 0.2], [0.2, 1.0, 0.2], [0.2, 0.2, 1.0], [1.0, 1.0, 1.0]];
        let offered: Vec<&Look> = calm_looks().collect();
        assert_eq!(offered[0].id, "idle");
        assert!(offered.len() >= 5, "{:?}", offered.iter().map(|l| l.id).collect::<Vec<_>>());
        for l in offered {
            assert!(l.calm() && !l.needs_beat(), "{}", l.id);
            for m in l.moves() {
                let g = generator_for(m, 0, l.section).unwrap();
                let lit = (0..32).any(|k| {
                    let mut f = Frame::transparent(16, 16);
                    g.render(&mut f, k as f64 * 0.5, &AudioBands::default(), &pal);
                    f.pixels.iter().any(|p| p.a > 0.05)
                });
                assert!(lit, "{}: {} is dark without music", l.id, m.effect);
            }
        }
    }

    /// The same for effect files, by what they say they suit and what they show without any sound.
    #[test]
    fn only_calm_effect_files_that_show_in_silence_are_offered_between_tracks() {
        let read = |t: &str| crate::fx::EffectFile::read(t).unwrap();
        let aurora = include_str!("../../../effects/aurora.kickfx");
        assert!(calm_file(&read(aurora)));
        assert!(!calm_file(&read(&aurora.replace("\"exp(-f * f) * folds\"", "\"exp(-f * f) * folds * bass\""))), "dark without bass");
        assert!(calm_file(&read(&aurora.replace("\"exp(-f * f) * folds\"", "\"exp(-f * f) * folds + 0.1 * bass\""))), "a little more with it is fine");
        assert!(!calm_file(&read(&aurora.replace("\"strobe\": false", "\"strobe\": true"))));
        assert!(!calm_file(&read(&aurora.replace("[\"melodic\", \"pause\"]", "[\"drop\"]"))));
        assert!(!calm_file(&read(include_str!("../../../effects/fire.kickfx"))));
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../effects");
        let calm: Vec<String> = std::fs::read_dir(dir).unwrap().filter_map(|f| std::fs::read_to_string(f.unwrap().path()).ok()).filter_map(|t| crate::fx::EffectFile::read(&t).ok()).filter(calm_file).map(|e| e.id).collect();
        assert!(calm.len() >= 3, "{calm:?}");
        println!("calm files: {calm:?}");
    }
}
