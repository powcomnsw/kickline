//! Is an effect file good enough for the library? Each one is played to a
//! made-up beat on three kinds of light: it has to show something, move, and
//! say so if it flashes.

use super::clip::Player;
use super::file::EffectFile;
use crate::audio::{AudioBand, AudioBands};
use crate::frame::Frame;
use crate::palette::{Paint, Rgb};
use crate::strip::StripPixel;
use std::collections::BTreeMap;
use std::sync::Arc;

const BEATS: usize = 16;
/// Pictures looked at per beat. At 180 BPM that is 72 a second.
const PER_BEAT: usize = 24;
/// How far the whole rig's brightness has to swing to count as a flash.
const SWING: f32 = 0.2;
/// The tempo flashes are counted at, and how many a second are too many.
const BPM: f32 = 180.0;
const MOST_FLASHES_A_SECOND: f32 = 3.0;
const WHITE: [Rgb; 4] = [[1.0; 3]; 4];

/// A made-up beat: a kick on every beat, a snare on two and four, hats between.
pub fn sound(beat: f64) -> AudioBands {
    let mut a = AudioBands::default();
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

/// The brightness of every light, for one moment.
fn lights(e: &Arc<EffectFile>, settings: &BTreeMap<String, f32>, (w, h): (usize, usize), beat: f64) -> Vec<f32> {
    let p = Player::new(e.clone(), settings, Paint::WHITE, beat, &sound(beat), &WHITE);
    if e.is_strip() {
        let at = |i: usize| StripPixel { fixture: i / w, fixtures: h, index: i % w, count: w, x: (i % w) as f32 / (w - 1) as f32, y: 0.0 };
        (0..w * h).map(|i| p.shade(at(i))).map(|c| c.a * c.r.max(c.g).max(c.b)).collect()
    } else {
        let mut f = Frame::transparent(w, h);
        p.draw(&mut f);
        f.pixels.iter().map(|c| c.a * c.r.max(c.g).max(c.b)).collect()
    }
}

/// What an effect does over sixteen beats.
struct Seen {
    brightest: f32,
    moves: bool,
    flashes_a_second: f32,
}

fn watch(e: &Arc<EffectFile>, settings: &BTreeMap<String, f32>, rig: (usize, usize)) -> Seen {
    let mut s = Seen { brightest: 0.0, moves: false, flashes_a_second: 0.0 };
    let mut first: Option<Vec<f32>> = None;
    // The last turning point of the whole rig's brightness, and which way it goes.
    let (mut low, mut high, mut rising, mut swings) = (f32::MAX, f32::MIN, None::<bool>, 0u32);
    for i in 0..BEATS * PER_BEAT {
        let l = lights(e, settings, rig, i as f64 / PER_BEAT as f64);
        s.brightest = l.iter().copied().fold(s.brightest, f32::max);
        let mean = l.iter().sum::<f32>() / l.len() as f32;
        low = low.min(mean);
        high = high.max(mean);
        if rising != Some(true) && mean > low + SWING {
            (rising, high) = (Some(true), mean);
            swings += 1;
        } else if rising != Some(false) && mean < high - SWING {
            (rising, low) = (Some(false), mean);
            swings += 1;
        }
        match &first {
            None => first = Some(l),
            Some(f) => s.moves |= f.iter().zip(&l).any(|(a, b)| (a - b).abs() > 0.05),
        }
    }
    // A flash is up and down again.
    s.flashes_a_second = (swings / 2) as f32 / (BEATS as f32 * 60.0 / BPM);
    s
}

/// Rigs to try it on: the usual canvas, a panel, one long strip.
fn rigs(e: &EffectFile) -> &'static [(usize, usize)] {
    if e.is_strip() {
        &[(144, 4), (30, 2)]
    } else {
        &[(64, 36), (16, 32), (144, 1)]
    }
}

/// The settings as they come, then each one at both ends.
fn ways(e: &EffectFile) -> Vec<BTreeMap<String, f32>> {
    let mut v = vec![BTreeMap::new()];
    for s in &e.settings {
        v.extend([s.min, s.max].map(|x| BTreeMap::from([(s.id.clone(), x)])));
    }
    v
}

/// Does the whole rig flash more than three times a second at 180 BPM, at any of its settings?
pub fn flashes(e: &Arc<EffectFile>) -> bool {
    ways(e).iter().any(|w| rigs(e).iter().any(|r| watch(e, w, *r).flashes_a_second > MOST_FLASHES_A_SECOND))
}

/// What is wrong with it; empty when it may go in the library.
pub fn problems(text: &str) -> Vec<String> {
    let e = match EffectFile::read(text) {
        Ok(e) => Arc::new(e),
        Err(why) => return vec![why],
    };
    let mut bad = Vec::new();
    for r in rigs(&e) {
        let s = watch(&e, &BTreeMap::new(), *r);
        let on = format!("on {} × {} lights", r.0, r.1);
        if s.brightest < 0.1 {
            bad.push(format!("It shows nothing {on}"));
        } else if !s.moves {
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
        assert_eq!(pack().len(), 10);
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
