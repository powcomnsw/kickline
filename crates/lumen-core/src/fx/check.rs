//! Is an effect file good enough for the library? Each one is played to a
//! made-up beat on a few kinds of light: it has to show something, change, and
//! say so if it flashes.
//!
//! The flash check follows the usual rule for photosensitive viewers: more
//! than three flashes a second over a good part of what can be seen. It looks
//! at stretches of the first 4,000 beats, so it can miss one that is made to
//! hide; the library is also looked over by a person.

use super::clip::Player;
use super::file::EffectFile;
use crate::audio::{AudioBand, AudioBands};
use crate::frame::{Frame, Rgba};
use crate::palette::{Paint, Rgb};
use crate::strip::StripPixel;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Pictures looked at per beat, on average: about 100 a second at 180 BPM.
const PER_BEAT: usize = 32;
/// Stretches of beats watched: (from, how many).
const STRETCHES: [(usize, usize); 3] = [(0, 8), (117, 8), (2050, 8)];
/// How far a part of the rig has to swing, in any one colour, to count as a flash.
const SWING: f32 = 0.2;
/// The tempo flashes are counted at, and how many a second are too many.
const BPM: f32 = 180.0;
const MOST_FLASHES_A_SECOND: f32 = 3.0;
/// A rig is watched in sixteen parts, and three of them flashing is too many;
/// a single strip in four, and one is (so a part always has plenty of lights,
/// and sparkles even out).
const PARTS: usize = 16;
/// Four colours that share no channel's brightness, so a change of colour shows.
const COLOURS: [Rgb; 4] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.3], [0.2, 0.3, 1.0], [1.0, 0.8, 0.6]];

/// A made-up beat: a kick on every beat, a snare on two and four, hats between.
pub fn sound(beat: f64) -> AudioBands {
    let mut a = AudioBands::default();
    let beat = beat.max(0.0);
    let ph = beat.fract() as f32;
    let hit = |since: f32| (1.0 - since * 2.5).max(0.0);
    let n = beat.floor() as u64;
    a.set(AudioBand::Kick, hit(ph));
    a.set(AudioBand::Snare, if n % 2 == 1 { hit(ph) } else { 0.0 });
    a.set(AudioBand::HiHat, hit((ph + 0.5).fract()));
    a.set(AudioBand::Sub, 0.3 + 0.6 * hit(ph));
    a.set(AudioBand::Bass, 0.8 - 0.5 * hit(ph));
    a.set(AudioBand::LowMid, 0.5);
    a.set(AudioBand::HighMid, 0.4);
    a.set(AudioBand::High, 0.3 + 0.4 * hit((ph + 0.5).fract()));
    a.hits = [n + 1, n.div_ceil(2), (beat + 0.5).floor() as u64, n + 1, n / 4 + 1];
    a
}

type Settings = BTreeMap<String, f32>;
/// Lights across and down (for a strip effect: along each strip, and how many strips).
type Rig = (usize, usize);

/// The colour of every light, for one moment.
fn lights(e: &Arc<EffectFile>, settings: &Settings, (w, h): Rig, beat: f64) -> Vec<Rgb> {
    let p = Player::new(e.clone(), settings, Paint::WHITE, beat, &sound(beat), &COLOURS);
    let seen = |c: Rgba| [c.r * c.a, c.g * c.a, c.b * c.a];
    if e.is_strip() {
        let at = |i: usize| StripPixel { fixture: i / w, fixtures: h, index: i % w, count: w, x: (i % w) as f32 / (w - 1) as f32, y: 0.0 };
        (0..w * h).map(|i| seen(p.shade(at(i)))).collect()
    } else {
        let mut f = Frame::transparent(w, h);
        p.draw(&mut f);
        f.pixels.into_iter().map(seen).collect()
    }
}

/// How many parts flashing is too many.
fn too_many((_, h): Rig) -> usize {
    if h < 4 { 1 } else { 3 }
}

/// Which part of the rig a light is in: a 4 × 4 grid, or four lengths of one strip.
fn part_of(i: usize, (w, h): Rig) -> usize {
    let (x, y) = (i % w, i / w);
    if h < 4 {
        x * 4 / w
    } else {
        (y * 4 / h) * 4 + x * 4 / w
    }
}

/// Counts swings up and down of one number.
#[derive(Clone, Copy)]
struct Swings {
    low: f32,
    high: f32,
    rising: Option<bool>,
    n: u32,
}

impl Swings {
    const NEW: Swings = Swings { low: f32::MAX, high: f32::MIN, rising: None, n: 0 };

    fn see(&mut self, x: f32) {
        self.low = self.low.min(x);
        self.high = self.high.max(x);
        if self.rising != Some(true) && x > self.low + SWING {
            (self.rising, self.high) = (Some(true), x);
            self.n += 1;
        } else if self.rising != Some(false) && x < self.high - SWING {
            (self.rising, self.low) = (Some(false), x);
            self.n += 1;
        }
    }
}

/// Does enough of the rig flash too fast, in any of the stretches?
fn flashes_with(e: &Arc<EffectFile>, settings: &Settings, rig: Rig) -> bool {
    let mut size = [0.0f32; PARTS];
    (0..rig.0 * rig.1).for_each(|i| size[part_of(i, rig)] += 1.0);
    size.iter_mut().for_each(|n| *n = n.max(1.0));
    STRETCHES.iter().any(|&(from, beats)| {
        let mut swings = [[Swings::NEW; 3]; PARTS];
        for i in 0..beats * PER_BEAT {
            // Not quite evenly spaced, so a flash can't keep in step and go unseen.
            let at = (i as f64 + (i as f64 * 0.618_034).fract() * 0.9) / PER_BEAT as f64;
            let mut mean = [[0.0f32; 3]; PARTS];
            for (k, c) in lights(e, settings, rig, from as f64 + at).into_iter().enumerate() {
                let p = part_of(k, rig);
                (0..3).for_each(|ch| mean[p][ch] += c[ch] / size[p]);
            }
            for (s, m) in swings.iter_mut().flatten().zip(mean.iter().flatten()) {
                s.see(*m);
            }
        }
        let seconds = beats as f32 * 60.0 / BPM;
        // A flash is up and down again.
        let too_fast = |s: &Swings| (s.n / 2) as f32 / seconds > MOST_FLASHES_A_SECOND;
        swings.iter().filter(|p| p.iter().any(too_fast)).count() >= too_many(rig)
    })
}

/// Rigs to try it on: the usual canvas, a panel, one long strip.
fn rigs(e: &EffectFile) -> &'static [Rig] {
    if e.is_strip() {
        &[(144, 4), (32, 1)]
    } else {
        &[(64, 36), (16, 32), (144, 1)]
    }
}

/// Smaller ones for the flash check, which looks at thousands of pictures.
fn small_rigs(e: &EffectFile) -> &'static [Rig] {
    if e.is_strip() {
        &[(144, 1), (96, 4)]
    } else {
        &[(32, 18), (144, 1)]
    }
}

/// The settings as they come, each slider from end to end, and all of them at the top.
fn ways(e: &EffectFile) -> Vec<Settings> {
    let mut v = vec![BTreeMap::new(), e.settings.iter().map(|s| (s.id.clone(), s.max)).collect()];
    for s in &e.settings {
        v.extend([0.0, 0.25, 0.5, 0.75, 1.0].map(|k| BTreeMap::from([(s.id.clone(), s.min + (s.max - s.min) * k)])));
    }
    v
}

/// Does it flash more than three times a second at 180 BPM, at any of its settings?
/// Takes up to a few seconds, so never call it where the lights or the window wait.
pub fn flashes(e: &Arc<EffectFile>) -> bool {
    ways(e).iter().any(|w| small_rigs(e).iter().any(|r| flashes_with(e, w, *r)))
}

/// How long one picture on the usual canvas takes, or 2,000 lights on strips, in
/// ms. The best of some goes, so a busy machine doesn't count against it.
pub fn draw_ms(e: &Arc<EffectFile>, goes: usize) -> f32 {
    let one = |k: usize| {
        let beat = k as f64 * 0.37;
        let p = Player::new(e.clone(), &BTreeMap::new(), Paint::WHITE, beat, &sound(beat), &COLOURS);
        if e.is_strip() {
            return p.time_ms(2000);
        }
        let t = std::time::Instant::now();
        let mut f = Frame::transparent(64, 36);
        p.draw(&mut f);
        std::hint::black_box(&f);
        t.elapsed().as_secs_f32() * 1000.0
    };
    (0..goes).map(one).fold(f32::MAX, f32::min)
}

/// What is wrong with it; empty when it may go in the library.
pub fn problems(text: &str) -> Vec<String> {
    let e = match EffectFile::read(text) {
        Ok(e) => Arc::new(e),
        Err(why) => return vec![why],
    };
    let mut bad = Vec::new();
    for r in rigs(&e) {
        let on = format!("on {} × {} lights", r.0, r.1);
        let first = lights(&e, &BTreeMap::new(), *r, 0.0);
        let (mut brightest, mut moves) = (0.0f32, false);
        for i in 0..16 * 8 {
            let l = lights(&e, &BTreeMap::new(), *r, i as f64 / 8.0);
            brightest = l.iter().flatten().copied().fold(brightest, f32::max);
            moves |= first.iter().flatten().zip(l.iter().flatten()).any(|(a, b)| (a - b).abs() > 0.05);
        }
        if brightest < 0.1 {
            bad.push(format!("It shows nothing {on}"));
        } else if !moves {
            bad.push(format!("It never changes {on}"));
        }
    }
    if e.shapes.is_empty() {
        bad.push("\"shapes\" is empty: Auto could only use it on mixed groups".into());
    }
    if !e.tags.strobe && flashes(&e) {
        bad.push("It flashes more than 3 times a second at 180 BPM, so it must say \"strobe\": true".into());
    }
    bad
}

#[cfg(test)]
mod tests {
    use super::super::file::RIPPLES;
    use super::*;

    const DRAW: &str = "smooth(0.2, 1, sin((d * rings - beat) * 2 * pi)) * (1 - d)";

    fn bad(brightness: &str) -> String {
        problems(&RIPPLES.replace(DRAW, brightness)).join("; ")
    }

    #[test]
    fn a_blank_or_frozen_effect_is_refused() {
        assert_eq!(bad(DRAW), "");
        assert!(bad("0").contains("shows nothing"));
        assert!(bad("d").contains("never changes"));
        assert!(bad("nonsense").contains("nonsense"));
    }

    #[test]
    fn an_unmarked_strobe_is_refused() {
        // Once a beat is the kick; twice a beat is a strobe.
        assert_eq!(bad("fract(beat) < 0.5"), "");
        assert!(bad("fract(beat * 2) < 0.5").contains("strobe"));
        assert!(problems(&RIPPLES.replace(DRAW, "fract(beat * 2) < 0.5").replace("\"strobe\": false", "\"strobe\": true")).is_empty());
        // Only at the end of a slider still counts.
        assert!(bad("fract(beat * rings / 3) < 0.5").contains("strobe"));
        // Small flickers all over the picture are no flash.
        assert_eq!(bad("rand(u * 64 + floor(beat * 8) * 7, v * 36)"), "");
    }

    #[test]
    fn flashing_is_found_however_it_is_dressed_up() {
        for (what, f) in [
            ("two halves taking turns", "if(u < 0.5, fract(beat * 4) < 0.5, fract(beat * 4) >= 0.5)"),
            ("a quarter of the rig", "(u < 0.25) * (fract(beat * 4) < 0.5) + 0.2 * v"),
            ("only later on", "if(beat < 100, fract(beat) < 0.5, fract(beat * 4) < 0.5)"),
            ("only in the middle of the slider", "if((rings > 3) * (rings < 4), fract(beat * 4) < 0.5, fract(beat) < 0.5)"),
            ("in step with the pictures looked at", "fract(beat * 32) < 0.5"),
        ] {
            assert!(bad(f).contains("strobe"), "{what}");
        }
        // Red and blue swapping, always at full brightness.
        let swap = |per_beat: &str| {
            let c = format!("{{ \"hue\": \"(fract(beat * {per_beat}) < 0.5) * 0.66\" }}");
            problems(&RIPPLES.replace(DRAW, "1").replace("{ \"palette\": \"d\" }", &c)).join("; ")
        };
        assert!(swap("4").contains("strobe"));
        assert_eq!(swap("0.5"), "");
    }

    #[test]
    fn a_change_of_colour_is_a_change() {
        for c in ["{ \"hue\": \"u + beat / 16\" }", "{ \"palette\": \"u + beat / 16\" }"] {
            assert_eq!(problems(&RIPPLES.replace(DRAW, "1").replace("{ \"palette\": \"d\" }", c)), Vec::<String>::new());
        }
    }

    fn pack() -> Vec<std::path::PathBuf> {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../effects");
        let mut v: Vec<_> = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).filter(|f| f.extension().is_some_and(|x| x == "kickfx")).collect();
        v.sort();
        v
    }

    #[test]
    fn the_first_pack_passes() {
        for f in pack() {
            let text = std::fs::read_to_string(&f).unwrap();
            assert_eq!(problems(&text), Vec::<String>::new(), "{}", f.display());
            assert_eq!(EffectFile::read(&text).unwrap().id, f.file_stem().unwrap().to_str().unwrap());
        }
        assert!(pack().len() >= 10);
    }

    /// Pictures of every effect in `effects/`, for looking at: KICKLINE_OUT is a folder.
    #[test]
    #[ignore]
    fn contact_sheet() {
        let out = std::env::var("KICKLINE_OUT").unwrap();
        let pal: [Rgb; 4] = [[1.0, 0.13, 0.0], [1.0, 0.5, 0.0], [1.0, 0.76, 0.0], [1.0, 0.0, 0.25]];
        for f in pack() {
            let e = Arc::new(EffectFile::read(&std::fs::read_to_string(&f).unwrap()).unwrap());
            println!("{}: {} steps", e.id, e.program.steps());
            for (k, beat) in [4.05, 4.3, 4.6, 5.1].into_iter().enumerate() {
                let p = Player::new(e.clone(), &BTreeMap::new(), Paint::Slot(1), beat, &sound(beat), &pal);
                let (w, h) = (64usize, 36usize);
                let mut fr = Frame::transparent(w, h);
                if e.is_strip() {
                    for i in (0..w * h).filter(|i| (i / w) % 6 < 3) {
                        fr.pixels[i] = p.shade(StripPixel { fixture: i / w / 6, fixtures: 6, index: i % w, count: w, x: (i % w) as f32 / 63.0, y: 0.0 });
                    }
                } else {
                    p.draw(&mut fr);
                }
                let mut ppm = format!("P6 {w} {h} 255\n").into_bytes();
                ppm.extend(fr.pixels.iter().flat_map(|c| [c.r * c.a, c.g * c.a, c.b * c.a].map(|x| (x * 255.0) as u8)));
                std::fs::write(format!("{out}/{}-{k}.ppm", e.id), ppm).unwrap();
            }
        }
    }
}
