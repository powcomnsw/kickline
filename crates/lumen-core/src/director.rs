//! Auto mode: the lighting director.
//!
//! It listens to the music (the section, how energetic it is) and runs a few
//! of its own layers: a wash, some motion (one layer per group, if the show
//! has groups) and accents on the drums. It picks effects and palettes by
//! what suits the moment, changes on the bar, and crossfades. Your own
//! layers stay on top and always win: while one of them plays, Auto steps
//! back, and Hold freezes what Auto is showing.
//!
//! Each of Auto's layers is really a pair, A and B, so a change is a
//! crossfade: the new effect starts on the idle layer and fades in while the
//! old one fades out.

use crate::fx::{registry, EffectFile, LibraryClip};
use crate::generator::Generator;
use std::collections::BTreeMap;
use std::sync::Arc;
use crate::audio::{AudioBand, AudioBands};
use crate::composition::{Clip, Layer};
use crate::blend::BlendMode;
use crate::choreography::{self, BeforeDrop, Theme};
use crate::modifiers::{Mirror, Modifiers};
use crate::palette::Palettes;
use crate::scenes::{self, Role};
use crate::playbook::{self, Bag, Drops, Look, Often, Ramp};
use crate::sections::{GenreProfile, Section};
use crate::stage_look::{self, StageLook};
use serde::{Deserialize, Serialize};

mod order;
mod rules;
pub use order::OwnOrder;
use order::Turn;
pub use rules::{ByGroup, GroupRules, There};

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

/// Between tracks, how long one calm look stays before the next has its turn:
/// 32 bars at the tempo that was playing, about a minute.
pub const CALM_BEATS: f64 = 128.0;
/// Beats one calm look takes to melt into the next.
const CALM_FADE_BEATS: f32 = 8.0;
/// Beats a look takes that comes at once.
const AT_ONCE_BEATS: f32 = 0.25;

/// Looks change on a line this many bars apart.
const LINE_BARS: u32 = 8;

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
    fn min_bars(&self) -> u32 {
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

/// What the director is told each frame.
pub struct Input<'a> {
    pub audio: &'a AudioBands,
    pub beat: f64,
    pub section: Section,
    pub beats_in: u32,
    pub groups: &'a [String],
    /// One of the user's own layers is playing.
    pub user_playing: bool,
    /// Where we are in the phrase.
    pub phrase: crate::set::Phrase,
    /// The beat can be trusted: looks that need it may play.
    pub steady: bool,
    /// Drops heard so far in this track (the second drop looks different).
    pub drops: u32,
    /// What each group is for.
    pub roles: &'a crate::roles::RoleMap,
    /// The music has gone quiet for good (the feed stalled or stopped): play a calm idle look.
    pub idle: bool,
    /// Bars until the song's part changes, where the track's own parts say so.
    pub part_ahead: Option<f32>,
    /// Beats until a drop, when that is the next part and the track's own parts say so.
    pub drop_ahead: Option<f32>,
    /// How big the drop playing is beside the track's others, 1 being its
    /// biggest (`trackparts::DropSize`). None: no drop, or not known.
    pub drop: Option<f32>,
    /// The shape each group makes on the stage.
    pub shapes: &'a [(String, crate::shape::Shape)],
}

#[derive(Clone, Debug)]
struct Slot {
    role: Role,
    group: Option<String>,
    /// Which layer of the pair is showing the current effect.
    cur: usize,
    fade: f32,
    fade_beats: f32,
    last_pick: f64,
    name: String,
    /// The unscaled effect, and the ramp that speeds it up or brightens it.
    base: Option<crate::generator::Generator>,
    ramp: Ramp,
    move_level: f32,
    speed: f32,
    /// Half a cycle behind the other half of its pair.
    answers: bool,
    /// Which of the two layers has a piece of one of the stage's own looks on it.
    piece: [bool; 2],
}

impl Slot {
    fn new(role: Role, group: Option<String>) -> Self {
        Slot { role, group, cur: 0, fade: 1.0, fade_beats: 1.0, last_pick: -1e9, name: String::new(), base: None, ramp: Ramp::NONE, move_level: 1.0, speed: 1.0, answers: false, piece: [false; 2] }
    }
}

/// How bright each part of a drop's look is, for how big the drop is. The
/// ones before the biggest hold back what lies under everything, so the effect
/// stands out on a dark rig and its kicks land as hard as ever; the biggest
/// fills the rig. (With all of it only a little dimmer, a track's three drops
/// were within a tenth of each other, which nobody sees.)
fn drop_level(level: f32, role: Role, size: Option<f32>) -> f32 {
    match (size, role) {
        // (Less of what lies under it all: at full, the kicks had nothing left to stand out from.)
        (Some(s), Role::Wash) if s >= 1.0 => level + (1.0 - level) * 0.2,
        (Some(s), _) if s >= 1.0 => level + (1.0 - level) * 0.6,
        (Some(s), Role::Wash) => level * (0.15 + 0.6 * s),
        (Some(s), Role::Motion) => level * (0.7 + 0.3 * s),
        _ => level,
    }
}

/// With the bass out (0: all there, 1: gone) the lights are low and tense:
/// what lies under it all nearly goes, and what moves with the tune stays.
fn without_bass(role: Role, out: f32) -> f32 {
    1.0 - out.clamp(0.0, 1.0)
        * match role {
            Role::Wash => 0.85,
            Role::Motion => 0.5,
            Role::Accent => 0.7,
        }
}

/// Beats in which the lights go down before a drop, and come back if there is none.
const DARK_IN_BEATS: f32 = 0.15;
/// Beats a drop may be late before the lights come back without it: the part
/// the track says and the part shown change a few frames apart.
const DROP_LATE_BEATS: f64 = 1.0;
/// How bright the eyes are while they are all there is.
const EYES: f32 = 0.9;

/// How much the groups an effect wasn't written for join in, of the ones it
/// was: hardly in a small drop, and the whole rig leads in the biggest.
const SUPPORT: f32 = 0.4;
fn drop_support(size: Option<f32>) -> f32 {
    match size {
        Some(s) if s >= 1.0 => 1.0,
        Some(s) => SUPPORT * s,
        None => SUPPORT,
    }
}

/// Bars before the song's next part in which a look whose time is up waits
/// for it. (In the sets of 25 December the needless changes came one and two
/// bars before the part, a look's worth of four being the least worth seeing.)
const PART_SOON_BARS: f32 = 4.0;

/// The stage's own looks have one turn in this many in their part of the song:
/// often enough to be this stage's, seldom enough to stay special.
const STAGE_ONE_IN: u32 = 3;

/// Beats the colours stay in a long part: sixteen bars, a hair less so that they
/// change with the look on the eight-bar line, and not a bar after it.
const COLOURS_BEATS: f64 = 63.0;

/// Beats a groove or a breakdown lasts before its look shows.
const CALM_SETTLE_BEATS: u32 = 2;
/// Beats within which going back to the part before brings its look back
/// (a drop given up is back in four; two bars away is a part of its own).
const BACK_BEATS: f64 = 5.0;

#[derive(Clone, Debug)]
pub struct Director {
    rng: u64,
    last_beat: f64,
    /// How energetic the music is right now (0..1).
    pub energy: f32,
    /// Where the energy is heading (what the section calls for): effects and
    /// palettes are chosen for this, not for the energy still catching up.
    mood: f32,
    /// How far a build-up has climbed (0 to 1): it sets how fast and how bright.
    climb: f32,
    live: f32,
    duck: f32,
    last_section: Option<Section>,
    last_palette: f64,
    slots: Vec<Slot>,
    /// Freeze what Auto is showing.
    pub hold: bool,
    /// What Auto is showing: (what it is, effect name).
    pub now: Vec<(String, String)>,
    pub palette_name: String,
    bags: [Bag; 5],
    /// The strongest drop looks, kept for a track's biggest drop.
    big: Bag,
    look: Option<&'static Look>,
    /// The part the look that is showing was picked for.
    shown: Option<Section>,
    /// The part last left, the look it had (or the effect file or the stage's own look, by name, that played by itself), and the beat it was left on.
    left: Option<(Section, &'static Look, Option<String>, f64)>,
    /// Bars since the look was picked.
    bars_in_look: u32,
    impact_until: f64,
    /// How far out the DJ has the bass (set by the composition).
    pub bass_out: f32,
    /// How dark it is before a drop (0 to 1), and the beat that drop is due on.
    before: f32,
    drop_due: Option<f64>,
    /// The track's theme, and the palette each part had in it.
    theme: Option<Theme>,
    colours: [Option<String>; 5],
    /// The looks that last opened each part, and the themes still to come.
    opened: [Option<&'static str>; 5],
    themes: Vec<Theme>,
    seen_drops: u32,
    /// How often the look has been changed without another taking its place.
    turn: u8,
    /// How long that impact is in all.
    impact_beats: f64,
    /// A drop the sound just confirmed (see `hit`), until the next step takes it.
    hit: bool,
    /// The next track took over: the beats its look has to come in (`new_track`).
    new_track: Option<f32>,
    mixing: bool,
    /// The beat the current section started on, for ramps.
    pub look_name: String,
    /// Why the look that is showing came on, in words (set recordings keep it).
    pub why: &'static str,
    /// Looks put on so far, the same one again included.
    pub picked: u32,
    /// The part changed while the look was held.
    held_over: bool,
    /// Play this now: a look's id, or "fx:<id>" for an effect file (a button asks for it).
    pub preview: Option<String>,
    /// What is showing was asked for by hand: it stays, on or off, until the next change.
    tried: bool,
    /// Move on to another look of this part now (asked once, done once).
    pub skip: bool,
    /// Bars until the look changes by itself, while that is known.
    pub next_in_bars: Option<u32>,
    /// In a drop that goes by the DJ's own order: another look has the next turn.
    another_next: bool,
    idle: bool,
    /// The calm look that last had its turn between tracks, and the beat it (or one being tried) came on.
    calm_last: String,
    calm_at: f64,
    /// Changes so far that an effect file could have stood in for, by role.
    turns: [u32; 3],
    /// The effect file the next look applied is: it plays by itself.
    alone: Option<Arc<EffectFile>>,
    /// Which effect file plays by itself next, part by part.
    alone_next: [usize; 5],
    /// The next look applied is this one of the stage's own.
    of_stage: Option<StageLook>,
    /// Looks each part has had, and those of the stage's own among them.
    stage_turns: [(u32, usize); 5],
    /// The last each part had, for the DJ's own order.
    had: [Option<String>; 5],
    /// How far each group with rules is on in this part of the song.
    group_on: BTreeMap<String, f32>,
    /// The slots of the right halves of pairs.
    rights: Vec<usize>,
    /// The stage's own look that is on, as it was put on.
    showing: Option<StageLook>,
    /// One of the stage's own that is being made: tried before it is saved.
    pub draft: Option<StageLook>,
    /// A look is being shown by hand: no effect files in it.
    as_written: bool,
    /// Whose turn is next, by role.
    next: [usize; 3],
    /// What stood in lately: (part, look, an effect id for each slot).
    stood: Vec<(Section, &'static str, Vec<Option<String>>)>,
}

impl Default for Director {
    fn default() -> Self {
        Director {
            rng: 0x9E37_79B9_7F4A_7C15,
            last_beat: 0.0,
            energy: 0.0,
            mood: 0.0,
            climb: 0.0,
            live: 0.0,
            duck: 1.0,
            last_section: None,
            last_palette: -1e9,
            slots: Vec::new(),
            hold: false,
            now: Vec::new(),
            palette_name: String::new(),
            bags: Default::default(),
            big: Bag::default(),
            look: None,
            shown: None,
            left: None,
            bars_in_look: 0,
            impact_until: -1.0,
            bass_out: 0.0,
            before: 0.0,
            drop_due: None,
            theme: None,
            colours: Default::default(),
            opened: [None; 5],
            themes: Vec::new(),
            seen_drops: 0,
            turn: 0,
            impact_beats: 4.0,
            hit: false,
            new_track: None,
            mixing: false,
            look_name: String::new(),
            why: "",
            picked: 0,
            held_over: false,
            preview: None,
            tried: false,
            idle: false,
            calm_last: String::new(),
            calm_at: 0.0,
            turns: [0; 3],
            alone: None,
            alone_next: [0; 5],
            of_stage: None,
            stage_turns: Default::default(),
            had: Default::default(),
            group_on: BTreeMap::new(),
            rights: Vec::new(),
            showing: None,
            draft: None,
            skip: false,
            next_in_bars: None,
            another_next: false,
            as_written: false,
            next: [0; 3],
            stood: Vec::new(),
        }
    }
}

/// Beats a build-up climbs for when nothing says how long it is.
const CLIMB_BEATS: f32 = 32.0;
/// The most of a climb done in a beat, unless it would miss the drop: when the
/// place in a track is found half way up, the lights catch up and don't jump.
const CLIMB_A_BEAT: f32 = 0.125;

/// How far through its climb a build-up is, 0 to 1: all the way up on the last
/// beat before the drop where the track's own parts say when that comes, else
/// after eight bars.
/// `early`: the beats before the drop it is up by, when the lights go then.
fn way_up(inp: &Input, early: f32) -> f32 {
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

fn base_energy(inp: &Input, climb: f32) -> f32 {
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

fn role_gain(r: Role) -> f32 {
    match r {
        Role::Wash => 0.55,
        Role::Motion => 0.9,
        Role::Accent => 0.8,
    }
}

fn role_fade(r: Role) -> f32 {
    match r {
        Role::Wash => 2.0,
        Role::Motion => 1.0,
        Role::Accent => 0.5,
    }
}

/// What is on this layer strobes.
fn strobes(l: &Layer) -> bool {
    l.active.is_some()
        && l.clip().is_some_and(|c| match &c.generator {
            Generator::Library(f) => registry::ready(&f.id).is_some_and(|e| e.tags.strobe),
            g => scenes::tags_for(&scenes::name(g)).strobe,
        })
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

impl Director {
    /// Start the random choices from a known place (tests, replays).
    pub fn seed(&mut self, seed: u64) {
        self.rng = seed | 1;
    }

    fn rand(&mut self) -> f32 {
        // xorshift64*
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        ((x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32) / (1u64 << 24) as f32
    }

    fn weighted(&mut self, weights: &[f32]) -> Option<usize> {
        let total: f32 = weights.iter().sum();
        if total <= 0.0 {
            return None;
        }
        let mut r = self.rand() * total;
        for (i, w) in weights.iter().enumerate() {
            if r < *w {
                return Some(i);
            }
            r -= w;
        }
        weights.iter().rposition(|w| *w > 0.0)
    }

    /// The next look for a section from its shuffled bag.
    /// `drop`: how big the drop is, where that is known: each look has the
    /// drops it is for (`DirectorSettings::drops`).
    fn pick_look(&mut self, s: &DirectorSettings, section: Section, steady: bool, drop: Option<f32>, opens: bool) -> Option<&'static Look> {
        let allowed = |l: &Look| {
            !s.off_looks.iter().any(|o| o == l.id)
                && !(l.strobe() && s.flash_safe)
                && !(l.needs_beat() && !steady)
                && !l.moves().any(|m| s.off_effects.iter().any(|o| o == m.effect))
        };
        // Kickline's own picks give way when they leave a drop with one look, over
        // and over; the DJ's hold. With nothing at all for it, it has all that is on.
        let drop = drop.filter(|_| section == Section::Drop);
        let chosen = |l: &Look| s.drop_looks.contains_key(l.id);
        let suits = |l: &Look| s.drops(l).suit(drop);
        let on: Vec<&Look> = playbook::looks_for(section).filter(|l| allowed(l)).collect();
        let picks = on.iter().filter(|l| suits(l)).count() >= 2 || on.iter().any(|l| chosen(l) && suits(l));
        let hold = on.iter().any(|l| suits(l) || !chosen(l));
        let biggest = picks && drop.is_some_and(|d| d >= 1.0);
        let ok = |l: &Look| allowed(l) && (drop.is_none() || suits(l) || !hold || !picks && !chosen(l));
        let bag = if biggest { &mut self.big } else { &mut self.bags[section.index()] };
        let mut bag = std::mem::take(bag);
        let often = |l: &Look| s.often(l.id);
        // A part opens with the track's theme, where a look of it may play: not the one that opened the part last time.
        let theme = self.theme.filter(|_| opens && section != Section::Pause);
        let opened = self.opened[section.index()];
        let mut look = theme.and_then(|t| bag.next_within(section, ok, |l| t.has(l), often, opened, || self.rand()));
        if look.is_none() {
            look = bag.next_by(section, ok, often, || self.rand());
        }
        if look.is_none() && !steady {
            // Never go dark for want of a beat-free look: play a beat look instead.
            look = bag.next_by(
                section,
                |l| !s.off_looks.iter().any(|o| o == l.id) && !(l.strobe() && s.flash_safe) && !l.moves().any(|m| s.off_effects.iter().any(|o| o == m.effect)),
                often,
                || self.rand(),
            );
        }
        *if biggest { &mut self.big } else { &mut self.bags[section.index()] } = bag;
        if opens {
            self.opened[section.index()] = look.map(|l| l.id);
        }
        look
    }

    /// Another track: a theme it hasn't had lately, and no colours yet.
    fn new_theme(&mut self) {
        self.colours = Default::default();
        if self.themes.is_empty() {
            self.themes = Theme::ALL.to_vec();
            for i in (1..self.themes.len()).rev() {
                let j = (self.rand() * (i + 1) as f32) as usize % (i + 1);
                self.themes.swap(i, j);
            }
            // (Not the same one for two tracks running.)
            if self.themes.last().copied() == self.theme {
                self.themes.rotate_right(1);
            }
        }
        self.theme = self.themes.pop();
    }

    /// The track's theme, while there is one.
    pub fn theme(&self) -> Option<Theme> {
        self.theme
    }

    /// How often the look showing has been changed without another taking its place.
    pub fn turn(&self) -> u8 {
        self.turn
    }

    /// The lights are down for a drop that is due.
    pub fn waits_for_a_drop(&self) -> bool {
        self.drop_due.is_some()
    }

    /// What the look does next in a long drop in place of making way: the
    /// number of the change, and what each slot then plays. None when it has
    /// had them all.
    fn next_turn(&self, s: &DirectorSettings) -> Option<(u8, Vec<Option<choreography::Turned>>)> {
        // (One the DJ made keeps the colours he gave it, and one asked for by hand is left as it is.)
        let own = self.look_name.starts_with(stage_look::PREFIX);
        if !s.drops_develop || self.another_next || self.tried || self.look.is_none() {
            return None;
        }
        (self.turn + 1..=2).filter(|n| *n == 1 || !own).find_map(|n| {
            let new: Vec<Option<choreography::Turned>> = self
                .slots
                .iter()
                .map(|sl| {
                    let g = sl.base.as_ref()?;
                    match n {
                        1 if sl.role == Role::Accent => None,
                        1 => choreography::turned(g),
                        _ => choreography::recoloured(g).map(|generator| choreography::Turned { generator, mirror: false, shift: 0.0 }),
                    }
                })
                .collect();
            // (It has to be seen: what moves has to be the one that changes.)
            let seen = self.slots.iter().zip(&new).any(|(sl, t)| sl.role == Role::Motion && t.is_some());
            seen.then_some((n, new))
        })
    }

    /// What comes at the next change, in words, when it isn't another look.
    pub fn next_change(&self, s: &DirectorSettings) -> Option<&'static str> {
        (self.shown == Some(Section::Drop)).then(|| self.next_turn(s)).flatten().map(|(n, _)| if n == 1 { "The other way round" } else { "Other colours" })
    }

    /// Change the look that is showing without another taking its place. It
    /// melts over like any change, and goes on from where it was.
    fn develop(&mut self, s: &DirectorSettings, auto: &mut [Layer]) -> bool {
        let Some((n, new)) = self.next_turn(s) else { return false };
        for (si, t) in new.into_iter().enumerate() {
            let Some(t) = t else { continue };
            let sl = &mut self.slots[si];
            let (old, new) = (si * 2 + sl.cur, si * 2 + 1 - sl.cur);
            let (beat, mirrored) = (auto[old].trigger_beat - t.shift, auto[old].mirrored != t.mirror);
            let g = if sl.ramp.is_none() { t.generator.clone() } else { playbook::scale_speed(&t.generator, sl.speed) };
            let l = &mut auto[new];
            l.clips[0] = Some(Clip::new(sl.name.clone(), g));
            (l.active, l.trigger_beat, l.mirrored) = (Some(0), beat, mirrored);
            sl.base = Some(t.generator);
            sl.cur = 1 - sl.cur;
            sl.fade = 0.0;
            sl.fade_beats = role_fade(sl.role);
        }
        self.turn = n;
        self.picked += 1;
        self.bars_in_look = 0;
        self.why = if n == 1 { "the other way round" } else { "other colours" };
        true
    }

    fn look_ok(&self, s: &DirectorSettings, l: &Look, steady: bool) -> bool {
        !s.off_looks.iter().any(|o| o == l.id) && !(l.strobe() && s.flash_safe) && !(l.needs_beat() && !steady) && !l.moves().any(|m| s.off_effects.iter().any(|o| o == m.effect))
    }

    /// Put a look on the slots: each role gets its move, crossfading from what
    /// it was playing (a role the look doesn't use fades out).
    /// The look's motion for one group: as written, or (when it wouldn't read
    /// on the group's shape) the nearest effect in energy that does.
    fn fit_shape(s: &DirectorSettings, m: playbook::Move, shape: crate::shape::Shape, section: Section) -> playbook::Move {
        use crate::shape::suits;
        let bank = scenes::bank();
        let strip = |name: &str| bank.iter().find(|sc| sc.name == name).is_some_and(|sc| sc.generator.is_strip());
        if suits(m.effect, strip(m.effect), shape) {
            return m;
        }
        let mid = |e: (f32, f32)| (e.0 + e.1) / 2.0;
        let want = mid(scenes::tags_for(m.effect).energy);
        bank.iter()
            .filter(|sc| {
                let t = scenes::tags_for(&sc.name);
                t.role == scenes::Role::Motion
                    && t.suits(section)
                    && !(s.flash_safe && t.strobe)
                    && !s.off_effects.contains(&sc.name)
                    && suits(&sc.name, sc.generator.is_strip(), shape)
            })
            .min_by(|a, b| {
                let da = (mid(scenes::tags_for(&a.name).energy) - want).abs();
                let db = (mid(scenes::tags_for(&b.name).energy) - want).abs();
                da.total_cmp(&db).then_with(|| a.name.cmp(&b.name))
            })
            .map_or(m, |sc| playbook::Move { effect: sc.name.as_str(), ..m })
    }

    /// May Auto play this effect file at all just now?
    fn file_ok(s: &DirectorSettings, e: &EffectFile) -> bool {
        s.library_effects.contains(&e.id) && !(s.flash_safe && e.tags.strobe)
    }

    /// Is there anything on this stage it can be made out on?
    fn reads(&self, e: &EffectFile, inp: &Input) -> bool {
        let shape = |sl: &Slot| sl.group.as_ref().and_then(|g| inp.shapes.iter().find(|(n, _)| n == g)).map_or(crate::shape::Shape::Mixed, |x| x.1);
        self.slots.iter().any(|sl| sl.role == e.tags.role && e.fits(shape(sl)))
    }

    /// The effect file to play by itself in this part, when no built-in look
    /// may: the ticked ones that suit the part and read on the stage take
    /// turns. (Wherever the files are ticked, "Auto plays what is on" has to hold.)
    fn file_alone(&mut self, s: &DirectorSettings, inp: &Input) -> Option<Arc<EffectFile>> {
        let fits: Vec<Arc<EffectFile>> = s
            .library_effects
            .iter()
            .filter_map(|id| registry::ready(id))
            .filter(|e| Self::file_ok(s, e) && e.tags.suits(inp.section) && self.reads(e, inp))
            .collect();
        if fits.is_empty() {
            return None;
        }
        let n = &mut self.alone_next[inp.section.index()];
        *n += 1;
        Some(fits[(*n - 1) % fits.len()].clone())
    }

    /// The effect files standing in for the look's own effects, slot by slot.
    /// The ones ticked take turns, one change in `ONE_IN` of each role, and one
    /// role at a time, so they never pile up and slow the lights. No
    /// random numbers are used, so without any ticked nothing changes at all.
    fn stand_ins(&mut self, s: &DirectorSettings, look: &'static Look, inp: &Input, back: bool) -> Vec<Option<Arc<EffectFile>>> {
        const ONE_IN: u32 = 3;
        let mut out = vec![None; self.slots.len()];
        if self.of_stage.is_some() {
            return out;
        }
        let shape_of = |sl: &Slot| sl.group.as_ref().and_then(|g| inp.shapes.iter().find(|(n, _)| n == g)).map_or(crate::shape::Shape::Mixed, |x| x.1);
        // An effect file playing by itself: on every slot of its role it reads on
        // (or, chosen by hand where it reads on none, on all of them: it was asked for).
        if let Some(e) = self.alone.take() {
            let none_fit = !self.slots.iter().any(|sl| sl.role == e.tags.role && e.fits(shape_of(sl)));
            for (o, sl) in out.iter_mut().zip(&self.slots) {
                if sl.role == e.tags.role && (none_fit || e.fits(shape_of(sl))) {
                    *o = Some(e.clone());
                }
            }
            return out;
        }
        // (In an order of the DJ's own they have turns of their own.)
        if s.library_effects.is_empty() || inp.idle || self.as_written || s.own_order[inp.section.index()].on {
            return out;
        }
        let ready: Vec<Arc<EffectFile>> = s.library_effects.iter().filter_map(|id| registry::ready(id)).filter(|e| Self::file_ok(s, e)).collect();
        // Going back to a look brings back what stood in for it.
        if let Some((_, _, ids)) = self.stood.iter().rev().find(|x| back && x.0 == inp.section && x.1 == look.id) {
            for (o, id) in out.iter_mut().zip(ids) {
                *o = id.as_ref().and_then(|id| ready.iter().find(|e| e.id == *id)).cloned();
            }
            return out;
        }
        let mut standing = false;
        for (r, (role, has)) in [(Role::Wash, look.wash.is_some()), (Role::Motion, look.motion.is_some()), (Role::Accent, look.accent.is_some())].into_iter().enumerate() {
            if !has {
                continue;
            }
            let shape = |sl: &Slot| sl.group.as_ref().and_then(|g| inp.shapes.iter().find(|(n, _)| n == g)).map_or(crate::shape::Shape::Mixed, |x| x.1);
            // For each slot of this role, which of them would do.
            let fits: Vec<&Arc<EffectFile>> = ready
                .iter()
                .filter(|e| e.tags.role == role && e.tags.suits(inp.section))
                .filter(|e| self.slots.iter().any(|sl| sl.role == role && e.fits(shape(sl))))
                .collect();
            if fits.is_empty() {
                continue;
            }
            self.turns[r] += 1;
            if self.turns[r] < ONE_IN || standing {
                continue;
            }
            self.turns[r] = 0;
            standing = true;
            let from = self.next[r];
            self.next[r] += 1;
            for (o, sl) in out.iter_mut().zip(&self.slots).filter(|(_, sl)| sl.role == role) {
                *o = (0..fits.len()).map(|k| fits[(from + k) % fits.len()]).find(|e| e.fits(shape(sl))).cloned();
            }
        }
        self.stood.push((inp.section, look.id, out.iter().map(|e| e.as_ref().map(|e| e.id.clone())).collect()));
        if self.stood.len() > 4 {
            self.stood.remove(0);
        }
        out
    }

    /// Speed an effect up for a build-up. With flash-safe on, what goes on and
    /// off over all its lights at once does so once a beat at most, and an
    /// effect file is only as fast as it was checked at. (What runs along the
    /// lights is on a few of them at a time: that may go as fast as it likes.)
    fn at_most(s: &DirectorSettings, g: &Generator, f: f32) -> f32 {
        let most = match g {
            _ if !s.flash_safe => return f,
            Generator::BeatPulse { per_beat, .. } | Generator::Burst { per_beat, .. } => 1.0 / per_beat.max(0.01),
            // (On and off again in two of its swaps.)
            Generator::Checker { beats, .. } => 2.0 * beats,
            Generator::Library(_) => 1.0,
            _ => return f,
        };
        f.min(most)
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_look(&mut self, s: &DirectorSettings, look: &'static Look, inp: &Input, auto: &mut [Layer], instant: bool, back: bool, beat: f64) {
        let stand_ins = self.stand_ins(s, look, inp, back);
        let of_stage = self.of_stage.take();
        self.look = Some(look);
        self.look_name = look.id.to_string();
        self.picked += 1;
        self.tried = false;
        self.bars_in_look = 0;
        self.turn = 0;
        for si in 0..self.slots.len() {
            let role = self.slots[si].role;
            let mv = match role {
                Role::Wash => look.wash,
                Role::Motion => look.motion,
                Role::Accent => look.accent,
            };
            let shape = self.slots[si].group.as_ref().and_then(|g| inp.shapes.iter().find(|(n, _)| n == g)).map(|(_, sh)| *sh);
            let mv = match (role, shape) {
                (Role::Motion, Some(sh)) => mv.map(|m| Self::fit_shape(s, m, sh, inp.section)),
                _ => mv,
            };
            let new = 1 - self.slots[si].cur;
            let gen = mv.and_then(|m| playbook::generator_for(&m, inp.drops, inp.section).map(|g| (m, g, m.effect.to_string())));
            let gen = match (gen, &stand_ins[si]) {
                (Some((m, mut own, _)), Some(e)) => {
                    let mut c = LibraryClip::new(e);
                    c.color = own.paint_mut().map_or(crate::palette::Paint::Slot(m.slot), |p| *p);
                    Some((m, Generator::Library(c), e.name.clone()))
                }
                // By itself: the look has nothing here.
                (None, Some(e)) => Some((playbook::Move { effect: "", slot: 0, level: 1.0, ramp: Ramp::NONE }, Generator::Library(LibraryClip::new(e)), e.name.clone())),
                (g, _) => g,
            };
            // One of the stage's own: this group's piece of it, just as it was made.
            let piece = of_stage.as_ref().filter(|_| role == Role::Motion).and_then(|l| l.piece(self.slots[si].group.as_deref()?));
            self.slots[si].piece[new] = piece.is_some();
            let gen = match piece.and_then(|p| Some((p, p.as_move(inp.section)?))) {
                Some((p, m)) => p.generator(inp.section).map(|g| {
                    let name = scenes::name(&g);
                    (m, g, name)
                }),
                None => gen,
            };
            let l = &mut auto[si * 2 + new];
            let sl = &mut self.slots[si];
            match gen {
                Some((m, g, name)) => {
                    sl.base = Some(g.clone());
                    sl.ramp = m.ramp;
                    sl.move_level = m.level;
                    sl.speed = m.ramp.speed_at(0.0);
                    sl.speed = Self::at_most(s, &g, sl.speed);
                    let g = if m.ramp.is_none() { g } else { playbook::scale_speed(&g, sl.speed) };
                    l.clips[0] = Some(Clip::new(name.clone(), g));
                    l.active = Some(0);
                    l.mirrored = false;
                    // (From a whole beat: a look put on between two, for another track or by hand, pulsed between them ever after.)
                    l.trigger_beat = beat.round();
                    // The right half of a pair answers the left, half a cycle behind.
                    sl.answers = role == Role::Motion && sl.group.as_ref().is_some_and(|g| inp.roles.get(g) == Some(crate::roles::StageRole::Right));
                    if sl.answers {
                        l.trigger_beat = beat.round() - 2.0;
                    }
                    sl.name = name;
                }
                None => {
                    l.clips[0] = None;
                    l.active = None;
                    sl.base = None;
                    sl.ramp = Ramp::NONE;
                    sl.move_level = 1.0;
                    sl.name = "—".into();
                }
            }
            sl.cur = new;
            sl.fade = 0.0;
            sl.fade_beats = if instant { AT_ONCE_BEATS } else { role_fade(role) };
            sl.last_pick = beat;
        }
    }

    /// How strongly a slot plays given the stage's roles: motion leads on the
    /// role its effect was written for and supports softly elsewhere; accents
    /// gather on the eyes. Without roles every slot plays fully.
    fn support_gain(&self, s: &DirectorSettings, sl: &Slot, inp: &Input) -> f32 {
        use crate::roles::StageRole;
        let roles = inp.roles;
        match sl.role {
            Role::Motion => {
                let (Some(g), Some(m)) = (&sl.group, self.look.and_then(|l| l.motion)) else { return 1.0 };
                if roles.is_empty() {
                    return 1.0;
                }
                let lead = playbook::lead_for(m.effect);
                let mut set = roles.groups_for(lead, inp.groups);
                if lead == StageRole::Left {
                    set.extend(roles.groups_for(StageRole::Right, inp.groups));
                }
                set.retain(|g| s.group_rules.get(g).is_none_or(|r| r.motion && r.parts[inp.section.index()]));
                if set.is_empty() || set.contains(g) {
                    1.0
                } else {
                    drop_support(inp.drop)
                }
            }
            Role::Accent if sl.group.is_none() && roles.has(StageRole::Eyes, inp.groups) => 0.6,
            _ => 1.0,
        }
    }

    /// `part`: one that starts now. In a track with a theme it has the colours
    /// it had before; within a part they change among the track's own.
    fn pick_palette(&mut self, s: &DirectorSettings, palettes: &mut Palettes, part: Option<Section>, beat: f64, over: Option<f32>) {
        let themed = s.track_theme && self.theme.is_some();
        let there = |n: &String| palettes.list.iter().position(|p| p.name == *n).filter(|_| !s.off_palettes.contains(n));
        if let Some(i) = part.filter(|_| themed).and_then(|p| self.colours[p.index()].as_ref()).and_then(there) {
            if i != palettes.active {
                palettes.select_over(i, beat, over);
            }
            self.palette_name = palettes.list[i].name.clone();
            return;
        }
        let own: Vec<usize> = self.colours.iter().flatten().filter_map(there).filter(|i| *i != palettes.active).collect();
        let among = |i: usize| !themed || part.is_some() || own.is_empty() || own.contains(&i);
        let e = self.mood;
        let weights: Vec<f32> = palettes
            .list
            .iter()
            .enumerate()
            .map(|(i, p)| if s.off_palettes.contains(&p.name) || !among(i) { 0.0 } else { fit(scenes::palette_energy(&p.name), e) * if i == palettes.active { 0.1 } else { 1.0 } })
            .collect();
        if let Some(i) = self.weighted(&weights) {
            palettes.select_over(i, beat, over);
            self.palette_name = palettes.list[i].name.clone();
            if let Some(p) = part {
                self.colours[p.index()] = Some(self.palette_name.clone());
            }
        }
    }

    /// Play this now, asked for by hand: a look (by its id) or an effect file
    /// ("fx:<id>"), by itself, whether or not Auto may pick it. It stays until
    /// the next change Auto would make anyway. False when it can't be shown:
    /// it isn't there, or it strobes and Flash-safe is on.
    fn try_now(&mut self, s: &DirectorSettings, id: &str, inp: &Input, auto: &mut [Layer], beat: f64) -> bool {
        if let Some(file) = id.strip_prefix("fx:") {
            let Some(e) = registry::ready(file).filter(|e| !(s.flash_safe && e.tags.strobe)) else { return false };
            self.apply_file(s, e, inp, auto, true, beat);
        } else if let Some(own) = id.strip_prefix(stage_look::PREFIX) {
            let draft = self.draft.take().filter(|l| l.id == own);
            let Some(l) = draft.or_else(|| s.stage_looks.iter().find(|l| l.id == own).cloned()).filter(|l| l.fits(inp.groups) && !(s.flash_safe && l.strobe())) else { return false };
            self.apply_stage(s, l, inp, auto, true, beat);
        } else {
            let Some(l) = playbook::find_any(id).filter(|l| !(s.flash_safe && l.strobe())) else { return false };
            // Just as it is, so the look that was asked for is the one seen.
            self.as_written = true;
            self.apply_look(s, l, inp, auto, true, false, beat);
            self.as_written = false;
        }
        self.why = "asked for by hand";
        self.tried = true;
        self.shown = Some(inp.section);
        self.calm_at = beat;
        true
    }

    /// Something asked for by hand is showing.
    pub fn trying(&self) -> bool {
        self.tried
    }

    /// What is being tried is no longer wanted: it stays only if Auto may play it.
    pub fn let_go(&mut self) {
        self.tried = false;
    }

    /// Put an effect file on the slots by itself.
    fn apply_file(&mut self, s: &DirectorSettings, e: Arc<EffectFile>, inp: &Input, auto: &mut [Layer], instant: bool, beat: f64) {
        let name = format!("fx:{}", e.id);
        self.alone = Some(e);
        self.apply_look(s, &playbook::FILE_ONLY[inp.section.index()], inp, auto, instant, false, beat);
        self.look_name = name;
    }

    /// The effect file or the stage's own look playing by itself just now, by name.
    fn by_itself(&self) -> Option<&str> {
        Some(self.look_name.as_str()).filter(|n| n.starts_with("fx:") || n.starts_with(stage_look::PREFIX))
    }

    /// Put one of the stage's own looks on: each group's piece on its own
    /// slot, and nothing over the whole stage.
    fn apply_stage(&mut self, s: &DirectorSettings, l: StageLook, inp: &Input, auto: &mut [Layer], instant: bool, beat: f64) {
        let name = l.engine_id();
        self.showing = Some(l.clone());
        self.of_stage = Some(l);
        self.apply_look(s, &playbook::FILE_ONLY[inp.section.index()], inp, auto, instant, false, beat);
        self.look_name = name;
    }

    /// May Auto play this one of the stage's own just now?
    fn stage_ok(s: &DirectorSettings, l: &StageLook, inp: &Input) -> bool {
        l.on && l.fits(inp.groups) && !(s.flash_safe && l.strobe())
    }

    /// The stage's own look to play in this part, when it is its turn: the
    /// first, and then one in `STAGE_ONE_IN`. `last_resort`: nothing else may play.
    /// (No random numbers, so a stage without any plays just what it did.)
    fn stage_due(&mut self, s: &DirectorSettings, inp: &Input, last_resort: bool) -> Option<StageLook> {
        let mut fits: Vec<&StageLook> = s.stage_looks.iter().filter(|l| l.section == inp.section && Self::stage_ok(s, l, inp)).collect();
        if !inp.steady && !last_resort {
            fits.retain(|l| !l.needs_beat());
        }
        // (When nothing else may play, one that is for other drops still does.)
        if inp.section == Section::Drop && !(last_resort && fits.iter().all(|l| !l.drops.suit(inp.drop))) {
            fits.retain(|l| l.drops.suit(inp.drop));
        }
        if fits.is_empty() {
            return None;
        }
        // One to play more has a second turn, after all the others have had
        // theirs; with only such ones, they have every other turn of the part.
        let is = |often: Often| fits.iter().filter(|l| l.often() == often).copied().collect::<Vec<_>>();
        let (more, less) = (is(Often::More), is(Often::Less));
        let all_more = more.len() == fits.len();
        let mut turns: Vec<Option<&StageLook>> = fits.iter().copied().map(Some).collect();
        if !all_more {
            turns.extend(more.iter().copied().map(Some));
        }
        // One to play less gives every other of its turns to Kickline's looks.
        if !less.is_empty() && !last_resort {
            let again: Vec<_> = turns.iter().map(|t| t.filter(|l| l.often() != Often::Less)).collect();
            turns.extend(again);
        }
        let (had, own) = &mut self.stage_turns[inp.section.index()];
        if !last_resort {
            *had += 1;
            if (*had - 1) % if all_more { 2 } else { STAGE_ONE_IN } != 0 {
                return None;
            }
        }
        *own += 1;
        turns[(*own - 1) % turns.len()].cloned()
    }

    /// What may play between tracks just now, in turn. Never empty.
    pub fn calm_now(s: &DirectorSettings) -> Vec<&str> {
        let may = |id: &str| match id.strip_prefix("fx:") {
            Some(file) => registry::ready(file).is_some_and(|e| playbook::calm_file(&e)),
            None => playbook::calm_looks().any(|l| l.id == id),
        };
        let list: Vec<&str> = s.calm_looks.iter().map(String::as_str).filter(|id| may(id)).collect();
        if list.is_empty() { vec![playbook::IDLE.id] } else { list }
    }

    /// Between tracks: a calm look, and when several are on, another every
    /// `CALM_BEATS`. `starting`: the music has only just stopped.
    fn step_calm(&mut self, s: &DirectorSettings, inp: &Input, auto: &mut [Layer], starting: bool, beat: f64) {
        let list = Self::calm_now(s);
        if beat < self.calm_at {
            self.calm_at = beat; // the clock was set back
        }
        let time_up = !self.hold && beat - self.calm_at >= CALM_BEATS && list.iter().any(|id| *id != self.look_name);
        // Switched off, or taken away. (One that is being tried has its time first.)
        let gone = !self.tried && !list.contains(&self.look_name.as_str());
        if !(starting || time_up || gone) {
            return;
        }
        // On from the one that had the last turn; the first when that isn't on any more.
        let i = list.iter().position(|id| *id == self.calm_last).map_or(0, |i| (i + 1) % list.len());
        let id = list[i];
        match id.strip_prefix("fx:").and_then(registry::ready) {
            Some(e) => self.apply_file(s, e, inp, auto, false, beat),
            None => self.apply_look(s, playbook::find_any(id).unwrap_or(&playbook::IDLE), inp, auto, false, false, beat),
        }
        self.why = if starting { "between tracks" } else if gone { "switched off" } else { "its bars were up" };
        if !starting {
            for sl in &mut self.slots {
                sl.fade_beats = CALM_FADE_BEATS;
            }
        }
        self.calm_last = id.to_string();
        self.calm_at = beat;
    }

    /// Drop everything Auto set up (it was switched off).
    fn clear(&mut self, auto: &mut Vec<Layer>) {
        auto.clear();
        self.slots.clear();
        self.now.clear();
        // Nothing is showing any more: the next step picks a look afresh.
        (self.look, self.shown) = (None, None);
    }

    /// A drop has just landed, confirmed by the sound: fire the one-bar impact
    /// now, whatever part is showing (unless one is already running).
    pub fn hit(&mut self) {
        self.hit = true;
    }

    /// Another track has taken over: it gets a look and colours of its own,
    /// coming in over this many beats (to its bar line).
    pub fn new_track(&mut self, beats: f32) {
        self.new_track = Some(beats);
    }

    /// The next track is coming in under this one: the look waits for it.
    pub fn mixing(&mut self, on: bool) {
        self.mixing = on;
    }

    /// Another Auto to run beside this one, for the track coming in under the
    /// one playing: it knows what has had its turn, and shows nothing yet.
    /// `beat` is that track's own.
    pub fn beside(&self, beat: f64) -> Director {
        Director {
            last_beat: beat,
            last_palette: beat - 64.0,
            last_section: None,
            slots: Vec::new(),
            now: Vec::new(),
            look: None,
            shown: None,
            left: None,
            alone: None,
            of_stage: None,
            draft: None,
            preview: None,
            impact_until: beat - 1.0,
            before: 0.0,
            drop_due: None,
            theme: None,
            seen_drops: 0,
            hit: false,
            new_track: None,
            mixing: false,
            tried: false,
            skip: false,
            energy: self.energy.min(0.6),
            ..self.clone()
        }
    }

    /// The count of beats this goes by moves on by `by` (it goes over to
    /// another clock): what is playing carries on where it is.
    pub fn count_from(&mut self, by: f64) {
        self.last_beat += by;
        self.last_palette += by;
        self.impact_until += by;
        self.calm_at += by;
        self.drop_due = self.drop_due.map(|d| d + by);
        if let Some(l) = &mut self.left {
            l.3 += by;
        }
        for sl in &mut self.slots {
            sl.last_pick += by;
        }
    }

    /// The layers this stage needs, a pair for each slot; kept as they are
    /// while the groups stay the same. True when they were made anew, empty.
    fn set_up(&mut self, s: &DirectorSettings, inp: &Input, auto: &mut Vec<Layer>) -> bool {
        // Which layers Auto needs: a wash and accents over everything, and
        // motion per group (or over everything when there are no groups).
        let mut wanted: Vec<(Role, Option<String>)> = vec![(Role::Wash, None), (Role::Accent, None)];
        let groups: Vec<&String> = inp.groups.iter().filter(|g| !s.off_groups.contains(g)).collect();
        if groups.is_empty() {
            wanted.push((Role::Motion, None));
        } else {
            for g in groups {
                wanted.push((Role::Motion, Some(g.clone())));
            }
            // Focal points get an accent of their own.
            for g in inp.roles.direct(crate::roles::StageRole::Eyes, inp.groups).into_iter().filter(|g| !s.off_groups.contains(g)) {
                wanted.push((Role::Accent, Some(g)));
            }
        }
        self.rights = wanted.iter().enumerate().filter(|(_, w)| w.1.as_ref().is_some_and(|g| inp.roles.get(g) == Some(crate::roles::StageRole::Right))).map(|x| x.0).collect();
        let same = self.slots.len() == wanted.len() && self.slots.iter().zip(&wanted).all(|(a, b)| a.role == b.0 && a.group == b.1);
        if !same {
            auto.clear();
            self.slots = wanted.into_iter().map(|(r, g)| Slot::new(r, g)).collect();
            for sl in &self.slots {
                for ab in ["A", "B"] {
                    let label = match &sl.group {
                        Some(g) => format!("Auto {} {} {}", sl.role.name(), g, ab),
                        None => format!("Auto {} {}", sl.role.name(), ab),
                    };
                    let mut l = Layer::new(label, 1);
                    l.blend = BlendMode::Add;
                    l.opacity = 0.0;
                    l.target = sl.group.clone();
                    auto.push(l);
                }
            }
            // And the eyes by themselves, for the moment before a drop.
            for g in inp.roles.direct(crate::roles::StageRole::Eyes, inp.groups).into_iter().filter(|g| !s.off_groups.contains(g)) {
                let mut l = Layer::new(format!("Auto Eyes {g}"), 1);
                l.blend = BlendMode::Add;
                l.opacity = 0.0;
                l.clips[0] = Some(Clip::new("Solid", Generator::Solid { color: crate::palette::Paint::WHITE }));
                l.target = Some(g);
                auto.push(l);
            }
        }
        !same
    }

    /// The groups have changed and the layers are new: what was showing goes on them, and stays its time.
    fn put_back(&mut self, s: &DirectorSettings, inp: &Input, auto: &mut [Layer], beat: f64) {
        let (tried, bars, picked) = (self.tried, self.bars_in_look, self.picked);
        if let Some(e) = self.look_name.strip_prefix("fx:").and_then(registry::ready) {
            self.apply_file(s, e, inp, auto, true, beat);
        } else if let Some(l) = self.showing.clone().filter(|l| l.engine_id() == self.look_name) {
            self.apply_stage(s, l, inp, auto, true, beat);
        } else if let Some(l) = self.look {
            self.as_written = true;
            self.apply_look(s, l, inp, auto, true, false, beat);
            self.as_written = false;
        }
        (self.tried, self.bars_in_look, self.picked) = (tried, bars, picked);
    }

    /// The layers Auto would play this with, for a picture of it on the stage:
    /// a look (by its id) or an effect file ("fx:<id>") that has been playing
    /// since the beat `since`, settled, at full energy, whether or not it is
    /// switched on. Nothing that is playing is touched. `inp.section` is the
    /// part it is shown for. `None` when there is no such thing.
    pub fn picture(s: &DirectorSettings, what: &str, inp: &Input, since: f64) -> Option<Vec<Layer>> {
        if let Some(own) = what.strip_prefix(stage_look::PREFIX) {
            return Some(Self::picture_of(s, s.stage_looks.iter().find(|l| l.id == own)?, inp, since));
        }
        let (mut d, mut auto) = (Director::default(), Vec::new());
        d.set_up(s, inp, &mut auto);
        match what.strip_prefix("fx:") {
            Some(file) => d.apply_file(s, registry::ready(file)?, inp, &mut auto, true, since),
            None => {
                d.as_written = true;
                d.apply_look(s, playbook::find_any(what)?, inp, &mut auto, true, false, since);
            }
        }
        d.settled(s, inp, &mut auto);
        Some(auto)
    }

    /// The same for one of the stage's own looks, saved or still being made.
    pub fn picture_of(s: &DirectorSettings, look: &StageLook, inp: &Input, since: f64) -> Vec<Layer> {
        let (mut d, mut auto) = (Director::default(), Vec::new());
        d.set_up(s, inp, &mut auto);
        d.apply_stage(s, look.clone(), inp, &mut auto, true, since);
        d.settled(s, inp, &mut auto);
        auto
    }

    /// What is on top of the look showing, group by group: as it is set now, so
    /// a change is seen at once. (A look going out keeps what it had.) In one of
    /// the stage's own, a group's own go before those of the whole look.
    fn modify(&mut self, s: &DirectorSettings, auto: &mut [Layer]) {
        let own = self.look_name.strip_prefix(stage_look::PREFIX).and_then(|id| s.stage_looks.iter().find(|l| l.id == id).filter(|_| !self.tried).or(self.showing.as_ref()));
        let whole = s.look_modifiers.get(&self.look_name).copied().unwrap_or_default();
        let of: Vec<Modifiers> = self.slots.iter().map(|sl| own.zip(sl.group.as_deref()).and_then(|(look, g)| look.piece(g)).map(|p| p.modifiers).filter(|m| !m.is_none()).unwrap_or(whole)).collect();
        for ((si, sl), m) in self.slots.iter_mut().enumerate().zip(of) {
            let l = &mut auto[si * 2 + sl.cur];
            l.modifiers = m;
            // (Mirrored, the two halves of a pair go together: neither answers the other.)
            let right = sl.role == Role::Motion && l.active.is_some() && self.rights.contains(&si);
            let answers = right && !matches!(m.mirror, Mirror::Sides | Mirror::Both);
            if answers != sl.answers {
                l.trigger_beat += if answers { -2.0 } else { 2.0 };
                sl.answers = answers;
            }
            l.flash_safe = s.flash_safe;
        }
    }

    /// Everything just put on as it is once faded in, at full energy.
    fn settled(&mut self, s: &DirectorSettings, inp: &Input, auto: &mut [Layer]) {
        self.modify(s, auto);
        self.by_the_rules(s, inp, 1.0, auto);
        let progress = way_up(inp, 1.0);
        for (si, sl) in self.slots.iter().enumerate() {
            let l = &mut auto[si * 2 + sl.cur];
            l.opacity = role_gain(sl.role) * sl.move_level * sl.ramp.level_at(progress) * self.support_gain(s, sl, inp);
            if let (Some(base), Some(c), false) = (&sl.base, l.clips[0].as_mut(), sl.ramp.is_none()) {
                c.generator = playbook::scale_speed(base, Self::at_most(s, base, sl.ramp.speed_at(progress)));
            }
        }
    }

    /// Run one frame of the director.
    pub fn step(&mut self, s: &DirectorSettings, inp: &Input, auto: &mut Vec<Layer>, palettes: &mut Palettes) {
        let beat = inp.beat;
        let hit = std::mem::take(&mut self.hit);
        if !s.on {
            if !auto.is_empty() || !self.slots.is_empty() {
                self.clear(auto);
            }
            self.last_beat = beat;
            self.last_section = None;
            return;
        }
        if self.set_up(s, inp, auto) && self.look.is_some() {
            self.put_back(s, inp, auto, beat);
        }

        let dbeat = if beat >= self.last_beat { (beat - self.last_beat).min(1.0) } else { 0.0 };
        let bar = s.genre.profile().bar_beats() as f64;
        let bar_crossed = beat >= self.last_beat && (self.last_beat / bar).floor() != (beat / bar).floor();
        self.last_beat = beat;

        // Energy: the section's character, nudged by how loud it is now.
        let changed = self.last_section != Some(inp.section);
        if changed {
            self.last_section = Some(inp.section);
        }
        // A track of its own has a theme of its own. (By ear the count of drops starting again tells it.)
        if s.track_theme {
            let by_ear = inp.drops < self.seen_drops && inp.part_ahead.is_none();
            if self.theme.is_none() || self.new_track.is_some() || by_ear || self.idle && !inp.idle {
                self.new_theme();
            }
        } else {
            self.theme = None;
        }
        self.seen_drops = inp.drops;
        // The moment before a drop: from `before_drop_beats` ahead until it lands.
        // (Not in a mix. One that is only noticed in the dark doesn't end it: in three
        // sets the lights flashed up between the dark and the drop.)
        let before = s.before_drop != BeforeDrop::Nothing && !self.hold && !inp.idle && !self.tried && (!self.mixing || self.drop_due.is_some());
        let early = if before && inp.drop_ahead.is_some() { s.before_drop_beats.max(1) as f32 } else { 1.0 };
        if !before || inp.section == Section::Drop {
            self.drop_due = None;
        } else if let Some(beats) = inp.drop_ahead {
            self.drop_due = (beats <= s.before_drop_beats as f32).then_some(beat + beats as f64);
        }
        self.drop_due = self.drop_due.filter(|due| beat < due + DROP_LATE_BEATS);
        // (A hit heard in the gap, a last kick or a fill, isn't the drop: it would use up the drop's own.)
        let hit = hit && self.drop_due.is_none_or(|due| due - beat < 0.25);
        self.before = match self.drop_due {
            _ if inp.section == Section::Drop || hit => 0.0,
            Some(_) => (self.before + dbeat as f32 / DARK_IN_BEATS).min(1.0),
            None => (self.before - dbeat as f32 / DARK_IN_BEATS).max(0.0),
        };
        self.climb = climb(if changed { 0.0 } else { self.climb }, inp, early, dbeat as f32);
        let instant = changed && matches!(inp.section, Section::Pause | Section::Drop);
        self.live += (inp.audio.get(AudioBand::Level) - self.live) * (dbeat as f32 * 0.5).min(1.0);
        let shift = (s.energy - 0.5) * 0.5 + s.genre.energy_shift();
        // The pause is dark whatever the (still fading) level says.
        let target = if inp.idle { 0.4 } else if inp.section == Section::Pause { 0.04 } else { (0.7 * base_energy(inp, self.climb) + 0.3 * self.live + shift).clamp(0.0, 1.0) };
        self.mood = target;
        if instant {
            self.energy = target;
        } else {
            self.energy += (target - self.energy) * dbeat as f32;
        }
        let duck_target = if inp.user_playing { s.under_manual.clamp(0.0, 1.0) } else { 1.0 };
        self.duck += (duck_target - self.duck) * (dbeat as f32).min(1.0);

        // Which look: a new one when the section changes, and in a long section
        // on a phrase line (every 8 bars) once the look has had its time.
        let bar_beats = s.genre.profile().bar_beats();
        if inp.phrase.new_bar {
            self.bars_in_look += 1;
        }
        let min_bars = s.min_bars();
        let line = inp.phrase.new_bar && inp.phrase.bar_in_phrase.is_multiple_of(LINE_BARS);
        let long_section = !matches!(inp.section, Section::Pause | Section::Drop) || inp.beats_in >= bar_beats * 8;
        // A look is stale when it's no longer allowed. Needing a beat that's
        // unsure only counts if a beat-free look is there to change to:
        // otherwise every pick is just as "stale" and the look would change
        // every frame.
        let beat_free_left = || playbook::looks_for(inp.section).any(|l| self.look_ok(s, l, false));
        // (One that is being tried only has to give way to Flash-safe, or when nothing of it is left.)
        let stale = !self.tried && self.look.is_some_and(|l| !self.look_ok(s, l, inp.steady) && (inp.steady || !self.look_ok(s, l, true) || beat_free_left()));
        // An effect file that was taken away, unticked or switched off makes room at once.
        // (Nor is one of the stage's own kept that was switched off, deleted, or lost its groups. The files in it were chosen in it.)
        let own = self.look_name.strip_prefix(stage_look::PREFIX);
        let trying = self.showing.as_ref().filter(|_| self.tried && own.is_some());
        let own_gone = own.is_some_and(|id| trying.map_or_else(|| !s.stage_looks.iter().any(|l| l.id == id && Self::stage_ok(s, l, inp)), |l| !l.fits(inp.groups)));
        let may = |e: &EffectFile| if self.tried || own.is_some() { !(s.flash_safe && e.tags.strobe) } else { Self::file_ok(s, e) };
        let gone = self.slots.iter().any(|sl| matches!(&sl.base, Some(Generator::Library(c)) if registry::ready(&c.id).is_none_or(|e| !may(&e))));
        let flashes = self.tried && s.flash_safe && (self.look.is_some_and(|l| l.strobe()) || trying.is_some_and(StageLook::strobe));
        let gone = gone || own_gone;
        let mut stale = stale || gone || flashes;
        if inp.idle && (gone || flashes) {
            self.tried = false; // so the calm looks take over again
        }
        if let Some(id) = self.preview.take() {
            if self.try_now(s, &id, inp, auto, beat) {
                stale = false;
                self.had_its_turn(s, inp.section);
            }
        }
        // The music has stopped for good: idle calmly rather than go dark.
        let idle_changed = inp.idle != self.idle;
        self.idle = inp.idle;
        if inp.idle {
            self.step_calm(s, inp, auto, idle_changed, beat);
        }
        // The look goes with the part. A groove or a breakdown gets its look
        // once it has lasted `CALM_SETTLE_BEATS` (by ear a part can flicker by
        // inside a second); a drop, a build-up and a pause at once, and so
        // does whatever follows a pause.
        let calm = matches!(inp.section, Section::Groove | Section::Melodic);
        let settling = calm && inp.beats_in < CALM_SETTLE_BEATS && self.shown.is_some_and(|p| p != Section::Pause);
        let part_due = self.shown != Some(inp.section) && !settling && !self.hold;
        let skip = std::mem::take(&mut self.skip) && !self.hold && !inp.idle;
        if self.hold {
            self.held_over = self.shown != Some(inp.section);
        }
        // Another part is about to start and brings its own look: not two changes running.
        // (So is another track, whose look comes in with it.)
        let part_soon = self.mixing || inp.part_ahead.is_some_and(|bars| bars < PART_SOON_BARS);
        let want_new = (idle_changed && !inp.idle) || (!inp.idle && (self.look.is_none() || stale || part_due || skip || (!self.hold && line && self.bars_in_look >= min_bars && long_section && !part_soon)));
        // How long until the look changes by itself: its time, then the next eight-bar line.
        self.next_in_bars = (!self.hold && !inp.idle && !matches!(inp.section, Section::Pause)).then(|| {
            let mut to_line = LINE_BARS - inp.phrase.bar_in_phrase % LINE_BARS;
            // (A drop doesn't move on in its first eight bars.)
            let phrase_bar = s.genre.profile().beats_per_bar.clamp(2, 12) as f32;
            let too_early = |to_line: u32| inp.section == Section::Drop && inp.beats_in as f32 + ((to_line as f32 - inp.phrase.in_bar) * phrase_bar).ceil() < (bar_beats * 8) as f32;
            while self.bars_in_look + to_line < min_bars || too_early(to_line) {
                to_line += LINE_BARS;
            }
            to_line
        });
        // (Never by itself, if the next part comes first or right after.)
        self.next_in_bars = self.next_in_bars.filter(|n| inp.part_ahead.is_none_or(|part| part - (*n as f32 - inp.phrase.in_bar) >= PART_SOON_BARS));
        // Another track took over: a look of its own, whatever its part.
        let mix = self.new_track.take().filter(|_| !self.hold && !inp.idle);
        let want_new = want_new || mix.is_some();
        let mut look_changed = false;
        // A long drop changes its look first, and only then has another. (In the DJ's own order the
        // next one comes at once: he said what plays, and in which order.)
        self.another_next = inp.section == Section::Drop && s.drops_develop && self.another_in_order(s, inp);
        // (On an eight-bar line the part's first look comes before the part has settled: it opens the part all the same.)
        let opens = self.shown != Some(inp.section);
        let its_time = want_new && !opens && self.look.is_some() && !(idle_changed || stale || part_due || skip || mix.is_some());
        let want_new = want_new && !(its_time && inp.section == Section::Drop && self.develop(s, auto));
        if want_new {
            // Back to a part left under `BACK_BEATS` ago (a short pause, a
            // drop that was given up): the look it had, not a new one.
            let back = self.left.clone().filter(|l| part_due && mix.is_none() && l.0 == inp.section && beat - l.3 < BACK_BEATS && self.look_ok(s, l.1, inp.steady));
            self.why = if idle_changed {
                "the music is back"
            } else if self.look.is_none() {
                "first look"
            } else if mix.is_some() {
                "the next track"
            } else if part_due && self.held_over {
                "hold released"
            } else if back.is_some() {
                "back to the part before"
            } else if part_due {
                "part change"
            } else if skip {
                "skip"
            } else if stale {
                // (Allowed but for the beat it needs, or not allowed any more.)
                if !gone && !flashes && !inp.steady && self.look.is_some_and(|l| self.look_ok(s, l, true)) { "the beat is unsure" } else { "switched off" }
            } else {
                "its bars were up"
            };
            self.held_over = false;
            let back_name = back.as_ref().and_then(|l| l.2.clone()).unwrap_or_default();
            let back_file = back_name.strip_prefix("fx:").and_then(registry::ready).filter(|e| Self::file_ok(s, e));
            let back_own = back_name.strip_prefix(stage_look::PREFIX).and_then(|id| s.stage_looks.iter().find(|l| l.id == id)).filter(|l| Self::stage_ok(s, l, inp)).cloned();
            let back = back.filter(|l| l.2.is_none()).map(|l| l.1);
            if let (Some(part), Some(old)) = (self.shown.filter(|p| *p != inp.section), self.look) {
                // (Not one that was only being tried: that isn't the part's own look.)
                self.left = (!self.tried).then(|| (part, old, self.by_itself().map(str::to_string), beat));
            }
            // The look it had, if it is back; else the next in the DJ's own order, if the part
            // has one; else one of the stage's own when it is their turn, and one of Kickline's.
            // With none of those allowed: one of the stage's own all the same, or an effect file.
            let quick = back_file.is_none() && matches!(inp.section, Section::Pause | Section::Drop);
            let was_there = back.is_some();
            let turn = back_file.map(Turn::File).or(back_own.map(Turn::Own)).or(back.map(Turn::Look));
            let turn = turn
                .or_else(|| self.next_in_order(s, inp))
                .or_else(|| self.stage_due(s, inp, false).map(Turn::Own))
                .or_else(|| self.pick_look(s, inp.section, inp.steady, inp.drop, !its_time && !skip).map(Turn::Look))
                .or_else(|| self.stage_due(s, inp, true).map(Turn::Own))
                .or_else(|| self.file_alone(s, inp).map(Turn::File));
            look_changed = turn.is_some() && (part_due || opens);
            match turn {
                Some(Turn::Look(l)) => self.apply_look(s, l, inp, auto, quick, was_there, beat),
                Some(Turn::Own(l)) => self.apply_stage(s, l, inp, auto, quick, beat),
                Some(Turn::File(e)) => self.apply_file(s, e, inp, auto, quick, beat),
                // Nothing at all is allowed for it: idle calmly, as when the music stops.
                None if self.look.is_none_or(|l| l.id != playbook::IDLE.id) => self.apply_look(s, &playbook::IDLE, inp, auto, false, false, beat),
                None => self.bars_in_look = 0,
            }
            self.shown = Some(inp.section);
            self.had_its_turn(s, inp.section);
        }
        if let Some(beats) = mix {
            look_changed = true;
            // (A drop or a pause comes at once, mix or not.)
            if !matches!(inp.section, Section::Pause | Section::Drop) {
                for sl in &mut self.slots {
                    sl.fade_beats = beats.max(role_fade(sl.role));
                }
            }
        }
        if changed && inp.section == Section::Drop && !inp.idle && !self.hold && self.look.is_some() && beat >= self.impact_until {
            // A drop lands with a one-bar impact before its look settles
            // (unless its hit has already landed: by ear it comes first).
            // (The biggest takes two bars to ease.)
            self.impact_beats = bar_beats as f64 * if inp.drop.is_some_and(|d| d >= 1.0) { 2.0 } else { 1.0 };
            self.impact_until = beat + self.impact_beats;
        }

        if hit && !inp.idle && inp.section != Section::Pause && beat >= self.impact_until {
            self.impact_beats = bar_beats as f64;
            self.impact_until = beat + self.impact_beats;
        }

        // Ramps: speed and brightness follow how far through the section we are.
        let progress = self.climb;
        for si in 0..self.slots.len() {
            let ramp = self.slots[si].ramp;
            if ramp.is_none() {
                continue;
            }
            let f = self.slots[si].base.as_ref().map_or(1.0, |g| Self::at_most(s, g, ramp.speed_at(progress)));
            if (f - self.slots[si].speed).abs() > 0.04 {
                if let Some(base) = self.slots[si].base.clone() {
                    let (idx, old) = (si * 2 + self.slots[si].cur, self.slots[si].speed);
                    if let Some(c) = auto[idx].clips[0].as_mut() {
                        c.generator = playbook::scale_speed(&base, f);
                    }
                    // Keep the effect's phase where it was while it speeds up.
                    auto[idx].trigger_beat = beat - (beat - auto[idx].trigger_beat) * (old / f) as f64;
                    self.slots[si].speed = f;
                }
            }
        }

        if s.palettes && !self.hold && (look_changed && inp.section != Section::Pause || (bar_crossed && !part_soon && beat - self.last_palette >= COLOURS_BEATS)) {
            self.last_palette = beat;
            let over = mix.filter(|_| inp.section != Section::Drop);
            self.pick_palette(s, palettes, look_changed.then_some(inp.section), beat, over);
        }

        self.modify(s, auto);
        // Flash-safe is a promise to the people in the room. However it got here, and be it only
        // while it fades out: nothing that strobes stays on the lights. What is there instead comes at once.
        if s.flash_safe && auto.iter().any(strobes) {
            for l in auto.iter_mut().filter(|l| strobes(l)) {
                (l.active, l.opacity) = (None, 0.0);
            }
            for sl in &mut self.slots {
                sl.fade_beats = AT_ONCE_BEATS;
            }
        }
        // Levels and the crossfade.
        for si in 0..self.slots.len() {
            let sl0 = &self.slots[si];
            let support = self.support_gain(s, sl0, inp);
            let mut level = self.energy.powf(0.8) * role_gain(sl0.role) * self.duck * sl0.move_level * sl0.ramp.level_at(progress) * support;
            level = drop_level(level, sl0.role, inp.drop);
            if beat < self.impact_until {
                // The impact: everything hits hard, easing down over the bar.
                let k = ((self.impact_until - beat) / self.impact_beats).clamp(0.0, 1.0) as f32;
                level = level + (1.0 - level) * k * if sl0.role == Role::Motion { 0.4 } else { 1.0 };
            }
            level *= without_bass(sl0.role, self.bass_out) * (1.0 - self.before);
            let sl = &mut self.slots[si];
            sl.fade = (sl.fade + dbeat as f32 / sl.fade_beats.max(0.01)).min(1.0);
            let (new, old) = (si * 2 + sl.cur, si * 2 + 1 - sl.cur);
            if auto[new].active.is_some() {
                auto[new].opacity = level * sl.fade;
            }
            if auto[old].active.is_some() {
                auto[old].opacity = level * (1.0 - sl.fade);
                if sl.fade >= 1.0 {
                    auto[old].active = None;
                    auto[old].opacity = 0.0;
                }
            }
        }

        let eyes = if s.before_drop == BeforeDrop::Eyes { self.before * EYES * self.duck } else { 0.0 };
        for l in &mut auto[self.slots.len() * 2..] {
            l.opacity = eyes;
            l.active = (eyes > 0.0).then_some(0);
        }
        self.by_the_rules(s, inp, dbeat as f32, auto);

        self.now = self
            .slots
            .iter()
            .enumerate()
            .map(|(si, sl)| {
                let what = match &sl.group {
                    Some(g) => format!("{} · {}", sl.role.name(), g),
                    None => sl.role.name().to_string(),
                };
                // (Kept off this group: it does nothing there.)
                let off = sl.group.as_deref().is_some_and(|g| auto[si * 2 + sl.cur].on_groups(&|x| x == g).0 <= 0.0);
                (what, if off { "—".into() } else { sl.name.clone() })
            })
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generator::Generator;
    use crate::palette::Paint;

    mod mixed;
    mod yardstick;

    pub(super) struct Rig {
        pub(super) d: Director,
        pub(super) s: DirectorSettings,
        pub(super) auto: Vec<Layer>,
        pub(super) pal: Palettes,
        audio: AudioBands,
        pub(super) beat: f64,
        pub(super) groups: Vec<String>,
        user: bool,
        phrase: crate::set::Phrase,
        steady: bool,
        drops: u32,
        pub(super) roles: crate::roles::RoleMap,
        pub(super) idle: bool,
        part_ahead: Option<f32>,
        drop_ahead: Option<f32>,
        pub(super) drop: Option<f32>,
        pub(super) shapes: Vec<(String, crate::shape::Shape)>,
    }

    impl Rig {
        pub(super) fn new() -> Self {
            let mut d = Director::default();
            d.seed(7);
            Rig { d, s: DirectorSettings { on: true, track_theme: false, drops_develop: false, ..Default::default() }, auto: Vec::new(), pal: Palettes::default(), audio: AudioBands::default(), beat: 0.0, groups: Vec::new(), user: false, phrase: Default::default(), steady: true, drops: 0, roles: Default::default(), idle: false, part_ahead: None, drop_ahead: None, drop: None, shapes: Vec::new() }
        }

        /// Play `beats` beats of a section (20 steps a beat). Returns the effect names seen.
        pub(super) fn play(&mut self, section: Section, beats: u32) -> Vec<String> {
            self.play_from(section, 0, beats)
        }

        /// The same, when `from` beats of it have already gone.
        pub(super) fn play_from(&mut self, section: Section, from: u32, beats: u32) -> Vec<String> {
            let mut seen: Vec<String> = Vec::new();
            for b in 0..beats * 20 {
                self.step(section, from + b / 20);
                for (_, n) in &self.d.now {
                    if !n.is_empty() && !seen.contains(n) {
                        seen.push(n.clone());
                    }
                }
            }
            seen
        }

        /// A twentieth of a beat.
        pub(super) fn step(&mut self, section: Section, beats_in: u32) {
            self.step_and(section, beats_in, |_, _| {});
        }

        /// The same, and a look at it with what it was told.
        pub(super) fn step_and(&mut self, section: Section, beats_in: u32, mut look: impl FnMut(&Rig, &Input)) {
            self.audio.set(AudioBand::Level, 0.7);
            self.phrase.update(self.beat, None, 4);
            let inp = Input { audio: &self.audio, beat: self.beat, section, beats_in, groups: &self.groups, user_playing: self.user, phrase: self.phrase, steady: self.steady, drops: self.drops, roles: &self.roles, idle: self.idle, part_ahead: self.part_ahead, drop_ahead: self.drop_ahead, drop: self.drop, shapes: &self.shapes };
            self.d.step(&self.s, &inp, &mut self.auto, &mut self.pal);
            look(self, &inp);
            self.beat += 0.05;
            if let Some(b) = &mut self.part_ahead {
                *b -= 0.05 / 4.0;
            }
            if let Some(b) = &mut self.drop_ahead {
                *b -= 0.05;
            }
        }
    }

    #[test]
    fn builds_a_wash_accents_and_motion_pairs() {
        let mut r = Rig::new();
        r.play(Section::Groove, 2);
        assert_eq!(r.auto.len(), 6, "wash, accent, motion x2 layers each");
        assert_eq!(r.d.now.len(), 3);
        assert!(r.d.now.iter().all(|(_, n)| !n.is_empty()));
        // With groups, motion runs per group.
        r.groups = vec!["Left".into(), "Right".into()];
        r.play(Section::Groove, 1);
        assert_eq!(r.auto.len(), 8);
        assert_eq!(r.auto.iter().filter(|l| l.target.as_deref() == Some("Left")).count(), 2);
    }

    fn dragon(r: &mut Rig) {
        r.groups = ["Spine", "Head", "Eyes"].map(String::from).to_vec();
        r.s.flash_safe = false;
        r.s.stage_looks = vec![
            StageLook::new("fire", "Fire breath", Section::Drop, &[("Head", "Bass bloom", 0, 1.0), ("Eyes", "Kick flash", 3, 1.0)]),
            StageLook::new("wing", "Wing beat", Section::Groove, &[("Spine", "Meteor", 1, 0.8)]),
        ];
    }

    /// The looks a part gets, one after another: `n` times this part, a pause between.
    pub(super) fn looks_of(r: &mut Rig, section: Section, n: usize) -> Vec<String> {
        (0..n)
            .map(|_| {
                r.play(Section::Pause, 8);
                r.play(section, 8);
                r.d.look_name.clone()
            })
            .collect()
    }

    /// The first drop is the stage's own, and then every third one.
    #[test]
    fn a_stages_own_looks_have_one_turn_in_three_in_their_part() {
        let mut r = Rig::new();
        dragon(&mut r);
        let drops = looks_of(&mut r, Section::Drop, 9);
        let own: Vec<usize> = drops.iter().enumerate().filter(|(_, n)| *n == "stage:fire").map(|x| x.0).collect();
        assert_eq!(own, [0, 3, 6], "{drops:?}");
        assert!(looks_of(&mut r, Section::Melodic, 6).iter().all(|n| !n.starts_with("stage:")), "it has none for that part");
    }

    /// Everything Auto lights but the eyes by themselves, and those.
    fn light(r: &Rig) -> (f32, f32) {
        let n = r.d.slots.len() * 2;
        let of = |l: &[Layer]| l.iter().filter(|l| l.active.is_some()).map(|l| l.opacity).fold(0.0, f32::max);
        (of(&r.auto[..n]), of(&r.auto[n..]))
    }

    fn up_to_a_drop(r: &mut Rig, beats_left: f32) {
        (r.part_ahead, r.drop_ahead) = (Some(8.0), Some(32.0));
        r.play(Section::BuildUp, (32.0 - beats_left) as u32);
    }

    /// The build-up peaked on the drop itself, so the drop had nothing left to jump from.
    #[test]
    fn it_goes_dark_just_before_a_drop_and_the_drop_lights_it_at_once() {
        for beats in BeforeDrop::BEATS {
            let mut r = Rig::new();
            (r.s.before_drop, r.s.before_drop_beats) = (BeforeDrop::Dark, beats);
            up_to_a_drop(&mut r, beats as f32 + 1.0);
            r.play_from(Section::BuildUp, 31 - beats, 1);
            let full = light(&r).0;
            assert!(full > 0.5, "{beats}: up all the way to it: {full}");
            r.play_from(Section::BuildUp, 32 - beats, beats);
            assert_eq!(light(&r).0, 0.0, "{beats}");
            (r.part_ahead, r.drop_ahead, r.drop) = (None, None, Some(1.0));
            r.play(Section::Drop, 1);
            assert!(light(&r).0 > full, "{beats}: {} after {full}", light(&r).0);
        }
    }

    /// With eyes on the stage they are what is left, white; without, it is dark.
    #[test]
    fn only_the_eyes_are_left_before_a_drop() {
        for eyes in [true, false] {
            let mut r = Rig::new();
            r.groups = ["Head", "Eyes"].map(String::from).to_vec();
            if eyes {
                r.roles.set("Eyes", Some(crate::roles::StageRole::Eyes));
            }
            up_to_a_drop(&mut r, 1.0);
            assert_eq!(light(&r), (0.0, if eyes { EYES } else { 0.0 }));
            (r.part_ahead, r.drop_ahead) = (None, None);
            r.play(Section::Drop, 1);
            assert_eq!(light(&r).1, 0.0);
        }
    }

    /// Turned back, or lost in the track: the lights don't wait in the dark for it.
    #[test]
    fn a_drop_that_does_not_come_brings_the_lights_back() {
        for what in ["turned back", "lost"] {
            let mut r = Rig::new();
            up_to_a_drop(&mut r, 1.0);
            assert_eq!(light(&r).0, 0.0);
            (r.part_ahead, r.drop_ahead) = if what == "lost" { (None, None) } else { (Some(6.0), Some(24.0)) };
            r.play_from(Section::BuildUp, 31, if what == "lost" { 3 } else { 1 });
            assert!(light(&r).0 > 0.5, "{what}: {}", light(&r).0);
        }
    }

    /// Off, held by hand, or with another track coming in, it plays on; and so
    /// it does before any other part.
    #[test]
    fn it_only_goes_dark_when_it_should() {
        let on = |change: &dyn Fn(&mut Rig)| {
            let mut r = Rig::new();
            up_to_a_drop(&mut r, 3.0);
            change(&mut r);
            r.play_from(Section::BuildUp, 29, 2);
            light(&r).0
        };
        assert_eq!(on(&|_| {}), 0.0);
        assert!(on(&|r| r.s.before_drop = BeforeDrop::Nothing) > 0.5);
        assert!(on(&|r| r.d.hold = true) > 0.5);
        assert!(on(&|r| r.d.mixing(true)) > 0.5);
        assert!(on(&|r| r.drop_ahead = None) > 0.5, "another part is next");
    }

    /// The next track was heard just then, and the lights flashed up a beat before the drop.
    #[test]
    fn a_mix_noticed_in_the_dark_does_not_end_it() {
        let mut r = Rig::new();
        up_to_a_drop(&mut r, 1.0);
        r.d.mixing(true);
        r.play_from(Section::BuildUp, 31, 1);
        assert_eq!(light(&r).0, 0.0);
    }

    /// A last kick in the gap used up the drop's own hit.
    #[test]
    fn a_kick_in_the_gap_is_not_the_drop() {
        let mut r = Rig::new();
        up_to_a_drop(&mut r, 1.0);
        r.d.hit();
        r.play_from(Section::BuildUp, 31, 1);
        assert_eq!(light(&r).0, 0.0);
        (r.part_ahead, r.drop_ahead) = (None, None);
        r.play(Section::Drop, 1);
        assert!(r.d.impact_until > r.beat, "the drop hits");
    }

    /// Every eight bars a long drop swapped its look for one that had nothing to do with it.
    #[test]
    fn a_long_drop_turns_its_look_round_then_recolours_it_then_moves_on() {
        for off in ["drop-chase", "drop-bass-meter", "drop-bounce", "drop-bass-sweep"] {
            let mut r = Rig::new();
            r.s.drops_develop = true;
            r.s.off_looks = playbook::looks_for(Section::Drop).filter(|l| l.id != off && l.id != "drop-flash").map(|l| l.id.to_string()).collect();
            r.play(Section::Pause, 8);
            let mut seen: Vec<(String, u8)> = Vec::new();
            for bar in 0..32 {
                r.play_from(Section::Drop, bar * 4, 4);
                let now = (r.d.look_name.clone(), r.d.turn);
                if seen.last() != Some(&now) {
                    seen.push(now);
                }
                assert!(light(&r).0 > 0.3, "never dark on the way: {}", light(&r).0);
            }
            let first = seen[0].0.clone();
            assert_eq!(seen[1..3], [(first.clone(), 1), (first.clone(), 2)], "{seen:?}");
            assert_ne!(seen[3].0, first, "{seen:?}");
        }
    }

    /// The effect goes on from where it was: only its direction or colour changes.
    #[test]
    fn a_turned_look_keeps_its_place_and_its_layers() {
        let mut r = Rig::new();
        r.s.drops_develop = true;
        r.d.preview = None;
        r.s.off_looks = playbook::looks_for(Section::Drop).filter(|l| l.id != "drop-chase").map(|l| l.id.to_string()).collect();
        r.play(Section::Drop, 28);
        let at = |r: &Rig| {
            let i = r.d.slots.iter().position(|s| s.role == Role::Motion).unwrap();
            let l = &r.auto[i * 2 + r.d.slots[i].cur];
            (l.trigger_beat, l.mirrored)
        };
        let was = at(&r);
        r.play_from(Section::Drop, 28, 8);
        assert_eq!(at(&r), (was.0, !was.1));
        // The next look isn't mirrored for that.
        r.play(Section::Pause, 8);
        r.play(Section::Groove, 8);
        assert!(r.auto.iter().filter(|l| l.active.is_some()).all(|l| !l.mirrored));
    }

    /// One tried by hand, and one of the stage's own, stay in the colours they were given.
    #[test]
    fn the_djs_own_look_is_turned_but_not_recoloured() {
        let mut r = Rig::new();
        dragon(&mut r);
        r.s.drops_develop = true;
        let spine = crate::stage_look::Piece { group: "Spine".into(), effect: "Meteor".into(), ..r.s.stage_looks[0].pieces[0].clone() };
        r.s.stage_looks[0].pieces.push(spine);
        r.play(Section::Pause, 8);
        let mut turns = Vec::new();
        for bar in 0..20 {
            r.play_from(Section::Drop, bar * 4, 4);
            if r.d.look_name == "stage:fire" && !turns.contains(&r.d.turn) {
                turns.push(r.d.turn);
            }
        }
        assert_eq!(turns, [0, 1]);
    }

    fn a_track(r: &mut Rig) -> Vec<(Section, String, usize)> {
        r.d.new_track(4.0);
        [Section::Groove, Section::Melodic, Section::BuildUp, Section::Drop, Section::Melodic, Section::Groove, Section::BuildUp, Section::Drop]
            .into_iter()
            .map(|s| {
                r.play(s, 32);
                (s, r.d.look_name.clone(), r.pal.active)
            })
            .collect()
    }

    /// Looks were shuffled, so nothing in a track had to do with anything else in it.
    #[test]
    fn a_tracks_parts_open_with_its_theme_and_its_colours_come_back() {
        let mut r = Rig::new();
        r.s.track_theme = true;
        let mut themes = Vec::new();
        for _ in 0..12 {
            let t = a_track(&mut r);
            let theme = r.d.theme().unwrap();
            let on = t.iter().filter(|(_, l, _)| playbook::find(l).is_some_and(|l| theme.has(l))).count();
            assert!(on >= 6, "{}: {on} of {}: {t:?}", theme.name(), t.len());
            for (i, j) in [(0, 5), (1, 4), (2, 6), (3, 7)] {
                assert_eq!(t[i].2, t[j].2, "the colours come back: {t:?}");
                assert_ne!(t[i].1, t[j].1, "but not the same look: {t:?}");
            }
            assert_ne!(themes.last(), Some(&theme), "another track, another theme");
            themes.push(theme);
        }
        themes.sort_by_key(|t| t.name());
        themes.dedup();
        assert_eq!(themes.len(), 4, "they all have their turn");
    }

    /// What is switched off stays off, theme or not.
    #[test]
    fn a_theme_never_plays_what_is_switched_off() {
        let mut r = Rig::new();
        r.s.track_theme = true;
        r.s.off_looks = playbook::LOOKS.iter().filter(|l| l.moves().any(|m| matches!(m.effect, "Radar" | "Chase" | "Meteor"))).map(|l| l.id.to_string()).collect();
        r.s.off_palettes = vec!["Fire".into(), "Ice".into()];
        for _ in 0..8 {
            for (_, l, p) in a_track(&mut r) {
                assert!(!r.s.off_looks.contains(&l), "{l}");
                assert!(!r.s.off_palettes.contains(&r.pal.list[p].name));
            }
        }
    }

    /// Shows saved before there were these open with them on.
    #[test]
    fn an_old_show_has_the_new_settings() {
        let s: DirectorSettings = serde_json::from_str("{}").unwrap();
        assert!((s.before_drop, s.before_drop_beats, s.drops_develop, s.track_theme) == (BeforeDrop::Eyes, 2, true, true));
    }

    /// Each group does what it was given; a group without a piece, and the whole stage, stay dark.
    #[test]
    fn a_stages_own_look_plays_each_groups_piece_and_nothing_else() {
        let mut r = Rig::new();
        dragon(&mut r);
        r.play(Section::Pause, 8);
        r.play(Section::Drop, 16);
        assert_eq!(r.d.look_name, "stage:fire");
        let lit: Vec<(Option<&str>, &str)> = r.auto.iter().filter(|l| l.active.is_some() && l.opacity > 0.05).map(|l| (l.target.as_deref(), l.clips[0].as_ref().unwrap().name.as_str())).collect();
        assert_eq!(lit, [(Some("Head"), "Bass bloom"), (Some("Eyes"), "Kick flash")]);
        // Its colours are its own: the second drop doesn't shift them.
        r.drops = 1;
        let paint = |r: &mut Rig| r.auto.iter_mut().find(|l| l.active.is_some() && l.target.as_deref() == Some("Eyes")).and_then(|l| l.clips[0].as_mut()?.generator.paint_mut().map(|p| *p));
        assert_eq!(paint(&mut r), Some(crate::palette::Paint::Slot(3)));
    }

    /// Loading another stage takes them away, and what is showing with them.
    #[test]
    fn a_stages_own_look_goes_when_it_is_off_or_the_stage_has_changed() {
        for change in [|r: &mut Rig| r.s.stage_looks.clear(), |r: &mut Rig| r.s.stage_looks[0].on = false, |r: &mut Rig| r.s.flash_safe = true] {
            let mut r = Rig::new();
            dragon(&mut r);
            r.s.stage_looks[0].pieces[1].effect = "Strobe".into();
            r.play(Section::Pause, 8);
            r.play(Section::Drop, 8);
            assert_eq!(r.d.look_name, "stage:fire");
            change(&mut r);
            r.play(Section::Drop, 1);
            assert!(!r.d.look_name.starts_with("stage:"), "{}", r.d.look_name);
            assert!(looks_of(&mut r, Section::Drop, 6).iter().all(|n| n != "stage:fire"));
        }
        // On a stage without its groups it never has a turn.
        let mut r = Rig::new();
        dragon(&mut r);
        r.groups = vec!["Bar".into()];
        assert!(looks_of(&mut r, Section::Drop, 6).iter().all(|n| n != "stage:fire"));
    }

    /// With every look of Kickline's own off for a part, the stage's own play all of it, and take turns.
    #[test]
    fn a_stages_own_looks_can_be_all_there_is_for_a_part() {
        let mut r = Rig::new();
        dragon(&mut r);
        r.s.stage_looks.push(StageLook::new("roar", "Roar", Section::Drop, &[("Head", "Bass throb", 1, 1.0)]));
        r.s.off_looks = playbook::looks_for(Section::Drop).map(|l| l.id.to_string()).collect();
        let seen = looks_of(&mut r, Section::Drop, 4);
        assert!(seen.iter().all(|n| n.starts_with("stage:")) && seen.windows(2).all(|w| w[0] != w[1]), "{seen:?}");
    }

    /// Tried from the page while it is still being made, whether or not it is on.
    #[test]
    fn a_stages_own_look_can_be_tried_before_it_is_saved() {
        let mut r = Rig::new();
        dragon(&mut r);
        r.play(Section::Groove, 8);
        r.d.draft = Some(StageLook { on: false, ..StageLook::new("new", "New one", Section::Drop, &[("Spine", "Chase", 2, 1.0)]) });
        r.d.preview = Some("stage:new".into());
        r.play(Section::Groove, 4);
        assert_eq!(r.d.look_name, "stage:new");
        assert!(r.d.trying());
    }

    /// Without any, Auto plays just what it did.
    #[test]
    fn a_stage_with_no_looks_of_its_own_plays_what_it_did() {
        let seen = |own: bool| {
            let mut r = Rig::new();
            dragon(&mut r);
            if own {
                r.s.stage_looks.iter_mut().for_each(|l| l.on = false);
            } else {
                r.s.stage_looks.clear();
            }
            [Section::Groove, Section::Drop].map(|s| looks_of(&mut r, s, 5))
        };
        assert_eq!(seen(true), seen(false));
    }

    /// A mix is part of the show: the next track brings a look and colours of
    /// its own, whatever part it is in, and they come in over the beats given
    /// (to the new track's bar line), the old look going out as they do.
    #[test]
    fn the_next_tracks_look_comes_in_over_the_mix() {
        let mut r = Rig::new();
        r.s.palettes = true;
        r.play(Section::Melodic, 24);
        let (old, colours, layers) = (r.d.look_name.clone(), r.pal.active, r.d.slots.iter().map(|s| s.cur).collect::<Vec<_>>());
        r.d.new_track(6.0);
        r.play_from(Section::Melodic, 24, 1);
        assert_ne!(r.d.look_name, old, "the same part, but another track");
        assert_eq!(r.d.why, "the next track");
        assert_ne!(r.pal.active, colours);
        let lit = |r: &Rig, old: bool| (0..r.d.slots.len()).map(|i| r.auto[i * 2 + if old { layers[i] } else { 1 - layers[i] }].opacity).fold(0.0f32, f32::max);
        assert!(lit(&r, true) > 3.0 * lit(&r, false), "a beat in, mostly the old one: {} and {}", lit(&r, true), lit(&r, false));
        r.play_from(Section::Melodic, 25, 2);
        // (The two looks need not be equally bright.)
        assert!((0.4..2.5).contains(&(lit(&r, true) / lit(&r, false))), "half way: {} and {}", lit(&r, true), lit(&r, false));
        r.play_from(Section::Melodic, 27, 4);
        assert_eq!(lit(&r, true), 0.0, "landed");
        let landed = r.d.look_name.clone();
        r.play_from(Section::Melodic, 31, 4);
        assert_eq!(r.d.look_name, landed, "and it stays");
    }

    /// A drop is a drop, mix or not: it hits at once.
    #[test]
    fn a_track_that_comes_in_with_its_drop_hits_at_once() {
        let mut r = Rig::new();
        r.play(Section::Melodic, 24);
        r.d.new_track(6.0);
        r.play(Section::Drop, 1);
        assert!(r.d.slots.iter().all(|s| s.fade >= 1.0), "{:?}", r.d.slots.iter().map(|s| s.fade).collect::<Vec<_>>());
    }

    /// While the next track is coming in, the look isn't changed for having
    /// had its time: the mix brings the next one. And a look held by hand stays.
    #[test]
    fn a_look_waits_for_the_mix() {
        let mut r = Rig::new();
        r.play(Section::Groove, 8);
        let look = r.d.look_name.clone();
        r.d.mixing(true);
        r.play_from(Section::Groove, 8, 160);
        assert_eq!(r.d.look_name, look);
        r.d.hold = true;
        r.d.new_track(6.0);
        r.play_from(Section::Groove, 168, 8);
        assert_eq!(r.d.look_name, look, "held");
        r.d.hold = false;
        r.d.mixing(false);
        r.play_from(Section::Groove, 176, 64);
        assert_ne!(r.d.look_name, look);
    }

    #[test]
    fn a_change_is_a_crossfade() {
        let mut r = Rig::new();
        r.play(Section::Groove, 8);
        // Run until the motion slot swaps its effect, watching both layers.
        let first = r.d.now[2].1.clone();
        let mut both = false;
        for _ in 0..400 {
            r.play(Section::Groove, 1);
            let pair = &r.auto[4..6];
            if pair.iter().all(|l| l.active.is_some() && l.opacity > 0.01) {
                both = true;
                // The two opacities fade in opposite directions (sum stays near the level).
                let sum = pair[0].opacity + pair[1].opacity;
                assert!(sum > 0.1);
            }
            if r.d.now[2].1 != first && both {
                break;
            }
        }
        assert!(both, "never saw both layers lit during a change");
        assert_ne!(r.d.now[2].1, first);
    }

    #[test]
    fn changes_only_on_bar_lines_and_not_too_often() {
        let mut r = Rig::new();
        r.play(Section::Groove, 4);
        let mut last = r.d.now.clone();
        let mut changes = 0;
        for _ in 0..64 {
            r.play(Section::Groove, 1);
            if r.d.now != last {
                changes += 1;
                // Landed on a beat that starts a bar (we step 20 times a beat).
                assert!((r.beat / 4.0).fract() < 0.3 || (r.beat / 4.0).fract() > 0.7, "beat {}", r.beat);
                last = r.d.now.clone();
            }
        }
        // 64 beats = 16 bars, motion every 4, wash every 8, accents every 2.
        assert!((2..=40).contains(&changes), "{changes} changes");
    }

    #[test]
    fn flash_safe_never_strobes() {
        let mut r = Rig::new();
        let mut names = Vec::new();
        for _ in 0..40 {
            names.extend(r.play(Section::Drop, 8));
            names.extend(r.play(Section::BuildUp, 8));
        }
        assert!(!names.iter().any(|n| n == "Strobe"), "{names:?}");
        r.s.flash_safe = false;
        let mut names = Vec::new();
        for _ in 0..60 {
            names.extend(r.play(Section::Drop, 8));
            names.extend(r.play(Section::BuildUp, 8));
        }
        assert!(names.iter().any(|n| n == "Strobe"), "strobe never picked with flash-safe off");
    }

    #[test]
    fn disabled_effects_and_groups_are_left_alone() {
        let mut r = Rig::new();
        r.groups = vec!["Left".into(), "Right".into()];
        r.s.off_groups = vec!["Right".into()];
        r.s.off_effects = vec!["Chase".into(), "Radar".into(), "Meteor".into()];
        let mut names = Vec::new();
        for _ in 0..40 {
            names.extend(r.play(Section::Groove, 8));
            names.extend(r.play(Section::Drop, 8));
        }
        assert!(!names.iter().any(|n| n == "Chase" || n == "Radar" || n == "Meteor"), "{names:?}");
        assert!(!r.auto.iter().any(|l| l.target.as_deref() == Some("Right")));
        assert!(r.auto.iter().any(|l| l.target.as_deref() == Some("Left")));
    }

    /// A group made, or taken away, while Auto plays: its layers are made
    /// anew, and stayed empty until the next look came, bars later.
    #[test]
    fn the_look_stays_on_when_the_groups_change() {
        let mut r = Rig::new();
        r.groups = vec!["Left".into()];
        r.play(Section::Groove, 8);
        let look = r.d.look_name.clone();
        r.groups.push("Right".into());
        r.play_from(Section::Groove, 8, 1);
        assert!(r.auto.iter().any(|l| l.active.is_some() && l.opacity > 0.0), "the lights are dark");
        assert_eq!(r.d.look_name, look);
        assert!(r.auto.iter().any(|l| l.active.is_some() && l.target.as_deref() == Some("Right")));
    }

    #[test]
    fn hold_freezes_the_look() {
        let mut r = Rig::new();
        r.play(Section::Groove, 8);
        r.d.hold = true;
        let frozen = r.d.now.clone();
        let pal = r.pal.active;
        r.play(Section::Drop, 32);
        r.play(Section::Melodic, 32);
        assert_eq!(r.d.now, frozen);
        assert_eq!(r.pal.active, pal);
        r.d.hold = false;
        r.play(Section::Drop, 16);
        assert_ne!(r.d.now, frozen);
    }

    #[test]
    fn steps_back_while_the_user_plays() {
        let mut r = Rig::new();
        r.play(Section::Groove, 16);
        let level = |r: &Rig| r.auto.iter().map(|l| l.opacity).sum::<f32>();
        let before = level(&r);
        r.user = true;
        r.play(Section::Groove, 8);
        let ducked = level(&r);
        assert!(ducked < before * 0.7, "{ducked} vs {before}");
        r.user = false;
        r.play(Section::Groove, 8);
        assert!(level(&r) > ducked * 1.3);
    }

    #[test]
    fn drop_is_brighter_than_a_breakdown_and_the_pause_is_dark() {
        let mut r = Rig::new();
        r.play(Section::Melodic, 16);
        let calm = r.d.energy;
        r.play(Section::Drop, 4);
        let loud = r.d.energy;
        assert!(loud > calm + 0.3, "{calm} {loud}");
        r.play(Section::Pause, 2);
        assert!(r.d.energy < 0.25, "{}", r.d.energy);
        let lit: f32 = r.auto.iter().map(|l| l.opacity).sum();
        assert!(lit < 0.6, "{lit}");
    }

    #[test]
    fn same_seed_same_show() {
        let run = || {
            let mut r = Rig::new();
            let mut v = Vec::new();
            for sec in [Section::Groove, Section::BuildUp, Section::Drop, Section::Melodic, Section::Drop] {
                v.extend(r.play(sec, 16));
            }
            (v, r.pal.active)
        };
        assert_eq!(run(), run());
    }

    /// Auto switched off and on again in the same part of a song left the
    /// lights dark until the next change: the layers were emptied but the
    /// look was still counted as showing, so none was picked.
    #[test]
    fn switched_off_and_on_again_auto_plays_at_once() {
        let mut r = Rig::new();
        r.play(Section::Groove, 4);
        r.s.on = false;
        r.play(Section::Groove, 1);
        r.s.on = true;
        r.play_from(Section::Groove, 5, 1);
        let playing = r.d.slots.iter().filter(|s| s.name != "—").count();
        assert!(playing > 0, "dark after switching Auto back on");
        assert!(r.auto.iter().any(|l| l.active.is_some()));
    }

    #[test]
    fn switching_off_removes_the_layers() {
        let mut r = Rig::new();
        r.play(Section::Groove, 4);
        assert!(!r.auto.is_empty());
        r.s.on = false;
        r.play(Section::Groove, 1);
        assert!(r.auto.is_empty());
        assert!(r.d.now.is_empty());
    }

    #[test]
    fn palette_follows_the_mood() {
        let mut r = Rig::new();
        let mut calm = [0u32; 8];
        let mut wild = [0u32; 8];
        for _ in 0..80 {
            r.play(Section::Melodic, 4);
            calm[r.pal.active] += 1;
            r.play(Section::Drop, 4);
            wild[r.pal.active] += 1;
        }
        let name = |i: usize| r.pal.list[i].name.clone();
        // Warm white and Ocean are calm colours, Police and Fire are not.
        let calm_hits = calm[7] + calm[6];
        let wild_hits = wild[7] + wild[6];
        assert!(calm_hits > wild_hits, "calm {calm:?} wild {wild:?} ({})", name(7));
    }

    #[test]
    fn a_section_never_plays_the_same_look_twice_running() {
        let mut r = Rig::new();
        r.s.flash_safe = false;
        let mut drops = Vec::new();
        let mut grooves = Vec::new();
        for _ in 0..24 {
            r.play(Section::Drop, 8);
            drops.push(r.d.look_name.clone());
            r.play(Section::Groove, 8);
            grooves.push(r.d.look_name.clone());
        }
        for v in [&drops, &grooves] {
            for w in v.windows(2) {
                assert_ne!(w[0], w[1], "{v:?}");
            }
        }
        // Every drop look gets used before any is used again.
        let n = playbook::looks_for(Section::Drop).count();
        for round in drops.chunks(n).take(2) {
            let mut ids = round.to_vec();
            ids.sort();
            ids.dedup();
            assert_eq!(ids.len(), round.len(), "{round:?}");
        }
    }

    #[test]
    fn build_ups_only_get_the_build_up_family_and_speed_up() {
        let mut r = Rig::new();
        r.s.flash_safe = false;
        for _ in 0..12 {
            r.play(Section::Groove, 4);
            r.play(Section::BuildUp, 2);
            assert!(r.d.look_name.starts_with("build-"), "{}", r.d.look_name);
        }
        // A build-up brightens and speeds up as it goes.
        r.play(Section::Groove, 4);
        r.play(Section::BuildUp, 2);
        let early: f32 = r.auto.iter().map(|l| l.opacity).sum();
        let speed_early = r.d.slots.iter().map(|s| s.speed).fold(0.0, f32::max);
        r.play(Section::BuildUp, 28);
        let late: f32 = r.auto.iter().map(|l| l.opacity).sum();
        let speed_late = r.d.slots.iter().map(|s| s.speed).fold(0.0, f32::max);
        assert!(late > early * 1.2, "{early} -> {late}");
        assert!(speed_late > speed_early * 1.5, "{speed_early} -> {speed_late}");
    }

    #[test]
    fn a_drop_lands_with_an_impact_that_eases_off() {
        let mut r = Rig::new();
        r.play(Section::Groove, 16);
        // Step the first bar of the drop and measure the brightest moment against the settled look.
        let mut peak = 0.0f32;
        for b in 0..(4 * 20) {
            self_step(&mut r, Section::Drop, b / 20);
            peak = peak.max(r.auto.iter().map(|l| l.opacity).sum());
        }
        let mut settled = 0.0f32;
        for b in 0..(8 * 20) {
            self_step(&mut r, Section::Drop, 4 + b / 20);
            settled = r.auto.iter().map(|l| l.opacity).sum();
        }
        assert!(peak > settled * 1.15, "impact {peak} vs settled {settled}");
    }

    /// A drop confirmed by the sound (the track's waveform forecast it and the
    /// bass landed) hits again even with the drop look already showing: the
    /// lights were often on "drop" all through the build. One impact at a time.
    #[test]
    fn a_confirmed_hit_fires_the_impact_again_but_never_stacks() {
        let mut r = Rig::new();
        r.play(Section::Groove, 16);
        let total = |r: &Rig| r.auto.iter().map(|l| l.opacity).sum::<f32>();
        // Into the drop: its own impact runs for a bar. A hit in the middle of it changes nothing.
        for b in 0..40 {
            self_step(&mut r, Section::Drop, b / 20);
        }
        let ends = r.d.impact_until;
        r.d.hit();
        self_step(&mut r, Section::Drop, 2);
        assert_eq!(r.d.impact_until, ends, "an impact already running isn't stretched");
        // Long after it has settled, a hit lights it up again for a bar.
        for b in 0..(12 * 20) {
            self_step(&mut r, Section::Drop, 2 + b / 20);
        }
        let settled = total(&r);
        r.d.hit();
        self_step(&mut r, Section::Drop, 14);
        assert!(total(&r) > settled * 1.15, "hit {} vs settled {settled}", total(&r));
        for b in 0..(6 * 20) {
            self_step(&mut r, Section::Drop, 14 + b / 20);
        }
        assert!((total(&r) - settled).abs() < settled * 0.05, "and eases back: {} vs {settled}", total(&r));
        // Nothing to hit in a pause, and a hit asked for then isn't kept for later.
        r.d.hit();
        for b in 0..20 {
            self_step(&mut r, Section::Pause, b / 20);
        }
        let before = r.d.impact_until;
        self_step(&mut r, Section::Groove, 0);
        assert_eq!(r.d.impact_until, before);
    }

    /// From a set on the rig: by ear a part could come and go inside a
    /// second (a drop left for the last beat of a gap, a big hit taken for a
    /// drop), and every one of those picked a fresh look. A groove or a
    /// breakdown now gets its look two beats in, so one that flickers by
    /// changes nothing; the drop it came back to still hits.
    #[test]
    fn a_calm_part_that_flickers_by_does_not_change_the_look() {
        let mut r = Rig::new();
        r.play(Section::Groove, 8);
        r.play(Section::Drop, 16);
        let drop_look = r.d.look_name.clone();
        r.play(Section::Groove, 1);
        assert_eq!(r.d.look_name, drop_look, "a beat of groove");
        self_step(&mut r, Section::Drop, 0);
        assert_eq!(r.d.look_name, drop_look, "and back: the same look");
        assert!(r.d.impact_until > r.beat, "the drop coming back hits");
        // One that stays gets its look two beats in.
        r.play(Section::Drop, 16);
        let drop_look = r.d.look_name.clone();
        r.play(Section::Melodic, 1);
        assert_eq!(r.d.look_name, drop_look);
        for b in 20..60 {
            self_step(&mut r, Section::Melodic, b / 20);
        }
        assert!(r.d.look_name.starts_with("melodic"), "{}", r.d.look_name);
    }

    /// From the same set: the music cut to silence four times in thirteen
    /// seconds, and each time the groove came back with a different look.
    /// Going back to a part left a few beats ago brings its look back:
    /// after a short pause, and after a drop that was given up.
    #[test]
    fn going_back_to_a_part_just_left_brings_its_look_back() {
        let mut r = Rig::new();
        r.play(Section::Groove, 16);
        let groove_look = r.d.look_name.clone();
        r.play(Section::Pause, 2);
        assert!(r.d.look_name.starts_with("pause"), "{}", r.d.look_name);
        self_step(&mut r, Section::Groove, 0);
        assert_eq!(r.d.look_name, groove_look, "at once after the pause");
        r.play(Section::Groove, 16);
        let groove_look = r.d.look_name.clone();
        r.play(Section::Drop, 2);
        assert!(r.d.look_name.starts_with("drop"), "{}", r.d.look_name);
        r.play(Section::Groove, 4);
        assert_eq!(r.d.look_name, groove_look, "after a drop that was given up");
        // Longer away: a look of its own, as before.
        let mut fresh = 0;
        for _ in 0..6 {
            let before = r.d.look_name.clone();
            r.play(Section::Drop, 12);
            r.play(Section::Groove, 12);
            fresh += (r.d.look_name != before) as u32;
        }
        assert!(fresh >= 3, "{fresh} of 6 came back different");
    }

    /// By ear the hit lands the moment the low end does, and the drop's look
    /// a beat or two later: one impact, not a second one when the look arrives.
    #[test]
    fn a_drop_arriving_just_after_its_hit_does_not_hit_twice() {
        let mut r = Rig::new();
        r.play(Section::Groove, 16);
        r.d.hit();
        self_step(&mut r, Section::Groove, 16);
        let ends = r.d.impact_until;
        assert!(ends > r.beat, "the hit started an impact");
        for _ in 0..20 {
            self_step(&mut r, Section::Groove, 17);
        }
        self_step(&mut r, Section::Drop, 0);
        assert_eq!(r.d.impact_until, ends, "the impact that is running goes on to its end");
        // With none running, the drop arriving is its own impact, as before.
        let mut r = Rig::new();
        r.play(Section::Groove, 16);
        self_step(&mut r, Section::Drop, 0);
        assert!(r.d.impact_until > r.beat);
    }

    fn self_step(r: &mut Rig, section: Section, beats_in: u32) {
        r.audio.set(AudioBand::Level, 0.7);
        r.phrase.update(r.beat, None, 4);
        let inp = Input { audio: &r.audio, beat: r.beat, section, beats_in, groups: &r.groups, user_playing: r.user, phrase: r.phrase, steady: r.steady, drops: r.drops, roles: &r.roles, idle: r.idle, part_ahead: None, drop_ahead: None, drop: None, shapes: &r.shapes };
        r.d.step(&r.s, &inp, &mut r.auto, &mut r.pal);
        r.beat += 0.05;
    }

    #[test]
    fn the_pause_is_dark_with_at_most_one_small_element() {
        let mut r = Rig::new();
        for _ in 0..10 {
            r.play(Section::Drop, 8);
            r.play(Section::Pause, 3);
            let lit = r.auto.iter().filter(|l| l.active.is_some() && l.opacity > 0.01).count();
            assert!(lit <= 1, "{lit} layers lit in the pause ({})", r.d.look_name);
            assert!(r.auto.iter().map(|l| l.opacity).sum::<f32>() < 0.2);
        }
    }

    #[test]
    fn without_a_steady_beat_only_beat_free_looks_play() {
        let mut r = Rig::new();
        r.steady = false;
        r.s.flash_safe = false;
        for _ in 0..30 {
            for sec in [Section::Groove, Section::Melodic, Section::Drop] {
                r.play(sec, 8);
                let l = playbook::find(&r.d.look_name).unwrap();
                assert!(!l.needs_beat(), "{} needs the beat", l.id);
            }
            // A section with no beat-free look still plays something rather than going dark.
            r.play(Section::BuildUp, 8);
            assert!(r.auto.iter().any(|l| l.active.is_some() && l.opacity > 0.05));
        }
    }

    /// From a live report: every beat-free groove look was switched off, the
    /// beat went unsure, and Auto changed look 261 times in 7 seconds.
    #[test]
    fn with_only_beat_looks_left_an_unsure_beat_doesnt_make_the_look_flicker() {
        let mut r = Rig::new();
        r.s.off_looks = playbook::looks_for(Section::Groove).filter(|l| !l.needs_beat()).map(|l| l.id.to_string()).collect();
        r.play(Section::Groove, 8);
        r.steady = false;
        let mut names = Vec::new();
        // 20 bars: changes on the 8-bar lines only (two or three), not every frame.
        for _ in 0..(4 * 20) {
            r.play(Section::Groove, 1);
            if names.last() != Some(&r.d.look_name) {
                names.push(r.d.look_name.clone());
            }
        }
        assert!(names.len() <= 4, "look changed {} times in 20 bars: {names:?}", names.len() - 1);
    }

    #[test]
    fn looks_can_be_switched_off_and_every_section_keeps_one() {
        let mut r = Rig::new();
        r.s.off_looks = vec!["drop-flash".into(), "drop-burst".into()];
        let mut seen = std::collections::HashSet::new();
        for _ in 0..40 {
            r.play(Section::Drop, 8);
            r.play(Section::Groove, 8);
            seen.insert(r.d.look_name.clone());
        }
        assert!(!seen.contains("drop-flash") && !seen.contains("drop-burst"));
        // Even with all but one off, that one plays rather than nothing.
        let keep = "groove-sweep";
        r.s.off_looks = playbook::looks_for(Section::Groove).filter(|l| l.id != keep).map(|l| l.id.to_string()).collect();
        r.play(Section::Melodic, 8);
        r.play(Section::Groove, 8);
        assert_eq!(r.d.look_name, keep);
    }

    #[test]
    fn a_long_section_moves_on_at_a_phrase_line() {
        let mut r = Rig::new();
        r.play(Section::Groove, 4);
        let first = r.d.look_name.clone();
        let mut changes = Vec::new();
        let mut last = first.clone();
        for _ in 0..(16 * 4) {
            r.play(Section::Groove, 1);
            if r.d.look_name != last {
                changes.push(r.beat);
                last = r.d.look_name.clone();
            }
        }
        assert!(!changes.is_empty(), "never moved on in 16 bars");
        for c in changes {
            let bar = (c / 4.0).round() as i64;
            assert_eq!(bar % 8, 0, "changed at beat {c}, not on an 8 bar line");
        }
    }

    #[test]
    fn the_second_drop_paints_a_different_colour() {
        let slot_of = |drops: u32| {
            let m = playbook::find("drop-chase").unwrap().motion.unwrap();
            match playbook::generator_for(&m, drops, Section::Drop).unwrap() {
                Generator::Chase { color: Paint::Slot(s), .. } => s,
                g => panic!("{g:?}"),
            }
        };
        assert_ne!(slot_of(1), slot_of(2));
    }

    fn level_of(r: &Rig, group: &str, role: Role) -> f32 {
        let i = r.d.slots.iter().position(|s| s.role == role && s.group.as_deref() == Some(group)).expect("slot");
        let sl = &r.d.slots[i];
        r.auto[i * 2 + sl.cur].opacity
    }

    #[test]
    fn motion_leads_on_the_role_it_was_written_for() {
        use crate::roles::StageRole;
        let mut r = Rig::new();
        r.groups = vec!["Edge".into(), "Panels".into()];
        r.roles.set("Edge", Some(StageRole::Path));
        r.roles.set("Panels", Some(StageRole::Fill));
        r.s.off_looks = crate::playbook::looks_for(Section::Groove).filter(|l| l.id != "groove-meteors").map(|l| l.id.to_string()).collect();
        r.play(Section::Groove, 8);
        assert_eq!(r.d.look_name, "groove-meteors");
        let (edge, panels) = (level_of(&r, "Edge", Role::Motion), level_of(&r, "Panels", Role::Motion));
        assert!(edge > panels * 1.5, "meteors run on the path: {edge} vs {panels}");
        assert!(panels > 0.0, "the panels still play, softly");
    }

    #[test]
    fn without_roles_every_group_plays_the_motion_fully() {
        let mut r = Rig::new();
        r.groups = vec!["A".into(), "B".into()];
        r.s.off_looks = crate::playbook::looks_for(Section::Groove).filter(|l| l.id != "groove-meteors").map(|l| l.id.to_string()).collect();
        r.play(Section::Groove, 8);
        assert_eq!(level_of(&r, "A", Role::Motion), level_of(&r, "B", Role::Motion));
    }

    #[test]
    fn accents_gather_on_the_eyes_when_the_stage_has_them() {
        use crate::roles::StageRole;
        let mut r = Rig::new();
        r.groups = vec!["Eye L".into(), "Eye R".into(), "Face".into()];
        r.roles.set("Eye L", Some(StageRole::Eyes));
        r.roles.set("Eye R", Some(StageRole::Eyes));
        r.play(Section::Groove, 8);
        let global = r.d.slots.iter().position(|s| s.role == Role::Accent && s.group.is_none()).unwrap();
        let global_op = r.auto[global * 2 + r.d.slots[global].cur].opacity;
        assert!(level_of(&r, "Eye L", Role::Accent) > global_op, "eyes get the full accent");
        assert!(r.d.slots.iter().filter(|s| s.role == Role::Accent && s.group.is_some()).count() == 2);
    }

    #[test]
    fn the_right_half_of_a_pair_answers_the_left() {
        use crate::roles::StageRole;
        let mut r = Rig::new();
        r.groups = vec!["L".into(), "R".into()];
        r.roles.set("L", Some(StageRole::Left));
        r.roles.set("R", Some(StageRole::Right));
        r.s.off_looks = crate::playbook::looks_for(Section::Groove).filter(|l| l.id != "groove-sweep").map(|l| l.id.to_string()).collect();
        r.play(Section::Groove, 2);
        let t = |g: &str| {
            let i = r.d.slots.iter().position(|s| s.role == Role::Motion && s.group.as_deref() == Some(g)).unwrap();
            r.auto[i * 2 + r.d.slots[i].cur].trigger_beat
        };
        assert!((t("L") - t("R")).abs() > 1.0, "the right half is half a cycle behind");
        assert!(level_of(&r, "L", Role::Motion) > 0.0 && level_of(&r, "R", Role::Motion) > 0.0);
    }

    fn brightest(r: &Rig) -> f32 {
        r.auto.iter().filter(|l| l.active.is_some()).map(|l| l.opacity).fold(0.0, f32::max)
    }

    #[test]
    fn when_the_music_stops_for_good_the_lights_idle_calmly_instead_of_going_dark() {
        let mut r = Rig::new();
        r.play(Section::Groove, 8);
        r.idle = true;
        r.play(Section::Pause, 12);
        assert_eq!(r.d.look_name, "idle");
        assert!(brightest(&r) > 0.12, "idle is dim but not dark: {}", brightest(&r));
        assert!(brightest(&r) < 0.6, "and calm: {}", brightest(&r));
    }

    #[test]
    fn idle_ends_when_the_music_returns() {
        let mut r = Rig::new();
        r.idle = true;
        r.play(Section::Pause, 8);
        assert_eq!(r.d.look_name, "idle");
        r.idle = false;
        r.play(Section::Groove, 8);
        assert_ne!(r.d.look_name, "idle");
        assert!(brightest(&r) > 0.3);
    }

    #[test]
    fn an_ordinary_pause_is_still_dark() {
        let mut r = Rig::new();
        r.play(Section::Groove, 8);
        r.play(Section::Pause, 8);
        assert_ne!(r.d.look_name, "idle");
        assert!(brightest(&r) < 0.12);
    }

    /// Library files as they are, for what plays between tracks.
    fn library() -> std::sync::MutexGuard<'static, ()> {
        let t = registry::test_turn();
        registry::replace_all(vec![]);
        registry::replace_all([include_str!("../../../effects/aurora.kickfx"), include_str!("../../../effects/fire.kickfx"), include_str!("../../../effects/lightning.kickfx")].iter().map(|x| EffectFile::read(x).unwrap()).collect());
        t
    }

    /// What plays while the music is off for `beats` beats, change by change: (look, beats it lasted).
    fn between(r: &mut Rig, beats: u32) -> Vec<(String, u32)> {
        r.idle = true;
        let mut seen: Vec<(String, u32)> = Vec::new();
        for b in 0..beats {
            r.play_from(Section::Pause, b, 1);
            match seen.last_mut() {
                Some(l) if l.0 == r.d.look_name => l.1 += 1,
                _ => seen.push((r.d.look_name.clone(), 1)),
            }
        }
        seen
    }

    /// A show saved before there was a choice plays what it always did
    /// between tracks: Slow breathe, all the way through.
    #[test]
    fn between_tracks_an_old_show_still_only_breathes() {
        let mut old = serde_json::to_value(DirectorSettings::default()).unwrap();
        old.as_object_mut().unwrap().remove("calm_looks").expect("saved with the show");
        let s: DirectorSettings = serde_json::from_value(old).unwrap();
        let mut r = Rig::new();
        r.s = DirectorSettings { on: true, ..s };
        r.play(Section::Groove, 8);
        assert_eq!(between(&mut r, 600), [("idle".to_string(), 600)]);
        assert_eq!(playing(&r), ["Breathe"]);
    }

    /// With several calm looks on, a long gap doesn't sit on one of them:
    /// they take turns, slowly, and the next gap goes on with the next.
    #[test]
    fn calm_looks_take_turns_slowly_between_tracks() {
        let _t = library();
        let mut r = Rig::new();
        r.s.calm_looks = vec!["idle".into(), "melodic-plasma".into(), "fx:aurora".into()];
        r.play(Section::Groove, 8);
        let seen = between(&mut r, 500);
        let names: Vec<&str> = seen.iter().map(|s| s.0.as_str()).collect();
        assert_eq!(names, ["idle", "melodic-plasma", "fx:aurora", "idle"]);
        assert!(seen[..3].iter().all(|s| s.1.abs_diff(128) <= 1), "32 bars each: {seen:?}");
        r.idle = false;
        r.play(Section::Groove, 8);
        assert!(r.d.look_name.starts_with("groove"), "{}", r.d.look_name);
        assert_eq!(between(&mut r, 100)[0].0, "melodic-plasma");
        // Held, it stays.
        r.d.hold = true;
        assert_eq!(between(&mut r, 400).len(), 1);
    }

    /// Whatever the setting says, nothing that flashes, needs a beat or is
    /// dark without music plays between tracks, and it is never nothing.
    #[test]
    fn only_calm_things_play_between_tracks_and_never_nothing() {
        let _t = library();
        for off in [vec![], vec!["drop-strobe", "groove-sweep", "pause-dark", "melodic-bands", "fx:fire", "fx:lightning", "fx:gone", "rubbish"]] {
            let mut r = Rig::new();
            r.s.flash_safe = false;
            r.s.calm_looks = off.iter().map(|s: &&str| s.to_string()).collect();
            r.play(Section::Groove, 8);
            assert_eq!(between(&mut r, 300), [("idle".to_string(), 300)], "{off:?}");
        }
    }

    /// Switching off the one that is playing moves on at once; one being
    /// tried stays its time.
    #[test]
    fn switching_off_the_calm_look_that_plays_moves_on_at_once() {
        let _t = library();
        let mut r = Rig::new();
        r.s.calm_looks = vec!["melodic-plasma".into(), "fx:aurora".into()];
        r.play(Section::Groove, 8);
        assert_eq!(between(&mut r, 20)[0].0, "melodic-plasma");
        r.s.calm_looks.remove(0);
        assert_eq!(between(&mut r, 20), [("fx:aurora".to_string(), 20)]);
        r.d.preview = Some("idle".into());
        let seen = between(&mut r, 200);
        assert_eq!(seen[0].0, "idle");
        assert!(seen[0].1.abs_diff(128) <= 1 && seen[1].0 == "fx:aurora", "{seen:?}");
    }

    /// Effect files for Auto to use: `(id, role, parts, shapes, strobe)`.
    pub(super) fn files(list: &[(&str, &str, &str, &str, bool)]) -> std::sync::MutexGuard<'static, ()> {
        use crate::fx::file::RIPPLES;
        let t = registry::test_turn();
        registry::replace_all(vec![]); // forget what another test switched off
        registry::replace_all(
            list.iter()
                .map(|(id, role, suits, shapes, strobe)| {
                    let text = RIPPLES
                        .replace("\"ripples\"", &format!("\"{id}\""))
                        .replace("\"Ripples\"", &format!("\"{id}\""))
                        .replace("\"motion\"", &format!("\"{role}\""))
                        .replace("[\"groove\", \"drop\"]", suits)
                        .replace("[\"panel\", \"loop\"]", shapes)
                        .replace("\"strobe\": false", &format!("\"strobe\": {strobe}"));
                    EffectFile::read(&text).unwrap()
                })
                .collect(),
        );
        t
    }
    pub(super) const ANY: &str = "[\"groove\", \"melodic\", \"build-up\", \"drop\"]";
    pub(super) const PANEL: &str = "[\"panel\"]";

    fn set(ticked: &[&str], looks: usize) -> (Rig, Vec<(String, String)>) {
        let mut r = Rig::new();
        r.s.library_effects = ticked.iter().map(|s| s.to_string()).collect();
        let mut motions = Vec::new();
        for i in 0..looks {
            r.play([Section::Groove, Section::Melodic, Section::BuildUp, Section::Drop][i % 4], 12);
            let m = r.d.slots.iter().find(|s| s.role == Role::Motion).unwrap().name.clone();
            motions.push((r.d.look_name.clone(), m));
        }
        (r, motions)
    }

    #[test]
    fn nothing_ticked_changes_nothing() {
        let bare = {
            let _t = files(&[]);
            set(&[], 40).1
        };
        let _t = files(&[("one", "motion", ANY, PANEL, false), ("two", "wash", ANY, PANEL, false)]);
        assert_eq!(set(&[], 40).1, bare);
        // And ticked, the looks are still the same ones: only effects are swapped.
        let looks = |v: &[(String, String)]| v.iter().map(|x| x.0.clone()).collect::<Vec<_>>();
        assert_eq!(looks(&set(&["one", "two"], 40).1), looks(&bare));
    }

    #[test]
    fn ticked_effects_take_every_third_turn_and_share() {
        let _t = files(&[("one", "motion", ANY, PANEL, false), ("two", "motion", ANY, PANEL, false), ("unticked", "motion", ANY, PANEL, false)]);
        let mut r = Rig::new();
        r.s.library_effects = vec!["one".into(), "two".into()];
        // Every change of the motion, as it happens (a part can bring two).
        let mut changes: Vec<String> = Vec::new();
        for i in 0..80 {
            for _ in 0..12 {
                r.play([Section::Groove, Section::Melodic, Section::BuildUp, Section::Drop][i % 4], 1);
                let sl = r.d.slots.iter().find(|s| s.role == Role::Motion).unwrap();
                if changes.last() != Some(&sl.name) {
                    changes.push(sl.name.clone());
                }
            }
        }
        let n = |id: &str| changes.iter().filter(|x| *x == id).count();
        assert!(n("one") >= 5 && n("one").abs_diff(n("two")) <= 2, "{} {}", n("one"), n("two"));
        let share = (n("one") + n("two")) as f32 / changes.len() as f32;
        assert!((0.2..0.5).contains(&share), "{share}");
        assert_eq!(n("unticked"), 0);
    }

    /// The one page of Auto's effects promises that Auto plays what is on.
    /// With every built-in look of a part off and effect files ticked, the
    /// lights showed nothing in that part: a file could only stand in for
    /// part of a look. Now the files play by themselves, taking turns.
    #[test]
    fn with_every_look_of_a_part_off_the_ticked_effect_files_play_by_themselves() {
        let _t = files(&[("one", "motion", ANY, PANEL, false), ("two", "wash", ANY, PANEL, false), ("unticked", "motion", ANY, PANEL, false), ("drops", "motion", "[\"drop\"]", PANEL, false)]);
        let mut r = Rig::new();
        r.s.library_effects = vec!["one".into(), "two".into(), "drops".into()];
        r.s.off_looks = playbook::looks_for(Section::Groove).map(|l| l.id.to_string()).collect();
        let mut looks = Vec::new();
        for _ in 0..6 {
            r.play(Section::Melodic, 8);
            assert!(r.d.look_name.starts_with("melodic"), "the other parts keep their looks: {}", r.d.look_name);
            let seen = r.play(Section::Groove, 16);
            looks.push(r.d.look_name.clone());
            let playing: Vec<&str> = r.d.slots.iter().map(|s| s.name.as_str()).filter(|n| *n != "—").collect();
            assert!(!playing.is_empty(), "the groove is dark");
            assert!(playing.iter().all(|n| ["one", "two"].contains(n)), "{playing:?} (seen {seen:?})");
        }
        assert!(looks.contains(&"fx:one".to_string()) && looks.contains(&"fx:two".to_string()), "they take turns: {looks:?}");
        assert!(looks.windows(2).all(|w| w[0] != w[1]), "{looks:?}");
    }

    /// With nothing at all allowed for a part, the lights idle calmly: they
    /// used to stay on whatever the part before was showing.
    #[test]
    fn with_nothing_allowed_for_a_part_the_lights_idle() {
        let _t = files(&[]);
        let mut r = Rig::new();
        r.s.off_looks = playbook::looks_for(Section::Groove).map(|l| l.id.to_string()).collect();
        r.play(Section::Drop, 8);
        r.play(Section::Groove, 16);
        assert_eq!(r.d.look_name, "idle");
        let playing: Vec<&str> = r.d.slots.iter().map(|s| s.name.as_str()).filter(|n| *n != "—").collect();
        assert_eq!(playing, ["Breathe"]);
        // And the next part has its own looks again.
        r.play(Section::Drop, 8);
        assert!(r.d.look_name.starts_with("drop"), "{}", r.d.look_name);
    }

    /// "Skip this look" on the Play screen: another look of the part, now.
    #[test]
    fn skip_moves_on_to_another_look_at_once() {
        let mut r = Rig::new();
        r.play(Section::Groove, 9);
        let was = r.d.look_name.clone();
        r.d.skip = true;
        r.play(Section::Groove, 1);
        assert!(r.d.look_name.starts_with("groove") && r.d.look_name != was, "{was} -> {}", r.d.look_name);
        assert!(!r.d.skip, "asked once, done once");
        // Not while held: the hold is what the DJ asked for last.
        r.d.hold = true;
        let was = r.d.look_name.clone();
        r.d.skip = true;
        r.play(Section::Groove, 1);
        assert_eq!(r.d.look_name, was);
    }

    /// A recording has to say what changed the look: in the set of 24 December
    /// two bursts of changes could have been the DJ on Skip or the engine, and
    /// nothing in the file told which.
    #[test]
    fn every_change_of_look_says_why_it_came() {
        let mut r = Rig::new();
        r.s.flash_safe = false;
        r.play(Section::Groove, 4);
        assert_eq!((r.d.why, r.d.picked), ("first look", 1));
        r.d.skip = true;
        r.play_from(Section::Groove, 4, 1);
        assert_eq!((r.d.why, r.d.picked), ("skip", 2));
        r.play(Section::Drop, 1);
        assert_eq!((r.d.why, r.d.picked), ("part change", 3));
        r.d.preview = Some("drop-chase".into());
        r.play_from(Section::Drop, 1, 1);
        assert_eq!((r.d.why, r.d.picked), ("asked for by hand", 4));
        r.d.let_go();
        r.s.off_looks.push("drop-chase".into());
        r.play_from(Section::Drop, 2, 1);
        assert_eq!((r.d.why, r.d.picked), ("switched off", 5));
        // Held through a change of part: the look comes when the hold goes.
        r.d.hold = true;
        r.play(Section::Melodic, 8);
        assert_eq!(r.d.picked, 5);
        r.d.hold = false;
        r.play_from(Section::Melodic, 8, 1);
        assert_eq!((r.d.why, r.d.picked), ("hold released", 6));
        // Left alone in one long part, its bars run out.
        r.play_from(Section::Melodic, 9, 64);
        assert_eq!(r.d.why, "its bars were up");
        assert!(r.d.picked > 6);
        // A part left for under two bars and come back to.
        let was = r.d.look_name.clone();
        r.play(Section::Pause, 3);
        assert_eq!(r.d.why, "part change");
        r.play(Section::Melodic, 1);
        assert_eq!((r.d.why, r.d.look_name.clone()), ("back to the part before", was));
        // The music stops for good, and starts again.
        r.idle = true;
        r.play_from(Section::Melodic, 1, 1);
        assert_eq!(r.d.why, "between tracks");
        r.idle = false;
        r.play_from(Section::Melodic, 2, 1);
        assert_eq!(r.d.why, "the music is back");
    }

    /// From the set of 24 December: five looks in 1.3 seconds at 0:19, and
    /// six in 1.8 at 1:30, with nobody touching anything as far as the engine
    /// goes. The track's bars lay half a bar off the count of beats, "a new
    /// bar" came every few frames, and on an eight-bar line a look had had its
    /// time again within a third of a second.
    #[test]
    fn a_look_has_its_time_when_the_bars_lie_half_a_bar_off_the_beat_count() {
        let mut r = Rig::new();
        r.s.genre = Genre::HardDance;
        let (mut last, mut changes) = (String::new(), Vec::new());
        for i in 0..(16 * 4 * 16) {
            let beat = 58.0 + i as f64 / 16.0;
            let hair = if i % 3 == 0 { 1e-9 } else { -1e-9 };
            r.phrase.update(beat, Some((beat - 2.0).rem_euclid(4.0) + hair), 4);
            let inp = Input { audio: &r.audio, beat, section: Section::BuildUp, beats_in: (i / 16) as u32, groups: &r.groups, user_playing: false, phrase: r.phrase, steady: true, drops: 0, roles: &r.roles, idle: false, part_ahead: None, drop_ahead: None, drop: None, shapes: &r.shapes };
            r.d.step(&r.s, &inp, &mut r.auto, &mut r.pal);
            if r.d.look_name != last {
                last = r.d.look_name.clone();
                changes.push(beat);
            }
        }
        assert!(changes.windows(2).all(|w| w[1] - w[0] >= 4.0 * r.s.min_bars() as f64), "looks changed at beats {changes:?}");
    }

    /// The Play screen says how many bars until the look changes: a look
    /// stays its time and then changes on the next eight-bar line.
    #[test]
    fn the_bars_until_the_next_look_are_known() {
        let mut r = Rig::new();
        r.play(Section::Groove, 4);
        let first = r.d.look_name.clone();
        let said = r.d.next_in_bars.expect("a groove moves on");
        assert!((1..=16).contains(&said), "{said}");
        // Played on, the look changes that many bars later, give or take the bar under way.
        let mut bars = 0;
        while r.d.look_name == first && bars < 40 {
            r.play_from(Section::Groove, 4 + bars * 4, 4);
            bars += 1;
        }
        assert!(bars.abs_diff(said) <= 1, "said {said}, took {bars}");
        r.d.hold = true;
        r.play_from(Section::Groove, 200, 1);
        assert_eq!(r.d.next_in_bars, None, "held: it doesn't change");
    }

    /// How far a build-up's climb has got, beat by beat: 0 as it starts, 1 at its top.
    fn climb_of(bars: u32, known: bool) -> Vec<f32> {
        let mut r = Rig::new();
        r.play(Section::Groove, 32);
        if known {
            r.part_ahead = Some(bars as f32);
        }
        (0..bars * 4)
            .map(|b| {
                r.play_from(Section::BuildUp, b, 1);
                r.d.climb
            })
            .collect()
    }

    /// The climb took eight bars whatever the track did: a four-bar build-up
    /// was cut off half way up, and a sixteen-bar one stood at its top for its
    /// whole second half. Where the track's own parts say when the drop comes,
    /// the lights get to the top with it.
    #[test]
    fn a_build_up_peaks_on_the_drop_however_long_it_is() {
        for bars in [2, 4, 8, 16, 32] {
            let c = climb_of(bars, true);
            let (half, end) = (c[c.len() / 2 - 1], *c.last().unwrap());
            assert!(end > 0.97, "{bars} bars: {end:.2} at the last beat");
            assert!((0.35..0.65).contains(&half), "{bars} bars: {half:.2} half way");
            assert!(c.windows(2).all(|w| w[1] >= w[0]), "{bars} bars: it never steps back {c:?}");
        }
    }

    /// By ear nothing says how long the build-up is: eight bars, as before.
    #[test]
    fn a_build_up_by_ear_climbs_for_eight_bars() {
        let c = climb_of(16, false);
        assert!((0.4..0.6).contains(&c[15]) && c[33] > 0.97, "{c:?}");
    }

    /// The place in the track can be confirmed, or lost, in the middle of a
    /// build-up: the lights go on climbing from where they are, with no jump.
    #[test]
    fn a_climb_has_no_jump_when_the_track_is_recognised_half_way() {
        for (then, name) in [(Some(2.0), "found late"), (Some(24.0), "found early in a long one")] {
            let mut r = Rig::new();
            r.play(Section::BuildUp, 16);
            r.part_ahead = then;
            let mut was = r.d.climb;
            for b in 16..23 {
                r.play_from(Section::BuildUp, b, 1);
                assert!((0.0..=0.13).contains(&(r.d.climb - was)), "{name}: {was:.2} to {:.2} in a beat", r.d.climb);
                was = r.d.climb;
            }
        }
    }

    /// The light itself, not only the count: over a sixteen-bar build-up of a
    /// known track it is still getting brighter in the last quarter.
    #[test]
    fn a_long_build_up_is_still_getting_brighter_at_its_end() {
        let mut r = Rig::new();
        r.s.palettes = false;
        r.play(Section::Groove, 32);
        r.part_ahead = Some(16.0);
        r.play_from(Section::BuildUp, 0, 32);
        let half = r.d.energy;
        r.play_from(Section::BuildUp, 32, 31);
        assert!(r.d.energy > half + 0.08, "{half:.2} half way, {:.2} at the end", r.d.energy);
    }

    /// From the sets of 25 December: 14 times a look's time was up exactly one
    /// bar before the part changed (Life Beyond Earth, It Goes Like That,
    /// Awake Me), and the lights changed twice running. The next part was
    /// known all along, from the track's own file: the look waits for it.
    #[test]
    fn a_look_does_not_change_just_before_the_part_does() {
        for (bars_left, waits) in [(1.0, true), (2.1, true), (3.9, true), (6.0, false)] {
            let mut r = Rig::new();
            // A look of its own, up to a bar before its time runs out on a line.
            r.play(Section::Groove, 4);
            while r.d.next_in_bars != Some(1) {
                r.play_from(Section::Groove, 40, 1);
            }
            let look = r.d.look_name.clone();
            // The line is at most a bar away, and the next part `bars_left` after it.
            let to_line = 1.0 - r.phrase.in_bar;
            r.part_ahead = Some(to_line + bars_left);
            r.play_from(Section::Groove, 41, 1);
            assert_eq!(r.d.next_in_bars.is_none(), waits, "{bars_left} bars before the part: it says {:?}", r.d.next_in_bars);
            r.play_from(Section::Groove, 42, 4);
            assert_eq!(r.d.look_name == look, waits, "a part {bars_left} bars after the line");
            if waits {
                r.part_ahead = None;
                r.play(Section::Drop, 1);
                assert_eq!(r.d.why, "part change", "one change, with the part");
            }
        }
    }

    /// From the set recorded at 9:11 on 25 December: five times the colours
    /// changed by themselves in the last bar before a part, which then brought
    /// colours of its own. They wait for it, as the look does.
    #[test]
    fn colours_do_not_change_just_before_the_part_does() {
        for (part_ahead, waits) in [(Some(3.0), true), (Some(20.0), false), (None, false)] {
            let mut r = Rig::new();
            r.s.palettes = true;
            r.play(Section::Groove, 60);
            let was = r.d.last_palette;
            // Their sixteen bars are up now.
            r.d.last_palette = r.beat - 64.0;
            let due = r.d.last_palette;
            r.part_ahead = part_ahead;
            r.play_from(Section::Groove, 60, 8);
            assert_eq!(r.d.last_palette == due, waits, "part in {part_ahead:?} bars (last changed at beat {was})");
        }
    }

    /// "Change every 4 bars" really gave eight: a look only changes on an
    /// eight-bar line, once it has had twice the setting (times the style's
    /// pace). The control shows what comes out of that, for every style.
    #[test]
    fn the_bars_between_looks_said_are_the_bars_they_really_last() {
        for genre in Genre::ALL {
            for change_bars in [1, 4, 5, 6, 8, 11, 16, 32] {
                let mut r = Rig::new();
                r.s.genre = genre;
                r.s.change_bars = change_bars;
                let said = r.s.bars_between_looks();
                let bar = 4;
                let mut at: Vec<u32> = Vec::new();
                let mut last = String::new();
                for b in 0..said * 4 + 8 {
                    r.play_from(Section::Groove, b * bar, bar);
                    if r.d.look_name != last {
                        at.push(b);
                        last = r.d.look_name.clone();
                        // Just changed on its line: the countdown says the same number.
                        if at.len() > 1 {
                            assert!(r.d.next_in_bars.unwrap().abs_diff(said) <= 1, "{genre:?} {change_bars}: {:?} vs {said}", r.d.next_in_bars);
                        }
                    }
                }
                // (The first runs from wherever the part began.)
                let lasted: Vec<u32> = at.windows(2).skip(1).map(|w| w[1] - w[0]).collect();
                assert!(!lasted.is_empty() && lasted.iter().all(|n| *n == said), "{genre:?} at {change_bars}: said {said}, lasted {lasted:?}");
            }
        }
    }

    /// Picking a number of bars: only those the style can really give are
    /// offered, picking one gives it, and picking the one it already is
    /// leaves the saved setting alone.
    #[test]
    fn every_number_of_bars_offered_can_be_had() {
        for genre in Genre::ALL {
            let mut s = DirectorSettings { genre, ..Default::default() };
            let offered = s.bars_offered();
            assert!(offered.len() >= 6 && offered.windows(2).all(|w| w[0] < w[1]), "{genre:?}: {offered:?}");
            for n in &offered {
                s.set_bars_between_looks(*n);
                assert_eq!(s.bars_between_looks(), *n, "{genre:?}");
                assert!((1..=32).contains(&s.change_bars));
            }
            for change_bars in 1..=32 {
                let mut s = DirectorSettings { genre, change_bars, ..Default::default() };
                assert!(offered.contains(&s.bars_between_looks()));
                s.set_bars_between_looks(s.bars_between_looks());
                assert_eq!(s.change_bars, change_bars, "{genre:?}: a saved show keeps its timing");
            }
        }
        // The default, and what it always gave.
        assert_eq!(DirectorSettings::default().bars_between_looks(), 8);
    }

    /// In a drop nothing changes for its first eight bars (sixteen counted at
    /// half time), whatever the setting: the countdown has to know.
    #[test]
    fn the_countdown_in_a_drop_waits_as_long_as_the_drop_does() {
        for genre in [Genre::House, Genre::HipHop] {
            let mut r = Rig::new();
            r.s.genre = genre;
            r.s.change_bars = 2;
            r.play(Section::Drop, 6);
            let first = r.d.look_name.clone();
            let said = r.d.next_in_bars.unwrap();
            let mut bars = 0;
            while r.d.look_name == first && bars < 40 {
                r.play_from(Section::Drop, 6 + bars * 4, 4);
                bars += 1;
            }
            assert!(bars.abs_diff(said) <= 1, "{genre:?}: said {said}, took {bars}");
        }
    }

    /// A look to play more plays twice as often as the others of its part, and
    /// still never twice running.
    #[test]
    fn a_look_to_play_more_plays_twice_as_often() {
        let mut r = Rig::new();
        r.s.flash_safe = false;
        r.s.fav_looks = vec!["groove-sweep".into()];
        let n = playbook::looks_for(Section::Groove).count();
        let mut grooves = Vec::new();
        for _ in 0..(n + 1) * 6 {
            r.play(Section::Drop, 8);
            r.play(Section::Groove, 8);
            grooves.push(r.d.look_name.clone());
        }
        let count = |id: &str| grooves.iter().filter(|g| *g == id).count();
        assert_eq!(count("groove-sweep"), 12, "{grooves:?}");
        assert_eq!(count("groove-meteors"), 6);
        assert!(grooves.windows(2).all(|w| w[0] != w[1]), "{grooves:?}");
    }

    /// The DJ takes the bass out: low, but never dark. Back in: all of it at once.
    #[test]
    fn the_lights_are_low_while_the_bass_is_out_and_hit_when_it_is_back() {
        let mut r = Rig::new();
        r.play(Section::Drop, 24);
        let light = |r: &Rig| r.auto.iter().filter(|l| l.active.is_some()).map(|l| l.opacity).sum::<f32>();
        let before = light(&r);
        r.d.bass_out = 1.0;
        r.play(Section::Drop, 4);
        let low = light(&r);
        assert!(low < before * 0.6 && low > before * 0.1, "{before} to {low}");
        r.d.bass_out = 0.0;
        r.d.hit();
        r.play(Section::Drop, 1);
        assert!(light(&r) > before, "{} after {before}", light(&r));
    }

    /// "2 - is it in the roadmap for user to control this sort of stuff?"
    /// (Fire breath, nine of 24 drop looks in one set.)
    #[test]
    fn a_look_can_be_played_less() {
        let mut r = Rig::new();
        r.s.flash_safe = false;
        r.s.set_often("groove-sweep", Often::Less);
        let n = playbook::looks_for(Section::Groove).count();
        let mut grooves = Vec::new();
        for _ in 0..(2 * n - 1) * 4 {
            r.play(Section::Drop, 8);
            r.play(Section::Groove, 8);
            grooves.push(r.d.look_name.clone());
        }
        let count = |id: &str| grooves.iter().filter(|g| *g == id).count();
        assert_eq!((count("groove-sweep"), count("groove-meteors")), (4, 8), "{grooves:?}");
        assert!(grooves.windows(2).all(|w| w[0] != w[1]), "{grooves:?}");
        r.s.set_often("groove-sweep", Often::More);
        assert_eq!((r.s.often("groove-sweep"), r.s.less_looks.len()), (Often::More, 0));
        r.s.set_often("groove-sweep", Often::Normal);
        assert!(r.s.fav_looks.is_empty());
    }

    /// The same for one of the stage's own, which may be the only one its part
    /// has: less is every sixth drop, more is every other one.
    #[test]
    fn a_stages_own_look_can_be_played_less_and_more() {
        for (often, at) in [(Often::Less, vec![0, 6]), (Often::Normal, vec![0, 3, 6]), (Often::More, vec![0, 2, 4, 6, 8])] {
            let mut r = Rig::new();
            dragon(&mut r);
            r.s.stage_looks[0].set_often(often);
            let drops = looks_of(&mut r, Section::Drop, 9);
            let own: Vec<usize> = drops.iter().enumerate().filter(|(_, n)| *n == "stage:fire").map(|x| x.0).collect();
            assert_eq!(own, at, "{often:?}");
        }
    }

    /// Fire breath opened the biggest drop of Mozart and of Fight For Something.
    #[test]
    fn a_drop_look_plays_in_the_drops_it_is_for() {
        let mut r = Rig::new();
        dragon(&mut r);
        r.s.stage_looks[0].drops = Drops::NotBiggest;
        r.s.set_drops(playbook::find("drop-ring").unwrap(), Drops::NotBiggest);
        r.s.set_drops(playbook::find("drop-chase").unwrap(), Drops::OnlyBiggest);
        let mut seen = |size: Option<f32>| -> Vec<String> {
            (0..24)
                .map(|_| {
                    r.play(Section::Pause, 8);
                    r.drop = size;
                    r.play(Section::Drop, 8);
                    r.drop = None;
                    r.d.look_name.clone()
                })
                .collect()
        };
        let (small, big, by_ear) = (seen(Some(0.4)), seen(Some(1.0)), seen(None));
        let has = |l: &[String], id: &str| l.iter().any(|x| x == id);
        assert!(has(&small, "stage:fire") && has(&small, "drop-ring") && !has(&small, "drop-chase"), "{small:?}");
        assert!(!has(&big, "stage:fire") && !has(&big, "drop-ring") && has(&big, "drop-chase"), "{big:?}");
        assert!(["stage:fire", "drop-ring", "drop-chase", "drop-strobe"].iter().all(|id| has(&by_ear, id)), "by ear any drop has any of them: {by_ear:?}");
        // Back to Kickline's own pick: nothing is kept of it.
        r.s.set_drops(playbook::find("drop-ring").unwrap(), Drops::OnlyBiggest);
        assert_eq!(r.s.drop_looks.len(), 1);
    }

    /// Nothing left on for the biggest drop: it has what there is, and is never dark.
    #[test]
    fn a_drop_no_look_is_for_has_any_that_is_on() {
        let mut r = Rig::new();
        r.s.flash_safe = false;
        r.s.off_looks = playbook::looks_for(Section::Drop).filter(|l| l.strongest()).map(|l| l.id.to_string()).collect();
        let seen = drops_of(&mut r, &[0.4, 1.0, 1.0]);
        assert!(seen.iter().all(|x| !x.0.strongest() && x.1 > 0.0));
        // The same when only the stage's own are on.
        dragon(&mut r);
        r.s.stage_looks[0].drops = Drops::NotBiggest;
        r.s.off_looks = playbook::looks_for(Section::Drop).map(|l| l.id.to_string()).collect();
        r.play(Section::Pause, 8);
        r.drop = Some(1.0);
        r.play(Section::Drop, 8);
        assert_eq!(r.d.look_name, "stage:fire");
    }

    /// A show from before these settings opens, its stars as "More"; and one without them is saved as it was.
    #[test]
    fn a_show_from_before_keeps_its_stars() {
        let s: DirectorSettings = serde_json::from_str(r#"{"fav_looks":["drop-ring"],"stage_looks":[{"id":"fire","name":"Fire breath","section":"Drop","fav":true,"pieces":[]}]}"#).unwrap();
        assert_eq!((s.often("drop-ring"), s.stage_looks[0].often(), s.stage_looks[0].drops), (Often::More, Often::More, Drops::Any));
        let text = serde_json::to_string(&s).unwrap();
        assert!(!["less", "drop_looks", "\"drops\""].iter().any(|w| text.contains(w)), "{text}");
    }

    fn playing(r: &Rig) -> Vec<String> {
        r.d.slots.iter().map(|s| s.name.clone()).filter(|n| n != "—").collect()
    }

    /// "Try it on the lights now" with a look that is switched off: Auto took
    /// it away again on the very next frame, so the DJ saw a flicker and no
    /// more. What is tried stays until the next change Auto would make anyway.
    #[test]
    fn a_tried_look_stays_until_the_next_change_even_when_it_is_switched_off() {
        let mut r = Rig::new();
        r.s.off_looks = vec!["groove-radar".into(), "drop-chase".into()];
        r.play(Section::Groove, 12);
        r.d.preview = Some("groove-radar".into());
        // From bar 3 its eight bars are up at bar 11, and the next eight-bar line is bar 16.
        r.play_from(Section::Groove, 12, 50);
        assert_eq!(r.d.look_name, "groove-radar", "until its normal time is up");
        r.play_from(Section::Groove, 62, 4);
        assert!(r.d.look_name.starts_with("groove") && r.d.look_name != "groove-radar", "{}", r.d.look_name);
        // One for another part, tried in this one: until the part changes.
        r.d.preview = Some("drop-chase".into());
        r.play_from(Section::Groove, 66, 8);
        assert_eq!(r.d.look_name, "drop-chase");
        r.play(Section::Melodic, 4);
        assert!(r.d.look_name.starts_with("melodic"), "{}", r.d.look_name);
    }

    /// Flash-safe is a promise to the people in the room: trying a strobe
    /// doesn't get round it, and switching it on ends a strobe being tried.
    #[test]
    fn a_strobe_cannot_be_tried_while_flash_safe_is_on() {
        let _t = files(&[("flash", "motion", ANY, PANEL, true)]);
        let mut r = Rig::new();
        r.play(Section::Drop, 6);
        let was = r.d.look_name.clone();
        for id in ["drop-strobe", "fx:flash"] {
            r.d.preview = Some(id.into());
            let seen = r.play_from(Section::Drop, 6, 1);
            assert_eq!(r.d.look_name, was);
            assert!(!seen.iter().any(|n| n == "Strobe" || n == "flash"), "{seen:?}");
        }
        r.s.flash_safe = false;
        for id in ["drop-strobe", "fx:flash"] {
            r.d.preview = Some(id.into());
            r.play_from(Section::Drop, 7, 2);
            assert_eq!(r.d.look_name, id);
            r.s.flash_safe = true;
            r.play_from(Section::Drop, 9, 1);
            assert_ne!(r.d.look_name, id);
            r.s.flash_safe = false;
        }
        // A look of the stage's own with a strobe in it, held too: it went on
        // until its bars were up. (Found by `mixed`, 30 December 2026.)
        dragon(&mut r);
        r.s.stage_looks[0].pieces[1].effect = "Strobe".into();
        for hold in [false, true] {
            (r.s.flash_safe, r.d.hold) = (false, hold);
            r.d.preview = Some("stage:fire".into());
            r.play_from(Section::Drop, 7, 2);
            assert_eq!(r.d.look_name, "stage:fire");
            r.s.flash_safe = true;
            r.play_from(Section::Drop, 9, 1);
            assert_ne!(r.d.look_name, "stage:fire", "held {hold}");
        }
    }

    /// The strobe that Flash-safe ends doesn't go on while it fades out: up to
    /// two beats of it, eight between tracks, and in a mix as long as the mix.
    #[test]
    fn a_strobe_is_gone_the_moment_flash_safe_is_pressed() {
        let _t = files(&[]);
        let strobing = |r: &Rig| r.auto.iter().filter(|l| l.active.is_some() && l.opacity > 0.0 && l.clips[0].as_ref().is_some_and(|c| c.name == "Strobe")).count();
        for (what, then) in [("playing", None), ("fading out in a mix", Some(32.0)), ("between tracks", None)] {
            let mut r = Rig::new();
            r.s.flash_safe = false;
            r.idle = what == "between tracks";
            r.play(Section::Groove, 8);
            r.d.preview = Some("drop-strobe".into());
            r.play_from(Section::Groove, 8, 2);
            if let Some(beats) = then {
                r.d.new_track(beats);
                r.play_from(Section::Groove, 10, 4);
            }
            assert!(strobing(&r) > 0, "{what}");
            r.s.flash_safe = true;
            r.step(Section::Groove, 14);
            assert_eq!(strobing(&r), 0, "{what}");
            // What comes in its place is there at once, not after a fade.
            r.play_from(Section::Groove, 14, 1);
            let lit = r.auto.iter().filter(|l| l.active.is_some()).map(|l| l.opacity).fold(0.0, f32::max);
            assert!(lit > 0.15, "{what}: {lit}");
        }
    }

    /// Tried by hand, one of the stage's own whose groups are then taken away
    /// lit nothing any more, and stayed until its bars were up.
    #[test]
    fn a_stages_own_look_being_tried_gives_way_when_there_is_nothing_left_of_it() {
        let mut r = Rig::new();
        dragon(&mut r);
        r.play(Section::Drop, 6);
        r.d.preview = Some("stage:fire".into());
        r.play_from(Section::Drop, 6, 2);
        assert_eq!(r.d.look_name, "stage:fire");
        r.groups.retain(|g| g != "Eyes");
        r.play_from(Section::Drop, 8, 1);
        assert_eq!(r.d.look_name, "stage:fire", "the head is still there");
        r.groups = vec!["Bar".into()];
        r.play_from(Section::Drop, 9, 1);
        assert_ne!(r.d.look_name, "stage:fire");
        assert!(r.auto.iter().any(|l| l.active.is_some()));
    }

    /// The same button for an effect file: it plays by itself, ticked or not,
    /// and also when it was written for shapes this stage doesn't have.
    #[test]
    fn a_tried_effect_file_plays_by_itself_until_the_next_change() {
        let _t = files(&[("one", "motion", ANY, PANEL, false), ("ticked", "wash", ANY, PANEL, false)]);
        let mut r = Rig::new();
        r.s.library_effects = vec!["ticked".into()];
        r.play(Section::Groove, 12);
        r.d.preview = Some("fx:one".into());
        r.play_from(Section::Groove, 12, 50);
        assert_eq!((r.d.look_name.as_str(), playing(&r)), ("fx:one", vec!["one".to_string()]));
        r.play_from(Section::Groove, 62, 4);
        assert!(r.d.look_name.starts_with("groove"), "{}", r.d.look_name);
        r.groups = vec!["dot".into()];
        r.shapes = vec![("dot".into(), crate::shape::Shape::Spot)];
        r.play(Section::Groove, 4);
        r.d.preview = Some("fx:one".into());
        r.play_from(Section::Groove, 4, 2);
        assert_eq!(playing(&r), ["one"]);
        // One that isn't there changes nothing.
        r.d.preview = Some("fx:gone".into());
        r.play_from(Section::Groove, 6, 1);
        assert_eq!(playing(&r), ["one"]);
    }

    /// "Never use" on something being tried: it goes at once, like any other.
    #[test]
    fn a_tried_look_can_be_let_go() {
        let mut r = Rig::new();
        r.s.off_looks = vec!["groove-radar".into()];
        r.play(Section::Groove, 12);
        r.d.preview = Some("groove-radar".into());
        r.play_from(Section::Groove, 12, 2);
        r.d.let_go();
        r.play_from(Section::Groove, 14, 1);
        assert_ne!(r.d.look_name, "groove-radar");
    }

    /// A short pause in a part where an effect file plays by itself: coming
    /// back brought "its look" back, which has nothing of its own, and the
    /// lights stayed dark until the next change.
    #[test]
    fn after_a_short_pause_the_effect_file_that_played_by_itself_is_back() {
        let _t = files(&[("one", "motion", ANY, PANEL, false), ("two", "motion", ANY, PANEL, false)]);
        let mut r = Rig::new();
        r.s.library_effects = vec!["one".into(), "two".into()];
        r.s.off_looks = playbook::looks_for(Section::Groove).map(|l| l.id.to_string()).collect();
        r.play(Section::Groove, 16);
        let was = (r.d.look_name.clone(), playing(&r));
        assert!(was.0.starts_with("fx:"));
        r.play(Section::Pause, 2);
        r.play(Section::Groove, 2);
        assert_eq!((r.d.look_name.clone(), playing(&r)), was);
    }

    #[test]
    fn an_effect_file_only_plays_where_it_suits() {
        let _t = files(&[("groove", "motion", "[\"groove\"]", PANEL, false), ("flash", "motion", ANY, PANEL, true), ("accent", "accent", ANY, PANEL, false), ("off", "motion", ANY, PANEL, false)]);
        registry::switch_off("off", "x");
        let (_, m) = set(&["groove", "flash", "accent", "off", "not here"], 80);
        assert!(m.iter().any(|x| x.1 == "groove"));
        for (look, name) in &m {
            assert!(name != "groove" || look.starts_with("groove"), "{look}");
            assert!(!["flash", "accent", "off"].contains(&name.as_str()), "{name}");
        }
        // On a group of the wrong shape: never.
        let mut r = Rig::new();
        r.s.library_effects = vec!["groove".into()];
        r.groups = vec!["dot".into(), "wall".into()];
        r.shapes = vec![("dot".into(), crate::shape::Shape::Spot), ("wall".into(), crate::shape::Shape::Panel)];
        let mut wall = 0;
        for _ in 0..12 {
            r.play(Section::Groove, 12);
            let on = |g: &str| r.d.slots.iter().any(|s| s.group.as_deref() == Some(g) && s.name == "groove");
            assert!(!on("dot"));
            wall += on("wall") as u32;
            r.play(Section::Drop, 12);
        }
        assert!(wall > 1);
    }

    #[test]
    fn going_back_brings_the_same_effect_file_back() {
        let _t = files(&[("one", "motion", ANY, PANEL, false), ("two", "motion", ANY, PANEL, false)]);
        let mut r = Rig::new();
        r.s.library_effects = vec!["one".into(), "two".into()];
        let motion = |r: &Rig| r.d.slots.iter().find(|s| s.role == Role::Motion).unwrap().name.clone();
        let mut seen = 0;
        for _ in 0..12 {
            r.play(Section::Groove, 12);
            let had = (r.d.look_name.clone(), motion(&r));
            r.play(Section::Drop, 2);
            r.play(Section::Groove, 4);
            assert_eq!((r.d.look_name.clone(), motion(&r)), had);
            seen += ["one", "two"].contains(&had.1.as_str()) as u32;
            r.play(Section::Melodic, 12);
        }
        assert!(seen > 0);
    }

    #[test]
    fn one_taken_away_while_it_plays_makes_room() {
        let _t = files(&[("one", "motion", ANY, PANEL, false)]);
        let mut r = Rig::new();
        r.s.library_effects = vec!["one".into()];
        let motion = |r: &Rig| r.d.slots.iter().find(|s| s.role == Role::Motion).unwrap().name.clone();
        let mut i = 0;
        while { r.play([Section::Groove, Section::Drop][i % 2], 12); motion(&r) != "one" } {
            i += 1;
            assert!(i < 30);
        }
        registry::switch_off("one", "x");
        r.play([Section::Groove, Section::Drop][i % 2], 1);
        assert_ne!(motion(&r), "one");
    }

    #[test]
    fn an_effect_file_runs_smoothly_through_a_build_up_and_flash_safe_caps_it() {
        let _t = files(&[("one", "motion", ANY, PANEL, false)]);
        for flash_safe in [true, false] {
            let mut r = Rig::new();
            r.s.flash_safe = flash_safe;
            r.s.library_effects = vec!["one".into()];
            let (mut fastest, mut builds) = (0.0f32, 0);
            for _ in 0..12 {
                r.play(Section::Groove, 12);
                let mut was: Option<(f64, f64, usize, f64)> = None;
                for b in 0..32 {
                    r.play_from(Section::BuildUp, b, 1);
                    let si = r.d.slots.iter().position(|s| s.role == Role::Motion).unwrap();
                    let at = si * 2 + r.d.slots[si].cur;
                    let Some(Generator::Library(c)) = r.auto[at].clips[0].as_ref().map(|c| &c.generator) else {
                        was = None;
                        continue;
                    };
                    builds += 1;
                    fastest = fastest.max(c.rate);
                    let phase = (r.beat - r.auto[at].trigger_beat) * c.rate as f64;
                    if let Some((p, b, _, rate)) = was.filter(|w| w.2 == at) {
                        let went = phase - p;
                        // It only ever gets faster, so never less than at the last look.
                        assert!(went >= (r.beat - b) * rate * 0.99 && (!flash_safe || went <= (r.beat - b) * 1.01), "{went} in {} beats", r.beat - b);
                    }
                    was = Some((phase, r.beat, at, c.rate as f64));
                }
            }
            assert!(builds > 20, "{builds}");
            assert_eq!(fastest > 1.0, !flash_safe, "{fastest}");
        }
    }

    /// What flashes over all its lights keeps to the beat; what runs along
    /// them goes on getting faster, and so does all of it without Flash-safe.
    #[test]
    fn with_flash_safe_a_build_up_never_pulses_more_than_once_a_beat() {
        let _t = files(&[]);
        for flash_safe in [true, false] {
            let mut r = Rig::new();
            r.s.flash_safe = flash_safe;
            r.play(Section::Groove, 8);
            r.play_from(Section::BuildUp, 0, 34);
            let (mut pulses, mut checks, mut runs) = (0.0f32, 0.0f32, 0.0f32);
            for id in ["build-chase", "build-burst", "build-checker"] {
                r.d.preview = Some(id.into());
                r.play_from(Section::BuildUp, 34, 2);
                for g in r.auto.iter().filter(|l| l.active.is_some()).filter_map(|l| l.clip()).map(|c| &c.generator) {
                    match g {
                        Generator::BeatPulse { per_beat, .. } | Generator::Burst { per_beat, .. } => pulses = pulses.max(*per_beat),
                        Generator::Checker { beats, .. } => checks = checks.max(0.5 / beats),
                        Generator::Chase { beats_per_cycle, .. } => runs = runs.max(1.0 / beats_per_cycle),
                        _ => {}
                    }
                }
            }
            assert!(runs > 1.1, "the runners get faster: {runs}");
            if flash_safe {
                assert!((0.99..=1.001).contains(&pulses) && (0.99..=1.001).contains(&checks), "{pulses} {checks}");
            } else {
                assert!(pulses > 2.0 && checks > 1.1, "{pulses} {checks}");
            }
        }
    }

    #[test]
    fn a_look_shown_by_hand_is_shown_as_written() {
        let _t = files(&[("one", "motion", ANY, PANEL, false)]);
        let mut r = Rig::new();
        r.s.library_effects = vec!["one".into()];
        r.play(Section::Groove, 12);
        for l in playbook::looks_for(Section::Groove).filter(|l| l.motion.is_some()).take(6) {
            r.d.preview = Some(l.id.into());
            r.play(Section::Groove, 1);
            assert!(r.d.slots.iter().all(|s| s.name != "one"), "{}", l.id);
        }
    }

    #[test]
    fn auto_gives_each_group_effects_that_read_on_its_shape() {
        use crate::shape::{suits, Shape};
        let strip = |name: &str| crate::scenes::bank().iter().find(|s| s.name == name).is_some_and(|s| s.generator.is_strip());
        let motion_on = |r: &Rig, g: &str| r.d.slots.iter().find(|s| s.role == Role::Motion && s.group.as_deref() == Some(g)).map(|s| s.name.clone()).unwrap();
        let mut r = Rig::new();
        r.groups = vec!["triangle".into(), "dot".into(), "rest".into()];
        r.shapes = vec![("triangle".into(), Shape::Loop), ("dot".into(), Shape::Spot), ("rest".into(), Shape::Mixed)];
        let (mut swapped, mut looks) = (0, 0);
        for _ in 0..30 {
            r.play(Section::Groove, 8);
            r.play(Section::Melodic, 8);
            let look = playbook::find(&r.d.look_name).unwrap();
            let Some(written) = look.motion.map(|m| m.effect) else { continue };
            looks += 1;
            let tri = motion_on(&r, "triangle");
            assert!(suits(&tri, strip(&tri), Shape::Loop), "{} on a loop in {}", tri, look.id);
            let dot = motion_on(&r, "dot");
            assert!(suits(&dot, strip(&dot), Shape::Spot), "{} on a spot in {}", dot, look.id);
            // A mixed group plays the look as written.
            assert_eq!(motion_on(&r, "rest"), written);
            if tri != written {
                swapped += 1;
            }
        }
        assert!(looks > 5 && swapped > 0, "{looks} looks, {swapped} swapped");
    }

    /// The looks and the light of a track's drops, one after another.
    fn drops_of(r: &mut Rig, sizes: &[f32]) -> Vec<(&'static Look, f32)> {
        sizes
            .iter()
            .map(|size| {
                r.play(Section::Pause, 8);
                r.drop = Some(*size);
                r.play(Section::Drop, 24);
                let lit = r.auto.iter().map(|l| l.opacity).sum::<f32>();
                r.drop = None;
                (r.d.look.unwrap(), lit)
            })
            .collect()
    }

    /// Every drop had the same chance of the strobe and the same light: the
    /// last one of a track was no bigger than its first.
    #[test]
    fn the_biggest_drop_has_the_strongest_looks_and_the_most_light() {
        let mut r = Rig::new();
        r.s.flash_safe = false;
        for _ in 0..4 {
            let seen = drops_of(&mut r, &[0.4, 0.8, 1.0]);
            let strong: Vec<bool> = seen.iter().map(|x| x.0.strongest()).collect();
            assert_eq!(strong, [false, false, true], "{:?}", seen.iter().map(|x| x.0.id).collect::<Vec<_>>());
            assert!(seen[0].1 < seen[1].1 && seen[1].1 < seen[2].1, "{:?}", seen.iter().map(|x| x.1).collect::<Vec<_>>());
        }
    }

    /// The groups an effect wasn't written for: hardly lit in a small drop, all of them in the biggest.
    #[test]
    fn the_whole_rig_leads_in_the_biggest_drop_only() {
        let support = |size: Option<f32>| {
            let mut r = Rig::new();
            r.groups = vec!["Spine".into(), "Belly".into()];
            r.roles.set("Spine", Some(crate::roles::StageRole::Path));
            r.roles.set("Belly", Some(crate::roles::StageRole::Fill));
            r.s.off_looks = playbook::LOOKS.iter().filter(|l| l.id != "drop-chase").map(|l| l.id.to_string()).collect();
            r.drop = size;
            r.play(Section::Drop, 24);
            let of = |g: &str| r.auto.iter().filter(|l| l.target.as_deref() == Some(g)).map(|l| l.opacity).fold(0.0, f32::max);
            of("Belly") / of("Spine")
        };
        assert!((support(None) - 0.4).abs() < 0.01, "as it was, where the drop isn't known");
        assert!(support(Some(0.4)) < 0.2 && support(Some(1.0)) > 0.99);
    }

    /// With only a few looks left on, no drop goes without one, and none is kept back.
    #[test]
    fn a_short_list_of_drop_looks_is_every_drops() {
        let mut r = Rig::new();
        r.s.flash_safe = false;
        r.s.off_looks = playbook::looks_for(Section::Drop).map(|l| l.id).filter(|id| !["drop-strobe", "drop-chase"].contains(id)).map(String::from).collect();
        let seen: Vec<&str> = drops_of(&mut r, &[0.4, 0.8, 1.0, 0.4, 0.8, 1.0]).iter().map(|x| x.0.id).collect();
        assert!(seen.windows(2).all(|w| w[0] != w[1]), "{seen:?}");
    }
}
