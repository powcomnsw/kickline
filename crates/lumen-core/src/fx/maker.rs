//! The effect maker: an effect described by plain choices (a shape, how it
//! moves, what it reacts to, its colours), and the effect file they make. The
//! choices are kept in the file, so it can be opened and changed again.

use super::file::{self, EffectFile};
use crate::sections::Section;
use serde::{Deserialize, Serialize};
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Shape {
    Rings,
    Stripes,
    Columns,
    Flames,
    Sparkles,
    Spiral,
    Frames,
    Wash,
    // Along strips.
    Comets,
    Blocks,
    Filling,
    StripFlames,
    StripSparkles,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Move {
    Outwards,
    Inwards,
    InAndOut,
    Right,
    Left,
    Up,
    Down,
    Clockwise,
    Anticlockwise,
    NewSpots,
    Bouncing,
    Forwards,
    Backwards,
    Still,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum React {
    Nothing,
    Kick,
    Snare,
    HiHats,
    Bass,
    Beat,
}

/// What a hit changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Change {
    Brightness,
    Size,
    Jump,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Colouring {
    /// The clip's own colour.
    Clip,
    Palette,
    Rainbow,
    Fire,
}

/// How a second shape joins the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Join {
    Add,
    Cut,
}

/// A number a shape has, as a slider: what it's called, and from where to where.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dial {
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub start: f32,
}

const fn dial(name: &'static str, min: f32, max: f32, start: f32) -> Option<Dial> {
    Some(Dial { name, min, max, start })
}

impl Shape {
    pub const PICTURES: [Shape; 8] = [Shape::Rings, Shape::Stripes, Shape::Columns, Shape::Flames, Shape::Sparkles, Shape::Spiral, Shape::Frames, Shape::Wash];
    pub const STRIPS: [Shape; 5] = [Shape::Comets, Shape::Blocks, Shape::Filling, Shape::StripFlames, Shape::StripSparkles];

    pub fn is_strip(self) -> bool {
        Self::STRIPS.contains(&self)
    }

    /// The shapes that can go with this one.
    pub fn family(self) -> &'static [Shape] {
        if self.is_strip() { &Self::STRIPS } else { &Self::PICTURES }
    }

    pub fn name(self) -> &'static str {
        match self {
            Shape::Rings => "Rings",
            Shape::Stripes => "Stripes",
            Shape::Columns => "Columns",
            Shape::Flames | Shape::StripFlames => "Flames",
            Shape::Sparkles | Shape::StripSparkles => "Sparkles",
            Shape::Spiral => "Spiral",
            Shape::Frames => "Frames",
            Shape::Wash => "Wash",
            Shape::Comets => "Comets",
            Shape::Blocks => "Blocks",
            Shape::Filling => "Filling",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Shape::Rings => "Circles from the middle",
            Shape::Stripes => "Bars side by side",
            Shape::Columns => "Columns that jump",
            Shape::Flames => "Flames from the bottom",
            Shape::Sparkles => "Points of light",
            Shape::Spiral => "Turning arms",
            Shape::Frames => "Frames rushing at you",
            Shape::Wash => "Colour everywhere",
            Shape::Comets => "Dots with a tail, along each strip",
            Shape::Blocks => "Blocks stepping along each strip",
            Shape::Filling => "Each strip fills up",
            Shape::StripFlames => "Flames climbing each strip",
            Shape::StripSparkles => "Points of light on each strip",
        }
    }

    /// The ways it can move, the usual one first.
    pub fn moves(self) -> &'static [Move] {
        use Move::*;
        match self {
            Shape::Rings | Shape::Frames => &[Outwards, Inwards, InAndOut, Still],
            Shape::Stripes => &[Right, Left, Down, Up, InAndOut, Still],
            Shape::Columns => &[Bouncing, Still],
            Shape::Flames => &[Up, Down],
            Shape::Sparkles => &[NewSpots, Down, Up, Still],
            Shape::Spiral => &[Clockwise, Anticlockwise, InAndOut, Still],
            Shape::Wash => &[Right, Left, Down, Up, Outwards, Still],
            Shape::Comets | Shape::Blocks => &[Forwards, Backwards, Outwards, Inwards, Still],
            Shape::Filling => &[Forwards, Backwards, Bouncing, Still],
            Shape::StripFlames => &[Forwards, Backwards],
            Shape::StripSparkles => &[NewSpots, Forwards, Backwards, Still],
        }
    }

    pub fn number(self) -> Option<Dial> {
        match self {
            Shape::Rings => dial("Rings", 1.0, 8.0, 3.0),
            Shape::Stripes => dial("Stripes", 1.0, 10.0, 4.0),
            Shape::Columns => dial("Columns", 3.0, 16.0, 8.0),
            Shape::Flames => dial("Flames", 3.0, 12.0, 7.0),
            Shape::StripFlames => dial("Flames", 4.0, 16.0, 9.0),
            Shape::Sparkles | Shape::StripSparkles => dial("How many", 0.02, 0.4, 0.12),
            Shape::Spiral => dial("Arms", 1.0, 6.0, 2.0),
            Shape::Frames => dial("Frames", 1.0, 4.0, 2.0),
            Shape::Wash => dial("Waves", 0.25, 3.0, 1.0),
            Shape::Comets => dial("Comets", 1.0, 6.0, 2.0),
            Shape::Blocks => dial("Blocks", 2.0, 24.0, 6.0),
            Shape::Filling => None,
        }
    }

    pub fn width(self) -> Option<Dial> {
        match self {
            Shape::Rings | Shape::Stripes | Shape::Spiral | Shape::Frames | Shape::Blocks => dial("Thickness", 0.1, 1.0, 0.45),
            Shape::Columns => dial("Thickness", 0.1, 1.0, 0.75),
            Shape::Flames | Shape::StripFlames => dial("Height", 0.1, 1.0, 0.6),
            Shape::Wash => dial("Light and dark", 0.0, 1.0, 0.5),
            Shape::Comets => dial("Tail", 0.1, 1.0, 0.5),
            Shape::Sparkles | Shape::StripSparkles | Shape::Filling => None,
        }
    }
}

impl Move {
    pub fn name(self) -> &'static str {
        match self {
            Move::Outwards => "Outwards",
            Move::Inwards => "Inwards",
            Move::InAndOut => "Back and forth",
            Move::Right => "Right",
            Move::Left => "Left",
            Move::Up => "Up",
            Move::Down => "Down",
            Move::Clockwise => "Clockwise",
            Move::Anticlockwise => "Anticlockwise",
            Move::NewSpots => "New spots",
            Move::Bouncing => "Bouncing",
            Move::Forwards => "Forwards",
            Move::Backwards => "Backwards",
            Move::Still => "Still",
        }
    }
}

impl React {
    pub const ALL: [React; 6] = [React::Nothing, React::Kick, React::Snare, React::HiHats, React::Bass, React::Beat];

    pub fn name(self) -> &'static str {
        match self {
            React::Nothing => "Nothing",
            React::Kick => "Kick",
            React::Snare => "Snare",
            React::HiHats => "Hi-hats",
            React::Bass => "Bass",
            React::Beat => "The beat",
        }
    }

    /// 1 on the hit, fading.
    fn level(self) -> &'static str {
        match self {
            React::Nothing => "0",
            React::Kick => "kick",
            React::Snare => "snare",
            React::HiHats => "hats",
            React::Bass => "bass",
            React::Beat => "(1 - fract(beat))",
        }
    }

    /// Counts its hits.
    fn count(self) -> Option<&'static str> {
        match self {
            React::Kick => Some("kicks"),
            React::Snare => Some("snares"),
            React::HiHats => Some("hatcount"),
            React::Beat => Some("floor(beat)"),
            React::Nothing | React::Bass => None,
        }
    }
}

impl Change {
    pub const ALL: [Change; 3] = [Change::Brightness, Change::Size, Change::Jump];

    pub fn name(self) -> &'static str {
        match self {
            Change::Brightness => "Brightness",
            Change::Size => "Size",
            Change::Jump => "Jump ahead",
        }
    }
}

impl Colouring {
    pub const ALL: [Colouring; 4] = [Colouring::Clip, Colouring::Palette, Colouring::Rainbow, Colouring::Fire];

    pub fn name(self) -> &'static str {
        match self {
            Colouring::Clip => "The clip's colour",
            Colouring::Palette => "Four palette colours",
            Colouring::Rainbow => "Rainbow",
            Colouring::Fire => "Fire",
        }
    }
}

/// The speeds on offer: times a beat, and what that is called.
pub const SPEEDS: [(f32, &str); 5] = [(0.125, "Every 8 beats"), (0.25, "Every 4"), (0.5, "Every 2"), (1.0, "Every beat"), (2.0, "Twice a beat")];

/// One shape and what it does.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub shape: Shape,
    pub moves: Move,
    /// Times a beat.
    pub speed: f32,
    pub react: React,
    pub change: Change,
    /// How much a hit changes it, 0..1.
    pub amount: f32,
    pub number: f32,
    pub width: f32,
    /// One of the palette's colours, or all of them across the shape.
    #[serde(default)]
    pub slot: Option<u8>,
}

impl Part {
    pub fn new(shape: Shape) -> Part {
        let start = |d: Option<Dial>| d.map_or(0.5, |d| d.start);
        Part { shape, moves: shape.moves()[0], speed: 0.5, react: React::Nothing, change: Change::Brightness, amount: 0.6, number: start(shape.number()), width: start(shape.width()), slot: None }
    }

    /// Another shape, keeping what still makes sense.
    pub fn become_shape(&mut self, shape: Shape) {
        let was = *self;
        *self = Part { speed: was.speed, react: was.react, change: was.change, amount: was.amount, slot: was.slot, ..Part::new(shape) };
        if shape.moves().contains(&was.moves) {
            self.moves = was.moves;
        }
    }

    /// New spots that come with the hits, not with time.
    fn by_hits(&self) -> bool {
        self.moves == Move::NewSpots && self.react.count().is_some()
    }

    /// Does time move it at all?
    pub fn has_speed(&self) -> bool {
        self.moves != Move::Still && !self.by_hits()
    }

    /// "Jump ahead" only means something when it's going somewhere.
    pub fn can_change(&self, c: Change) -> bool {
        c != Change::Jump || self.has_speed()
    }

    /// "Rings outwards, bigger on the kick"
    fn says(&self) -> String {
        let mut s = self.shape.name().to_string();
        if !matches!(self.moves, Move::Still) {
            let _ = write!(s, " {}", self.moves.name().to_lowercase());
        }
        if self.react != React::Nothing {
            let what = match self.change {
                Change::Brightness => "brighter",
                Change::Size => "bigger",
                Change::Jump => "jumping",
            };
            let on = match self.react {
                React::Beat => "the beat".to_string(),
                r => format!("the {}", r.name().to_lowercase()),
            };
            let _ = write!(s, ", {what} on {on}");
        }
        s
    }
}

/// A slider the effect can have on its clip.
#[derive(Clone, Debug, PartialEq)]
pub struct Slider {
    pub id: String,
    pub name: String,
    pub min: f32,
    pub max: f32,
    pub value: f32,
}

/// An effect as chosen in the maker.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recipe {
    /// One or two; all along strips, or none.
    pub parts: Vec<Part>,
    pub join: Join,
    pub colour: Colouring,
    /// Ids of the sliders to keep on the clip.
    pub keep: Vec<String>,
}

fn num(x: f32) -> String {
    let s = format!("{x:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

impl Recipe {
    pub fn new(shape: Shape) -> Recipe {
        Recipe { parts: vec![Part::new(shape)], join: Join::Add, colour: Colouring::Palette, keep: ["speed1", "number1", "amount1"].map(String::from).to_vec() }
    }

    /// The ready-made starting points: (name, note, choices).
    pub fn starts() -> Vec<(&'static str, &'static str, Recipe)> {
        let with = |shape: Shape, f: &dyn Fn(&mut Recipe)| {
            let mut r = Recipe::new(shape);
            f(&mut r);
            (shape.name(), shape.note(), r)
        };
        let react = |p: &mut Part, r: React, c: Change, amount: f32| (p.react, p.change, p.amount) = (r, c, amount);
        vec![
            with(Shape::Rings, &|r| react(&mut r.parts[0], React::Kick, Change::Size, 0.4)),
            with(Shape::Stripes, &|_| {}),
            with(Shape::Columns, &|r| react(&mut r.parts[0], React::Kick, Change::Size, 0.6)),
            with(Shape::Flames, &|r| {
                react(&mut r.parts[0], React::Kick, Change::Size, 0.3);
                r.colour = Colouring::Fire;
            }),
            with(Shape::Sparkles, &|r| {
                react(&mut r.parts[0], React::Kick, Change::Brightness, 0.8);
                r.colour = Colouring::Clip;
            }),
            with(Shape::Spiral, &|_| {}),
            with(Shape::Frames, &|_| {}),
            with(Shape::Wash, &|r| r.parts[0].speed = 0.25),
            with(Shape::Comets, &|_| {}),
            with(Shape::Blocks, &|_| {}),
            with(Shape::Filling, &|_| {}),
            with(Shape::StripFlames, &|r| {
                react(&mut r.parts[0], React::Kick, Change::Size, 0.3);
                r.colour = Colouring::Fire;
            }),
        ]
    }

    pub fn is_strip(&self) -> bool {
        self.parts.first().is_some_and(|p| p.shape.is_strip())
    }

    /// Put right anything a file may have wrong. `None` when it makes no sense at all.
    pub fn mended(mut self) -> Option<Recipe> {
        self.parts.truncate(2);
        let strip = self.is_strip();
        self.parts.retain(|p| p.shape.is_strip() == strip);
        for p in &mut self.parts {
            if !p.shape.moves().contains(&p.moves) {
                p.moves = p.shape.moves()[0];
            }
            if !p.can_change(p.change) {
                p.change = Change::Brightness;
            }
            let hold = |x: f32, d: Option<Dial>| if x.is_finite() { d.map_or(x, |d| x.clamp(d.min, d.max)) } else { d.map_or(0.5, |d| d.start) };
            p.number = hold(p.number, p.shape.number());
            p.width = hold(p.width, p.shape.width());
            p.speed = if p.speed.is_finite() { p.speed.clamp(0.05, 4.0) } else { 0.5 };
            p.amount = if p.amount.is_finite() { p.amount.clamp(0.0, 1.0) } else { 0.6 };
            p.slot = p.slot.filter(|s| *s < 4);
        }
        (!self.parts.is_empty()).then_some(self)
    }

    /// The same, a step calmer: for when it strobes.
    pub fn calmed(&self) -> Recipe {
        let mut r = self.clone();
        for p in &mut r.parts {
            if p.has_speed() && p.speed > 0.5 {
                p.speed *= 0.5;
            } else if matches!(p.react, React::HiHats | React::Snare) {
                p.react = React::Beat;
            } else if p.react != React::Nothing {
                p.amount *= 0.6;
            } else if p.has_speed() {
                p.speed = (p.speed * 0.5).max(0.125);
            }
        }
        // A slider goes up to once a beat; without it the speed stays put.
        if r.parts.iter().all(|p| p.speed <= 0.5) {
            r.keep.retain(|k| !k.starts_with("speed"));
        }
        r
    }

    /// Every slider these choices could have.
    pub fn sliders(&self) -> Vec<Slider> {
        let two = self.parts.len() > 1;
        let mut v = Vec::new();
        for (i, p) in self.parts.iter().enumerate() {
            let mut add = |id: &str, name: &str, min: f32, max: f32, value: f32| {
                let name = if two && name != p.shape.name() { format!("{}: {}", p.shape.name(), name.to_lowercase()) } else { name.to_string() };
                v.push(Slider { id: format!("{id}{}", i + 1), name, min, max, value });
            };
            if p.has_speed() {
                // Up to once a beat, or to what was chosen if that is faster: the
                // flash check goes by the whole slider.
                add("speed", "Speed", 0.05, p.speed.max(1.0), p.speed);
            }
            if let Some(d) = p.shape.number() {
                add("number", d.name, d.min, d.max, p.number);
            }
            if let Some(d) = p.shape.width() {
                add("width", d.name, d.min, d.max, p.width);
            }
            if p.react != React::Nothing {
                let name = match p.react {
                    React::Beat => "Beat".to_string(),
                    r => r.name().to_string(),
                };
                add("amount", &name, 0.0, 1.0, p.amount);
            }
        }
        // The same shape twice would give two sliders one name.
        for i in 1..v.len() {
            if v[..i].iter().any(|s| s.name == v[i].name) {
                v[i].name.push_str(" (2)");
            }
        }
        v
    }

    /// The sliders kept on the clip (a file has room for eight).
    pub fn kept(&self) -> Vec<Slider> {
        let mut v = self.sliders();
        v.retain(|s| self.keep.contains(&s.id));
        v.truncate(file::MAX_SETTINGS);
        v
    }

    /// The effect in a few words.
    pub fn says(&self) -> String {
        match &self.parts[..] {
            [a, b] => format!("{}. {} {}", a.says(), if self.join == Join::Add { "With" } else { "Cut by" }, b.shape.name().to_lowercase()),
            [a, ..] => a.says(),
            [] => String::new(),
        }
        .chars()
        .take(100)
        .collect()
    }

    /// The formulas for part `i`: lets, then the names of its light and colour.
    fn formulas(&self, i: usize, lets: &mut Vec<(String, String)>) -> (String, String) {
        let p = &self.parts[i];
        let n = i + 1;
        let kept = self.kept();
        let val = |id: &str, x: f32| {
            let id = format!("{id}{n}");
            if kept.iter().any(|s| s.id == id) { id } else { num(x) }
        };
        let (number, width, amount) = (val("number", p.number), val("width", p.width), val("amount", p.amount));
        let mut set = |name: &str, f: String| {
            let name = format!("{name}{n}");
            lets.push((name.clone(), f));
            name
        };
        let reacts = p.react != React::Nothing;
        let level = p.react.level();
        let sized = reacts && p.change == Change::Size;
        // Bigger on the hit: a stretch for shapes, a boost for heights.
        let z = if sized { set("z", format!("1 + {amount} * {level}")) } else { "1".into() };
        let tall = if sized { format!("(1 - 0.6 * {amount} + 1.1 * {amount} * {level})") } else { "1".into() };
        let t = if p.has_speed() {
            let speed = val("speed", p.speed);
            let jump = if reacts && p.change == Change::Jump { format!(" + {amount} * {level} * 0.6") } else { String::new() };
            set("t", format!("beat * {speed}{jump}"))
        } else {
            "0".into()
        };
        use Move::*;
        // Where a pattern has got to: `along` counts how many go by.
        let phase = |along: String| match p.moves {
            Outwards | Right | Down | Clockwise | Forwards => format!("{along} - {t}"),
            Inwards | Left | Up | Anticlockwise | Backwards => format!("{along} + {t}"),
            InAndOut => format!("{along} - 0.5 * sin({t} * 2 * pi)"),
            _ => along,
        };
        // Lit near every whole number.
        let bands = |x: &str| format!("smooth(1 - {width}, 1 - {width} * 0.5, abs(fract({x}) - 0.5) * 2)");
        let across = if matches!(p.moves, Down | Up) { "v" } else { "u" };
        let (mut light, colour) = match p.shape {
            Shape::Rings | Shape::Frames => {
                let d = if p.shape == Shape::Rings { "len(u - 0.5, v - 0.5)" } else { "max(abs(u - 0.5), abs(v - 0.5))" };
                let d = set("d", d.into());
                let x = set("p", phase(format!("{d} * {number} * 1.4 / {z}")));
                (format!("{} * (1 - {d} * 0.6)", bands(&x)), format!("{d} * 1.2"))
            }
            Shape::Stripes => {
                let x = set("p", phase(format!("({across} - 0.5) * {number} / {z}")));
                (bands(&x), format!("{across} * 0.75"))
            }
            Shape::Spiral => {
                let d = set("d", "len(u - 0.5, v - 0.5)".into());
                let x = set("p", phase(format!("(atan2(v - 0.5, u - 0.5) / (2 * pi) + 0.5) * floor({number}) + {d} * 2.5 / {z}")));
                (bands(&x), format!("{d} * 1.2"))
            }
            Shape::Wash => {
                let along = if p.moves == Outwards { "len(u - 0.5, v - 0.5) * 1.4" } else { across };
                let x = set("p", phase(format!("{along} * {number} / {z}")));
                (format!("1 - {width} * (0.5 - 0.5 * cos({x} * 2 * pi))"), format!("{x} * 0.5"))
            }
            Shape::Columns => {
                let c = set("c", format!("u * floor({number})"));
                let h = if p.moves == Still { format!("rand(floor({c}), {n})") } else { format!("noise(floor({c}) * 7.3 + {n}, {t} * 2)") };
                (format!("smooth(0, 0.08, (0.15 + 0.85 * {h}) * {tall} - (1 - v)) * step(fract({c}), {width})"), "(1 - v) * 0.75".into())
            }
            Shape::Flames => {
                let (up, sign) = if p.moves == Down { ("v", "-") } else { ("(1 - v)", "+") };
                let h = set("h", format!("(noise(u * {number}, v * {number} * 0.6 {sign} {t} * 2) * 0.65 + noise(u * {number} * 2, v * {number} * 1.2 {sign} {t} * 3) * 0.35) * 0.95 + 0.5 - {up} * 1.3 / ((0.3 + 1.1 * {width}) * {tall})"));
                (format!("smooth(0.05, 0.6, {h})"), format!("clamp({h}, 0, 1) * 0.75"))
            }
            Shape::StripFlames => {
                let (along, sign) = if p.moves == Backwards { ("(1 - x)", "+") } else { ("x", "-") };
                let h = set("h", format!("(noise(x * {number} {sign} {t} * 2, strip * 7.3 + {t}) * 0.7 + noise(x * {number} * 2.3 {sign} {t} * 3, strip * 3.1) * 0.3) * 0.95 + 0.55 - {along} * 1.25 / ((0.3 + 1.1 * {width}) * {tall})"));
                (format!("smooth(0.05, 0.6, {h})"), format!("clamp({h}, 0, 1) * 0.75"))
            }
            Shape::Sparkles | Shape::StripSparkles => {
                // A grid of spots; which are lit is drawn by lot.
                let (gx, gy) = if p.shape == Shape::Sparkles { ("floor(u * 32)", "v * 18") } else { ("strip * 3", "x * 48") };
                let new = if p.by_hits() {
                    p.react.count().unwrap_or("0").to_string()
                } else if p.moves == NewSpots {
                    format!("floor({t} * 2)")
                } else {
                    "0".into()
                };
                let new = set("n", format!("{new} * 37 + {n}"));
                let gy = match p.moves {
                    Down | Forwards => format!("floor({gy} - {t} * 8)"),
                    Up | Backwards => format!("floor({gy} + {t} * 8)"),
                    _ => format!("floor({gy})"),
                };
                let lot = set("r", format!("rand({gx} + {new}, {gy} + {new})"));
                let many = if sized { format!("{number} * (1 + 2 * {amount} * {level})") } else { number.clone() };
                let fade = if p.moves == NewSpots && !p.by_hits() { format!(" * (1 - fract({t} * 2))") } else { String::new() };
                (format!("({lot} < {many}){fade}"), format!("{lot} / {number} * 0.75"))
            }
            Shape::Comets => {
                let along = if matches!(p.moves, Outwards | Inwards) { "abs(x - 0.5) * 2" } else { "x" };
                let x = set("p", phase(format!("{along} * floor({number})")));
                // The tail is on the side it came from.
                let behind = if matches!(p.moves, Inwards | Backwards) { format!("fract({x})") } else { format!("1 - fract({x})") };
                (format!("clamp(1 - ({behind}) / ({width} * {z}), 0, 1)"), "x * 0.75".into())
            }
            Shape::Blocks => {
                let along = if matches!(p.moves, Outwards | Inwards) { "abs(x - 0.5)" } else { "x" };
                let x = set("p", phase(format!("{along} * {number} / {z}")));
                (bands(&x), "x * 0.75".into())
            }
            Shape::Filling => {
                let from = if p.moves == Backwards { "(1 - x)" } else { "x" };
                let full = match p.moves {
                    Bouncing => format!("0.5 - 0.5 * cos({t} * 2 * pi)"),
                    Still => "0.7".into(),
                    _ => format!("fract({t})"),
                };
                (format!("smooth(0.04, 0, {from} - ({full}) * {tall})"), "x * 0.75".into())
            }
        };
        if reacts && p.change == Change::Brightness {
            light = format!("({light}) * (1 - {amount} + {amount} * {level})");
        }
        let light = set("light", light);
        let colour = match (self.colour, p.slot) {
            (Colouring::Palette, Some(s)) => num(s as f32 * 0.25),
            (Colouring::Fire, _) => format!("clamp({colour}, 0, 1) * 0.16"),
            _ => colour,
        };
        (light, colour)
    }

    /// The effect file for these choices.
    pub fn file(&self, d: &Details) -> String {
        let mut lets = Vec::new();
        let made: Vec<(String, String)> = (0..self.parts.len()).map(|i| self.formulas(i, &mut lets)).collect();
        let (light, colour) = match &made[..] {
            [a, b] if self.join == Join::Add => (format!("max({}, {})", a.0, b.0), format!("if({} > {}, {}, {})", b.0, a.0, b.1, a.1)),
            [a, b] => (format!("{} * (1 - {})", a.0, b.0), a.1.clone()),
            [a, ..] => a.clone(),
            [] => ("0".into(), "0".into()),
        };
        let shapes: &[&str] = if self.is_strip() { &["line", "loop", "panel"] } else { &["panel", "loop", "line", "spot"] };
        let energy = |s: Section| match s {
            Section::Groove => (0.3f32, 0.8f32),
            Section::Melodic => (0.0, 0.5),
            Section::BuildUp => (0.4, 0.9),
            Section::Pause => (0.0, 0.4),
            Section::Drop => (0.6, 1.0),
        };
        let lo = d.suits.iter().map(|s| energy(*s).0).fold(1.0, f32::min);
        let hi = d.suits.iter().map(|s| energy(*s).1).fold(lo, f32::max);
        let role = match self.parts.first().map(|p| p.shape) {
            Some(Shape::Wash) => "wash",
            Some(Shape::Sparkles | Shape::StripSparkles) => "accent",
            _ => "motion",
        };
        let settings: Vec<_> = self.kept().iter().map(|s| serde_json::json!({ "id": s.id, "name": s.name, "min": s.min, "max": s.max, "default": s.value })).collect();
        let mut f = serde_json::json!({
            "format": 1, "id": d.id, "version": d.version, "name": d.name.trim(), "about": self.says(), "made_by": "Kickline's effect maker", "licence": "Its maker's",
            "kind": if self.is_strip() { "strip" } else { "canvas" }, "role": role, "energy": [lo, hi],
            "suits": d.suits.iter().map(|s| file::part_name(*s)).collect::<Vec<_>>(), "shapes": shapes, "strobe": d.strobe,
            "settings": settings, "let": lets, "brightness": light, "maker": self,
        });
        match self.colour {
            Colouring::Clip => {}
            Colouring::Palette => f["colour"] = serde_json::json!({ "palette": colour }),
            Colouring::Rainbow | Colouring::Fire => f["colour"] = serde_json::json!({ "hue": colour }),
        }
        serde_json::to_string_pretty(&f).unwrap_or_default()
    }

    /// Ready to draw, for the maker's previews.
    pub fn effect(&self) -> Result<EffectFile, String> {
        EffectFile::read(&self.file(&Details { id: "preview".into(), name: "Preview".into(), version: 1, suits: vec![Section::Groove], strobe: false }))
    }
}

/// What a file needs beside the choices.
#[derive(Clone, Debug, PartialEq)]
pub struct Details {
    pub id: String,
    pub name: String,
    pub version: u32,
    pub suits: Vec<Section>,
    pub strobe: bool,
}

/// An id for a new effect called this: "Kick rings!" as "my-kick-rings", or
/// "my-kick-rings-2" when that is taken.
/// Two people's "My rings" get different ones, so sharing doesn't replace
/// anything: `salt` is any number that differs each time.
pub fn new_id(name: &str, salt: u32, taken: &dyn Fn(&str) -> bool) -> String {
    let mut s = String::from("my");
    for w in name.to_lowercase().split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).skip_while(|w| *w == "my") {
        s.push('-');
        s.push_str(w);
    }
    s.truncate(30);
    let s = if s == "my" { "my-effect".to_string() } else { s.trim_end_matches('-').to_string() };
    let tail = |n: u32| (0..4).map(|k| char::from_digit(n.wrapping_mul(2_654_435_761) / 36u32.pow(k) % 36, 36).unwrap_or('0')).collect::<String>();
    (0..).map(|n| format!("{s}-{}", tail(salt.wrapping_add(n)))).find(|s| !taken(s)).unwrap_or(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::AudioBands;
    use crate::frame::Frame;
    use crate::fx::{check, formula, Player};
    use crate::palette::Paint;
    use crate::strip::StripPixel;
    use std::sync::Arc;

    fn all_shapes() -> impl Iterator<Item = Shape> {
        Shape::PICTURES.into_iter().chain(Shape::STRIPS)
    }

    fn lights(e: &Arc<EffectFile>, beat: f64, audio: &AudioBands) -> Vec<f32> {
        let p = Player::new(e.clone(), &Default::default(), Paint::WHITE, beat, audio, &[[1.0; 3]; 4]);
        if e.is_strip() {
            return (0..144).map(|i| p.shade(StripPixel { fixture: i / 48, fixtures: 3, index: i % 48, count: 48, x: (i % 48) as f32 / 47.0, y: 0.0 }).a).collect();
        }
        let mut f = Frame::transparent(32, 18);
        p.draw(&mut f);
        f.pixels.iter().map(|p| p.a).collect()
    }

    /// Every choice there is, one shape at a time.
    fn every_choice(mut see: impl FnMut(&Recipe)) {
        for shape in all_shapes() {
            for moves in shape.moves() {
                for react in React::ALL {
                    for change in Change::ALL {
                        for colour in Colouring::ALL {
                            let mut r = Recipe::new(shape);
                            r.colour = colour;
                            r.parts[0] = Part { moves: *moves, react, change, ..r.parts[0] };
                            if r.parts[0].can_change(change) {
                                see(&r);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn every_choice_makes_an_effect_that_shows() {
        let mut n = 0;
        every_choice(|r| {
            let e = Arc::new(r.effect().unwrap_or_else(|e| panic!("{e}: {r:?}")));
            let lit = (0..16).map(|b| lights(&e, b as f64 * 0.55, &check::sound(b as f64 * 0.55)).into_iter().fold(0.0, f32::max)).fold(0.0, f32::max);
            assert!(lit > 0.3, "{lit}: {r:?}");
            n += 1;
        });
        assert!(n > 1000);
    }

    #[test]
    fn moving_ones_move_and_reacting_ones_react() {
        every_choice(|r| {
            if r.colour != Colouring::Palette {
                return;
            }
            let p = r.parts[0];
            let e = Arc::new(r.effect().unwrap());
            let differ = |a: &[f32], b: &[f32]| a.iter().zip(b).any(|(a, b)| (a - b).abs() > 0.04);
            let quiet = AudioBands::default();
            if p.has_speed() && !(p.react != React::Nothing && p.change == Change::Brightness) {
                assert!((1..8).any(|k| differ(&lights(&e, 0.0, &quiet), &lights(&e, k as f64 * 0.3, &quiet))), "doesn't move: {r:?}");
            }
            if p.react != React::Nothing && p.react != React::Beat {
                let mut loud = quiet;
                for b in [crate::audio::AudioBand::Kick, crate::audio::AudioBand::Snare, crate::audio::AudioBand::HiHat, crate::audio::AudioBand::Bass] {
                    loud.set(b, 1.0);
                }
                assert!([0.3, 0.6, 1.4].iter().any(|b| differ(&lights(&e, *b, &quiet), &lights(&e, *b, &loud))), "doesn't react: {r:?}");
            }
        });
    }

    #[test]
    fn two_shapes_together_fit_in_a_file() {
        for a in all_shapes() {
            for b in a.family() {
                for join in [Join::Add, Join::Cut] {
                    let mut r = Recipe::new(a);
                    r.parts.push(Part::new(*b));
                    r.join = join;
                    for p in &mut r.parts {
                        (p.react, p.change) = (React::Kick, Change::Size);
                    }
                    r.keep = r.sliders().iter().map(|s| s.id.clone()).collect();
                    let e = r.effect().unwrap_or_else(|e| panic!("{e}: {a:?} and {b:?}"));
                    assert!(e.settings.len() <= file::MAX_SETTINGS);
                    let mut names: Vec<_> = e.settings.iter().map(|s| s.name.clone()).collect();
                    names.sort();
                    names.dedup();
                    assert_eq!(names.len(), e.settings.len(), "{names:?}");
                }
            }
        }
    }

    #[test]
    fn a_second_shape_adds_or_cuts() {
        let mut r = Recipe::new(Shape::Wash);
        r.parts[0].width = 0.0;
        r.parts.push(Part { moves: Move::Still, ..Part::new(Shape::Stripes) });
        let lit = |r: &Recipe| lights(&Arc::new(r.effect().unwrap()), 0.0, &AudioBands::default()).iter().filter(|x| **x > 0.5).count();
        assert_eq!(lit(&r), 32 * 18);
        r.join = Join::Cut;
        assert!((50..32 * 18 - 50).contains(&lit(&r)));
    }

    #[test]
    fn the_choices_come_back_out_of_the_file() {
        let mut r = Recipe::new(Shape::Comets);
        r.parts[0].react = React::Snare;
        r.parts.push(Part { slot: Some(3), ..Part::new(Shape::StripSparkles) });
        r.keep = vec!["speed1".into(), "width1".into()];
        let d = Details { id: "my-x".into(), name: " X ".into(), version: 7, suits: vec![Section::Groove, Section::Drop], strobe: true };
        let e = EffectFile::read(&r.file(&d)).unwrap();
        assert_eq!(e.recipe(), Some(r));
        assert_eq!((e.name.as_str(), e.version, e.tags.strobe), ("X", 7, true));
        assert!(e.tags.suits(Section::Drop) && !e.tags.suits(Section::Pause));
        assert_eq!(e.settings.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["speed1", "width1"]);
        // A file with choices this Kickline doesn't know still plays; it just can't be opened in the maker.
        let odd = EffectFile::read(&Recipe::new(Shape::Rings).file(&d).replace("\"shape\": \"rings\"", "\"shape\": \"dragons\"")).unwrap();
        assert_eq!(odd.recipe(), None);
        // Nonsense numbers are put right.
        let mut wild = Recipe::new(Shape::Rings);
        wild.parts[0] = Part { number: 9e9, speed: f32::NAN, amount: -3.0, moves: Move::Forwards, slot: Some(9), ..wild.parts[0] };
        let m = wild.mended().unwrap().parts[0];
        assert_eq!((m.number, m.speed, m.amount, m.moves, m.slot), (8.0, 0.5, 0.0, Move::Outwards, None));
        assert_eq!(Recipe { parts: vec![], ..Recipe::new(Shape::Rings) }.mended(), None);
    }

    #[test]
    fn the_starting_points_are_good_and_dont_strobe() {
        for (name, _, r) in Recipe::starts() {
            let d = Details { id: "x".into(), name: name.into(), version: 1, suits: vec![Section::Groove], strobe: false };
            assert_eq!(check::problems(&r.file(&d)), Vec::<String>::new(), "{name}");
        }
    }

    #[test]
    fn ids_are_safe_and_free() {
        let id = |name: &str, salt| new_id(name, salt, &|_| false);
        assert!(id("Kick rings!", 1).starts_with("my-kick-rings-"));
        assert!(id("My rings", 1).starts_with("my-rings-"));
        assert!(id("炎 🔥", 1).starts_with("my-effect-"));
        let many: std::collections::BTreeSet<String> = (0..500).map(|s| id("Rings", s)).collect();
        assert!(many.len() > 495, "{}", many.len());
        let first = id("Rings", 7);
        assert_ne!(new_id("Rings", 7, &|s| s == first), first);
        assert!(many.iter().all(|s| file::is_id(s)) && file::is_id(&id(&"very long name ".repeat(9), 3)));
        assert!(!formula::is_taken("speed1"));
    }

    #[test]
    fn changing_shape_keeps_what_still_makes_sense() {
        let mut p = Part { moves: Move::Inwards, speed: 1.0, react: React::Kick, ..Part::new(Shape::Rings) };
        p.become_shape(Shape::Frames);
        assert_eq!((p.moves, p.speed, p.react), (Move::Inwards, 1.0, React::Kick));
        p.become_shape(Shape::Columns);
        assert_eq!((p.moves, p.number), (Move::Bouncing, 8.0));
    }

    /// Pictures of every starting point and move, for looking at: KICKLINE_OUT is a folder.
    #[test]
    #[ignore]
    fn maker_sheet() {
        let out = std::env::var("KICKLINE_OUT").unwrap();
        let pal = [[1.0, 0.13, 0.0], [1.0, 0.5, 0.0], [1.0, 0.76, 0.0], [1.0, 0.0, 0.25]];
        for shape in all_shapes() {
            for (m, mv) in shape.moves().iter().enumerate() {
                let start = Recipe::starts().into_iter().find(|s| s.2.parts[0].shape == shape).map_or(Recipe::new(shape), |s| s.2);
                let mut r = start;
                r.parts[0].moves = *mv;
                let e = Arc::new(r.effect().unwrap());
                for (k, beat) in [8.02, 8.4].into_iter().enumerate() {
                    let p = Player::new(e.clone(), &Default::default(), Paint::Slot(1), beat, &check::sound(beat), &pal);
                    let mut f = Frame::transparent(64, 36);
                    if e.is_strip() {
                        for i in (0..64 * 36).filter(|i| (i / 64) % 6 < 3) {
                            f.pixels[i] = p.shade(StripPixel { fixture: i / 64 / 6, fixtures: 6, index: i % 64, count: 64, x: (i % 64) as f32 / 63.0, y: 0.0 });
                        }
                    } else {
                        p.draw(&mut f);
                    }
                    let mut ppm = b"P6 64 36 255\n".to_vec();
                    ppm.extend(f.pixels.iter().flat_map(|c| [c.r * c.a, c.g * c.a, c.b * c.a].map(|x| (x * 255.0) as u8)));
                    std::fs::write(format!("{out}/{}-{}{shape:?}-{m}-{k}.ppm", u8::from(e.is_strip()), shape as u8 + 10), ppm).unwrap();
                }
            }
        }
    }
}
