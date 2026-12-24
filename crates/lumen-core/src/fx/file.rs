//! The effect file (`.kickfx`): JSON holding a name, what the effect is good
//! for, its settings, and the formulas that draw it.

use super::formula::{self, Program};
use crate::scenes::{Role, Tags};
use crate::sections::Section;
use crate::shape::Shape;
use serde::Deserialize;

/// The newest file format this Kickline can read.
pub const FORMAT: u32 = 1;
pub const MAX_BYTES: usize = 64 * 1024;
pub const MAX_SETTINGS: usize = 8;
/// Strip effects are worked out light by light, so they get fewer steps.
pub const MAX_STRIP_STEPS: usize = 192;
/// What `beat` and the hit counters wrap at, so they stay exact.
pub const WRAP: u32 = 4096;

/// Numbers every effect gets, in slot order; then the ones for its kind, then its settings.
pub const COMMON: [&str; 12] = ["beat", "kick", "snare", "hats", "sub", "bass", "lowmid", "highmid", "high", "kicks", "snares", "hatcount"];
pub const CANVAS: [&str; 2] = ["u", "v"];
pub const STRIP: [&str; 6] = ["x", "y", "strip", "strips", "pixel", "pixels"];
pub const MAX_INPUTS: usize = COMMON.len() + STRIP.len() + MAX_SETTINGS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A picture laid over the lights.
    Canvas,
    /// Runs along each strip.
    Strip,
}

/// Where the colour comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Colour {
    /// The clip's own colour.
    Clip,
    /// A formula: 0..1 across the four palette colours.
    Palette,
    /// A formula: 0..1 round the rainbow.
    Hue,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    pub id: String,
    pub name: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
}

/// An effect, read and ready to draw.
#[derive(Clone, Debug)]
pub struct EffectFile {
    /// The file format it was written in.
    pub format: u32,
    pub id: String,
    pub version: u32,
    pub name: String,
    pub about: String,
    pub made_by: String,
    pub licence: String,
    pub kind: Kind,
    pub tags: Tags,
    pub shapes: Vec<String>,
    pub settings: Vec<Setting>,
    pub colour: Colour,
    /// Outputs: brightness, then the colour formula if there is one.
    pub program: Program,
    in_silence: bool,
    maker: Option<serde_json::Value>,
}

/// Drawn small at sixteen moments with every sound at nothing: is there some light at nearly all of them?
fn glows_in_silence(program: &Program, kind: Kind, settings: &[Setting]) -> bool {
    let own = COMMON.len() + if kind == Kind::Strip { STRIP.len() } else { CANVAS.len() };
    let mut ins = [0.0; MAX_INPUTS];
    for (i, s) in settings.iter().enumerate() {
        ins[own + i] = s.default;
    }
    let mut out = [0.0; 2];
    let lit = (0..16).filter(|k| {
        ins[0] = *k as f32 * 1.75;
        (0..4).any(|row| {
            (0..16).any(|at| {
                let (x, y) = ((at as f32 + 0.5) / 16.0, (row as f32 + 0.5) / 4.0);
                match kind {
                    Kind::Canvas => ins[COMMON.len()..own].copy_from_slice(&[x, y]),
                    Kind::Strip => ins[COMMON.len()..own].copy_from_slice(&[x, 0.5, row as f32, 4.0, at as f32, 16.0]),
                }
                program.run(&ins, &mut out);
                out[0] > 0.1
            })
        })
    });
    lit.count() >= 14
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    format: u32,
    id: String,
    version: u32,
    name: String,
    about: String,
    made_by: String,
    licence: String,
    kind: Kind,
    role: String,
    energy: (f32, f32),
    suits: Vec<String>,
    shapes: Vec<String>,
    #[serde(default)]
    strobe: bool,
    #[serde(default)]
    settings: Vec<Setting>,
    #[serde(default, rename = "let")]
    lets: Vec<(String, String)>,
    brightness: String,
    colour: Option<RawColour>,
    /// The choices it was made from, when it was made in the maker.
    #[serde(default)]
    maker: Option<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum RawColour {
    Palette(String),
    Hue(String),
}

/// Small letters, digits and dashes, so an id is always a safe file name.
pub fn is_id(s: &str) -> bool {
    (1..=40).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

/// A part of a song, as files name it.
pub fn part_name(s: Section) -> &'static str {
    match s {
        Section::Groove => "groove",
        Section::Melodic => "melodic",
        Section::BuildUp => "build-up",
        Section::Pause => "pause",
        Section::Drop => "drop",
    }
}

fn part(s: &str) -> Option<Section> {
    Some(match s {
        "groove" => Section::Groove,
        "melodic" => Section::Melodic,
        "build-up" => Section::BuildUp,
        "pause" => Section::Pause,
        "drop" => Section::Drop,
        _ => return None,
    })
}

/// Text shown on screen: one short line.
fn line(what: &str, s: &str, most: usize) -> Result<(), String> {
    if s.trim().is_empty() {
        return Err(format!("\"{what}\" is empty"));
    }
    if s.chars().count() > most || s.chars().any(|c| c.is_control()) {
        return Err(format!("\"{what}\" must be one line of at most {most} letters"));
    }
    Ok(())
}

impl EffectFile {
    pub fn read(text: &str) -> Result<EffectFile, String> {
        if text.len() > MAX_BYTES {
            return Err("The file is too big (64 KB at most)".into());
        }
        // The format first, on its own: a newer file may hold things this one can't name.
        #[derive(Deserialize)]
        struct Format {
            format: u32,
        }
        let f: Format = serde_json::from_str(text).map_err(|e| format!("Not an effect file: {e}"))?;
        if f.format > FORMAT {
            return Err("Needs a newer Kickline".into());
        }
        let r: Raw = serde_json::from_str(text).map_err(|e| format!("Something is wrong in the file: {e}"))?;
        if !is_id(&r.id) {
            return Err(format!("The id \"{}\" may only hold small letters, digits and dashes (40 at most)", r.id.chars().take(40).collect::<String>()));
        }
        line("name", &r.name, 32)?;
        line("about", &r.about, 100)?;
        line("made_by", &r.made_by, 60)?;
        line("licence", &r.licence, 40)?;
        let role = match r.role.as_str() {
            "wash" => Role::Wash,
            "motion" => Role::Motion,
            "accent" => Role::Accent,
            o => return Err(format!("The role \"{o}\" isn't one of wash, motion, accent")),
        };
        let (lo, hi) = r.energy;
        if !(0.0..=1.0).contains(&lo) || !(0.0..=1.0).contains(&hi) || lo > hi {
            return Err("\"energy\" must be two numbers from 0 to 1, the smaller one first".into());
        }
        let mut sections = 0;
        for s in &r.suits {
            let p = part(s).ok_or_else(|| format!("\"{s}\" isn't a part of a song (groove, melodic, build-up, pause, drop)"))?;
            sections |= 1 << p.index();
        }
        if sections == 0 {
            return Err("\"suits\" is empty: name at least one part of a song".into());
        }
        if let Some(s) = r.shapes.iter().find(|s| !["panel", "line", "loop", "spot"].contains(&s.as_str())) {
            return Err(format!("\"{s}\" isn't a shape (panel, line, loop, spot)"));
        }
        if r.settings.len() > MAX_SETTINGS {
            return Err(format!("Too many settings ({MAX_SETTINGS} at most)"));
        }
        let mut names: Vec<&str> = COMMON.to_vec();
        match r.kind {
            Kind::Canvas => names.extend(CANVAS),
            Kind::Strip => names.extend(STRIP),
        }
        for s in &r.settings {
            line("name of a setting", &s.name, 24)?;
            if !formula::is_name(&s.id) || formula::is_taken(&s.id) || names.contains(&s.id.as_str()) {
                return Err(format!("The setting \"{}\" needs another id", s.name));
            }
            if !(s.min.is_finite() && s.max.is_finite() && s.min < s.max && (s.min..=s.max).contains(&s.default)) {
                return Err(format!("The setting \"{}\" needs min below max, and a default between them", s.name));
            }
            names.push(&s.id);
        }
        let mut out = vec![r.brightness.as_str()];
        let colour = match &r.colour {
            None => Colour::Clip,
            Some(RawColour::Palette(f)) => {
                out.push(f);
                Colour::Palette
            }
            Some(RawColour::Hue(f)) => {
                out.push(f);
                Colour::Hue
            }
        };
        let program = formula::compile(&names, &r.lets, &out).map_err(|e| format!("A formula is wrong: {e}"))?;
        if r.kind == Kind::Strip && program.steps() > MAX_STRIP_STEPS {
            return Err(format!("The formulas are too long for a strip effect: {} steps, {MAX_STRIP_STEPS} at most", program.steps()));
        }
        Ok(EffectFile {
            format: r.format,
            id: r.id,
            version: r.version,
            name: r.name,
            about: r.about,
            made_by: r.made_by,
            licence: r.licence,
            kind: r.kind,
            tags: Tags { role, energy: (lo, hi), sections, strobe: r.strobe },
            shapes: r.shapes,
            in_silence: glows_in_silence(&program, r.kind, &r.settings),
            settings: r.settings,
            colour,
            program,
            maker: r.maker,
        })
    }

    /// Does it read on a group of this shape?
    pub fn fits(&self, s: Shape) -> bool {
        let want = match s {
            Shape::Mixed => return true,
            Shape::Panel => "panel",
            Shape::Line { .. } => "line",
            Shape::Loop => "loop",
            Shape::Spot => "spot",
        };
        self.shapes.iter().any(|x| x == want)
    }

    /// The choices it was made from, if it can be opened in the maker.
    pub fn recipe(&self) -> Option<super::maker::Recipe> {
        serde_json::from_value::<super::maker::Recipe>(self.maker.clone()?).ok()?.mended()
    }

    /// The parts of a song it suits.
    pub fn parts(&self) -> Vec<Section> {
        Section::ALL.into_iter().filter(|s| self.tags.suits(*s)).collect()
    }

    /// Does it still show something with no music playing? (Many listen a
    /// little, to swell on the kick, and are fine without.)
    pub fn shows_in_silence(&self) -> bool {
        self.in_silence
    }

    pub fn is_strip(&self) -> bool {
        self.kind == Kind::Strip
    }

    /// Which of the browser's categories it belongs in (`scenes::catalog`).
    pub fn category(&self) -> &'static str {
        match (self.kind, self.tags.role) {
            (Kind::Strip, _) => "Along strips",
            (_, Role::Wash) => "Washes",
            (_, Role::Motion) => "Movement",
            (_, Role::Accent) => "On the beat",
        }
    }
}

/// A small effect for tests.
#[cfg(test)]
pub const RIPPLES: &str = include_str!("../../testdata/ripples.kickfx");

#[cfg(test)]
mod tests {
    use super::*;

    fn with(from: &str, to: &str) -> Result<EffectFile, String> {
        assert!(RIPPLES.contains(from), "{from}");
        EffectFile::read(&RIPPLES.replace(from, to))
    }

    #[test]
    fn the_example_reads() {
        let e = EffectFile::read(RIPPLES).unwrap();
        assert_eq!((e.name.as_str(), e.settings[0].default), ("Ripples", 3.0));
        assert!(e.tags.suits(Section::Drop) && !e.tags.suits(Section::Melodic));
        assert!(e.fits(Shape::Panel) && e.fits(Shape::Mixed) && !e.fits(Shape::Spot));
        assert_eq!(e.category(), "Movement");
    }

    #[test]
    fn bad_files_say_why() {
        let bad = [
            ("\"format\": 1", "\"format\": 2, \"sparkles\": true", "Needs a newer Kickline"),
            ("\"ripples\"", "\"../x\"", "id"),
            ("\"min\": 1", "\"min\": 9", "Rings"),
            ("[0.4, 1.0]", "[1.0, 0.0]", "energy"),
            ("\"canvas\"", "\"strip\"", "\"u\""),
            ("\"drop\"]", "\"chorus\"]", "chorus"),
            ("\"panel\"", "\"cube\"", "cube"),
            ("\"motion\"", "\"dance\"", "dance"),
            ("\"id\": \"rings\"", "\"id\": \"beat\"", "Rings"),
            ("\"Ripples\"", "\"\"", "name"),
            ("\"Rings leave", "\"Rings\\nleave", "about"),
            ("(1 - d)", "(1 - q)", "\"q\""),
            ("\"strobe\"", "\"strobes\"", "strobes"),
        ];
        for (from, to, why) in bad {
            let e = with(from, to).err().unwrap_or_else(|| panic!("{to} was read"));
            assert!(e.contains(why), "{to}: {e}");
        }
        assert!(EffectFile::read("hello").unwrap_err().contains("Not an effect file"));
        assert!(EffectFile::read(&" ".repeat(MAX_BYTES + 1)).unwrap_err().contains("too big"));
    }

    #[test]
    fn strip_effects_get_fewer_steps() {
        let strip = |f: &str| EffectFile::read(&RIPPLES.replace("\"canvas\"", "\"strip\"").replace("len(u - 0.5, v - 0.5)", "x").replace("(1 - d)", f));
        assert!(strip("(1 - d)").is_ok());
        assert!(strip(&vec!["x"; 95].join("+")).unwrap_err().contains("too long for a strip"));
    }
}
