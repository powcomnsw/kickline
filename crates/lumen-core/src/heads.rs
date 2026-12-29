//! Moving heads: where they point, the moves Auto makes with them, and how a
//! direction becomes the turns of the two motors.
//!
//! A direction is said from the head itself, the same for one hung from a
//! truss and one standing on the floor (`Aim`): how far to the side, and how
//! far from straight out of its base towards the crowd. The motors know
//! nothing of that: they turn the yoke (pan) and nod in it (tilt), and there
//! are always several ways to the same place. `Driver` takes the shortest, no
//! faster than allowed, and says when the lamp must be dark.
//!
//! Not tried on a real light yet (28 December 2026).

use crate::playbook::Often;
use crate::Section;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::f32::consts::TAU;

/// Where a head points, in degrees.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Aim {
    /// To the side: left is minus, seen from the front.
    pub side: f32,
    /// From straight out of its base (0: down when hung, up on the floor)
    /// towards the crowd (90: level).
    pub out: f32,
}

/// The furthest it is aimed either way.
pub const SIDE_MOST: f32 = 60.0;
pub const OUT_MOST: f32 = 135.0;

impl Aim {
    pub const fn new(side: f32, out: f32) -> Aim {
        Aim { side, out }
    }

    /// To the right, away from the base, and towards the crowd: a unit long.
    pub fn direction(self) -> [f32; 3] {
        let (s, o) = (self.side.to_radians(), self.out.to_radians());
        [s.sin(), s.cos() * o.cos(), s.cos() * o.sin()]
    }

    pub fn within_reach(self) -> Aim {
        let ok = |v: f32| if v.is_finite() { v } else { 0.0 };
        Aim { side: ok(self.side).clamp(-SIDE_MOST, SIDE_MOST), out: ok(self.out).clamp(0.0, OUT_MOST) }
    }
}

/// The angles from straight out of the base at which a beam can meet
/// people's eyes. (The same for both ways round: a head four metres up meets
/// eyes 3 to 20 m away at 52 to 83 degrees from straight down, one on the
/// floor at 85 and more from straight down, which is 95 and less from up.)
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Eyes {
    pub from: f32,
    pub to: f32,
}

impl Default for Eyes {
    fn default() -> Self {
        Eyes { from: 50.0, to: 100.0 }
    }
}

/// Round the area, how near a beam may come (degrees).
const EYES_MARGIN: f32 = 3.0;

impl Eyes {
    /// Whether a beam this way, or within `margin` degrees of it, can meet them.
    pub fn meet(&self, d: [f32; 3], margin: f32) -> bool {
        let angle = d[1].clamp(-1.0, 1.0).acos().to_degrees();
        // (Behind the head there is the stage, not the crowd.)
        d[2] > -0.2 && angle > self.from - margin && angle < self.to + margin
    }

    /// `out` at the edge of the area, for a beam this far to the side; None: there is no such place.
    pub fn edge(angle: f32, side: f32) -> Option<f32> {
        let c = angle.to_radians().cos() / side.to_radians().cos();
        (c.abs() <= 1.0).then(|| c.acos().to_degrees())
    }

    /// The nearest place to `a` that is clear of them.
    pub fn clear(&self, a: Aim) -> Aim {
        let near = EYES_MARGIN + 0.5;
        if !self.meet(a.direction(), near) {
            return a;
        }
        let (low, high) = (Self::edge(self.from - near, a.side), Self::edge(self.to + near, a.side).filter(|o| *o <= OUT_MOST));
        match (low, high) {
            (Some(l), Some(h)) => Aim { out: if a.out - l <= h - a.out { l } else { h }, ..a },
            (Some(l), None) => Aim { out: l, ..a },
            // (So far to the side that no place is low enough: less far, then.)
            _ => {
                let most = (self.from - near).max(0.0);
                Aim { side: a.side.clamp(-most, most), out: 0.0 }
            }
        }
    }
}

/// How far a head turns, all the way from one end to the other (degrees).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Turns {
    pub pan: u16,
    pub tilt: u16,
}

impl Default for Turns {
    /// What nearly every moving head does.
    fn default() -> Self {
        Turns { pan: 540, tilt: 270 }
    }
}

/// How one head is put up, and where it points for each of the stage's positions.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HeadRig {
    /// It stands on the floor. (Otherwise it hangs.)
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub floor: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub flip_pan: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub flip_tilt: bool,
    /// One for each of `HeadsRig::positions`; none: `usual_aim`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub aims: Vec<Option<Aim>>,
}

impl HeadRig {
    pub fn is_usual(&self) -> bool {
        *self == HeadRig::default()
    }

    /// Where it points for position `k`; `across`: its place in the row, -1 to 1.
    pub fn aim(&self, k: usize, across: f32) -> Aim {
        self.aims.get(k).copied().flatten().unwrap_or_else(|| usual_aim(k, across)).within_reach()
    }

    pub fn set_aim(&mut self, k: usize, a: Aim) {
        if self.aims.len() <= k {
            self.aims.resize(k + 1, None);
        }
        self.aims[k] = Some(a.within_reach());
    }
}

/// What all the stage's heads share.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HeadsRig {
    pub positions: Vec<String>,
    /// Beams go dark where they can meet people's eyes, and moves keep clear of there.
    pub keep_out: bool,
    pub eyes: Eyes,
    /// How fast the motors may turn: 1 is as fast as most heads can.
    pub fastest: f32,
}

/// The positions there always are. (`usual_aim` goes by their place in this list.)
pub const POSITIONS: [&str; 4] = ["Centre", "Over the crowd", "Ceiling", "DJ"];

impl Default for HeadsRig {
    fn default() -> Self {
        HeadsRig { positions: POSITIONS.map(String::from).to_vec(), keep_out: true, eyes: Eyes::default(), fastest: 0.6 }
    }
}

impl HeadsRig {
    pub fn is_usual(&self) -> bool {
        *self == HeadsRig::default()
    }
}

/// Where a head points for a position nobody has set.
pub fn usual_aim(position: usize, across: f32) -> Aim {
    match position {
        1 => Aim::new(across * 18.0, 112.0),
        2 => Aim::new(across * 30.0, 124.0),
        3 => Aim::new(-across * 20.0, 40.0),
        _ => Aim::new(-across * 34.0, 30.0),
    }
}

/// A head's place in a row of `n`: -1 at the left end, 1 at the right.
pub fn across(i: usize, n: usize) -> f32 {
    if n < 2 { 0.0 } else { 2.0 * i as f32 / (n - 1) as f32 - 1.0 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Move {
    FanOut,
    CrossOver,
    Snap,
    Gather,
    Rise,
    Wave,
    Circle,
    Sides,
    Sweep,
    Still,
}

/// How long one round of a move takes, in bars.
pub const SPEEDS: [f64; 4] = [8.0, 4.0, 2.0, 1.0];

impl Move {
    pub const ALL: [Move; 10] = [Move::FanOut, Move::CrossOver, Move::Snap, Move::Gather, Move::Rise, Move::Wave, Move::Circle, Move::Sides, Move::Sweep, Move::Still];

    /// What it is called in a saved show.
    pub fn id(self) -> &'static str {
        match self {
            Move::FanOut => "fan-out",
            Move::CrossOver => "cross-over",
            Move::Snap => "snap",
            Move::Gather => "gather",
            Move::Rise => "rise",
            Move::Wave => "wave",
            Move::Circle => "circle",
            Move::Sides => "left-and-right",
            Move::Sweep => "slow-sweep",
            Move::Still => "hold-still",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Move::FanOut => "Fan out",
            Move::CrossOver => "Cross over",
            Move::Snap => "Snap",
            Move::Gather => "Gather",
            Move::Rise => "Rise",
            Move::Wave => "Wave",
            Move::Circle => "Circle",
            Move::Sides => "Left and right",
            Move::Sweep => "Slow sweep",
            Move::Still => "Hold still",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Move::FanOut => "Opens from the middle and closes again, together.",
            Move::CrossOver => "Jumps to the other side, dark on the way over.",
            Move::Snap => "On to the next of your positions, dark on the way.",
            Move::Gather => "All close in on your Centre position before the drop.",
            Move::Rise => "Lifts slowly until the drop hits.",
            Move::Wave => "One after another, along the row.",
            Move::Circle => "Small circles, all in step.",
            Move::Sides => "Mirrored pairs swing in and out.",
            Move::Sweep => "A long, calm sweep across the stage.",
            Move::Still => "Stays at your Centre position. Only the colour moves.",
        }
    }

    /// The settings it comes with.
    pub fn usual(self) -> MoveSay {
        let (part, speed) = match self {
            Move::FanOut => (Section::Drop, 2),
            Move::CrossOver | Move::Snap => (Section::Drop, 3),
            Move::Gather | Move::Rise => (Section::BuildUp, 0),
            Move::Wave | Move::Circle | Move::Sides => (Section::Groove, 2),
            Move::Sweep => (Section::Melodic, 0),
            Move::Still => (Section::Melodic, 2),
        };
        // (Snap is the hardest on the motors: it waits to be switched on. Gobos want time to be seen.)
        MoveSay { on: self != Move::Snap, parts: vec![part], speed, size: 1.0, often: Often::Normal, gobos: self == Move::Sweep, strobe: Strobes::Off }
    }

    /// It goes one way and stays there, timed to end with the drop.
    pub fn builds(self) -> bool {
        matches!(self, Move::Gather | Move::Rise)
    }

    /// Where a head points: `rounds` of the move so far, its place `across`
    /// the row, how far the move goes (`size`), and its own `positions`.
    pub fn aim(self, rounds: f64, across: f32, size: f32, positions: &[Aim]) -> Aim {
        let turn = (rounds.rem_euclid(1.0) as f32) * TAU;
        let centre = positions.first().copied().unwrap_or(usual_aim(0, across));
        let a = match self {
            Move::FanOut => {
                let o = 0.5 - 0.5 * turn.cos();
                Aim::new(across * (12.0 + 34.0 * o * size), 18.0 + 14.0 * o * size)
            }
            Move::CrossOver => {
                let way = if rounds.rem_euclid(1.0) < 0.5 { -1.0 } else { 1.0 };
                Aim::new(across * 34.0 * size * way, 22.0)
            }
            Move::Snap => {
                let to = positions.get(rounds.max(0.0) as usize % positions.len().max(1)).copied().unwrap_or(centre);
                Aim::new(centre.side + (to.side - centre.side) * size, centre.out + (to.out - centre.out) * size)
            }
            Move::Gather => {
                let k = rounds.clamp(0.0, 1.0) as f32;
                let from = Aim::new(across * 34.0 * size, 22.0);
                Aim::new(from.side + (centre.side - from.side) * k, from.out + (centre.out - from.out) * k)
            }
            Move::Rise => Aim::new(across * 20.0, 6.0 + 50.0 * size * rounds.clamp(0.0, 1.0) as f32),
            Move::Wave => Aim::new(across * 12.0, 24.0 + 20.0 * size * (turn - (across + 1.0) * 1.35).sin()),
            Move::Circle => Aim::new(across * 14.0 + 16.0 * size * turn.cos(), 26.0 + 16.0 * size * turn.sin()),
            Move::Sides => Aim::new(across * (16.0 + 24.0 * size * turn.sin()), 22.0),
            Move::Sweep => Aim::new(across * 5.0 + 32.0 * size * turn.sin(), 24.0),
            Move::Still => centre,
        };
        a.within_reach()
    }
}

/// When a move strobes. (With Flash-safe on: never.)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Strobes {
    #[default]
    Off,
    /// Its first bar; the last before the drop for one that builds up.
    Bar,
    All,
}

impl Strobes {
    fn is_off(&self) -> bool {
        *self == Strobes::Off
    }
}

/// What the DJ has said about one move.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MoveSay {
    pub on: bool,
    /// The parts of a song it plays in.
    pub parts: Vec<Section>,
    /// One of `SPEEDS`.
    pub speed: usize,
    /// How far it goes: 0.2 to 1.
    pub size: f32,
    pub often: Often,
    /// With gobos in the beam, another each time it comes on. (Otherwise open.)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gobos: bool,
    #[serde(default, skip_serializing_if = "Strobes::is_off")]
    pub strobe: Strobes,
}

/// Those that were changed, by `Move::id`.
pub type Moves = BTreeMap<String, MoveSay>;

pub fn say(moves: &Moves, m: Move) -> MoveSay {
    moves.get(m.id()).cloned().unwrap_or_else(|| m.usual())
}

pub fn set_say(moves: &mut Moves, m: Move, s: MoveSay) {
    if s == m.usual() {
        moves.remove(m.id());
    } else {
        moves.insert(m.id().into(), s);
    }
}

/// The move that plays, and since when.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Playing {
    pub what: Move,
    pub since: f64,
}

impl Playing {
    /// Rounds of it done by `beat`. One that builds up ends where the drop is, when that is known.
    pub fn rounds(&self, beat: f64, beats_per_bar: f64, speed: usize, drop_ahead: Option<f32>) -> f64 {
        let long = SPEEDS[speed.min(SPEEDS.len() - 1)] * beats_per_bar;
        if self.what.builds() {
            let by_the_clock = (beat - self.since) / long;
            return drop_ahead.map_or(by_the_clock, |d| 1.0 - d as f64 / long).clamp(0.0, 1.0);
        }
        // (Not from when it was picked: from the bars, so that every jump is on the "1".)
        if self.what == Move::Snap { ((beat - self.since) / long + 1e-6).max(0.0).floor() } else { beat / long }
    }

    /// Whether it strobes at this beat.
    pub fn strobes(&self, when: Strobes, beat: f64, beats_per_bar: f64, speed: usize, drop_ahead: Option<f32>) -> bool {
        match (when, drop_ahead) {
            (Strobes::Off, _) => false,
            (Strobes::All, _) => true,
            (Strobes::Bar, Some(d)) if self.what.builds() => d as f64 <= beats_per_bar,
            // (By ear: the last bar it is made to take, and not on and on after it.)
            (Strobes::Bar, None) if self.what.builds() => {
                let left = self.since + SPEEDS[speed.min(SPEEDS.len() - 1)] * beats_per_bar - beat;
                left > 0.0 && left <= beats_per_bar
            }
            (Strobes::Bar, _) => (0.0..beats_per_bar).contains(&(beat - self.since)),
        }
    }
}

/// Which move Auto makes, a new one with each new look.
#[derive(Clone, Debug)]
pub struct Picker {
    now: Playing,
    /// The look and part it was picked for.
    of: (String, Option<Section>),
    /// Picked by hand: it stays until the next look.
    pub by_hand: bool,
    /// The part changed at this beat, and its look hasn't come yet.
    look_due: Option<f64>,
    /// The last move each part had.
    last: Vec<(Section, Move)>,
    seed: u64,
}

/// A look this soon after its part (beats) belongs to it: the move for it plays already.
const LOOK_FOLLOWS: f64 = 4.0;

impl Default for Picker {
    fn default() -> Self {
        Picker { now: Playing { what: Move::Still, since: 0.0 }, of: Default::default(), by_hand: false, look_due: None, last: Vec::new(), seed: 0x9E37_79B9_7F4A_7C15 }
    }
}

impl Picker {
    /// Where its choices begin.
    pub fn seed(&mut self, seed: u64) {
        // (Spread out, so that seeds next to each other begin far apart; never 0.)
        self.seed = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    }

    pub fn now(&self) -> Playing {
        self.now
    }

    pub fn by_hand(&mut self, what: Move, beat: f64) {
        (self.now, self.by_hand) = (Playing { what, since: beat }, true);
    }

    /// Auto's look and the part of the song as they are now (`auto`: it is on).
    pub fn step(&mut self, moves: &Moves, auto: bool, look: &str, part: Section, beat: f64) {
        if !auto {
            // Auto off: they hold still, or do what was picked by hand.
            if !self.by_hand && self.now.what != Move::Still {
                self.now = Playing { what: Move::Still, since: beat };
            }
            (self.of, self.look_due) = (Default::default(), None);
            return;
        }
        let of = (look.to_string(), Some(part));
        if of == self.of {
            return;
        }
        // (A pick made while Auto was off, or with nothing known yet, isn't the last look's.)
        let first = self.of.1.is_none();
        let (new_look, new_part) = (of.0 != self.of.0, of.1 != self.of.1);
        self.of = of;
        let due = self.look_due.take();
        if new_part && !new_look {
            self.look_due = Some(beat);
        } else if !new_part && due.is_some_and(|d| (0.0..LOOK_FOLLOWS).contains(&(beat - d))) {
            return;
        }
        if self.by_hand && first {
            return;
        }
        self.by_hand = false;
        if part == Section::Pause {
            return;
        }
        let what = self.pick(moves, part);
        self.last.retain(|l| l.0 != part);
        self.last.push((part, what));
        if what != self.now.what || what.builds() {
            self.now = Playing { what, since: beat };
        }
    }

    fn pick(&mut self, moves: &Moves, part: Section) -> Move {
        let mut may: Vec<(Move, u64)> = Move::ALL.into_iter().filter_map(|m| {
            let s = say(moves, m);
            let share = match s.often {
                Often::Less => 1,
                Often::Normal => 2,
                Often::More => 4,
            };
            (s.on && s.parts.contains(&part)).then_some((m, share))
        }).collect();
        if may.len() > 1 {
            may.retain(|m| m.0 != self.now.what);
        }
        // Not what this part had last time either, unless it's to play more often than the others.
        let last = self.last.iter().find(|l| l.0 == part).map(|l| l.1);
        if let Some(l) = may.iter().copied().find(|m| Some(m.0) == last) {
            if may.iter().any(|m| m.0 != l.0 && m.1 >= l.1) {
                may.retain(|m| m.0 != l.0);
            }
        }
        let all: u64 = may.iter().map(|m| m.1).sum();
        if all == 0 {
            return Move::Still;
        }
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        let mut at = (self.seed >> 20) % all;
        for (m, share) in may {
            if at < share {
                return m;
            }
            at -= share;
        }
        Move::Still
    }
}

/// Degrees a second most heads can turn, flat out.
const PAN_A_SECOND: f32 = 250.0;
const TILT_A_SECOND: f32 = 200.0;
/// A place further off than this is jumped to in the dark, until it is this near.
const JUMP: f32 = 25.0;
const ARRIVED: f32 = 4.0;
/// How long a lamp stays dark after the eyes (seconds): a real head is a little behind what it is told.
const LINGER_S: f32 = 0.25;
/// How quickly it goes dark and comes back (seconds).
const FADE_S: f32 = 0.05;

/// One head's motors: where they have been told to be, and whether the lamp may be lit.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Driver {
    /// Degrees from the middle of their turn, before flips.
    pan: f32,
    tilt: f32,
    started: bool,
    jumping: bool,
    dark_for: f32,
    light: f32,
}

/// What a head is told.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Told {
    /// 0 to 1 of the whole turn.
    pub pan: f32,
    pub tilt: f32,
    /// How much of its light it may give.
    pub light: f32,
    /// Where it points by now (see `Aim::direction`).
    pub direction: [f32; 3],
}

impl Driver {
    /// The turns (pan, tilt) that point this way, the nearest to where the motors are.
    fn turns_to(&self, d: [f32; 3], turns: Turns) -> (f32, f32) {
        let tilt = d[1].clamp(-1.0, 1.0).acos().to_degrees();
        // (Straight out of the base any pan will do: the one it has.)
        if tilt < 0.5 {
            return (self.pan, tilt.min(turns.tilt as f32 / 2.0));
        }
        let pan = d[0].atan2(d[2]).to_degrees();
        let (most_pan, most_tilt) = (turns.pan as f32 / 2.0, turns.tilt as f32 / 2.0);
        let mut best: Option<(f32, (f32, f32))> = None;
        for (p, t) in [(pan, tilt), (pan + 180.0, -tilt)] {
            for round in -2..=2 {
                let p = p + round as f32 * 360.0;
                if p.abs() > most_pan + 0.01 || t.abs() > most_tilt + 0.01 {
                    continue;
                }
                let way = if self.started { (p - self.pan).abs().max((t - self.tilt).abs()) } else { p.abs() + if t < 0.0 { 1.0 } else { 0.0 } };
                if best.is_none_or(|b| way < b.0 - 0.01) {
                    best = Some((way, (p, t)));
                }
            }
        }
        // (A head that can't get there goes as near as it turns.)
        best.map_or((pan.clamp(-most_pan, most_pan), tilt.clamp(-most_tilt, most_tilt)), |b| b.1)
    }

    /// Which way it points, from its turns.
    fn direction(&self) -> [f32; 3] {
        let (p, t) = (self.pan.to_radians(), self.tilt.to_radians());
        [t.sin() * p.sin(), t.cos(), t.sin() * p.cos()]
    }

    /// `dt` seconds on, towards `aim`.
    pub fn step(&mut self, aim: Aim, rig: &HeadRig, all: &HeadsRig, turns: Turns, dt: f32) -> Told {
        let mut aim = aim.within_reach();
        if all.keep_out {
            aim = all.eyes.clear(aim);
        }
        let to = self.turns_to(aim.direction(), turns);
        if self.started {
            let most = all.fastest.clamp(0.05, 1.0) * dt.max(0.0);
            self.pan += (to.0 - self.pan).clamp(-PAN_A_SECOND * most, PAN_A_SECOND * most);
            self.tilt += (to.1 - self.tilt).clamp(-TILT_A_SECOND * most, TILT_A_SECOND * most);
        } else {
            // Where the real one is isn't known yet: dark while it gets there.
            (self.pan, self.tilt, self.started, self.dark_for) = (to.0, to.1, true, 1.5);
        }
        let now = self.direction();
        let goal = aim.direction();
        let off = (0..3).map(|k| now[k] * goal[k]).sum::<f32>().clamp(-1.0, 1.0).acos().to_degrees();
        self.jumping = off > if self.jumping { ARRIVED } else { JUMP };
        if all.keep_out && all.eyes.meet(now, EYES_MARGIN) {
            self.dark_for = self.dark_for.max(LINGER_S);
        }
        let dark = self.jumping || self.dark_for > 0.0;
        self.dark_for = (self.dark_for - dt).max(0.0);
        let step = dt / FADE_S;
        // (Into people's eyes at once; the fade is for the jumps.)
        self.light = if all.keep_out && all.eyes.meet(now, EYES_MARGIN) { 0.0 } else { (self.light + if dark { -step } else { step }).clamp(0.0, 1.0) };
        // (Hung, it sees the room upside down: turning right for the crowd is the other way round for it.)
        let way = |flip: bool| if flip { -1.0 } else { 1.0 };
        let pan = self.pan * way(rig.flip_pan) * way(rig.floor);
        let tilt = self.tilt * way(rig.flip_tilt);
        let part = |at: f32, all: u16| (0.5 + at / all.max(1) as f32).clamp(0.0, 1.0);
        Told { pan: part(pan, turns.pan), tilt: part(tilt, turns.tilt), light: self.light, direction: now }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 44.0;

    /// The direction a head would really point, from what it is told: the check on `turns_to`.
    fn points(t: Told, turns: Turns) -> [f32; 3] {
        let (p, l) = (((t.pan - 0.5) * turns.pan as f32).to_radians(), ((t.tilt - 0.5) * turns.tilt as f32).to_radians());
        [l.sin() * p.sin(), l.cos(), l.sin() * p.cos()]
    }

    fn apart(a: [f32; 3], b: [f32; 3]) -> f32 {
        (0..3).map(|k| a[k] * b[k]).sum::<f32>().clamp(-1.0, 1.0).acos().to_degrees()
    }

    fn free() -> HeadsRig {
        HeadsRig { keep_out: false, fastest: 1.0, ..Default::default() }
    }

    #[test]
    fn a_head_ends_up_pointing_where_it_was_aimed() {
        let turns = Turns::default();
        for side in [-60.0, -34.0, -5.0, 0.0, 12.0, 60.0] {
            for out in [0.0, 20.0, 45.0, 90.0, 120.0, 135.0] {
                let (mut d, a) = (Driver::default(), Aim::new(side, out));
                d.step(Aim::new(-side, 40.0), &HeadRig::default(), &free(), turns, DT);
                let t = (0..200).map(|_| d.step(a, &HeadRig::default(), &free(), turns, DT)).last().unwrap();
                assert!(apart(points(t, turns), a.direction()) < 0.3, "{a:?} came out as {t:?}");
                assert!(t.light == 1.0);
            }
        }
    }

    /// Straight down is where a head's yoke would have to spin half round to go
    /// on the same way: it nods through instead.
    #[test]
    fn a_sweep_through_straight_down_does_not_spin_the_yoke() {
        let (mut d, turns) = (Driver::default(), Turns::default());
        let mut last: Option<Told> = None;
        for k in 0..400 {
            let t = d.step(Aim::new(-40.0 + 0.2 * k as f32, 0.0), &HeadRig::default(), &free(), turns, DT);
            if let Some(l) = last {
                assert!((t.pan - l.pan).abs() * 540.0 < 3.0, "pan jumped at {k}");
            }
            assert!(k < 80 || t.light == 1.0, "went dark at {k}");
            last = Some(t);
        }
    }

    #[test]
    fn the_motors_never_turn_faster_than_allowed() {
        let all = HeadsRig { fastest: 0.4, ..Default::default() };
        let (mut d, turns) = (Driver::default(), Turns::default());
        let mut last = d.step(Aim::new(-50.0, 10.0), &HeadRig::default(), &all, turns, DT);
        for k in 0..600 {
            let a = if k / 60 % 2 == 0 { Aim::new(50.0, 40.0) } else { Aim::new(-50.0, 120.0) };
            let t = d.step(a, &HeadRig::default(), &all, turns, DT);
            assert!((t.pan - last.pan).abs() * 540.0 <= PAN_A_SECOND * 0.4 * DT + 0.01);
            assert!((t.tilt - last.tilt).abs() * 270.0 <= TILT_A_SECOND * 0.4 * DT + 0.01);
            last = t;
        }
    }

    /// The one that matters: whatever it is told to do, no light where eyes are.
    #[test]
    fn a_beam_is_dark_wherever_it_can_meet_peoples_eyes() {
        let all = HeadsRig { fastest: 1.0, ..Default::default() };
        let (mut crossed, mut lit_after) = (0, 0);
        for m in Move::ALL {
            for (i, speed) in [(0, 3), (1, 2), (3, 3)] {
                let (mut d, x) = (Driver::default(), across(i, 4));
                let positions: Vec<Aim> = (0..4).map(|k| usual_aim(k, x)).collect();
                for k in 0..44 * 30 {
                    let beat = k as f64 * DT as f64 * 2.5;
                    let play = Playing { what: m, since: 0.0 };
                    let t = d.step(m.aim(play.rounds(beat, 4.0, speed, None), x, 1.0, &positions), &HeadRig::default(), &all, Turns::default(), DT);
                    let meets = all.eyes.meet(t.direction, 0.0);
                    crossed += meets as u32;
                    assert!(!meets || t.light == 0.0, "{m:?} lit at {:?}", t.direction);
                    lit_after += (t.light == 1.0) as u32;
                }
            }
        }
        assert!(crossed > 100, "Snap goes through there and back");
        assert!(lit_after > 44 * 30 * 20, "and they are lit most of the time: {lit_after}");
    }

    #[test]
    fn an_aim_at_eyes_becomes_the_nearest_clear_one() {
        let e = Eyes::default();
        for side in -60..=60 {
            for out in 0..=135 {
                let a = Aim::new(side as f32, out as f32);
                assert!(!e.meet(e.clear(a).direction(), EYES_MARGIN), "{a:?} -> {:?}", e.clear(a));
            }
        }
        assert_eq!(e.clear(Aim::new(10.0, 20.0)), Aim::new(10.0, 20.0));
        assert!(e.clear(Aim::new(0.0, 60.0)).out < 50.0 && e.clear(Aim::new(0.0, 90.0)).out > 100.0);
    }

    #[test]
    fn hung_and_standing_heads_turn_opposite_ways_and_flips_turn_them_round() {
        let turns = Turns::default();
        let to = |rig: HeadRig| Driver::default().step(Aim::new(30.0, 30.0), &rig, &free(), turns, DT);
        let hung = to(HeadRig::default());
        let floor = to(HeadRig { floor: true, ..Default::default() });
        assert!((hung.pan + floor.pan - 1.0).abs() < 1e-5 && hung.pan > 0.5 && hung.tilt == floor.tilt);
        let flipped = to(HeadRig { flip_pan: true, flip_tilt: true, ..Default::default() });
        assert!((flipped.pan + hung.pan - 1.0).abs() < 1e-5 && (flipped.tilt + hung.tilt - 1.0).abs() < 1e-5);
    }

    #[test]
    fn a_build_up_ends_with_the_drop_when_that_is_known() {
        let p = Playing { what: Move::Gather, since: 100.0 };
        assert_eq!(p.rounds(116.0, 4.0, 0, None), 0.5);
        assert_eq!(p.rounds(116.0, 4.0, 0, Some(8.0)), 0.75);
        assert_eq!(p.rounds(116.0, 4.0, 0, Some(0.0)), 1.0);
        assert_eq!(p.rounds(400.0, 4.0, 0, None), 1.0, "and stays there");
        let x = across(3, 4);
        assert_eq!(Move::Gather.aim(1.0, x, 1.0, &[Aim::new(-34.0, 30.0)]), Aim::new(-34.0, 30.0));
    }

    #[test]
    fn a_new_look_brings_another_move_that_is_on_for_the_part() {
        let mut moves = Moves::new();
        let mut p = Picker::default();
        let mut seen = std::collections::BTreeSet::new();
        for k in 0..60 {
            let was = p.now().what;
            p.step(&moves, true, &format!("look {k}"), Section::Groove, k as f64 * 32.0);
            assert_ne!(p.now().what, was);
            seen.insert(p.now().what);
        }
        assert_eq!(seen.into_iter().collect::<Vec<_>>(), [Move::Wave, Move::Circle, Move::Sides]);
        for m in [Move::Wave, Move::Circle, Move::Sides] {
            set_say(&mut moves, m, MoveSay { on: false, ..m.usual() });
        }
        p.step(&moves, true, "another", Section::Groove, 9000.0);
        assert_eq!(p.now().what, Move::Still, "nothing on");
        p.step(&moves, true, "drop", Section::Drop, 9010.0);
        assert!(matches!(p.now().what, Move::FanOut | Move::CrossOver), "not Snap: it is off");
        let before = p.now();
        p.step(&moves, true, "pause", Section::Pause, 9020.0);
        assert_eq!(p.now(), before, "a pause changes nothing");
    }

    /// In the set of 28 December the look came 0.4 s after the part, and the
    /// heads began one move and dropped it for another.
    #[test]
    fn a_look_that_follows_its_part_does_not_change_the_move_again() {
        let (moves, mut p) = (Moves::new(), Picker::default());
        for k in 0..20 {
            let at = k as f64 * 64.0;
            p.step(&moves, true, &format!("drop {k}"), Section::Drop, at);
            p.step(&moves, true, &format!("drop {k}"), Section::Groove, at + 32.0);
            let first = p.now();
            assert!(say(&moves, first.what).parts.contains(&Section::Groove), "at once with the part: {first:?}");
            p.step(&moves, true, &format!("groove {k}"), Section::Groove, at + 33.1);
            assert_eq!(p.now(), first, "its look, a beat later");
            p.step(&moves, true, &format!("groove {k}, another"), Section::Groove, at + 48.0);
            assert_ne!(p.now().what, first.what, "a look of its own brings a move");
        }
        // One picked by hand in between belongs to the look that is coming.
        p.step(&moves, true, "groove 19, another", Section::Drop, 5000.0);
        p.by_hand(Move::Circle, 5001.0);
        p.step(&moves, true, "y", Section::Drop, 5002.0);
        assert_eq!((p.now().what, p.by_hand), (Move::Circle, true));
    }

    /// Four build-ups in that set, and Rise in all of them.
    #[test]
    fn the_next_build_up_gets_the_other_move() {
        let (mut moves, mut p) = (Moves::new(), Picker::default());
        let builds = |p: &mut Picker, moves: &Moves| -> Vec<Move> {
            (0..40).map(|k| {
                p.step(moves, true, &format!("d{k}"), Section::Drop, k as f64 * 64.0);
                p.step(moves, true, &format!("b{k}"), Section::BuildUp, k as f64 * 64.0 + 32.0);
                p.now().what
            }).collect()
        };
        let b = builds(&mut p, &moves);
        assert!(b.windows(2).all(|w| w[0] != w[1]), "{b:?}");
        // "More" still means more.
        set_say(&mut moves, Move::Gather, MoveSay { often: Often::More, ..Move::Gather.usual() });
        let b = builds(&mut p, &moves);
        let gathers = b.iter().filter(|m| **m == Move::Gather).count();
        assert!((22..38).contains(&gathers), "{gathers} of 40");
    }

    /// Each start of the app had the same moves in the same order.
    #[test]
    fn another_seed_is_another_order() {
        let order = |seed| {
            let (moves, mut p) = (Moves::new(), Picker::default());
            p.seed(seed);
            (0..24).map(|k| { p.step(&moves, true, &format!("{k}"), Section::Groove, k as f64 * 32.0); p.now().what }).collect::<Vec<_>>()
        };
        assert_eq!(order(5), order(5));
        assert_ne!(order(5), order(6));
    }

    #[test]
    fn a_pick_by_hand_stays_until_the_next_look() {
        let (moves, mut p) = (Moves::new(), Picker::default());
        p.step(&moves, true, "a", Section::Groove, 0.0);
        p.by_hand(Move::Snap, 4.0);
        p.step(&moves, true, "a", Section::Groove, 8.0);
        assert_eq!((p.now().what, p.by_hand), (Move::Snap, true));
        p.step(&moves, true, "b", Section::Groove, 32.0);
        assert!(p.now().what != Move::Snap && !p.by_hand);
        // With Auto off there is no next look: it stays.
        p.by_hand(Move::Circle, 40.0);
        for _ in 0..3 {
            p.step(&moves, false, "", Section::Drop, 50.0);
        }
        assert_eq!(p.now().what, Move::Circle);
    }

    /// Only what was changed is saved, and it comes back.
    #[test]
    fn moves_are_saved_only_where_they_were_changed() {
        let mut moves = Moves::new();
        set_say(&mut moves, Move::Snap, MoveSay { on: true, ..Move::Snap.usual() });
        let back: Moves = serde_json::from_str(&serde_json::to_string(&moves).unwrap()).unwrap();
        assert!(say(&back, Move::Snap).on && say(&back, Move::Wave) == Move::Wave.usual());
        set_say(&mut moves, Move::Snap, Move::Snap.usual());
        assert!(moves.is_empty());
        let r: HeadRig = serde_json::from_str("{}").unwrap();
        assert!(r.is_usual() && serde_json::to_string(&r).unwrap() == "{}");
    }

    #[test]
    fn one_bar_of_strobe_is_the_first_of_a_move_and_the_last_before_a_drop() {
        let p = |what| Playing { what, since: 100.0 };
        let on = |what, beat: f64, drop: Option<f32>| p(what).strobes(Strobes::Bar, beat, 4.0, 1, drop);
        assert_eq!([100.0, 103.9, 104.0, 130.0].map(|b| on(Move::FanOut, b, None)), [true, true, false, false]);
        // Rise takes four bars here: the drop is where the track says, and by ear at its end.
        assert_eq!([(100.0, 32.0), (128.5, 3.5), (131.9, 0.1)].map(|(b, d)| on(Move::Rise, b, Some(d))), [false, true, true]);
        assert_eq!([100.0, 111.0, 112.0, 115.9, 116.5, 140.0].map(|b| on(Move::Rise, b, None)), [false, false, true, true, false, false]);
        assert!(p(Move::Wave).strobes(Strobes::All, 300.0, 4.0, 1, None) && !p(Move::Wave).strobes(Strobes::Off, 100.0, 4.0, 1, None));
    }

    /// What was said of a move before there were gobos and strobe opens, and says no more than it did.
    #[test]
    fn a_move_said_before_there_were_gobos_opens() {
        let was = r#"{"on":true,"parts":["Drop"],"speed":2,"size":0.8,"often":"Normal"}"#;
        let s: MoveSay = serde_json::from_str(was).unwrap();
        assert!(!s.gobos && s.strobe == Strobes::Off);
        assert_eq!(serde_json::to_string(&s).unwrap(), was);
    }
}
