//! What a moving head can do besides shining and turning: a colour wheel,
//! gobos, a strobe. Its fixture file says which value has which of them, in
//! the words and marks of whoever wrote it; here that becomes a list of places.

use roxmltree::Node;
use serde::{Deserialize, Serialize};

/// What a channel that Kickline holds still has places for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Places {
    /// The colours of a wheel (or ready-made ones), each with the value that has it in the light.
    Colours(Vec<(u8, [u8; 3])>),
    /// Gobos by name, each with its value; and the value with none of them in the light.
    Gobos { open: u8, gobos: Vec<(u8, String)> },
    /// The value at which it strobes, about `STROBE_HZ` times a second where the file says how fast.
    Strobe(u8),
}

const STROBE_HZ: f32 = 10.0;
/// Where only "slow to fast" is said: this far up.
const FAST: f32 = 0.7;
/// The most places kept of one channel. (Some have a hundred ready-made colours.)
const MOST: usize = 40;

const WHITE: [u8; 3] = [255; 3];

/// A colour by its everyday name. (Longer names first: "light blue" is not "blue".)
const NAMES: [(&str, [u8; 3]); 40] = [
    ("warm white", [255, 214, 170]),
    ("yellow green", [160, 255, 0]),
    ("light yellow", [255, 255, 128]),
    ("dark yellow", [220, 190, 0]),
    ("light purple", [176, 128, 255]),
    ("light orange", [255, 170, 80]),
    ("light green", [128, 255, 128]),
    ("light blue", [64, 160, 255]),
    ("light pink", [255, 160, 208]),
    ("light red", [255, 80, 80]),
    ("dark orange", [255, 96, 0]),
    ("dark green", [0, 160, 0]),
    ("dark blue", [0, 0, 176]),
    ("dark red", [190, 0, 0]),
    ("deep blue", [0, 0, 176]),
    ("deep red", [190, 0, 0]),
    ("sky blue", [64, 160, 255]),
    ("rose red", [255, 0, 100]),
    ("no colour", WHITE),
    ("no color", WHITE),
    ("no function", WHITE),
    ("turquoise", [0, 224, 200]),
    ("lavender", [176, 128, 255]),
    ("magenta", [255, 0, 255]),
    ("fuchsia", [255, 0, 160]),
    ("violet", [128, 0, 255]),
    ("purple", [128, 0, 255]),
    ("orange", [255, 128, 0]),
    ("yellow", [255, 255, 0]),
    ("indigo", [75, 0, 200]),
    ("amber", [255, 176, 0]),
    ("white", WHITE),
    ("green", [0, 255, 0]),
    ("open", WHITE),
    ("pink", [255, 80, 160]),
    ("cyan", [0, 255, 255]),
    ("blue", [0, 0, 255]),
    ("lime", [160, 255, 0]),
    ("aqua", [0, 255, 255]),
    ("red", [255, 0, 0]),
];

/// A range that does something by itself, and isn't a place that stays.
fn moves(text: &str) -> bool {
    ["rotat", "rainbow", "scroll", "spin", "random", "audio", "sound", "chase", "cycl", "shak", "bounc", "speed", "puls", "->", ">", "→", "cw", "increasing", "clockwise", "jump", "gradual"].iter().any(|w| text.contains(w))
}

/// "White (fast)", "Yellow 603" and "Open / white" by the name in them; None for "Red + blue".
fn colour_named(text: &str) -> Option<[u8; 3]> {
    let words: Vec<&str> = text.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty() && !["fast", "slow", "filter", "static", "colour", "color"].contains(w)).collect();
    let plain = words.join(" ");
    if ["open white", "white open"].contains(&plain.as_str()) {
        return Some(WHITE);
    }
    let plain = if words.is_empty() { text.trim() } else { &plain };
    NAMES.iter().find(|n| n.0 == plain).map(|n| n.1).or_else(|| (text.contains("no colo") || text.contains("no function")).then_some(WHITE))
}

fn hex(s: Option<&str>) -> Option<[u8; 3]> {
    let s = s?.strip_prefix('#').filter(|s| s.len() == 6 && s.is_ascii())?;
    let at = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
    Some([at(0)?, at(2)?, at(4)?])
}

/// One range of a channel.
struct Range<'a> {
    min: u8,
    max: u8,
    /// Lower case.
    text: String,
    said: String,
    preset: Option<&'a str>,
    res: [Option<&'a str>; 2],
}

impl Range<'_> {
    fn middle(&self) -> u8 {
        ((self.min as u16 + self.max as u16) / 2) as u8
    }

    /// This far from its first value to its last.
    fn at(&self, k: f32) -> u8 {
        (self.min as f32 + (self.max as f32 - self.min as f32) * k.clamp(0.0, 1.0)).round() as u8
    }
}

fn ranges<'a, 'i: 'a>(ch: Node<'a, 'i>) -> Vec<Range<'a>> {
    let number = |c: &Node<'a, 'i>, name: &str| c.attribute(name).and_then(|v| v.parse::<u8>().ok());
    ch.children()
        .filter(|c| c.has_tag_name("Capability"))
        .filter_map(|c| {
            let said = c.text().unwrap_or("").trim().to_string();
            Some(Range { min: number(&c, "Min")?, max: number(&c, "Max")?, text: said.to_lowercase(), said, preset: c.attribute("Preset"), res: [c.attribute("Res1"), c.attribute("Res2")] })
        })
        .collect()
}

fn colours(all: &[Range]) -> Option<Places> {
    let mut out: Vec<(u8, [u8; 3])> = Vec::new();
    for r in all {
        let rgb = match r.preset {
            Some("ColorMacro") if !["rotat", "rainbow", "scroll", "spin", "random"].iter().any(|w| r.text.contains(w)) => hex(r.res[0]).or_else(|| colour_named(&r.text)),
            None if !moves(&r.text) => colour_named(&r.text),
            _ => None,
        };
        if let Some(c) = rgb.filter(|c| *c != [0; 3] && !out.iter().any(|o| o.1 == *c)) {
            out.push((r.middle(), c));
        }
    }
    out.truncate(MOST);
    (out.len() >= 2).then_some(Places::Colours(out))
}

/// "Rot. gobo 3 (fast)" is "Gobo 3".
fn gobo_name(said: &str) -> String {
    let cut = said.trim_end_matches("(fast)").trim_end_matches("(slow)").trim();
    let lower = cut.to_lowercase();
    match lower.find("gobo") {
        Some(i) if i > 0 && lower.is_ascii() && ["rot", "ind", "sta", "fix", "ani"].iter().any(|w| lower.starts_with(w)) => format!("G{}", &cut[i + 1..]),
        _ => cut.to_string(),
    }
}

fn gobos(all: &[Range], held: u8) -> Option<Places> {
    let (mut open, mut gobos) = (None, Vec::<(u8, String)>::new());
    for r in all {
        let picture = r.preset == Some("GoboMacro");
        if !(picture || r.preset.is_none()) || ["shak", "bounc", "scroll", "rainbow", "rotation", "spin", "speed", "index of", "random", "audio", "->"].iter().any(|w| r.text.contains(w)) {
            continue;
        }
        let is_open = ["open", "no gobo", "empty", "clear", "white"].iter().any(|w| r.text.contains(w)) || ["none", "off", "solid", "spot"].contains(&r.text.as_str()) || r.res[0].is_some_and(|f| f.ends_with("open.svg"));
        if is_open {
            open = open.or(Some(r.middle()));
            continue;
        }
        let name = gobo_name(&r.said);
        // (Without a picture it has to say that it is one.)
        let lower = name.to_lowercase();
        let numbered = lower.strip_prefix("gobo").map_or(lower.as_str(), str::trim).starts_with(|c: char| c.is_ascii_digit());
        if (picture || numbered) && !name.is_empty() && !gobos.iter().any(|g| g.1 == name) {
            gobos.push((r.middle(), name));
        }
    }
    gobos.truncate(MOST);
    (gobos.len() >= 2).then(|| Places::Gobos { open: open.unwrap_or(held), gobos })
}

fn strobe(all: &[Range], preset: Option<&str>) -> Option<Places> {
    let hz = |s: Option<&str>| s.and_then(|s| s.trim_end_matches("Hz").trim().parse::<f32>().ok());
    // Where it says how often: as near as it gets.
    for r in all.iter().filter(|r| r.preset == Some("StrobeFreqRange")) {
        if let (Some(a), Some(b)) = (hz(r.res[0]), hz(r.res[1])) {
            if a != b {
                return Some(Places::Strobe(r.at((STROBE_HZ - a) / (b - a))));
            }
        }
    }
    let steps = all.iter().filter(|r| r.preset == Some("StrobeFrequency")).filter_map(|r| Some((hz(r.res[0])?, r)));
    if let Some((_, r)) = steps.min_by(|a, b| (a.0 - STROBE_HZ).abs().total_cmp(&(b.0 - STROBE_HZ).abs())) {
        return Some(Places::Strobe(r.middle()));
    }
    let up = |r: &Range| match r.preset {
        Some("StrobeSlowToFast" | "StrobeFreqRange") => Some(true),
        Some("StrobeFastToSlow") => Some(false),
        None if r.text.contains("strob") && !["random", "no strob", "puls", "strobe off", "stop"].iter().any(|w| r.text.contains(w)) => {
            Some(!matches!((r.text.find("fast"), r.text.find("slow")), (Some(f), Some(s)) if f < s))
        }
        _ => None,
    };
    if let Some((r, up)) = all.iter().find_map(|r| Some((r, up(r)?))) {
        return Some(Places::Strobe(r.at(if up { FAST } else { 1.0 - FAST })));
    }
    match preset {
        Some("ShutterStrobeSlowFast") => Some(Places::Strobe(179)),
        Some("ShutterStrobeFastSlow") => Some(Places::Strobe(77)),
        _ => None,
    }
}

/// The places of a channel, by its group in the file and its preset.
/// `held`: the safe value it has otherwise.
pub(crate) fn places(ch: Node, group: &str, preset: Option<&str>, shutter: bool, held: u8) -> Option<Places> {
    let all = ranges(ch);
    if shutter || preset.is_some_and(|p| p.starts_with("ShutterStrobe")) || ch.attribute("Name").is_some_and(|n| n.to_lowercase().contains("strobe")) {
        return strobe(&all, preset);
    }
    match group {
        "Colour" => colours(&all),
        "Gobo" => gobos(&all, held),
        _ if preset == Some("ColorMacro") || preset == Some("ColorWheel") => colours(&all),
        _ => None,
    }
}

/// How far apart two colours look, whatever their brightness: by hue, and by how pale they are.
fn apart(a: [f32; 3], b: [f32; 3]) -> f32 {
    let flat = |c: [f32; 3]| {
        let most = c.iter().copied().fold(1e-4, f32::max);
        let [r, g, b] = c.map(|v| v / most);
        (r - g, (r + g) / 2.0 - b)
    };
    let ((ax, ay), (bx, by)) = (flat(a), flat(b));
    ((ax - bx).powi(2) + (ay - by).powi(2)).sqrt()
}

/// The place of the colour nearest to `want` among a wheel's. The one that is
/// in the light now stays while no other is clearly nearer: a wheel is heard.
pub fn nearest(wheel: &[[u8; 3]], want: [f32; 3], now: Option<usize>) -> Option<usize> {
    let far = |i: usize| apart(wheel[i].map(|v| v as f32 / 255.0), want);
    let best = (0..wheel.len()).min_by(|&a, &b| far(a).total_cmp(&far(b)))?;
    Some(now.filter(|&n| n < wheel.len() && far(n) <= far(best) * 1.25 + 0.05).unwrap_or(best))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_go_by_the_name_in_them() {
        let of = |t: &str| colour_named(&t.to_lowercase());
        assert_eq!([of("Yellow 603"), of("White (fast)"), of("Open / white"), of("Light Blue"), of("No function")], [Some([255, 255, 0]), Some(WHITE), Some(WHITE), Some([64, 160, 255]), Some(WHITE)]);
        assert_eq!([of("Red / Green"), of("Color 3"), of("CTC 5500"), of("")], [None; 4]);
    }

    #[test]
    fn the_wheel_goes_to_the_nearest_colour_and_does_not_waver() {
        // White, red, yellow, green, cyan, blue, magenta.
        let wheel = [[255, 255, 255], [255, 0, 0], [255, 255, 0], [0, 255, 0], [0, 255, 255], [0, 0, 255], [255, 0, 255]];
        let go = |c: [f32; 3], now| nearest(&wheel, c, now).unwrap();
        assert_eq!(go([0.9, 0.1, 0.0], None), 1);
        assert_eq!(go([0.05, 0.0, 0.2], None), 5, "however dark it is");
        assert_eq!(go([0.8, 0.8, 0.75], None), 0);
        // Orange lies between red and yellow: whichever is there stays.
        let orange = [1.0, 0.52, 0.0];
        assert_eq!([go(orange, Some(1)), go(orange, Some(2))], [1, 2]);
        assert_eq!(go(orange, Some(5)), go(orange, None));
        assert_eq!(nearest(&[], orange, None), None);
    }

    #[test]
    fn gobos_have_short_names() {
        assert_eq!(["Rot. Gobo 3", "Gobo 2 (fast)", "Indexed Gobo 1", "Gobo 5 (dichroic)", "Dots"].map(gobo_name), ["Gobo 3", "Gobo 2", "Gobo 1", "Gobo 5 (dichroic)", "Dots"]);
    }
}
