//! Two more example stages besides the DJ stage: a face and a dragon. They
//! are only examples (the user's real stages differ every time), but they
//! stress what the DJ stage doesn't: a closed outline, focal points, and a
//! long chain of strips that an effect has to run along as one line.

use lumen_core::stage_look::StageLook;
use lumen_core::{Composition, Looks, Section, StageRole};
use lumen_fixtures::{AdvancedOutput, Fixture, FixtureType, Lumiverse};
use std::collections::BTreeMap;

/// Places fixtures and numbers their controller outputs (H807SA: output N
/// starts on universe 4 x (N - 1)).
struct Builder {
    o: AdvancedOutput,
    /// The LEDs on each output so far.
    used: BTreeMap<u16, u16>,
}

impl Builder {
    fn new() -> Self {
        let mut o = AdvancedOutput { aspect: 16.0 / 9.0, ..Default::default() };
        o.lumiverses.push(Lumiverse::new("H807SA", 0));
        Builder { o, used: BTreeMap::new() }
    }

    fn type_of(&mut self, cols: usize, rows: usize) -> usize {
        let name = if rows == 1 { format!("Pixel strip {cols} RGB") } else { format!("LED matrix {cols}x{rows}") };
        if let Some(i) = self.o.types.iter().position(|t| t.name == name) {
            return i;
        }
        self.o.types.push(FixtureType::new(&name, cols, rows, "RGB"));
        self.o.types.len() - 1
    }

    fn put(&mut self, name: &str, type_id: usize, out: u16, x: f32, y: f32, w: f32, h: f32, rot: f32, groups: &[&str]) -> usize {
        let used = self.used.entry(out).or_insert(0);
        // (170 RGB LEDs fill a universe: the one after them starts the next.)
        let (universe, led) = (*used / 170, *used % 170);
        *used += self.o.types[type_id].pixel_count() as u16;
        self.o.fixtures.push(Fixture {
            name: name.into(),
            type_id,
            lumiverse: 0,
            address: 1 + led * 3,
            x,
            y,
            w,
            h,
            rotation: rot,
            snake: rot == 0.0 && self.o.types[type_id].rows > 1,
            reverse: false,
            universe_offset: (out - 1) * 4 + universe,
            path_order: 0,
            path_reverse: false,
            head: Default::default(),
            white: Default::default(),
            groups: groups.iter().map(|g| g.to_string()).collect(),
        });
        self.o.fixtures.len() - 1
    }

    /// A strip from `a` to `b` (canvas fractions).
    fn strip(&mut self, name: &str, px: usize, out: u16, a: (f32, f32), b: (f32, f32), groups: &[&str]) -> usize {
        let asp = self.o.aspect;
        let (dx, dy) = ((b.0 - a.0) * asp, b.1 - a.1);
        let t = self.type_of(px, 1);
        self.put(name, t, out, (a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0, (dx * dx + dy * dy).sqrt() / asp, 0.018, dy.atan2(dx).to_degrees(), groups)
    }

    fn matrix(&mut self, name: &str, cols: usize, rows: usize, out: u16, x: f32, y: f32, w: f32, h: f32, groups: &[&str]) -> usize {
        let t = self.type_of(cols, rows);
        self.put(name, t, out, x, y, w, h, 0.0, groups)
    }

    fn finish(mut self, roles: &[(&str, StageRole)], stage_looks: Vec<StageLook>) -> crate::show::Project {
        self.o.groups = self.o.group_names();
        for (g, r) in roles {
            self.o.roles.set(g, Some(*r));
        }
        let mut c = Composition::demo();
        c.layers.clear();
        c.director.on = true;
        c.director.stage_looks = stage_looks;
        c.looks = Looks { auto: true, palette: [Some(0), Some(1), Some(2), None, Some(0)], level: [0.8, 0.6, 0.9, 0.1, 1.0] };
        c.apply_look(Section::Groove);
        crate::show::Project { composition: c, output: self.o }
    }
}

/// A face: a closed head outline, two eyes, brows, a mouth and a nose.
pub fn face_show() -> crate::show::Project {
    let mut b = Builder::new();
    let asp = b.o.aspect;
    // Head: ten strips round an oval, in one closed loop.
    let (cx, cy, rx, ry) = (0.5, 0.5, 0.26, 0.44);
    let pt = |k: usize| -> (f32, f32) {
        let a = (-90.0f32 + 36.0 * k as f32).to_radians();
        (cx + rx * a.cos() * 9.0 / 16.0 * 1.0 / (asp / (16.0 / 9.0)), cy + ry * a.sin())
    };
    for k in 0..10 {
        b.strip(&format!("Head {}", k + 1), 30, 1, pt(k), pt((k + 1) % 10), &["Head"]);
    }
    b.matrix("Eye left", 8, 8, 2, 0.43, 0.38, 0.06, 0.11, &["Eye left"]);
    b.matrix("Eye right", 8, 8, 3, 0.57, 0.38, 0.06, 0.11, &["Eye right"]);
    b.strip("Brow left", 30, 4, (0.39, 0.27), (0.47, 0.25), &["Brow left"]);
    b.strip("Brow right", 30, 4, (0.53, 0.25), (0.61, 0.27), &["Brow right"]);
    b.matrix("Nose", 8, 8, 5, 0.5, 0.5, 0.05, 0.1, &["Nose"]);
    // Mouth: five strips along a smile, in order from the left corner.
    let mouth = [(0.41, 0.62), (0.45, 0.67), (0.5, 0.69), (0.55, 0.67), (0.59, 0.62)];
    for k in 0..4 {
        let i = b.strip(&format!("Mouth {}", k + 1), 30, 6, mouth[k], mouth[k + 1], &["Mouth"]);
        b.o.fixtures[i].path_order = k as u16 + 1;
    }
    b.finish(&[("Head", StageRole::Outline), ("Eye left", StageRole::Eyes), ("Eye right", StageRole::Eyes), ("Brow left", StageRole::Left), ("Brow right", StageRole::Right), ("Nose", StageRole::Centre), ("Mouth", StageRole::Path)], face_looks())
}

/// The face's own looks, one for each part of a song.
pub fn face_looks() -> Vec<StageLook> {
    use Section::*;
    vec![
        StageLook::new("shout", "Shout", Drop, &[("Mouth", "Bass throb", 0, 1.0), ("Eye left", "Kick flash", 3, 1.0), ("Eye right", "Kick flash", 3, 1.0), ("Brow left", "Kick burst", 2, 1.0), ("Brow right", "Kick burst", 2, 1.0), ("Head", "Meteor", 1, 0.9), ("Nose", "Bass bloom", 0, 0.8)]),
        StageLook::new("look-around", "Look around", Groove, &[("Eye left", "Left \u{2194} right", 2, 1.0), ("Eye right", "Left \u{2194} right", 2, 1.0), ("Head", "Dashes", 0, 0.7), ("Mouth", "Meteor bounce", 1, 0.9), ("Brow left", "Beat pulse", 3, 0.7), ("Brow right", "Beat pulse", 3, 0.7)]),
        StageLook::new("wide-awake", "Wide awake", BuildUp, &[("Head", "Fill to the bar", 1, 1.0), ("Eye left", "Beat pulse", 2, 1.0), ("Eye right", "Beat pulse", 2, 1.0), ("Brow left", "Fill to the bar", 0, 0.8), ("Brow right", "Fill to the bar", 0, 0.8)]),
        StageLook::new("daydream", "Daydream", Melodic, &[("Eye left", "Breathe", 0, 0.9), ("Eye right", "Breathe", 0, 0.9), ("Head", "Wave across strips", 1, 0.6), ("Mouth", "Breathe", 2, 0.6)]),
        StageLook::new("wink", "Wink", Pause, &[("Eye left", "Solid", 0, 1.0)]),
    ]
}

/// The dragon's own looks, one for each part of a song.
pub fn dragon_looks() -> Vec<StageLook> {
    use Section::*;
    vec![
        StageLook::new("fire-breath", "Fire breath", Drop, &[("Head", "Bass bloom", 0, 1.0), ("Belly", "Kick burst", 1, 0.9), ("Spine", "Meteor", 0, 0.9), ("Wing left", "Bass throb", 2, 0.8), ("Wing right", "Bass throb", 2, 0.8), ("Eye left", "Kick flash", 3, 1.0), ("Eye right", "Kick flash", 3, 1.0)]),
        // (The right wing answers the left, half a cycle behind.)
        StageLook::new("wing-beat", "Wing beat", Groove, &[("Wing left", "Wipe", 0, 1.0), ("Wing right", "Wipe", 0, 1.0), ("Spine", "Meteor", 2, 0.9), ("Head", "Breathe", 1, 0.4), ("Belly", "Breathe", 1, 0.4), ("Eye left", "Solid", 3, 0.8), ("Eye right", "Solid", 3, 0.8)]),
        StageLook::new("waking-up", "Waking up", BuildUp, &[("Spine", "Fill to the bar", 1, 1.0), ("Wing left", "Fill to the bar", 0, 0.8), ("Wing right", "Fill to the bar", 0, 0.8), ("Eye left", "Beat pulse", 2, 1.0), ("Eye right", "Beat pulse", 2, 1.0)]),
        StageLook::new("asleep", "Asleep", Melodic, &[("Belly", "Breathe", 0, 1.0), ("Spine", "Wave across strips", 1, 0.5), ("Wing left", "Plasma", 1, 0.35), ("Wing right", "Plasma", 1, 0.35), ("Head", "Breathe", 1, 0.3)]),
        StageLook::new("only-the-eyes", "Only the eyes", Pause, &[("Eye left", "Solid", 0, 1.0), ("Eye right", "Solid", 0, 1.0)]),
    ]
}

/// The looks for a show made from one of the examples before they had any
/// (its groups are still the example's). None for any other stage.
pub fn looks_for_an_example(o: &AdvancedOutput) -> Vec<StageLook> {
    let mut groups = o.group_names();
    groups.sort();
    for (looks, show) in [(dragon_looks(), dragon_show()), (face_looks(), face_show())] {
        let mut theirs = show.output.group_names();
        theirs.sort();
        if groups == theirs {
            return looks;
        }
    }
    Vec::new()
}

/// A dragon: a long spine that has to be run as one line, wings, a head,
/// two eyes and a belly.
pub fn dragon_show() -> crate::show::Project {
    let mut b = Builder::new();
    // Spine: two rows of four strips, the second row wired back the other way.
    for k in 0..4 {
        let x0 = 0.25 + 0.125 * k as f32;
        let i = b.strip(&format!("Spine {}", k + 1), 60, 1, (x0, 0.74), (x0 + 0.125, 0.74), &["Spine"]);
        b.o.fixtures[i].path_order = k as u16 + 1;
    }
    for k in 0..4 {
        let x1 = 0.75 - 0.125 * k as f32;
        let i = b.strip(&format!("Spine {}", k + 5), 60, 1, (x1 - 0.125, 0.84), (x1, 0.84), &["Spine"]);
        b.o.fixtures[i].path_order = k as u16 + 5;
        b.o.fixtures[i].path_reverse = true;
    }
    b.matrix("Wing left", 16, 16, 2, 0.14, 0.38, 0.2, 0.62, &["Wing left"]);
    b.matrix("Wing right", 16, 16, 3, 0.86, 0.38, 0.2, 0.62, &["Wing right"]);
    b.matrix("Head", 16, 8, 4, 0.5, 0.3, 0.2, 0.3, &["Head"]);
    b.matrix("Eye left", 8, 8, 5, 0.44, 0.2, 0.05, 0.09, &["Eye left"]);
    b.matrix("Eye right", 8, 8, 6, 0.56, 0.2, 0.05, 0.09, &["Eye right"]);
    b.matrix("Belly", 16, 8, 7, 0.5, 0.56, 0.24, 0.2, &["Belly"]);
    b.finish(&[("Spine", StageRole::Path), ("Wing left", StageRole::Left), ("Wing right", StageRole::Right), ("Head", StageRole::Centre), ("Eye left", StageRole::Eyes), ("Eye right", StageRole::Eyes), ("Belly", StageRole::Fill)], dragon_looks())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stages() -> Vec<(&'static str, crate::show::Project)> {
        vec![("face", face_show()), ("dragon", dragon_show())]
    }

    /// Every piece names a group the stage has and an effect there is, there
    /// is one look for each part, and each lights something and strobes nowhere.
    #[test]
    fn the_examples_own_looks_play_on_them() {
        for (n, p) in stages() {
            let groups = p.output.group_names();
            let looks = &p.composition.director.stage_looks;
            assert!(Section::ALL.iter().all(|s| looks.iter().filter(|l| l.section == *s).count() == 1), "{n}");
            let e = crate::engine::Engine::new(p.composition.clone(), p.output.clone());
            for l in looks {
                for piece in &l.pieces {
                    assert!(groups.contains(&piece.group) && piece.there(), "{n}, {}: {piece:?}", l.name);
                }
                assert!(!l.strobe(), "{n}: {}", l.name);
                // (At least over a bar: a flash is dark between kicks.)
                let quiet = ["Kick flash", "Kick burst", "Bass throb", "Bass bloom"];
                if l.pieces.iter().any(|p| !quiet.contains(&p.effect.as_str())) {
                    let lit = e.lights_of_look(l, -1.3).iter().flatten().filter(|c| c.iter().any(|v| *v > 40)).count();
                    assert!(lit > 0, "{n}: {} is dark", l.name);
                }
            }
        }
    }

    #[test]
    fn an_older_show_of_an_example_gets_its_looks_and_no_other_does() {
        assert_eq!(looks_for_an_example(&dragon_show().output), dragon_looks());
        assert_eq!(looks_for_an_example(&face_show().output), face_looks());
        let mut other = dragon_show().output;
        other.rename_group("Spine", "Tail");
        assert!(looks_for_an_example(&other).is_empty());
    }

    #[test]
    fn stages_are_addressed_like_an_h807sa_and_nothing_spills() {
        for (n, p) in stages() {
            for f in &p.output.fixtures {
                for s in p.output.layout(f) {
                    assert!(s.universe_offset < f.universe_offset + 4, "{n}: {} spills into the next output", f.name);
                }
            }
        }
    }

    /// Strips further down a long output than its first 170 LEDs all started on
    /// the first channel of the next universe, one on top of the other: the
    /// Output page said "7 overlapping address ranges" of the face.
    #[test]
    fn no_example_sends_two_lights_the_same_channels() {
        for (n, p) in stages().into_iter().chain([("DJ stage", crate::stage::example_show())]) {
            let o = &p.output;
            let both: Vec<_> = o.conflicts().into_iter().map(|(a, b)| (&o.fixtures[a].name, &o.fixtures[b].name)).collect();
            assert!(both.is_empty(), "{n}: {both:?}");
        }
    }

    #[test]
    fn every_group_has_a_role_that_matches_the_layout_guess() {
        for (n, p) in stages() {
            let o = &p.output;
            let guess = o.suggest_roles();
            for g in o.group_names() {
                assert!(o.roles.get(&g).is_some(), "{n}: {g} has no role");
            }
            // The guess is only a guess, but it should be right for these obvious shapes.
            let agree = o.group_names().iter().filter(|g| guess.get(g) == o.roles.get(g)).count();
            assert!(agree * 10 >= o.group_names().len() * 7, "{n}: the guess agrees on {agree} of {}", o.group_names().len());
        }
    }

    #[test]
    fn the_dragon_spine_is_one_line_in_wiring_order() {
        let p = dragon_show();
        let m = p.output.group_members("Spine");
        let orders: Vec<u16> = m.iter().map(|&i| p.output.fixtures[i].path_order).collect();
        assert_eq!(orders, (1..=8).collect::<Vec<u16>>());
        assert!(p.output.fixtures[m[7]].path_reverse && !p.output.fixtures[m[0]].path_reverse);
    }

    #[test]
    fn the_face_mouth_runs_left_to_right() {
        let p = face_show();
        let m = p.output.group_members("Mouth");
        let xs: Vec<f32> = m.iter().map(|&i| p.output.fixtures[i].x).collect();
        assert!(xs.windows(2).all(|w| w[0] < w[1]), "{xs:?}");
    }

    // ---- The same playbook on any stage

    use crate::engine::Engine;
    use std::time::Instant;

    /// Which fixtures have any light going to them right now.
    fn lit(e: &Engine) -> Vec<bool> {
        e.output
            .fixtures
            .iter()
            .map(|f| {
                let Some(lv) = e.output.lumiverses.get(f.lumiverse) else { return false };
                e.output.layout(f).iter().any(|s| e.dmx.get(&(f.lumiverse, lv.universe + s.universe_offset)).is_some_and(|u| u[s.start..(s.start + s.len).min(u.len())].iter().any(|&b| b > 0)))
            })
            .collect()
    }

    /// Plays every look of every lit section on a stage and returns, per look,
    /// the share of fixtures that lit at some point.
    fn coverage(p: &crate::show::Project) -> Vec<(&'static str, lumen_core::Section, f32)> {
        let mut e = Engine::new(p.composition.clone(), p.output.clone());
        e.comp.director.on = true;
        e.start_demo_audio();
        let t0 = Instant::now();
        let mut out = Vec::new();
        for _ in 0..30 {
            e.step(1.0 / 44.0, false, t0);
        }
        for look in lumen_core::playbook::LOOKS.iter().filter(|l| l.section != lumen_core::Section::Pause) {
            e.comp.director_rt.preview = Some(look.id.to_string());
            let mut any = vec![false; e.output.fixtures.len()];
            for k in 0..30 {
                e.comp.director_rt.jump_to_energy(0.85);
                e.step(1.0 / 44.0, false, t0);
                if k >= 12 && k % 3 == 0 {
                    for (a, l) in any.iter_mut().zip(lit(&e)) {
                        *a |= l;
                    }
                }
            }
            out.push((look.id, look.section, any.iter().filter(|&&a| a).count() as f32 / any.len().max(1) as f32));
        }
        out
    }

    fn without_roles(mut p: crate::show::Project) -> crate::show::Project {
        p.output.roles = Default::default();
        p
    }

    /// A made-up stage: a few strips and panels scattered about, in a few groups.
    fn random_stage(seed: u64, with_roles: bool) -> crate::show::Project {
        let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut r = move || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 11) as f32 / (1u64 << 53) as f32
        };
        let mut b = Builder::new();
        let names = ["Alpha", "Beta", "Gamma"];
        for k in 0..(3 + (r() * 6.0) as usize) {
            let g = if r() < 0.25 { vec![] } else { vec![names[(r() * 3.0) as usize % 3]] };
            let out = 1 + (k as u16 % 6);
            if r() < 0.6 {
                let a = (0.1 + 0.8 * r(), 0.1 + 0.8 * r());
                let c = ((a.0 + 0.2 * (r() - 0.5)).clamp(0.05, 0.95), (a.1 + 0.2 * (r() - 0.5)).clamp(0.05, 0.95));
                b.strip(&format!("S{k}"), 30, out, a, c, &g);
            } else {
                b.matrix(&format!("M{k}"), 8, 8, out, 0.1 + 0.8 * r(), 0.1 + 0.8 * r(), 0.05 + 0.15 * r(), 0.1 + 0.3 * r(), &g);
            }
        }
        let suggested = {
            let mut t = Builder { o: b.o.clone(), used: b.used.clone() };
            t.o.groups = t.o.group_names();
            t.o.suggest_roles()
        };
        let mut p = b.finish(&[], Vec::new());
        if with_roles {
            p.output.roles = suggested;
        }
        p
    }

    #[test]
    fn every_look_lights_something_on_every_stage_with_or_without_roles() {
        let mut all = vec![("DJ stage", crate::stage::example_show()), ("face", face_show()), ("dragon", dragon_show())];
        let bare: Vec<_> = all.iter().map(|(n, p)| (*n, without_roles(p.clone()))).collect();
        all.extend(bare);
        for seed in 1..=1 {
            all.push(("random", random_stage(seed, true)));
            all.push(("random bare", random_stage(seed, false)));
        }
        for (name, p) in &all {
            let cov = coverage(p);
            if std::env::var("COVERAGE").is_ok() {
                let (lo, hi) = cov.iter().fold((1.0f32, 0.0f32), |(l, h), c| (l.min(c.2), h.max(c.2)));
                eprintln!("{name}: {} looks, coverage {:.0}%..{:.0}%", cov.len(), lo * 100.0, hi * 100.0);
            }
            for (id, section, share) in &cov {
                assert!(*share > 0.0, "{name}: look {id} lights nothing");
                if *section == lumen_core::Section::Drop {
                    assert!(*share >= 0.5, "{name}: drop look {id} lights only {:.0}% of the rig", share * 100.0);
                }
            }
        }
    }

    #[test]
    fn an_old_show_without_roles_still_plays() {
        let p = without_roles(crate::stage::example_show());
        assert!(p.output.roles.is_empty());
        let cov = coverage(&p);
        assert!(cov.iter().all(|(_, _, share)| *share > 0.0));
    }

    #[test]
    fn the_left_fader_darkens_only_the_left_side_of_the_stage() {
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        e.comp.director.on = true;
        e.start_demo_audio();
        let t0 = Instant::now();
        let left = e.output.group_members("Left panel");
        let right = e.output.group_members("Right panel");
        assert!(!left.is_empty() && !right.is_empty());
        let run = |e: &mut Engine| {
            let mut any = vec![false; e.output.fixtures.len()];
            for k in 0..90 {
                e.comp.director_rt.jump_to_energy(0.9);
                e.step(1.0 / 44.0, false, t0);
                if k > 30 && k % 5 == 0 {
                    for (a, l) in any.iter_mut().zip(lit(e)) {
                        *a |= l;
                    }
                }
            }
            any
        };
        let before = run(&mut e);
        assert!(left.iter().all(|&i| before[i]) && right.iter().all(|&i| before[i]));
        e.comp.gains.left = 0.0;
        let after = run(&mut e);
        assert!(left.iter().all(|&i| !after[i]), "left fader at zero: left panel dark");
        assert!(right.iter().all(|&i| after[i]), "the right side carries on");
    }

    #[test]
    fn auto_keeps_a_log_of_what_it_played_for_the_set_overview() {
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        e.start_demo_audio();
        let t0 = Instant::now();
        for _ in 0..200 {
            e.step(1.0 / 44.0, false, t0);
        }
        assert!(e.set_log.is_empty(), "nothing is logged while Auto is off");
        e.comp.director.on = true;
        for _ in 0..2500 {
            e.step(1.0 / 44.0, false, t0);
        }
        assert!(e.set_log.len() >= 3, "looks changed over the run: {}", e.set_log.len());
        assert!(e.set_log.windows(2).all(|w| w[1].t >= w[0].t));
        assert!(e.set_log.windows(2).all(|w| (w[0].section, &w[0].look) != (w[1].section, &w[1].look)), "only changes are kept");
        assert!(e.set_log.iter().all(|l| !l.look.is_empty()));
    }

    #[test]
    fn the_report_keeps_a_second_by_second_record_of_clock_music_and_auto() {
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        e.start_demo_audio();
        e.comp.director.on = true;
        let t0 = Instant::now();
        // 20 s of the demo beat.
        for _ in 0..(44 * 20) {
            e.step(1.0 / 44.0, false, t0);
        }
        let s = e.trace.samples();
        assert!((19..=21).contains(&s.len()), "one sample a second: {}", s.len());
        assert!(s.windows(2).all(|w| w[1].t > w[0].t));
        let late = &s[s.len() - 5..];
        assert!(late.iter().map(|x| x.kicks).sum::<u64>() > 0, "kicks were counted");
        assert!(late.iter().all(|x| x.auto && x.audio_tempo > 0.0 && x.clock == "AUDIO"), "{:?}", late.last());
        assert!(late.iter().any(|x| !x.look.is_empty()), "Auto's look was recorded");
        assert!(late.iter().all(|x| x.hit_age_ms < 50.0), "hits are timed back by their sound's age, not the time since: {:?}", late.last());
        assert!(late.iter().all(|x| !x.output_on && x.packets == 0));
    }

    #[test]
    fn example_stages_are_read_as_the_shapes_they_are() {
        use lumen_core::shape::Shape;
        let of = |p: &crate::show::Project, g: &str| crate::engine::group_shapes(&p.output).into_iter().find(|(n, _)| n == g).map(|(_, s)| s);
        let dj = crate::stage::example_show();
        assert_eq!(of(&dj, "Triangle"), Some(Shape::Loop));
        assert_eq!(of(&dj, "Square"), Some(Shape::Loop));
        assert_eq!(of(&dj, "Centre matrix"), Some(Shape::Panel));
        let face = face_show();
        assert_eq!(of(&face, "Head"), Some(Shape::Loop));
        assert!(matches!(of(&face, "Brow left"), Some(Shape::Line { .. })));
        assert!(matches!(of(&dragon_show(), "Spine"), Some(Shape::Line { .. })));
        // A rig from a user report, if one is lying around.
        if let Ok(text) = std::fs::read_to_string("/tmp/user_rig.json") {
            let p: crate::show::Project = serde_json::from_str(&text).unwrap();
            eprintln!("user rig: {:?}", crate::engine::group_shapes(&p.output).iter().map(|(g, s)| format!("{g}={}", s.name())).collect::<Vec<_>>());
        }
    }

    /// The whole chain without rekordbox itself: a stand-in for rekordbox's
    /// analysis of the demo track (its waveform as Kickline hears it, and its
    /// exact beat grid), the real matcher, and the engine following the lock.
    #[test]
    fn matching_the_track_puts_the_lights_on_its_beat_grid() {
        use crate::rekordbox::{match_heard, Loaded};
        use lumen_core::anlz::{Analysis, GridBeat, WAVE_RATE};
        use std::time::Duration;
        let p = crate::stage::example_show();
        let step_s = 1.0 / 44.0;
        // 1. "Analyse" the demo: what Kickline hears of it over 90 s.
        let mut e = Engine::new(p.composition.clone(), p.output.clone());
        e.start_demo_audio();
        let spb = 60.0 / e.comp.bpm;
        let t0 = Instant::now();
        let mut env: Vec<f32> = Vec::new();
        let mut taken = 0usize;
        for k in 1..=(44 * 90) {
            e.step(step_s, false, t0 + Duration::from_secs_f64(k as f64 * step_s));
            // The engine keeps 20 s; collect what's new every 10 s.
            if k % (44 * 10) == 0 {
                let all = e.heard_env_for_test();
                let total = e.heard_total_for_test();
                let new = total - taken;
                env.extend_from_slice(&all[all.len() - new..]);
                taken = total;
            }
        }
        let peak = env.iter().cloned().fold(1e-6, f32::max);
        // rekordbox's waveform: 150 columns a second, heights 0 to 31.
        let wave: Vec<u8> = env.iter().flat_map(|v| std::iter::repeat_n(((v / peak) * 31.0) as u8, 3)).collect();
        assert!(wave.len() as f32 / WAVE_RATE > 15.0);
        let grid: Vec<GridBeat> = (0..((90.0 / spb) as u32)).map(|k| GridBeat { in_bar: (k % 4 + 1) as u16, bpm: e.comp.bpm as f32, ms: (k as f64 * spb * 1000.0) as u32 }).collect();
        let a = Analysis { grid, phrases: None, wave, low: Vec::new() };
        let track = Loaded::new("demo".into(), "Demo".into(), a);
        // 2. Play it again from the start: the full 20 s of hearing fills from 20 s in.
        let mut e = Engine::new(p.composition, p.output);
        e.start_demo_audio();
        let t0 = Instant::now();
        let mut lock = None;
        let mut now = t0;
        for k in 0..(44 * 70) {
            now = t0 + Duration::from_secs_f64(k as f64 * step_s);
            e.step(step_s, false, now);
            if k % 88 == 0 && k > 44 * 20 {
                if let Some(h) = e.heard() {
                    let h = crate::rekordbox::Heard { at: now, ..h };
                    if let Some((l, _)) = match_heard(lock.as_ref(), &h, std::slice::from_ref(&track), None) {
                        lock = l;
                    }
                }
                e.track.lock = lock.clone();
            }
        }
        let l = lock.expect("never matched");
        assert!(l.fit.sure_of_beat(), "{:?}", l.fit);
        // 3. The lights' beat is the demo's true beat.
        assert_eq!(e.clock_out.source, lumen_core::ClockSource::Track);
        let true_beat = (now - t0).as_secs_f64() / spb;
        let err = (e.clock_out.analysis_beat - true_beat).rem_euclid(1.0);
        let err = err.min(1.0 - err);
        assert!(err < 0.08, "the lights are {err:.3} of a beat off the track's grid ({:?})", l.fit);
    }

    #[test]
    fn auto_detect_hears_the_style_and_a_genre_tag_decides_at_once() {
        use lumen_core::Genre;
        let run = |bpm: f64, tag: &str, auto: bool, seconds: u32| {
            let p = crate::stage::example_show();
            let mut e = Engine::new(p.composition, p.output);
            e.comp.bpm = bpm;
            e.comp.director.genre = Genre::House;
            e.comp.director.auto_style = auto;
            e.track.name = "Some track".into();
            e.track.genre = tag.into();
            e.start_demo_audio();
            let t0 = Instant::now();
            for _ in 0..(44 * seconds) {
                e.step(1.0 / 44.0, false, t0);
            }
            (e.comp.director.genre, e.style.why.clone())
        };
        // A kick on every beat at 156: hard dance, from listening.
        let (g, why) = run(156.0, "", true, 90);
        assert_eq!(g, Genre::HardDance, "{why:?}");
        assert!(why.unwrap().contains("BPM"));
        // A genre tag decides straight away.
        let (g, why) = run(156.0, "Drum & Bass", true, 2);
        assert_eq!(g, Genre::DrumAndBass, "{why:?}");
        // From the set of 24 December: a festival's hardstyle anthem at 160 BPM
        // was "EDM / Festival" by its title the moment it was logged.
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        e.comp.bpm = 160.0;
        e.comp.director.genre = Genre::HardDance;
        e.comp.director.auto_style = true;
        e.track.name = "Vertile & The Saints - Awake Me (Official Intents Festival 2026 Anthem)".into();
        e.start_demo_audio();
        let t0 = Instant::now();
        for k in 0..(44 * 90) {
            e.step(1.0 / 44.0, false, t0);
            assert_eq!(e.comp.director.genre, Genre::HardDance, "{} s in: {:?}", k / 44, e.style.why);
        }
        assert!(e.style.why.as_ref().is_some_and(|w| w.contains("BPM")), "decided by what is heard: {:?}", e.style.why);
        // Auto-detect off: the style stays as chosen.
        assert_eq!(run(156.0, "Drum & Bass", false, 30).0, Genre::House);
    }
}
