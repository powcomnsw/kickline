//! Flash-safe, measured on the lights themselves, by the rule that effects of
//! the library have to keep (`lumen_core::fx::check`): a good part of the rig
//! doesn't flash more than three times a second.

use super::*;
use lumen_core::{AudioBand, Section};

const HZ: f64 = 44.0;
/// How far the light has to go up and down again to count as a flash (0 to 1).
const SWING: f32 = 0.2;
/// How often a second is too often. (Three, and a little for where the seconds begin.)
const TOO_OFTEN: f32 = 3.05;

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

/// A show with a beat, and Auto on.
struct Playing {
    e: Engine,
    t0: Instant,
    /// Seconds gone.
    s: f64,
    /// Whether there is a kick and a bassline.
    bass: bool,
    hits: [u64; 5],
}

impl Playing {
    fn new(p: crate::project::Project, bpm: f64) -> Playing {
        let mut e = Engine::new(p.composition, p.output);
        e.set_audio(AudioSource::Live(AudioFeed::manual("loopback", 48_000, None)));
        e.comp.bpm = bpm;
        assert!(e.comp.director.flash_safe, "as it comes");
        e.set_auto(true);
        Playing { e, t0: Instant::now(), s: 0.0, bass: true, hits: [0; 5] }
    }

    /// Plays on. How much of the rig flashed too often meanwhile, and how often a second the quickest part of it did.
    fn play(&mut self, seconds: f64) -> (f32, f32) {
        // (Each light in quarters: what runs along it is on a few of them at a time.)
        let mut swings = vec![[[Swings::NEW; 3]; 4]; self.e.output.fixtures.len()];
        let end = self.s + seconds;
        while self.s < end {
            self.step();
            for (l, sw) in self.e.lights.iter().zip(&mut swings) {
                for (q, sw) in sw.iter_mut().enumerate() {
                    let from = l.len() * q / 4;
                    let part = &l[from..(l.len() * (q + 1) / 4).max(from + 1).min(l.len())];
                    for (c, sw) in sw.iter_mut().enumerate() {
                        sw.see(part.iter().map(|p| p[c] as f32).sum::<f32>() / part.len().max(1) as f32 / 255.0);
                    }
                }
            }
        }
        let all: usize = self.e.lights.iter().map(|l| l.len()).sum();
        let quarters = self.e.lights.iter().zip(&swings).flat_map(|(l, sw)| sw.iter().map(move |q| (l.len() as f32 / 4.0 / all as f32, q.iter().map(|s| (s.n / 2) as f32 / seconds as f32).fold(0.0, f32::max))));
        quarters.fold((0.0, 0.0), |(share, most), (size, often)| (share + if often > TOO_OFTEN { size } else { 0.0 }, most.max(often)))
    }

    fn step(&mut self) {
        let e = &mut self.e;
        let (beat, low) = (e.comp.beat, self.bass as u8 as f32);
        let hit = |every: f64, off: f64| (1.0 - ((beat + off).rem_euclid(every) * 2.5) as f32).max(0.0);
        let mut heard = AudioBands::default();
        for (band, x) in [
            (AudioBand::Level, 0.6 + 0.2 * hit(1.0, 0.0)),
            (AudioBand::Sub, low * (0.3 + 0.6 * hit(1.0, 0.0))),
            (AudioBand::Bass, low * (0.4 + 0.4 * hit(1.0, 0.0))),
            (AudioBand::LowMid, 0.5),
            (AudioBand::HighMid, 0.4),
            (AudioBand::High, 0.3 + 0.4 * hit(1.0, 0.5)),
            (AudioBand::Kick, low * hit(1.0, 0.0)),
            (AudioBand::Snare, low * hit(2.0, 1.0)),
            (AudioBand::HiHat, hit(1.0, 0.5)),
        ] {
            heard.set(band, x);
        }
        heard.raw = [0.15 + 0.2 * low, 0.35 * low * hit(1.0, 0.0), 0.35 * low * (0.5 + 0.5 * hit(1.0, 0.0)), 0.2, 0.15, 0.12];
        let was = beat - e.comp.bpm / 60.0 / HZ;
        let on = |every: f64, off: f64| ((beat + off) / every).floor() > ((was + off) / every).floor();
        self.hits[0] += (self.bass && on(1.0, 0.0)) as u64;
        self.hits[1] += (self.bass && on(2.0, 1.0)) as u64;
        self.hits[2] += on(1.0, 0.5) as u64;
        heard.hits = self.hits;
        e.bands_for_test = Some(heard);
        e.step(1.0 / HZ, false, self.t0 + Duration::from_secs_f64(self.s));
        self.s += 1.0 / HZ;
    }

    /// This look, held, `seconds` after it came.
    fn look(&mut self, id: &str, seconds: f64) {
        self.e.play_scene(id);
        self.e.comp.director_rt.hold = true;
        self.play(seconds);
        assert_eq!(self.e.comp.director_rt.look_name, id);
    }
}

fn stages() -> [(&'static str, crate::project::Project); 3] {
    [("the DJ stage", crate::stage::example_show()), ("the face", crate::example_stages::face_show()), ("the dragon", crate::example_stages::dragon_show())]
}

/// At the end of a build-up everything ran 2.4 times as fast, Flash-safe or
/// not: at 150 BPM the pulse over all lights came six times a second, and
/// three of the seven looks had the whole DJ stage flash like that.
#[test]
fn with_flash_safe_the_rig_does_not_flash_at_the_end_of_a_build_up() {
    let mut p = Playing::new(crate::stage::example_show(), 150.0);
    p.play(1.0);
    p.e.comp.sections.force(Section::BuildUp, 512);
    // (To the top of the climb, where it is fastest: it stays there.)
    p.play(14.0);
    for l in lumen_core::playbook::looks_for(Section::BuildUp).filter(|l| !l.strobe()) {
        p.look(l.id, 0.5);
        let (share, most) = p.play(3.0);
        assert!(share <= 0.2, "{}: {:.0} % of the rig flashes more than three times a second, {most:.1} times at the quickest", l.id, share * 100.0);
    }
    // And the measure would see it.
    p.e.comp.director.flash_safe = false;
    p.look("build-strobe", 0.5);
    let (share, most) = p.play(3.0);
    assert!(share > 0.9 && most > 5.0, "{share} {most}");
}

/// Every look on every example stage, at more tempos: `cargo test --release -- study_how_often --ignored --nocapture`.
#[test]
#[ignore = "a study: how often each of Kickline's own looks flashes, with Flash-safe on"]
fn study_how_often_the_looks_flash() {
    let tempos = [128.0, 140.0, 150.0, 160.0, 175.0, 190.0];
    for n in 0..3 {
        println!("{}, at {tempos:?} BPM: how much of it flashes more than three times a second, and how often the quickest part", stages()[n].0);
        let mut said: Vec<(&str, String, f32)> = lumen_core::playbook::LOOKS.iter().filter(|l| !l.strobe()).map(|l| (l.id, String::new(), 0.0)).collect();
        for bpm in tempos {
            let [a, b, c] = stages();
            let mut p = Playing::new([a, b, c].into_iter().nth(n).unwrap().1, bpm);
            p.play(1.0);
            for part in Section::ALL {
                p.bass = !matches!(part, Section::Pause | Section::Melodic);
                p.e.comp.sections.force(part, 2048);
                p.play(if part == Section::BuildUp { 40.0 * 60.0 / bpm } else { 2.0 });
                for l in lumen_core::playbook::looks_for(part).filter(|l| !l.strobe()) {
                    p.look(l.id, 2.0);
                    let (share, most) = p.play(6.0);
                    let s = said.iter_mut().find(|s| s.0 == l.id).unwrap();
                    s.1 += &format!(" | {:3.0} % {most:4.1}", share * 100.0);
                    s.2 = s.2.max(share);
                }
            }
        }
        said.iter().filter(|s| s.2 > 0.0).for_each(|s| println!("  {:22}{}", s.0, s.1));
    }
}
