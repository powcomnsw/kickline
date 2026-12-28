//! The moving heads as they are each frame: which move they make, where each
//! one points by now, and what colour it has.
//!
//! Their colour is the look's own, from the palette: a head has one light, and
//! an effect that runs across the stage would only make it blink. How bright
//! is what the other lights show, so that they go dark before a drop, down in a
//! breakdown and out with Blackout together. With Auto off they are lights
//! like any other, and show what the layers have where they stand.

use lumen_core::heads::{across, say, Aim, Driver, Move, Picker, Told, Turns};
use lumen_core::{AutoMix, Composition, Frame, Rgba};
use lumen_fixtures::AdvancedOutput;

/// One head, for this frame.
#[derive(Clone, Copy, Debug)]
pub struct Head {
    pub told: Told,
    /// Its colour in place of what the picture has there.
    colour: Option<[f32; 3]>,
}

/// Every fixture's, or None where it is no moving head.
#[derive(Clone, Debug, Default)]
pub struct Now(Vec<Option<Head>>);

impl Now {
    pub fn get(&self, fixture: usize) -> Option<&Head> {
        self.0.get(fixture)?.as_ref()
    }

    pub fn turns(&self, fixture: usize) -> Option<(f32, f32)> {
        self.get(fixture).map(|h| (h.told.pan, h.told.tilt))
    }

    /// What a light of this fixture shows, for what it would have.
    pub fn colour(&self, fixture: usize, c: Rgba) -> Rgba {
        let Some(h) = self.get(fixture) else { return c };
        let [r, g, b] = h.colour.unwrap_or([c.r, c.g, c.b]);
        Rgba { r: r * h.told.light, g: g * h.told.light, b: b * h.told.light, a: c.a }
    }
}

/// The Moving heads page has them while something is being aimed there.
#[derive(Clone, Debug, Default)]
pub struct Aiming {
    /// Where each fixture points (as `AdvancedOutput::fixtures`).
    pub aims: Vec<Option<Aim>>,
    /// Only this one is lit.
    pub only: Option<usize>,
}

#[derive(Default)]
pub struct Heads {
    pub now: Now,
    pub picker: Picker,
    /// Set by the page, which takes it back when it is left.
    pub aiming: Option<Aiming>,
    drivers: Vec<Driver>,
    /// Which fixtures were heads: with others, the motors' places are not known any more.
    of: Vec<usize>,
    /// How bright the other lights were in the last frame.
    others: f32,
}

/// The brightest lights that say how bright the look is: this share of them.
const BRIGHTEST: usize = 20;

/// How bright the brightest twentieth of these is, 0 to 1.
fn bright(mut all: Vec<f32>) -> f32 {
    if all.is_empty() {
        return 0.0;
    }
    let n = (all.len() / BRIGHTEST).max(1);
    all.select_nth_unstable_by(n - 1, |a, b| b.total_cmp(a));
    all[..n].iter().sum::<f32>() / n as f32
}

impl Heads {
    /// Another order of moves each time the app starts.
    pub fn begin() -> Heads {
        let mut h = Heads::default();
        h.picker.seed(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_millis() as u64));
        h
    }

    pub fn any(&self) -> bool {
        !self.of.is_empty()
    }

    pub fn playing(&self) -> Move {
        self.picker.now().what
    }

    pub fn step(&mut self, output: &AdvancedOutput, comp: &Composition, frame: &Frame, dt: f32) {
        let heads = output.moving_heads();
        if heads != self.of || self.drivers.len() != heads.len() {
            (self.drivers, self.of) = (vec![Driver::default(); heads.len()], heads.clone());
        }
        let auto = comp.director.on;
        let part = if comp.idle { lumen_core::Section::Melodic } else { comp.sections.current() };
        self.picker.step(&comp.director.head_moves, auto, &comp.director_rt.look_name, part, comp.beat);
        self.now.0.clear();
        if heads.is_empty() {
            return;
        }
        self.now.0.resize(output.fixtures.len(), None);
        let playing = self.picker.now();
        let s = say(&comp.director.head_moves, playing.what);
        let bar = comp.director.genre.profile().beats_per_bar.clamp(2, 12) as f64;
        let rounds = playing.rounds(comp.beat, bar, s.speed, comp.drop_ahead);
        let pal = comp.palettes.current(comp.beat);
        // (Your own layers alone: then they light the heads too.)
        let by_look = auto && comp.director.mix == AutoMix::Alone;
        let level = by_look.then(|| self.others.max(bright(frame.pixels.iter().map(|p| p.r.max(p.g).max(p.b).clamp(0.0, 1.0)).collect())));
        let n = heads.len();
        for (i, &fi) in heads.iter().enumerate() {
            let fx = &output.fixtures[fi];
            let x = across(i, n);
            let positions: Vec<Aim> = (0..output.heads.positions.len().max(1)).map(|k| fx.head.aim(k, x)).collect();
            let held = self.aiming.as_ref().and_then(|a| a.aims.get(fi).copied().flatten());
            let kind = output.types.get(fx.type_id);
            // (One that can't be made dark would sweep people's eyes on its way: it stays put.)
            let what = if kind.is_some_and(|t| t.goes_dark()) { playing.what } else { Move::Still };
            let aim = held.unwrap_or_else(|| what.aim(rounds, x, s.size, &positions));
            let turns = kind.and_then(|t| t.turns).unwrap_or(Turns::default());
            let told = self.drivers[i].step(aim, &fx.head, &output.heads, turns, dt);
            let colour = match &self.aiming {
                // Being aimed: white, whatever plays.
                Some(a) => Some(if a.only.is_none_or(|o| o == fi) { [1.0; 3] } else { [0.0; 3] }),
                None => level.map(|l| {
                    // (In pairs from the outside in, in two of the palette's colours.)
                    let c = pal[1 + i.min(n - 1 - i) % 2];
                    let most = c.iter().copied().fold(0.01, f32::max);
                    c.map(|v| v / most * l)
                }),
            };
            self.now.0[fi] = Some(Head { told, colour });
        }
    }

    /// What the lights showed in this frame, for how bright the heads are in the next.
    pub fn seen(&mut self, lights: &[Vec<[u8; 3]>]) {
        if self.of.is_empty() {
            return;
        }
        let all = lights.iter().enumerate().filter(|(fi, _)| !self.of.contains(fi)).flat_map(|(_, l)| l).map(|c| c.iter().copied().max().unwrap_or(0) as f32 / 255.0).collect();
        self.others = bright(all);
    }
}

/// How many heads `put_examples` adds.
const EXAMPLES: usize = 4;
const EXAMPLE: &str = "Example moving head";

fn is_example(o: &AdvancedOutput, type_id: usize) -> bool {
    o.types.get(type_id).is_some_and(|t| t.name == EXAMPLE)
}

pub fn has_examples(o: &AdvancedOutput) -> bool {
    o.fixtures.iter().any(|f| is_example(o, f.type_id))
}

/// Take them off, and what was put there for them where nothing else has come after it.
pub fn remove_examples(o: &mut AdvancedOutput) {
    let ids: Vec<usize> = (0..o.types.len()).filter(|&i| is_example(o, i)).collect();
    let theirs: Vec<usize> = o.fixtures.iter().filter(|f| ids.contains(&f.type_id)).map(|f| f.lumiverse).collect();
    o.fixtures.retain(|f| !ids.contains(&f.type_id));
    if o.types.last().is_some_and(|t| t.name == EXAMPLE) {
        o.types.pop();
    }
    let last = o.lumiverses.len().wrapping_sub(1);
    if theirs.contains(&last) && !o.lumiverses[last].enabled && o.fixtures.iter().all(|f| f.lumiverse != last) {
        o.lumiverses.pop();
    }
}

/// Four made-up heads in a row over the stage, on a lumiverse of their own
/// that sends nothing: to see the moves without a real one.
pub fn put_examples(o: &mut AdvancedOutput) {
    use lumen_fixtures::{Axis, ChannelFn, Fixture, FixtureType, Lumiverse, Slot};
    let slot = |name: &str, func: ChannelFn, axis: Option<Axis>, fine: bool| Slot { name: name.into(), func, pixel: axis.is_none().then_some(0), fine, axis, closed: None };
    let slots = vec![
        slot("Pan", ChannelFn::Fixed(128), Some(Axis::Pan), false),
        slot("Pan fine", ChannelFn::Fixed(0), Some(Axis::Pan), true),
        slot("Tilt", ChannelFn::Fixed(128), Some(Axis::Tilt), false),
        slot("Tilt fine", ChannelFn::Fixed(0), Some(Axis::Tilt), true),
        slot("Dimmer", ChannelFn::Dimmer, None, false),
        slot("Red", ChannelFn::Red, None, false),
        slot("Green", ChannelFn::Green, None, false),
        slot("Blue", ChannelFn::Blue, None, false),
    ];
    o.types.push(FixtureType { slots: Some(slots), ..FixtureType::new(EXAMPLE, 1, 1, "") });
    // (After all the others, so that it can't be mistaken for one of theirs.)
    let universe = o.lumiverses.iter().map(|l| l.universe).max().map_or(0, |u| u + 1).max(100);
    o.lumiverses.push(Lumiverse { enabled: false, ..Lumiverse::new("Example heads (sends nothing)", universe) });
    for i in 0..EXAMPLES {
        o.fixtures.push(Fixture {
            name: format!("Head {}", i + 1),
            type_id: o.types.len() - 1,
            lumiverse: o.lumiverses.len() - 1,
            address: 1 + 8 * i as u16,
            x: 0.2 + 0.2 * i as f32,
            y: 0.03,
            w: 0.02,
            h: 0.035,
            rotation: 0.0,
            snake: false,
            reverse: false,
            universe_offset: 0,
            path_order: 0,
            path_reverse: false,
            head: Default::default(),
            white: Default::default(),
            groups: Vec::new(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Engine;
    use std::time::Instant;

    fn engine() -> Engine {
        let mut o = AdvancedOutput::demo();
        put_examples(&mut o);
        let mut comp = Composition::new(64, 36, 6);
        comp.director.on = true;
        let mut e = Engine::new(comp, o);
        e.start_demo_audio();
        e
    }

    fn run(e: &mut Engine, ticks: usize) {
        for _ in 0..ticks {
            e.step(1.0 / 44.0, false, Instant::now());
        }
    }

    /// From the picker to the bytes: they move, in the look's colours, and go dark with the rest.
    #[test]
    fn heads_move_and_shine_with_the_look_and_go_dark_with_blackout() {
        let mut e = engine();
        run(&mut e, 44 * 12);
        e.heads.picker.by_hand(Move::Sides, e.comp.beat);
        let lv = e.output.lumiverses.len() - 1;
        let uni = e.output.lumiverses[lv].universe;
        let (mut pans, mut lit) = (std::collections::BTreeSet::new(), 0);
        for _ in 0..44 * 6 {
            run(&mut e, 1);
            let d = &e.dmx[&(lv, uni)];
            pans.insert((d[0], d[1]));
            lit += (d[4] > 40) as u32;
        }
        assert!(pans.len() > 100, "smooth: {} places", pans.len());
        assert!(lit > 100, "lit in {lit} of 264 frames");
        let first = e.output.fixtures.len() - EXAMPLES;
        assert!(e.heads.now.get(first).is_some() && e.heads.now.get(0).is_none());
        e.blackout = true;
        run(&mut e, 2);
        let d = &e.dmx[&(lv, uni)];
        assert!((0..EXAMPLES).all(|i| d[8 * i + 4] == 0) && d[0] != 0, "dark, and still pointed");
    }

    /// Someone with none has nothing of theirs changed.
    #[test]
    fn a_stage_without_heads_sends_what_it_always_did() {
        let mut e = Engine::new(Composition::demo(), AdvancedOutput::demo());
        run(&mut e, 5);
        assert!(!e.heads.any() && e.heads.now.get(0).is_none());
        let saved = serde_json::to_string(&(&e.output, &e.comp)).unwrap();
        for word in ["\"head\"", "\"heads\"", "\"head_moves\"", "\"turns\"", "\"axis\""] {
            assert!(!saved.contains(word), "{word} in the show file");
        }
    }

    #[test]
    fn aiming_takes_them_over_in_white_until_it_is_done() {
        let mut e = engine();
        run(&mut e, 44 * 3);
        let first = e.output.fixtures.len() - EXAMPLES;
        let mut aims = vec![None; e.output.fixtures.len()];
        aims[first..].iter_mut().for_each(|a| *a = Some(Aim::new(10.0, 20.0)));
        e.heads.aiming = Some(Aiming { aims, only: Some(first + 1) });
        run(&mut e, 44 * 4);
        let shown: Vec<_> = (first..first + EXAMPLES).map(|f| e.lights[f][0]).collect();
        assert_eq!(shown, [[0; 3], [255; 3], [0; 3], [0; 3]]);
        let d = e.heads.now.get(first).unwrap().told.direction;
        let want = Aim::new(10.0, 20.0).direction();
        assert!((0..3).all(|k| (d[k] - want[k]).abs() < 0.01));
        e.heads.aiming = None;
        run(&mut e, 2);
        assert!(e.lights[first + 1][0] != [255; 3] || e.lights[first][0] != [0; 3]);
    }

    /// The example ones must never reach a real light.
    #[test]
    fn the_example_heads_are_on_a_lumiverse_that_sends_nothing() {
        let mut o = AdvancedOutput::demo();
        let had = o.lumiverses.len();
        put_examples(&mut o);
        assert!(!o.lumiverses[had].enabled && o.lumiverses[..had].iter().all(|l| l.universe != o.lumiverses[had].universe));
        assert!(o.fixtures.iter().filter(|f| f.lumiverse == had).count() == EXAMPLES && o.moving_heads().len() == EXAMPLES);
        assert!(has_examples(&o));
        remove_examples(&mut o);
        assert_eq!(serde_json::to_string(&o).unwrap(), serde_json::to_string(&AdvancedOutput::demo()).unwrap(), "as it was");
    }
}
