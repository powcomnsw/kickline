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

use crate::fx::{registry, EffectFile};
use crate::generator::Generator;
use crate::audio::AudioBands;
use crate::composition::Layer;
use crate::choreography::{self, Theme};
use crate::palette::Palettes;
use crate::scenes::Role;
use crate::playbook::{self, Look};
use crate::sections::Section;
use crate::stage_look::{self, StageLook};

mod energy;
mod landing;
mod order;
mod pick;
mod rules;
mod settings;
mod slots;
mod stand;
mod track;
mod turns;
mod why;

use energy::Energy;
use landing::Landing;
use pick::{Dice, Picks, Wanted};
use slots::{Light, Slots};
use stand::{Music, Stand};
use track::{Track, COLOURS_BEATS};
use turns::{may_file, may_own, FileTurns, StageTurns};
use why::Why;
pub use order::OwnOrder;
use order::Turn;
pub use rules::{ByGroup, GroupRules, There};
pub use settings::{AutoMix, DirectorSettings, Genre};

/// Between tracks, how long one calm look stays before the next has its turn:
/// 32 bars at the tempo that was playing, about a minute.
pub const CALM_BEATS: f64 = 128.0;
/// Beats one calm look takes to melt into the next.
const CALM_FADE_BEATS: f32 = 8.0;

/// Looks change on a line this many bars apart.
const LINE_BARS: u32 = 8;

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

/// Bars before the song's next part in which a look whose time is up waits
/// for it. (In the sets of 25 December the needless changes came one and two
/// bars before the part, a look's worth of four being the least worth seeing.)
const PART_SOON_BARS: f32 = 4.0;

/// Beats a groove or a breakdown lasts before its look shows.
const CALM_SETTLE_BEATS: u32 = 2;
/// Beats within which going back to the part before brings its look back
/// (a drop given up is back in four; two bars away is a part of its own).
const BACK_BEATS: f64 = 5.0;

/// The part last left.
#[derive(Clone, Debug)]
struct Left {
    part: Section,
    /// The look it had, or the effect file or the stage's own look, by name, that played by itself.
    look: &'static Look,
    by_itself: Option<String>,
    /// The beat it was left on.
    at: f64,
}

/// One frame, as all the steps of it see it.
struct Moment {
    beat: f64,
    /// Beats since the last one.
    dbeat: f32,
    /// The music's part has just changed.
    new_part: bool,
    /// A bar begins.
    new_bar: bool,
    /// A drop's own hit was heard.
    hit: bool,
}

/// What is showing may not stay.
#[derive(Clone, Copy, PartialEq)]
enum Stale {
    /// It needs a beat, and the beat is unsure.
    Beat,
    /// It was switched off.
    Off,
    /// It strobes, or it isn't there any more: not even what is tried by hand stays.
    Gone,
}

/// A change of look that is due.
struct Due {
    why: Why,
    /// The part's own look: it has had none yet.
    part: bool,
    skip: bool,
    /// Another track took over: the beats its look has to come in.
    over: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct Director {
    dice: Dice,
    last_beat: f64,
    energy: Energy,
    landing: Landing,
    last_section: Option<Section>,
    slots: Slots,
    /// Who decides what shows: Auto, or the DJ.
    stand: Stand,
    /// What Auto is showing: (what it is, effect name).
    pub now: Vec<(String, String)>,
    pub palette_name: String,
    picks: Picks,
    track: Track,
    look: Option<&'static Look>,
    /// The part the look that is showing was picked for.
    shown: Option<Section>,
    left: Option<Left>,
    /// Bars since the look was picked.
    bars_in_look: u32,
    /// How far out the DJ has the bass (set by the composition).
    pub bass_out: f32,
    /// How often the look has been changed without another taking its place.
    turn: u8,
    /// The next track took over: the beats its look has to come in (`new_track`).
    new_track: Option<f32>,
    mixing: bool,
    /// What is showing, as the engine calls it.
    pub look_name: String,
    /// Why that came on.
    why: Option<Why>,
    /// Looks put on so far, the same one again included.
    pub picked: u32,
    /// The part changed while the look was held.
    held_over: bool,
    /// Play this now: a look's id, or "fx:<id>" for an effect file (a button asks for it).
    pub preview: Option<String>,
    /// Move on to another look of this part now (asked once, done once).
    pub skip: bool,
    /// Bars until the look changes by itself, while that is known.
    pub next_in_bars: Option<u32>,
    /// In a drop that goes by the DJ's own order: another look has the next turn.
    another_next: bool,
    /// The calm look that last had its turn between tracks, and the beat it (or one being tried) came on.
    calm_last: String,
    calm_at: f64,
    file_turns: FileTurns,
    stage_turns: StageTurns,
    /// The last each part had, for the DJ's own order.
    had: [Option<String>; 5],
    /// The stage's own look that is on, as it was put on.
    showing: Option<StageLook>,
    /// One of the stage's own that is being made: tried before it is saved.
    pub draft: Option<StageLook>,
}

impl Default for Director {
    fn default() -> Self {
        Director {
            dice: Dice::default(),
            last_beat: 0.0,
            energy: Energy::default(),
            landing: Landing::default(),
            last_section: None,
            slots: Slots::default(),
            stand: Stand::default(),
            now: Vec::new(),
            palette_name: String::new(),
            picks: Picks::default(),
            track: Track::default(),
            look: None,
            shown: None,
            left: None,
            bars_in_look: 0,
            bass_out: 0.0,
            turn: 0,
            new_track: None,
            mixing: false,
            look_name: String::new(),
            why: None,
            picked: 0,
            held_over: false,
            preview: None,
            calm_last: String::new(),
            calm_at: 0.0,
            file_turns: FileTurns::default(),
            stage_turns: StageTurns::default(),
            had: Default::default(),
            showing: None,
            draft: None,
            skip: false,
            next_in_bars: None,
            another_next: false,
        }
    }
}

/// How something is put on.
#[derive(Clone, Copy)]
struct How {
    /// Now, not melting over.
    at_once: bool,
    /// It was on a moment ago: what stood in for its effects is back too.
    back: bool,
    /// Just as it is: no effect files in it.
    as_written: bool,
}

impl How {
    /// So that what was asked for is what is seen.
    const BY_HAND: How = How { at_once: true, back: false, as_written: true };
    const MELTING: How = How { at_once: false, back: false, as_written: false };
}

impl Director {
    /// Start the random choices from a known place (tests, replays).
    pub fn seed(&mut self, seed: u64) {
        self.dice = Dice::from(seed);
    }

    /// The track's theme, while there is one.
    pub fn theme(&self) -> Option<Theme> {
        self.track.theme
    }

    /// The lights went over to this one's track, from the track of `before`:
    /// its look was picked some time ago, for a reason of its own.
    pub fn takes_over_from(&mut self, before: &Director) {
        self.why = Some(Why::NextTrack);
        // (They count apart, and the same number would pass for the same look.)
        self.picked = self.picked.max(before.picked) + 1;
    }

    /// Why what is showing came on, in words (set recordings keep it).
    pub fn why(&self) -> &'static str {
        self.why.map_or("", Why::words)
    }

    /// How energetic the music is right now (0..1).
    pub fn energy(&self) -> f32 {
        self.energy.now
    }

    /// As if it had been this energetic for a while (for pictures of a stage).
    pub fn jump_to_energy(&mut self, now: f32) {
        self.energy.now = now;
    }

    /// How often the look showing has been changed without another taking its place.
    pub fn turn(&self) -> u8 {
        self.turn
    }

    /// The lights are down for a drop that is due.
    pub fn waits_for_a_drop(&self) -> bool {
        self.landing.waits()
    }

    /// What the look does next in a long drop in place of making way: the
    /// number of the change, and what each slot then plays. None when it has
    /// had them all.
    fn next_turn(&self, s: &DirectorSettings) -> Option<(u8, Vec<Option<choreography::Turned>>)> {
        // (One the DJ made keeps the colours he gave it, and one asked for by hand is left as it is.)
        let own = self.look_name.starts_with(stage_look::PREFIX);
        if !s.drops_develop || self.another_next || self.stand.tried() || self.look.is_none() {
            return None;
        }
        (self.turn + 1..=2).filter(|n| *n == 1 || !own).find_map(|n| Some((n, self.slots.turned(n)?)))
    }

    /// What comes at the next change, in words, when it isn't another look.
    pub fn next_change(&self, s: &DirectorSettings) -> Option<&'static str> {
        (self.shown == Some(Section::Drop)).then(|| self.next_turn(s)).flatten().map(|(n, _)| if n == 1 { "The other way round" } else { "Other colours" })
    }

    /// Change the look that is showing without another taking its place. It
    /// melts over like any change, and goes on from where it was.
    fn develop(&mut self, s: &DirectorSettings, auto: &mut [Layer]) -> bool {
        let Some((n, new)) = self.next_turn(s) else { return false };
        self.slots.turn(new, auto);
        self.turn = n;
        self.picked += 1;
        self.bars_in_look = 0;
        self.why = Some(if n == 1 { Why::OtherWayRound } else { Why::OtherColours });
        true
    }

    /// Put this on: each slot gets its part of it, crossfading from what it was
    /// playing (one that has none in it fades out).
    fn put_on(&mut self, s: &DirectorSettings, what: Turn, how: How, inp: &Input, auto: &mut [Layer], beat: f64) {
        let name = what.id();
        let look = if let Turn::Look(l) = &what { l } else { &playbook::FILE_ONLY[inp.section.index()] };
        let stand_ins = match &what {
            Turn::Look(l) if !how.as_written => self.file_turns.stand_in(s, l, &self.slots, inp, how.back),
            Turn::File(e) => turns::by_itself(&self.slots, e, inp),
            _ => vec![None; self.slots.len()],
        };
        let of_stage = if let Turn::Own(l) = what { Some(l) } else { None };
        self.look = Some(look);
        self.look_name = name;
        self.picked += 1;
        self.stand.shows_by_hand(false);
        self.bars_in_look = 0;
        self.turn = 0;
        self.slots.put(s, look, &stand_ins, of_stage.as_ref(), how.at_once, inp, auto, beat);
        if of_stage.is_some() {
            self.showing = of_stage;
        }
    }

    /// Play this now, asked for by hand: a look (by its id) or an effect file
    /// ("fx:<id>"), by itself, whether or not Auto may pick it. It stays until
    /// the next change Auto would make anyway. False when it can't be shown:
    /// it isn't there, or it strobes and Flash-safe is on.
    fn try_now(&mut self, s: &DirectorSettings, id: &str, inp: &Input, auto: &mut [Layer], beat: f64) -> bool {
        let what = if let Some(file) = id.strip_prefix("fx:") {
            registry::ready(file).filter(|e| !(s.flash_safe && e.tags.strobe)).map(Turn::File)
        } else if let Some(own) = id.strip_prefix(stage_look::PREFIX) {
            let draft = self.draft.take().filter(|l| l.id == own);
            draft.or_else(|| s.stage_looks.iter().find(|l| l.id == own).cloned()).filter(|l| l.fits(inp.groups) && !(s.flash_safe && l.strobe())).map(Turn::Own)
        } else {
            playbook::find_any(id).filter(|l| !(s.flash_safe && l.strobe())).map(Turn::Look)
        };
        let Some(what) = what else { return false };
        self.put_on(s, what, How::BY_HAND, inp, auto, beat);
        self.why = Some(Why::ByHand);
        self.stand.shows_by_hand(true);
        self.shown = Some(inp.section);
        self.calm_at = beat;
        true
    }

    /// Something asked for by hand is showing: it stays until the next change.
    pub fn trying(&self) -> bool {
        self.stand.tried()
    }

    /// What shows is held.
    pub fn held(&self) -> bool {
        self.stand.held()
    }

    /// Hold what shows, or let it go.
    pub fn hold(&mut self, on: bool) {
        self.stand.hold(on);
    }

    /// What is being tried is no longer wanted: it stays only if Auto may play it.
    pub fn let_go(&mut self) {
        self.stand.shows_by_hand(false);
    }

    /// The effect file or the stage's own look playing by itself just now, by name.
    fn by_itself(&self) -> Option<&str> {
        Some(self.look_name.as_str()).filter(|n| n.starts_with("fx:") || n.starts_with(stage_look::PREFIX))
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
        let time_up = !self.stand.held() && beat - self.calm_at >= CALM_BEATS && list.iter().any(|id| *id != self.look_name);
        // Switched off, or taken away. (One that is being tried has its time first.)
        let gone = !self.stand.tried() && !list.contains(&self.look_name.as_str());
        if !(starting || time_up || gone) {
            return;
        }
        // On from the one that had the last turn; the first when that isn't on any more.
        let i = list.iter().position(|id| *id == self.calm_last).map_or(0, |i| (i + 1) % list.len());
        let id = list[i];
        let what = id.strip_prefix("fx:").and_then(registry::ready).map_or_else(|| Turn::Look(playbook::find_any(id).unwrap_or(&playbook::IDLE)), Turn::File);
        self.put_on(s, what, How::MELTING, inp, auto, beat);
        self.why = Some(if starting { Why::BetweenTracks } else if gone { Why::SwitchedOff } else { Why::ItsBarsWereUp });
        if !starting {
            self.slots.melt_over(CALM_FADE_BEATS);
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
        self.landing.heard = true;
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
        let mut stand = self.stand;
        stand.shows_by_hand(false);
        Director {
            last_beat: beat,
            track: self.track.beside(beat),
            last_section: None,
            slots: self.slots.beside(),
            now: Vec::new(),
            look: None,
            shown: None,
            left: None,
            draft: None,
            preview: None,
            landing: self.landing.beside(beat),
            new_track: None,
            mixing: false,
            stand,
            skip: false,
            energy: self.energy.no_more_than(0.6),
            ..self.clone()
        }
    }

    /// The count of beats this goes by moves on by `by` (it goes over to
    /// another clock): what is playing carries on where it is.
    pub fn count_from(&mut self, by: f64) {
        self.last_beat += by;
        self.track.coloured_at += by;
        self.landing.count_from(by);
        self.calm_at += by;
        if let Some(l) = &mut self.left {
            l.at += by;
        }
    }

    /// The groups have changed and the layers are new: what was showing goes on them, and stays its time.
    fn put_back(&mut self, s: &DirectorSettings, inp: &Input, auto: &mut [Layer], beat: f64) {
        let (stand, bars, picked) = (self.stand, self.bars_in_look, self.picked);
        let file = self.look_name.strip_prefix("fx:").and_then(registry::ready).map(Turn::File);
        let own = || self.showing.clone().filter(|l| l.engine_id() == self.look_name).map(Turn::Own);
        if let Some(what) = file.or_else(own).or(self.look.map(Turn::Look)) {
            self.put_on(s, what, How::BY_HAND, inp, auto, beat);
        }
        (self.stand, self.bars_in_look, self.picked) = (stand, bars, picked);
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
        let what = match what.strip_prefix("fx:") {
            Some(file) => Turn::File(registry::ready(file)?),
            None => Turn::Look(playbook::find_any(what)?),
        };
        Some(Self::picture_with(s, what, inp, since))
    }

    /// The same for one of the stage's own looks, saved or still being made.
    pub fn picture_of(s: &DirectorSettings, look: &StageLook, inp: &Input, since: f64) -> Vec<Layer> {
        Self::picture_with(s, Turn::Own(look.clone()), inp, since)
    }

    fn picture_with(s: &DirectorSettings, what: Turn, inp: &Input, since: f64) -> Vec<Layer> {
        let (mut d, mut auto) = (Director::default(), Vec::new());
        d.slots.set_up(s, inp, &mut auto);
        d.put_on(s, what, How::BY_HAND, inp, &mut auto, since);
        d.modify(s, &mut auto);
        d.slots.by_the_rules(s, inp, d.shown.unwrap_or(inp.section), 1.0, &mut auto);
        d.slots.settled(s, inp, &mut auto);
        auto
    }

    /// What is on top of the look showing, group by group: as it is set now, so
    /// a change is seen at once.
    fn modify(&mut self, s: &DirectorSettings, auto: &mut [Layer]) {
        let own = self.look_name.strip_prefix(stage_look::PREFIX).and_then(|id| s.stage_looks.iter().find(|l| l.id == id).filter(|_| !self.stand.tried()).or(self.showing.as_ref()));
        self.slots.modify(s, own, s.look_modifiers.get(&self.look_name).copied().unwrap_or_default(), auto);
    }

    /// Run one frame of the director.
    pub fn step(&mut self, s: &DirectorSettings, inp: &Input, auto: &mut Vec<Layer>, palettes: &mut Palettes) {
        let heard = std::mem::take(&mut self.landing.heard);
        if !s.on {
            if !auto.is_empty() || !self.slots.is_empty() {
                self.clear(auto);
            }
            self.last_beat = inp.beat;
            self.last_section = None;
            return;
        }
        if self.slots.set_up(s, inp, auto) && self.look.is_some() {
            self.put_back(s, inp, auto, inp.beat);
        }
        let now = self.listen(s, inp, heard);
        let mut stale = self.stale(s, inp);
        if inp.idle && stale == Some(Stale::Gone) {
            self.stand.shows_by_hand(false); // so the calm looks take over again
        }
        if self.play_what_was_asked_for(s, inp, auto) {
            stale = None;
        }
        // The music has stopped for good: idle calmly rather than go dark.
        let music = self.stand.music(inp.idle);
        if inp.idle {
            self.step_calm(s, inp, auto, music == Music::Stopped, now.beat);
        }
        let due = self.due(s, inp, stale, music == Music::IsBack);
        self.next_in_bars = self.changes_in(s, inp);
        // A long drop changes its look first, and only then has another. (In the DJ's own order the
        // next one comes at once: he said what plays, and in which order.)
        self.another_next = inp.section == Section::Drop && s.drops_develop && self.another_in_order(s, inp);
        let over = due.as_ref().and_then(|d| d.over);
        let changed = due.is_some_and(|d| self.change(s, &d, inp, auto));
        self.land(s, inp, &now);
        self.slots.climb(s, self.energy.climb, auto, now.beat);
        self.colour(s, inp, &now, changed, over, palettes);
        self.show(s, inp, &now, auto);
    }

    /// The music, a frame on: where in the beat, how energetic, a drop about to land.
    fn listen(&mut self, s: &DirectorSettings, inp: &Input, heard: bool) -> Moment {
        let (was, beat) = (std::mem::replace(&mut self.last_beat, inp.beat), inp.beat);
        let bar = s.genre.profile().bar_beats() as f64;
        let mut now = Moment {
            beat,
            dbeat: if beat >= was { (beat - was).min(1.0) as f32 } else { 0.0 },
            new_part: self.last_section.replace(inp.section) != Some(inp.section),
            new_bar: beat >= was && (was / bar).floor() != (beat / bar).floor(),
            hit: false,
        };
        self.track.follow(s, inp, self.new_track.is_some() || self.stand.calm() && !inp.idle, &mut self.dice);
        // The moment before a drop. (Not in a mix, unless it has begun.)
        let before = Landing::wanted(s) && self.stand.autos_own() && !inp.idle && (!self.mixing || self.landing.waits());
        now.hit = self.landing.wait(s, inp, before, heard, beat, now.dbeat);
        self.energy.step(s, inp, now.new_part, Landing::up_by(s, inp, before), now.dbeat);
        if inp.phrase.new_bar {
            self.bars_in_look += 1;
        }
        now
    }

    /// Why what is showing may not stay, if it may not.
    fn stale(&self, s: &DirectorSettings, inp: &Input) -> Option<Stale> {
        // An effect file that was taken away, unticked or switched off makes room at once.
        // (Nor is one of the stage's own kept that was switched off, deleted, or lost its groups. The files in it were chosen in it.)
        let own = self.look_name.strip_prefix(stage_look::PREFIX);
        let trying = self.showing.as_ref().filter(|_| self.stand.tried() && own.is_some());
        let own_gone = own.is_some_and(|id| trying.map_or_else(|| !s.stage_looks.iter().any(|l| l.id == id && may_own(s, l, inp)), |l| !l.fits(inp.groups)));
        let may = |e: &EffectFile| if self.stand.tried() || own.is_some() { !(s.flash_safe && e.tags.strobe) } else { may_file(s, e) };
        let file_gone = self.slots.iter().any(|sl| matches!(&sl.base, Some(Generator::Library(c)) if registry::ready(&c.id).is_none_or(|e| !may(&e))));
        let flashes = self.stand.tried() && s.flash_safe && (self.look.is_some_and(|l| l.strobe()) || trying.is_some_and(StageLook::strobe));
        if file_gone || own_gone || flashes {
            return Some(Stale::Gone);
        }
        // (One that is being tried only has to give way to Flash-safe, or when nothing of it is left.)
        let look = self.look.filter(|l| !self.stand.tried() && !pick::may(s, l, inp.steady))?;
        if inp.steady || !pick::may(s, look, true) {
            return Some(Stale::Off);
        }
        // (Held, it stays all the same: the DJ would rather have it out of time than gone.)
        if self.stand.held() {
            return None;
        }
        // Needing a beat that's unsure only counts if a beat-free look is there
        // to change to: otherwise every pick is just as stale, and the look
        // would change every frame.
        playbook::looks_for(inp.section).any(|l| pick::may(s, l, false)).then_some(Stale::Beat)
    }

    /// What a button asked for, if one did. True when it plays now.
    fn play_what_was_asked_for(&mut self, s: &DirectorSettings, inp: &Input, auto: &mut [Layer]) -> bool {
        let plays = self.preview.take().is_some_and(|id| self.try_now(s, &id, inp, auto, inp.beat));
        if plays {
            self.had_its_turn(s, inp.section);
        }
        plays
    }

    /// Another part is about to start and brings its own look: not two changes running.
    /// (So is another track, whose look comes in with it.)
    fn part_soon(&self, inp: &Input) -> bool {
        self.mixing || inp.part_ahead.is_some_and(|bars| bars < PART_SOON_BARS)
    }

    /// Whether the look should change now, and why. `back_on`: the music is back.
    fn due(&mut self, s: &DirectorSettings, inp: &Input, stale: Option<Stale>, back_on: bool) -> Option<Due> {
        // The look goes with the part. A groove or a breakdown gets its look
        // once it has lasted `CALM_SETTLE_BEATS` (by ear a part can flicker by
        // inside a second); a drop, a build-up and a pause at once, and so
        // does whatever follows a pause.
        let calm = matches!(inp.section, Section::Groove | Section::Melodic);
        let settling = calm && inp.beats_in < CALM_SETTLE_BEATS && self.shown.is_some_and(|p| p != Section::Pause);
        let part = self.shown != Some(inp.section) && !settling && !self.stand.held();
        let skip = std::mem::take(&mut self.skip) && !self.stand.held();
        // Another track took over: a look of its own, whatever its part.
        let over = self.new_track.take().filter(|_| !self.stand.held());
        if self.stand.held() {
            self.held_over = self.shown != Some(inp.section);
        }
        if inp.idle {
            return None;
        }
        let why = if back_on {
            Why::MusicIsBack
        } else if self.look.is_none() {
            Why::FirstLook
        } else if over.is_some() {
            Why::NextTrack
        } else if part {
            if self.held_over { Why::HoldReleased } else { Why::PartChange }
        } else if skip {
            Why::Skip
        } else if let Some(stale) = stale {
            if stale == Stale::Beat { Why::BeatUnsure } else { Why::SwitchedOff }
        } else if self.time_is_up(s, inp) {
            Why::ItsBarsWereUp
        } else {
            return None;
        };
        Some(Due { why, part, skip, over })
    }

    /// In a long part the look changes on a phrase line, once it has had its time.
    fn time_is_up(&self, s: &DirectorSettings, inp: &Input) -> bool {
        let line = inp.phrase.new_bar && inp.phrase.bar_in_phrase.is_multiple_of(LINE_BARS);
        let long = !matches!(inp.section, Section::Pause | Section::Drop) || inp.beats_in >= s.genre.profile().bar_beats() * 8;
        !self.stand.held() && line && self.bars_in_look >= s.min_bars() && long && !self.part_soon(inp)
    }

    /// Bars until the look changes by itself: its time, then the next
    /// eight-bar line. None when it won't, or the next part comes first or right after.
    fn changes_in(&self, s: &DirectorSettings, inp: &Input) -> Option<u32> {
        if self.stand.held() || inp.idle || inp.section == Section::Pause {
            return None;
        }
        let p = s.genre.profile();
        let mut to_line = LINE_BARS - inp.phrase.bar_in_phrase % LINE_BARS;
        // (A drop doesn't move on in its first eight bars.)
        let phrase_bar = p.beats_per_bar.clamp(2, 12) as f32;
        let too_early = |to_line: u32| inp.section == Section::Drop && inp.beats_in as f32 + ((to_line as f32 - inp.phrase.in_bar) * phrase_bar).ceil() < (p.bar_beats() * 8) as f32;
        while self.bars_in_look + to_line < s.min_bars() || too_early(to_line) {
            to_line += LINE_BARS;
        }
        Some(to_line).filter(|n| inp.part_ahead.is_none_or(|part| part - (*n as f32 - inp.phrase.in_bar) >= PART_SOON_BARS))
    }

    /// Change the look. True when the part or the track has its own now, and
    /// with it colours of its own.
    fn change(&mut self, s: &DirectorSettings, due: &Due, inp: &Input, auto: &mut [Layer]) -> bool {
        // (On an eight-bar line the part's first look comes before the part has settled: it opens the part all the same.)
        let opens = self.shown != Some(inp.section);
        let its_time = due.why == Why::ItsBarsWereUp && !opens;
        if its_time && inp.section == Section::Drop && self.develop(s, auto) {
            return false;
        }
        // Back to a part left under `BACK_BEATS` ago (a short pause, a
        // drop that was given up): the look it had, not a new one.
        let back = self.left.clone().filter(|l| due.part && due.over.is_none() && l.part == inp.section && inp.beat - l.at < BACK_BEATS && pick::may(s, l.look, inp.steady));
        self.why = Some(if back.is_some() && due.why == Why::PartChange { Why::BackToThePartBefore } else { due.why });
        self.held_over = false;
        if let (Some(part), Some(look)) = (self.shown.filter(|p| *p != inp.section), self.look) {
            // (Not one that was only being tried: that isn't the part's own look.)
            self.left = (!self.stand.tried()).then(|| Left { part, look, by_itself: self.by_itself().map(str::to_string), at: inp.beat });
        }
        let back = back.and_then(|l| Self::had_before(s, l, inp));
        let quick = !matches!(back, Some(Turn::File(_))) && matches!(inp.section, Section::Pause | Section::Drop);
        let how = How { at_once: quick, back: matches!(back, Some(Turn::Look(_))), as_written: false };
        let opens_with = !its_time && !due.skip;
        let next = back.or_else(|| self.whose_turn(s, inp, opens_with));
        let its_own = next.is_some() && (due.part || opens);
        match next {
            Some(what) => self.put_on(s, what, how, inp, auto, inp.beat),
            // Nothing at all is allowed for it: idle calmly, as when the music stops.
            None if self.look.is_none_or(|l| l.id != playbook::IDLE.id) => self.put_on(s, Turn::Look(&playbook::IDLE), How::MELTING, inp, auto, inp.beat),
            None => self.bars_in_look = 0,
        }
        self.shown = Some(inp.section);
        self.had_its_turn(s, inp.section);
        // (A drop or a pause comes at once, mix or not.)
        if let Some(beats) = due.over.filter(|_| !matches!(inp.section, Section::Pause | Section::Drop)) {
            self.slots.melt_over_at_least(beats);
        }
        its_own || due.over.is_some()
    }

    /// What the part last left had on, if that may play.
    fn had_before(s: &DirectorSettings, l: Left, inp: &Input) -> Option<Turn> {
        let Some(name) = l.by_itself else { return Some(Turn::Look(l.look)) };
        match name.strip_prefix("fx:") {
            Some(file) => registry::ready(file).filter(|e| may_file(s, e)).map(Turn::File),
            None => s.stage_looks.iter().find(|l| l.engine_id() == name).filter(|l| may_own(s, l, inp)).cloned().map(Turn::Own),
        }
    }

    /// The next in the DJ's own order, if the part has one; else one of the
    /// stage's own when it is their turn, and one of Kickline's. With none of
    /// those allowed: one of the stage's own all the same, or an effect file.
    fn whose_turn(&mut self, s: &DirectorSettings, inp: &Input, opens: bool) -> Option<Turn> {
        let wanted = Wanted { part: inp.section, steady: inp.steady, drop: inp.drop, opens, theme: self.track.theme };
        self.next_in_order(s, inp)
            .or_else(|| self.stage_turns.due(s, inp, false).map(Turn::Own))
            .or_else(|| self.picks.look(s, &wanted, &mut self.dice).map(Turn::Look))
            .or_else(|| self.stage_turns.due(s, inp, true).map(Turn::Own))
            .or_else(|| self.file_turns.alone(s, &self.slots, inp).map(Turn::File))
    }

    /// A drop lands with a one-bar impact before its look settles (unless its
    /// hit has already landed: by ear it comes first). The biggest takes two
    /// bars to ease.
    fn land(&mut self, s: &DirectorSettings, inp: &Input, now: &Moment) {
        let bar = s.genre.profile().bar_beats() as f64;
        if now.new_part && inp.section == Section::Drop && !inp.idle && !self.stand.held() && self.look.is_some() {
            self.landing.hit(now.beat, bar * if inp.drop.is_some_and(|d| d >= 1.0) { 2.0 } else { 1.0 });
        }
        if now.hit && !inp.idle && inp.section != Section::Pause {
            self.landing.hit(now.beat, bar);
        }
    }

    /// The colours: with the look of a part or a track, and in a long part once
    /// they have had their time. `over`: the beats the next track comes in over.
    fn colour(&mut self, s: &DirectorSettings, inp: &Input, now: &Moment, changed: bool, over: Option<f32>, palettes: &mut Palettes) {
        let time_up = || now.new_bar && !self.part_soon(inp) && now.beat - self.track.coloured_at >= COLOURS_BEATS;
        if !s.palettes || self.stand.held() || !(changed && inp.section != Section::Pause || time_up()) {
            return;
        }
        self.track.coloured_at = now.beat;
        let change = track::Change { energy: self.energy.goal, part: changed.then_some(inp.section), beat: now.beat, over: over.filter(|_| inp.section != Section::Drop) };
        if let Some(name) = self.track.recolour(s, palettes, &change, &mut self.dice) {
            self.palette_name = name;
        }
    }

    /// All of it on the layers: what is on top of the look, how bright each is, the groups' rules.
    fn show(&mut self, s: &DirectorSettings, inp: &Input, now: &Moment, auto: &mut [Layer]) {
        self.modify(s, auto);
        if s.flash_safe {
            self.slots.no_strobes(auto);
        }
        let light = Light { energy: self.energy.now, duck: self.energy.duck, climb: self.energy.climb, impact: self.landing.impact(now.beat), bass_out: self.bass_out, dark: self.landing.dark };
        self.slots.light(s, inp, &light, now.dbeat, auto);
        // (The part the look is for, so that a group goes off and comes on with it.)
        self.slots.by_the_rules(s, inp, self.shown.unwrap_or(inp.section), now.dbeat, auto);
        self.now = self.slots.now(auto);
    }
}

#[cfg(test)]
mod tests;
