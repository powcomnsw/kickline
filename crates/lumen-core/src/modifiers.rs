//! Modifiers: changes on top of any effect, so that each of them has more
//! than one look. Mirrored, turned, the other way round, repeated, larger, with
//! trails, chopped on the beat.
//!
//! All but the last two only say where in the effect a light looks
//! (`Warp`), so they are as sharp as the effect itself, on the canvas and
//! along strips. Chopping is brightness on the beat. Trails need to remember
//! what the lights showed: the engine does that, light by light (`Glow`).

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mirror {
    #[default]
    Off,
    /// The left half of the stage and the right half are each other's picture.
    Sides,
    /// The top and the bottom are.
    UpDown,
    Both,
}

impl Mirror {
    pub const ALL: [Mirror; 4] = [Mirror::Off, Mirror::Sides, Mirror::UpDown, Mirror::Both];

    pub fn name(self) -> &'static str {
        match self {
            Mirror::Off => "Off",
            Mirror::Sides => "Sides",
            Mirror::UpDown => "Up / down",
            Mirror::Both => "Both",
        }
    }
}

/// What is put on top of an effect, or of a whole look.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Modifiers {
    pub mirror: Mirror,
    /// So many quarter turns clockwise (0 to 3). Nothing along a strip.
    pub rotate: u8,
    /// What goes to the right goes to the left.
    pub reverse: bool,
    /// So many times side by side and above each other (1: once, as it is).
    pub repeat: u8,
    /// So many times as large, about the middle (1 to 4).
    pub zoom: f32,
    /// How much larger still on each kick (0 to 1).
    pub pump: f32,
    /// How long what was lit stays (0 to 1: a second).
    pub trails: f32,
    /// On and off so many times a beat (0: not).
    pub chop: u8,
}

impl Default for Modifiers {
    fn default() -> Self {
        Modifiers { mirror: Mirror::Off, rotate: 0, reverse: false, repeat: 1, zoom: 1.0, pump: 0.0, trails: 0.0, chop: 0 }
    }
}

/// The most flashes a second that flash-safe allows.
const SAFE_FLASHES: f64 = 3.0;

impl Modifiers {
    pub fn is_none(&self) -> bool {
        *self == Modifiers::default()
    }

    /// Where in the effect each light looks, with this much of a kick.
    /// `turned`: the effect is the other way round. `mid`: where the middle of
    /// the stage is in what the effect is drawn over, across and down (0 to 1
    /// within it). A group on one side of the middle has nothing to mirror
    /// in itself: the one on the right is the other way round from the one on
    /// the left, as two wings are.
    pub fn warp(&self, kick: f32, turned: bool, mid: (f32, f32)) -> Warp {
        let zoom = self.zoom.clamp(1.0, 4.0) * (1.0 + self.pump.clamp(0.0, 1.0) * kick.clamp(0.0, 1.0));
        let along = |on: bool, mid: f32| match mid {
            _ if !on => Fold::No,
            m if m <= EDGE => Fold::Turned,
            m if m >= 1.0 - EDGE => Fold::No,
            m => Fold::At(m),
        };
        Warp {
            across: along(matches!(self.mirror, Mirror::Sides | Mirror::Both), mid.0),
            down: along(matches!(self.mirror, Mirror::UpDown | Mirror::Both), mid.1),
            repeat: self.repeat.clamp(1, 4),
            zoom,
            rotate: self.rotate % 4,
            turned: turned != self.reverse,
        }
    }

    /// Is it lit at this beat? `safe` slows it down to what flash-safe allows.
    pub fn lit(&self, beat: f64, bpm: f64, safe: bool) -> bool {
        if self.chop == 0 {
            return true;
        }
        let mut times = self.chop as f64;
        while safe && times * bpm / 60.0 > SAFE_FLASHES {
            times /= 2.0;
        }
        (beat * times).rem_euclid(1.0) < 0.5
    }

    /// In words, for its button: "Mirror, repeat 3, pump". Nothing when there are none.
    pub fn words(&self) -> String {
        let all = [
            (self.mirror != Mirror::Off, "mirror".to_string()),
            (!self.rotate.is_multiple_of(4), "rotate".into()),
            (self.reverse, "reverse".into()),
            (self.repeat > 1, format!("repeat {}", self.repeat)),
            (self.zoom > 1.0, "zoom".into()),
            (self.pump > 0.0, "pump".into()),
            (self.trails > 0.0, "trails".into()),
            (self.chop > 0, "chop".into()),
        ];
        let words = all.into_iter().filter(|w| w.0).map(|w| w.1).collect::<Vec<_>>().join(", ");
        let mut c = words.chars();
        c.next().map_or(String::new(), |first| first.to_uppercase().chain(c).collect())
    }
}

/// How near a group's edge the middle of the stage may be and still count as
/// beside the group, not in it.
const EDGE: f32 = 0.12;

/// How one direction is mirrored.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Fold {
    #[default]
    No,
    /// All of it the other way round.
    Turned,
    /// The two sides of this place show the same, meeting there.
    At(f32),
}

impl Fold {
    fn at(self, x: f32) -> f32 {
        match self {
            Fold::No => x,
            Fold::Turned => 1.0 - x,
            Fold::At(m) if x < m => x / m,
            Fold::At(m) => (1.0 - x) / (1.0 - m),
        }
    }
}

/// From a light's place to the place in the effect that it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Warp {
    across: Fold,
    down: Fold,
    pub repeat: u8,
    pub zoom: f32,
    /// Quarter turns clockwise.
    pub rotate: u8,
    pub turned: bool,
}

impl Default for Warp {
    fn default() -> Self {
        Warp { across: Fold::No, down: Fold::No, repeat: 1, zoom: 1.0, rotate: 0, turned: false }
    }
}

impl Warp {
    pub fn is_none(&self) -> bool {
        *self == Warp::default()
    }

    /// (Places run 0 to 1 over the group or the strip. Those outside it stay outside.)
    pub fn at(&self, u: f32, v: f32) -> (f32, f32) {
        let zoomed = |x: f32| if self.zoom == 1.0 { x } else { (x - 0.5) / self.zoom + 0.5 };
        let again = |x: f32| {
            let n = self.repeat as f32;
            // (The far edge is the end of the last one, not the start of another.)
            if self.repeat <= 1 || !(0.0..=1.0).contains(&x) { x } else { x * n - (x * n).floor().min(n - 1.0) }
        };
        let (u, v) = (again(zoomed(self.across.at(u))), again(zoomed(self.down.at(v))));
        let (u, v) = match self.rotate {
            1 => (v, 1.0 - u),
            2 => (1.0 - u, 1.0 - v),
            3 => (1.0 - v, u),
            _ => (u, v),
        };
        (if self.turned { 1.0 - u } else { u }, v)
    }

    /// The same along a strip, which has only the one direction to turn to.
    pub fn along_a_strip(self) -> Warp {
        Warp { rotate: 0, ..self }
    }
}

/// Seconds until next to nothing is left, with trails all the way up.
const LONGEST_S: f32 = 1.2;
/// How dim a layer can be before its trails go with it: when the lights go
/// down for a drop or a cut, nothing lingers.
const SHOWN: f32 = 0.15;

/// What is left of the light a lamp showed, `dt` seconds on.
pub fn left_of(trails: f32, dt: f32) -> f32 {
    if trails <= 0.0 { 0.0 } else { (-4.0 * dt / (LONGEST_S * trails.min(1.0))).exp() }
}

/// The trails a layer gives, for how brightly it plays.
pub fn trails_at(trails: f32, opacity: f32) -> f32 {
    trails.clamp(0.0, 1.0) * (opacity / SHOWN).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The middle of the stage is the middle of the group.
    const HERE: (f32, f32) = (0.5, 0.5);

    fn with(f: impl Fn(&mut Modifiers)) -> Modifiers {
        let mut m = Modifiers::default();
        f(&mut m);
        m
    }

    #[test]
    fn with_none_every_light_looks_where_it_is() {
        for (u, v) in [(0.0, 0.0), (0.3, 0.9), (1.0, 1.0), (1.4, -0.2)] {
            let (a, b) = Modifiers::default().warp(1.0, false, HERE).at(u, v);
            assert!((a - u).abs() < 1e-6 && (b - v).abs() < 1e-6);
        }
        assert!(Modifiers::default().is_none() && Modifiers::default().words().is_empty());
    }

    /// Both halves show all of the effect, meeting in the middle.
    #[test]
    fn mirrored_the_two_halves_are_the_same() {
        let w = with(|m| m.mirror = Mirror::Sides).warp(0.0, false, HERE);
        for x in [0.0, 0.1, 0.25, 0.4, 0.5] {
            assert!((w.at(x, 0.2).0 - w.at(1.0 - x, 0.2).0).abs() < 1e-6);
            assert!((w.at(x, 0.2).0 - 2.0 * x).abs() < 1e-6 && w.at(x, 0.2).1 == 0.2);
        }
    }

    /// Each wing was mirrored in itself, and both beat the same way.
    #[test]
    fn two_groups_beside_the_middle_mirror_each_other() {
        let m = with(|m| m.mirror = Mirror::Sides);
        // The middle is far right of the left wing, and far left of the right one.
        let (left, right) = (m.warp(0.0, false, (2.2, 0.5)), m.warp(0.0, false, (-1.2, 0.5)));
        for x in [0.0, 0.2, 0.7, 1.0] {
            assert_eq!(left.at(x, 0.3), (x, 0.3));
            assert!((right.at(1.0 - x, 0.3).0 - x).abs() < 1e-6);
        }
        // A stage that isn't in the middle of the canvas is mirrored about its own middle.
        let off = m.warp(0.0, false, (0.4, 0.5));
        assert!((off.at(0.4, 0.0).0 - 1.0).abs() < 1e-6 && off.at(0.0, 0.0).0 == 0.0 && off.at(1.0, 0.0).0 == 0.0);
    }

    /// A chase to the right climbs down the wings, and mirrored it still does the same in both.
    #[test]
    fn rotated_what_came_from_the_left_comes_from_the_top() {
        let turned = |n: u8| with(|m| m.rotate = n).warp(0.0, false, HERE);
        assert_eq!(turned(1).at(0.3, 0.0).0, 0.0);
        assert_eq!(turned(2).at(1.0, 0.3).0, 0.0);
        assert_eq!(turned(3).at(0.3, 1.0).0, 0.0);
        let w = with(|m| (m.rotate, m.mirror) = (1, Mirror::Sides)).warp(0.0, false, HERE);
        assert_eq!(w.at(0.2, 0.7), w.at(0.8, 0.7));
        // A strip only has the one direction.
        assert_eq!(turned(1).along_a_strip().at(0.3, 0.5), (0.3, 0.5));
    }

    /// Auto turns a long drop's look round half way: one that is reversed goes back.
    #[test]
    fn reversed_it_goes_the_other_way_along_strips_too() {
        let m = with(|m| m.reverse = true);
        assert_eq!(m.warp(0.0, false, HERE).along_a_strip().at(0.25, 0.5), (0.75, 0.5));
        assert_eq!(m.warp(0.0, true, HERE).at(0.25, 0.5), (0.25, 0.5));
        // Rotated as well: from the bottom, not the top.
        assert_eq!(with(|m| (m.reverse, m.rotate) = (true, 1)).warp(0.0, false, HERE).at(0.3, 1.0).0, 0.0);
    }

    #[test]
    fn repeated_it_starts_again_in_each_part_and_ends_at_the_edge() {
        let w = with(|m| m.repeat = 3).warp(0.0, false, HERE);
        assert!((w.at(0.1, 0.5).0 - w.at(0.1 + 1.0 / 3.0, 0.5).0).abs() < 1e-5);
        assert_eq!((w.at(0.0, 0.0), w.at(1.0, 1.0)), ((0.0, 0.0), (1.0, 1.0)));
    }

    #[test]
    fn zoomed_in_the_middle_stays_and_the_kick_makes_it_larger() {
        let m = with(|m| (m.zoom, m.pump) = (2.0, 0.5));
        assert_eq!(m.warp(0.0, false, HERE).at(0.5, 0.5), (0.5, 0.5));
        assert_eq!(m.warp(0.0, false, HERE).at(0.0, 0.5).0, 0.25);
        assert!(m.warp(1.0, false, HERE).at(0.0, 0.5).0 > 0.25);
    }

    #[test]
    fn chopped_it_is_on_for_the_beat_and_off_between() {
        let m = with(|m| m.chop = 1);
        assert!(m.lit(8.0, 150.0, true) && m.lit(8.4, 150.0, true) && !m.lit(8.5, 150.0, true));
        // Four times a beat at 150 is ten a second.
        let flashes = |safe| {
            let m = with(|m| m.chop = 4);
            // (Ten seconds of it: 25 beats.)
            let on: Vec<bool> = (0..10_000).map(|i| m.lit(i as f64 / 1000.0 * 2.5, 150.0, safe)).collect();
            on.windows(2).filter(|w| !w[0] && w[1]).count() as f64 / 10.0
        };
        assert!(flashes(false) > 9.0 && flashes(true) <= SAFE_FLASHES, "{} {}", flashes(false), flashes(true));
    }

    #[test]
    fn trails_fade_in_about_their_time_and_go_with_the_layer() {
        assert!(left_of(1.0, LONGEST_S) < 0.02 && left_of(1.0, 0.1) > 0.7);
        assert_eq!((left_of(0.0, 0.01), trails_at(1.0, 0.0), trails_at(0.5, 0.8)), (0.0, 0.0, 0.5));
    }

    #[test]
    fn they_are_kept_and_old_shows_have_none() {
        let m = with(|m| (m.mirror, m.trails, m.chop) = (Mirror::Both, 0.4, 2));
        assert_eq!(serde_json::from_str::<Modifiers>(&serde_json::to_string(&m).unwrap()).unwrap(), m);
        assert!(serde_json::from_str::<Modifiers>("{}").unwrap().is_none());
        assert_eq!(m.words(), "Mirror, trails, chop");
    }
}
