//! What the DJ chose for Auto, saved with the show.

use super::order::OwnOrder;
use super::rules::GroupRules;
use super::LINE_BARS;
use crate::choreography::BeforeDrop;
use crate::modifiers::Modifiers;
use crate::playbook::{self, Drops, Look, Often};
use crate::sections::{GenreProfile, Section};
use crate::stage_look::StageLook;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Genre {
    House,
    Techno,
    Edm,
    Trance,
    DrumAndBass,
    HipHop,
    /// Hardstyle, hard techno, rave: a hard kick on every beat, 140-170 BPM.
    HardDance,
}

impl Genre {
    pub const ALL: [Genre; 7] = [Genre::House, Genre::Techno, Genre::Edm, Genre::Trance, Genre::HardDance, Genre::DrumAndBass, Genre::HipHop];

    pub fn name(self) -> &'static str {
        match self {
            Genre::House => "House",
            Genre::Techno => "Techno",
            Genre::Edm => "EDM / Festival",
            Genre::Trance => "Trance",
            Genre::DrumAndBass => "Drum & Bass",
            Genre::HipHop => "Hip-hop / R&B",
            Genre::HardDance => "Hard dance",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Genre::House => "Steady four-on-the-floor, 118-130 BPM",
            Genre::Techno => "Driving and dark, 125-150 BPM",
            Genre::Edm => "Big builds and drops, 126-150 BPM",
            Genre::Trance => "Long builds, slow colour changes, 128-140 BPM",
            Genre::DrumAndBass => "Two kicks a bar, fast, 160-180 BPM",
            Genre::HipHop => "Sparse kicks, laid back, 70-100 BPM",
            Genre::HardDance => "Hardstyle, hard techno, rave: a hard kick on every beat, 140-170 BPM",
        }
    }

    /// How sections are judged for this genre: bar length, half-time feel,
    /// kick counts, settle time and build/drop thresholds. House is the
    /// original behaviour.
    pub fn profile(self) -> GenreProfile {
        let base = GenreProfile::default();
        match self {
            Genre::House => base,
            Genre::Techno => GenreProfile { settle_beats: 4, drop_bass: 0.75, ..base },
            Genre::Edm => GenreProfile { build_rise: 1.15, ..base },
            // Long builds and breakdowns: wait two bars before believing a change.
            Genre::Trance => GenreProfile { settle_beats: 8, ..base },
            // A hard kick on every beat, in every part. Judged on how full the
            // un-levelled low end is against the fullest of the last two
            // minutes (`sections::LowEnd`), worked out on six recorded sets:
            // the levelled sub used before showed a drop through two thirds of
            // the builds, grooves and breakdowns.
            Genre::HardDance => GenreProfile { settle_beats: 4, drop_bass: 0.75, build_rise: 1.15, drop_high: 0.55, melodic_bass: 0.55, full_low: 0.8, hold_bars: 2, ..base },
            // Two kicks a bar, snares on 2 and 4.
            Genre::DrumAndBass => GenreProfile { groove_kicks: 2, melodic_kicks: 0, ..base },
            // Felt at half the tempo: one snare a bar of eight beats, sparse kicks.
            Genre::HipHop => GenreProfile {
                half_time: true,
                groove_kicks: 3,
                melodic_kicks: 1,
                settle_beats: 8,
                snare_roll: 12,
                ..base
            },
        }
    }

    /// The old name for `profile()`.
    pub fn tuning(self) -> GenreProfile {
        self.profile()
    }

    /// Multiplies how long effects stay (1 = the "change every" setting).
    pub fn pace(self) -> f64 {
        match self {
            Genre::House => 1.0,
            Genre::Techno => 1.0,
            Genre::Edm => 0.75,
            Genre::Trance => 1.5,
            Genre::DrumAndBass => 1.0,
            Genre::HipHop => 1.5,
            Genre::HardDance => 0.75,
        }
    }

    /// Pushes the overall energy up or down.
    pub fn energy_shift(self) -> f32 {
        match self {
            Genre::Edm => 0.08,
            Genre::HardDance => 0.08,
            Genre::Techno => 0.03,
            Genre::HipHop => -0.1,
            _ => 0.0,
        }
    }
}

fn yes() -> bool {
    true
}

/// How Auto shares the stage with the layers you play yourself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutoMix {
    /// While Auto is on, only Auto plays; your layers wait until you switch Auto off.
    #[default]
    Alone,
    /// Auto plays underneath your layers and lets down while one of yours plays.
    Layered,
}

impl AutoMix {
    pub const ALL: [AutoMix; 2] = [AutoMix::Alone, AutoMix::Layered];

    pub fn name(self) -> &'static str {
        match self {
            AutoMix::Alone => "Auto only",
            AutoMix::Layered => "With my layers",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            AutoMix::Alone => "Your own layers stay quiet while Auto is on. Switch Auto off and they come back.",
            AutoMix::Layered => "Auto plays under your layers and lets down while one of them plays.",
        }
    }
}

/// Auto mode's settings, saved with the show.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DirectorSettings {
    pub on: bool,
    /// Whether your own layers play while Auto is on.
    pub mix: AutoMix,
    pub genre: Genre,
    /// Work out the style from each track (rekordbox's tag, tempo and kick); `genre` then follows it.
    #[serde(default = "yes")]
    pub auto_style: bool,
    /// Calm (0) to wild (1).
    pub energy: f32,
    /// How long a look stays, as saved. Not bars: see `bars_between_looks`, which is what to show.
    pub change_bars: u32,
    /// Never pick strobing effects.
    pub flash_safe: bool,
    /// The lights go down when the DJ takes the bass out, and hit when it slams back in.
    pub bass_knob: bool,
    /// What the lights do just before a drop, and for how many beats.
    pub before_drop: BeforeDrop,
    pub before_drop_beats: u32,
    /// A long drop keeps its look a while: turned round, then in other colours.
    pub drops_develop: bool,
    /// Each track has a theme: a kind of movement and colours that come back.
    pub track_theme: bool,
    /// Let Auto change the palette too.
    pub palettes: bool,
    /// How much Auto lets down while one of your own layers plays (1 = not at all).
    pub under_manual: f32,
    /// Effects Auto must not use (by name).
    pub off_effects: Vec<String>,
    /// Effects that came as files (from the library, or your own) Auto may use, by id.
    pub library_effects: Vec<String>,
    /// Looks Auto must not play (by id).
    pub off_looks: Vec<String>,
    /// Looks (by id) Auto plays twice as often, and those it plays half as often.
    pub fav_looks: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub less_looks: Vec<String>,
    /// Drop looks (by id) that play in other drops than Kickline would have them in.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub drop_looks: BTreeMap<String, Drops>,
    /// What plays between tracks, in turn: ids of `playbook::calm_looks`, or
    /// "fx:<id>" for an effect file. With none that can play, Slow breathe does.
    pub calm_looks: Vec<String>,
    /// What is put on top of a look, by its id (or "fx:<id>"): mirrored, trails and so on.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub look_modifiers: BTreeMap<String, Modifiers>,
    /// What the DJ has said about the moving heads' moves.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub head_moves: crate::heads::Moves,
    /// The looks that belong to this stage.
    pub stage_looks: Vec<StageLook>,
    /// Looks in an order of the DJ's own, for the parts of the song that have one.
    #[serde(skip_serializing_if = "OwnOrder::none")]
    pub own_order: [OwnOrder; 5],
    /// Palettes Auto must not use.
    pub off_palettes: Vec<String>,
    /// Groups Auto's movement stays off: how it was said before there were
    /// rules. (`rules` and `set_rules` have both.)
    pub off_groups: Vec<String>,
    /// What Auto may do on a group of lights, by its name.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub group_rules: BTreeMap<String, GroupRules>,
    /// Show mode: on launch and all night, keep output and Auto on and keep looking for the music.
    pub show_mode: bool,
}

/// Kickline's own pick of the drops for a drop look.
fn own_drops(l: &Look) -> Drops {
    if l.strongest() { Drops::OnlyBiggest } else { Drops::NotBiggest }
}

impl Default for DirectorSettings {
    fn default() -> Self {
        DirectorSettings {
            on: false,
            mix: AutoMix::Alone,
            genre: Genre::House,
            auto_style: true,
            energy: 0.5,
            change_bars: 4,
            flash_safe: true,
            bass_knob: true,
            before_drop: BeforeDrop::default(),
            before_drop_beats: 2,
            drops_develop: true,
            track_theme: true,
            palettes: true,
            under_manual: 0.4,
            off_effects: Vec::new(),
            library_effects: Vec::new(),
            off_looks: Vec::new(),
            fav_looks: Vec::new(),
            less_looks: Vec::new(),
            drop_looks: BTreeMap::new(),
            calm_looks: vec![playbook::IDLE.id.into()],
            look_modifiers: BTreeMap::new(),
            head_moves: BTreeMap::new(),
            stage_looks: Vec::new(),
            own_order: Default::default(),
            off_palettes: Vec::new(),
            off_groups: Vec::new(),
            group_rules: BTreeMap::new(),
            show_mode: false,
        }
    }
}

impl DirectorSettings {
    /// How often a built-in look plays.
    pub fn often(&self, id: &str) -> Often {
        let has = |l: &[String]| l.iter().any(|x| x == id);
        if has(&self.less_looks) { Often::Less } else if has(&self.fav_looks) { Often::More } else { Often::Normal }
    }

    pub fn set_often(&mut self, id: &str, often: Often) {
        for (list, is) in [(&mut self.less_looks, Often::Less), (&mut self.fav_looks, Often::More)] {
            list.retain(|x| x != id);
            if often == is {
                list.push(id.to_string());
            }
        }
    }

    /// Which drops a built-in drop look plays in: as chosen, else the
    /// strongest are kept for a track's biggest and the others go before it.
    /// (In an order of the DJ's own only what he chose counts.)
    pub fn drops(&self, l: &Look) -> Drops {
        self.drop_looks.get(l.id).copied().unwrap_or(if self.own_order[Section::Drop.index()].on { Drops::Any } else { own_drops(l) })
    }

    pub fn set_drops(&mut self, l: &Look, drops: Drops) {
        if drops == own_drops(l) && !self.own_order[Section::Drop.index()].on {
            self.drop_looks.remove(l.id);
        } else {
            self.drop_looks.insert(l.id.to_string(), drops);
        }
    }

    /// The bars a look has to have had before it may move on.
    pub(super) fn min_bars(&self) -> u32 {
        ((self.change_bars.max(1) as f64 * 2.0 * self.genre.pace()).round() as u32).max(4)
    }

    /// Bars from one look to the next in a long part, as it really comes out:
    /// a look has its time (`min_bars`) and then waits for the eight-bar line.
    /// `change_bars` is what is saved, and isn't bars: this is what to show.
    pub fn bars_between_looks(&self) -> u32 {
        self.min_bars().div_ceil(LINE_BARS) * LINE_BARS
    }

    /// The numbers of bars this style of music can have between looks.
    pub fn bars_offered(&self) -> Vec<u32> {
        let mut v: Vec<u32> = (1..=32).map(|change_bars| DirectorSettings { change_bars, genre: self.genre, ..Default::default() }.bars_between_looks()).collect();
        v.dedup();
        v
    }

    /// Set the time between looks to one of `bars_offered`. The saved number
    /// isn't touched when it already gives that.
    pub fn set_bars_between_looks(&mut self, bars: u32) {
        if self.bars_between_looks() == bars {
            return;
        }
        let gives = |change_bars| DirectorSettings { change_bars, genre: self.genre, ..Default::default() }.bars_between_looks();
        if let Some(c) = (1..=32).rev().find(|c| gives(*c) == bars) {
            self.change_bars = c;
        }
    }
}
