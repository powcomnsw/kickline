//! For work on the inside of Auto that nobody should see: what it does over
//! many random mixes, as numbers to lay beside those from before the work.
//!
//! `YARDSTICK=/tmp/before.txt cargo test --release -p lumen-core \
//!  auto_in_numbers -- --ignored`, change something, the same to another
//! file, and `diff` the two. A line is one mix: what was chosen, how bright,
//! the colours, and the same for the Auto beside it (the track coming in).

use super::mixed::{Mixed, GROUPS};
use super::*;
use crate::modifiers::{Mirror, Modifiers};
use crate::roles::StageRole;
use crate::shape::Shape;
use std::fmt::Write;

/// Whatever is written in it, as one number.
#[derive(Clone, Copy)]
pub struct Sum(u64);

impl Write for Sum {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.bytes(s.as_bytes());
        Ok(())
    }
}

impl Sum {
    fn new() -> Sum {
        Sum(0xcbf2_9ce4_8422_2325)
    }

    fn bytes(&mut self, b: &[u8]) {
        for x in b {
            self.0 = (self.0 ^ *x as u64).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}

struct Sums([Sum; 3]);

impl Sums {
    /// `all`: what is drawn as well, which takes long to write down.
    fn add(&mut self, d: &Director, auto: &[Layer], pal: &Palettes, all: bool) {
        let [chosen, bright, colours] = &mut self.0;
        write!(chosen, "{} {} {} {:?} {} {}", d.look_name, d.why(), d.picked, d.next_in_bars, d.turn(), d.waits_for_a_drop()).unwrap();
        write!(colours, "{} {}", d.palette_name, pal.active).unwrap();
        bright.bytes(&d.energy().to_bits().to_le_bytes());
        for l in auto {
            bright.bytes(&l.opacity.to_bits().to_le_bytes());
            bright.bytes(&l.trigger_beat.to_bits().to_le_bytes());
            write!(chosen, "{:?}{}", l.active, l.mirrored).unwrap();
        }
        if all {
            write!(chosen, "{:?} {:?}", d.now, d.theme()).unwrap();
            write!(colours, "{pal:?}").unwrap();
            for l in auto {
                write!(chosen, "{} {:?} {:?} {:?} {} {:?}", l.name, l.by_group, l.target, l.modifiers, l.flash_safe, l.clip().map(|c| (&c.name, &c.generator))).unwrap();
            }
        }
    }
}

#[test]
#[ignore = "for work on the inside of Auto: see the top of this file"]
fn auto_in_numbers() {
    let _t = files(&super::mixed::FILES);
    let to = std::env::var("YARDSTICK").expect("YARDSTICK=<a file to write to>");
    let many = std::env::var("MIXES").ok().and_then(|v| v.parse().ok()).unwrap_or(600);
    let mut out = String::new();
    for n in 0..many {
        let mut m = Mixed::new(n);
        // What the mixes themselves leave out: a stage with roles, shapes and rules.
        if n % 2 == 1 {
            for (g, role) in GROUPS.iter().zip([StageRole::Fill, StageRole::Eyes, StageRole::Eyes, StageRole::Path, StageRole::Left, StageRole::Right]) {
                m.r.roles.set(g, Some(role));
            }
        }
        if n % 3 == 1 {
            m.r.shapes = GROUPS.iter().zip([Shape::Panel, Shape::Spot, Shape::Loop, Shape::Line { vertical: false }, Shape::Mixed, Shape::Line { vertical: true }]).map(|(g, s)| (g.to_string(), s)).collect();
        }
        if n % 5 == 1 {
            m.r.s.group_rules.insert("Head".into(), GroupRules { wash: false, brightest: 0.6, ..Default::default() });
            m.r.s.group_rules.insert("Mouth".into(), GroupRules { accent: false, parts: [true, false, true, true, true], ..Default::default() });
        }
        if n % 7 == 1 {
            for l in playbook::LOOKS.iter().step_by(3) {
                m.r.s.look_modifiers.insert(l.id.into(), Modifiers { mirror: Mirror::Sides, ..Default::default() });
            }
        }
        let mut sums = Sums([Sum::new(); 3]);
        let mut beside: Option<(Director, Vec<Layer>, Palettes)> = None;
        let mut beside_sums = Sums([Sum::new(); 3]);
        let mut wrong = String::new();
        for beat in 0..400 {
            // The next track, as the composition brings it in: beside this one,
            // on a count of its own, and then in its place.
            if beat % 90 == 60 {
                beside = Some((m.r.d.beside(m.r.beat), Vec::new(), m.r.pal.clone()));
            }
            if beat % 90 == 80 && n % 2 == 0 {
                if let Some((d, auto, pal)) = beside.take() {
                    (m.r.d, m.r.auto, m.r.pal) = (d, auto, pal);
                    m.r.d.count_from(-3.25);
                    m.r.beat -= 3.25;
                }
            } else if beat % 90 == 89 {
                beside = None;
            }
            // A drop that is known to come (or doesn't, after all), and the bass out for a while.
            if n % 4 != 3 && m.r.drop_ahead.is_none() && matches!(m.part, Section::BuildUp | Section::Pause) {
                m.r.drop_ahead = m.r.part_ahead.map(|bars| bars * 4.0);
            }
            m.r.d.bass_out = if beat % 50 < 6 { 0.2 * (beat % 50) as f32 } else { 0.0 };
            let mut tick = 0;
            let went = m.play_and(1, |r, inp| {
                sums.add(&r.d, &r.auto, &r.pal, tick == 0);
                if let Some((d, auto, pal)) = &mut beside {
                    let part = if inp.section == Section::Groove { Section::Drop } else { Section::Groove };
                    d.step(&r.s, &Input { section: part, ..*inp }, auto, pal);
                    beside_sums.add(d, auto, pal, tick == 0);
                }
                tick += 1;
            });
            // (The mix's own books are upset by a change of decks: it has to be the same complaint.)
            if let (Err(e), true) = (went, wrong.is_empty()) {
                wrong = format!("beat {beat}: {e}");
            }
        }
        let [a, b, c] = sums.0.map(|s| s.0);
        let [d, e, f] = beside_sums.0.map(|s| s.0);
        writeln!(out, "{n} chosen {a:016x} bright {b:016x} colours {c:016x} beside {d:016x} {e:016x} {f:016x} {wrong}").unwrap();
    }
    std::fs::write(&to, out).unwrap();
}
