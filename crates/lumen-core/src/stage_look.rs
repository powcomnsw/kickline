//! Looks that belong to one stage ("signature looks"): for one part of a
//! song, what each group of the stage does. Fire in the dragon's head, its
//! wings throbbing with the bass, its eyes flashing on the kick.
//!
//! The playbook's looks are written for any stage and say what a role does;
//! these name the stage's own groups. They are saved with the show and in the
//! stage profile, so they come and go with the stage.

use crate::fx::{registry, LibraryClip};
use crate::generator::Generator;
use crate::modifiers::Modifiers;
use crate::palette::Paint;
use crate::playbook::{self, Drops, Move, Often, Ramp};
use crate::scenes;
use crate::sections::Section;
use serde::{Deserialize, Serialize};

/// What one group does in it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    pub group: String,
    /// The effect's name in the effect browser, or "fx:<id>" for an effect file.
    pub effect: String,
    /// Which of the palette's four colours it paints with.
    pub slot: u8,
    /// How bright (0..1).
    pub level: f32,
    /// On top of it: mirrored, trails and so on.
    #[serde(default, skip_serializing_if = "Modifiers::is_none")]
    pub modifiers: Modifiers,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StageLook {
    /// Stays the same when it is renamed.
    pub id: String,
    pub name: String,
    pub section: Section,
    /// Auto may play it.
    #[serde(default = "yes")]
    pub on: bool,
    /// Played more: it has twice the turns of the others of its part.
    #[serde(default)]
    pub fav: bool,
    /// Played less: half the turns.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub less: bool,
    /// Which drops it is for, when it is for drops.
    #[serde(default, skip_serializing_if = "Drops::is_any")]
    pub drops: Drops,
    /// A group that isn't here stays dark.
    pub pieces: Vec<Piece>,
}

fn yes() -> bool {
    true
}

/// What the engine and the recordings call one: "stage:<id>".
pub const PREFIX: &str = "stage:";

impl StageLook {
    pub fn new(id: &str, name: &str, section: Section, pieces: &[(&str, &str, u8, f32)]) -> Self {
        let pieces = pieces.iter().map(|&(group, effect, slot, level)| Piece { group: group.into(), effect: effect.into(), slot, level, modifiers: Modifiers::default() }).collect();
        StageLook { id: id.into(), name: name.into(), section, on: true, fav: false, less: false, drops: Drops::Any, pieces }
    }

    pub fn often(&self) -> Often {
        if self.less { Often::Less } else if self.fav { Often::More } else { Often::Normal }
    }

    pub fn set_often(&mut self, often: Often) {
        (self.less, self.fav) = (often == Often::Less, often == Often::More);
    }

    /// What the engine calls it.
    pub fn engine_id(&self) -> String {
        format!("{PREFIX}{}", self.id)
    }

    pub fn piece(&self, group: &str) -> Option<&Piece> {
        self.pieces.iter().find(|p| p.group == group)
    }

    /// Something in it strobes.
    pub fn strobe(&self) -> bool {
        self.pieces.iter().any(|p| match p.effect.strip_prefix("fx:") {
            Some(id) => registry::ready(id).is_some_and(|e| e.tags.strobe),
            None => scenes::tags_for(&p.effect).strobe,
        })
    }

    /// Something in it only makes sense on a steady beat.
    pub fn needs_beat(&self) -> bool {
        self.pieces.iter().any(|p| !p.effect.starts_with("fx:") && playbook::effect_needs_beat(&p.effect))
    }

    /// Does it light anything on a stage with these groups?
    pub fn fits(&self, groups: &[String]) -> bool {
        self.pieces.iter().any(|p| groups.contains(&p.group) && p.there())
    }
}

impl Piece {
    /// Its effect is there to play (a file can be missing on another computer).
    pub fn there(&self) -> bool {
        match self.effect.strip_prefix("fx:") {
            Some(id) => registry::ready(id).is_some(),
            None => scenes::bank().iter().any(|s| s.name == self.effect),
        }
    }

    /// Its effect in its colour, to play from a layer.
    pub fn generator(&self, section: Section) -> Option<Generator> {
        let m = self.as_move(section)?;
        match self.effect.strip_prefix("fx:") {
            Some(id) => registry::ready(id).map(|e| {
                let mut c = LibraryClip::new(&e);
                c.color = Paint::Slot(m.slot);
                Generator::Library(c)
            }),
            None => playbook::generator_for(&m, 0, section),
        }
    }

    /// As Auto's own looks have it. A build-up climbs like the others do.
    pub(crate) fn as_move(&self, section: Section) -> Option<Move> {
        let effect = if self.effect.starts_with("fx:") { "" } else { scenes::bank().iter().find(|s| s.name == self.effect)?.name.as_str() };
        let ramp = if section == Section::BuildUp { Ramp::BUILD } else { Ramp::NONE };
        Some(Move { effect, slot: self.slot % 4, level: self.level.clamp(0.0, 1.0), ramp })
    }
}

/// An id no other of these has.
pub fn free_id(looks: &[StageLook]) -> String {
    (1..).map(|n| format!("look-{n}")).find(|id| looks.iter().all(|l| l.id != *id)).unwrap_or_default()
}

/// A group has a new name: the looks go on naming it.
pub fn rename_group(looks: &mut [StageLook], from: &str, to: &str) {
    for p in looks.iter_mut().flat_map(|l| &mut l.pieces).filter(|p| p.group == from) {
        p.group = to.into();
    }
}
