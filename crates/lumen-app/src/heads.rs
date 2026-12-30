//! The moving heads as they are each frame: which move they make, where each
//! one points by now, and what colour it has.
//!
//! Their colour is the look's own, from the palette: a head has one light, and
//! an effect that runs across the stage would only make it blink. How bright
//! is what the other lights show, so that they go dark before a drop, down in a
//! breakdown and out with Blackout together. With Auto off they are lights
//! like any other, and show what the layers have where they stand.
//!
//! One that can't mix its colours has a wheel: it shows the colour on it that
//! is nearest. Gobos and strobe go with the move that plays.

use lumen_core::heads::{across, say, Aim, Driver, Move, Picker, Told, Turns};
use lumen_core::{AutoMix, Composition, Frame, Rgba};
use lumen_fixtures::{wheels, AdvancedOutput, HeadTold};
use std::cell::Cell;

/// How a head strobes just now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Strobe {
    #[default]
    No,
    /// With its own shutter.
    Own,
    /// It has none that Kickline knows: its light is switched on and off.
    Blinked,
}

/// One head, for this frame.
#[derive(Clone, Copy, Debug)]
pub struct Head {
    pub told: Told,
    /// Its colour in place of what the picture has there.
    colour: Option<[f32; 3]>,
    /// The place on its colour wheel, and the colour that is.
    wheel: Option<(usize, [f32; 3])>,
    pub gobo: Option<usize>,
    strobe: Strobe,
    /// Between two flashes.
    off: bool,
}

impl Head {
    /// To be drawn: its light is out between two flashes of a strobe.
    pub fn seen(&self) -> bool {
        !self.off
    }
}

/// Every fixture's, or None where it is no moving head.
#[derive(Clone, Debug, Default)]
pub struct Now {
    heads: Vec<Option<Head>>,
    /// What the picture had where each stands.
    there: Vec<Cell<[f32; 3]>>,
}

impl Now {
    pub fn get(&self, fixture: usize) -> Option<&Head> {
        self.heads.get(fixture)?.as_ref()
    }

    pub fn told(&self, fixture: usize) -> Option<HeadTold> {
        self.get(fixture).map(|h| HeadTold { pan: h.told.pan, tilt: h.told.tilt, colour: h.wheel.map(|w| w.0), gobo: h.gobo, strobe: h.strobe == Strobe::Own })
    }

    /// What a light of this fixture shows, for what it would have.
    pub fn colour(&self, fixture: usize, c: Rgba) -> Rgba {
        let Some(h) = self.get(fixture) else { return c };
        if let Some(there) = self.there.get(fixture) {
            there.set([c.r, c.g, c.b]);
        }
        let mut shown = h.colour.unwrap_or([c.r, c.g, c.b]);
        if let Some((_, of)) = h.wheel {
            let most = shown.iter().copied().fold(0.0, f32::max);
            shown = of.map(|v| v * most);
        }
        let light = if h.strobe == Strobe::Blinked && h.off { 0.0 } else { h.told.light };
        let [r, g, b] = shown.map(|v| v * light);
        Rgba { r, g, b, a: c.a }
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
    /// The colour each has in its light, by its place on the wheel.
    wheels: Vec<Option<usize>>,
    /// Which fixtures were heads: with others, the motors' places are not known any more.
    of: Vec<usize>,
    /// Moves so far, for another gobo with each; and the one that was playing.
    moves: usize,
    move_was: Option<(Move, f64)>,
    /// How far through a flash of the strobe.
    flash: f32,
    /// How bright the other lights were in the last frame.
    others: f32,
}

/// Flashes a second, where Kickline makes them.
const STROBE_HZ: f32 = 10.0;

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
            (self.drivers, self.wheels, self.of) = (vec![Driver::default(); heads.len()], vec![None; heads.len()], heads.clone());
        }
        let auto = comp.director.on;
        let part = if comp.idle { lumen_core::Section::Melodic } else { comp.sections.current() };
        self.picker.step(&comp.director.head_moves, auto, &comp.director_rt.look_name, part, comp.beat);
        self.now.heads.clear();
        if heads.is_empty() {
            self.now.there.clear();
            return;
        }
        self.now.heads.resize(output.fixtures.len(), None);
        self.now.there.resize(output.fixtures.len(), Default::default());
        let playing = self.picker.now();
        if self.move_was.replace((playing.what, playing.since)) != Some((playing.what, playing.since)) {
            self.moves += 1;
        }
        let s = say(&comp.director.head_moves, playing.what);
        let bar = comp.director.genre.profile().beats_per_bar.clamp(2, 12) as f64;
        let rounds = playing.rounds(comp.beat, bar, s.speed, comp.drop_ahead);
        let (pal, chosen) = (comp.palettes.current(comp.beat), comp.palettes.target());
        let strobes = !comp.director.flash_safe && !comp.idle && self.aiming.is_none() && playing.strobes(s.strobe, comp.beat, bar, s.speed, comp.drop_ahead);
        self.flash = if strobes { (self.flash + dt * STROBE_HZ).fract() } else { 0.0 };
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
                    let c = pal[1 + i.min(n - 1 - i) % 2];
                    let most = c.iter().copied().fold(0.01, f32::max);
                    c.map(|v| v / most * l)
                }),
            };
            // (In pairs from the outside in, in two of the palette's colours.)
            let wheel = kind.map(|t| t.wheel()).unwrap_or_default();
            let there = self.now.there[fi].get();
            let want = match &self.aiming {
                Some(_) => Some([1.0; 3]),
                // (The palette that is coming, not the colours in between: a wheel would stop at each.)
                None if by_look => Some(chosen[1 + i.min(n - 1 - i) % 2]),
                None => Some(there).filter(|c| c.iter().any(|v| *v > 0.03)),
            };
            if let Some(c) = want {
                self.wheels[i] = wheels::nearest(&wheel, c, self.wheels[i]);
            }
            let place = self.wheels[i].and_then(|k| Some((k, wheel.get(k)?.map(|v| v as f32 / 255.0))));
            let gobos = kind.filter(|_| s.gobos && self.aiming.is_none()).map(|t| t.gobos_on()).unwrap_or_default();
            let gobo = (!gobos.is_empty()).then(|| gobos[self.moves % gobos.len()]);
            let strobe = match kind {
                Some(t) if strobes && t.strobes() => Strobe::Own,
                Some(t) if strobes && t.goes_dark() => Strobe::Blinked,
                _ => Strobe::No,
            };
            self.now.heads[fi] = Some(Head { told, colour, wheel: place, gobo, strobe, off: strobe != Strobe::No && self.flash >= 0.5 });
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

/// How many heads `put_examples` adds, and the channels of each.
const EXAMPLES: usize = 4;
const CHANNELS: usize = 10;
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
    use lumen_fixtures::{Axis, ChannelFn, Fixture, FixtureType, Lumiverse, Places, Slot};
    let slot = |name: &str, func: ChannelFn, axis: Option<Axis>, fine: bool| Slot { name: name.into(), func, pixel: axis.is_none().then_some(0), fine, axis, closed: None, places: None };
    let held = |name: &str, places: Places| Slot { pixel: None, places: Some(places), ..slot(name, ChannelFn::Fixed(0), None, false) };
    let gobos = ["Dots", "Cone", "Spiral", "Stars", "Bars", "Leaves"].iter().zip(1u8..).map(|(g, k)| (k * 16, g.to_string())).collect();
    let slots = vec![
        slot("Pan", ChannelFn::Fixed(128), Some(Axis::Pan), false),
        slot("Pan fine", ChannelFn::Fixed(0), Some(Axis::Pan), true),
        slot("Tilt", ChannelFn::Fixed(128), Some(Axis::Tilt), false),
        slot("Tilt fine", ChannelFn::Fixed(0), Some(Axis::Tilt), true),
        slot("Dimmer", ChannelFn::Dimmer, None, false),
        slot("Red", ChannelFn::Red, None, false),
        slot("Green", ChannelFn::Green, None, false),
        slot("Blue", ChannelFn::Blue, None, false),
        held("Gobo", Places::Gobos { open: 0, gobos }),
        held("Strobe", Places::Strobe(180)),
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
            address: 1 + (CHANNELS * i) as u16,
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
        e.hand.set_blackout(true);
        run(&mut e, 2);
        let d = &e.dmx[&(lv, uni)];
        assert!((0..EXAMPLES).all(|i| d[CHANNELS * i + 4] == 0) && d[0] != 0, "dark, and still pointed");
    }

    /// Someone with none has nothing of theirs changed.
    #[test]
    fn a_stage_without_heads_sends_what_it_always_did() {
        let mut e = Engine::new(Composition::demo(), AdvancedOutput::demo());
        run(&mut e, 5);
        assert!(!e.heads.any() && e.heads.now.get(0).is_none());
        let saved = serde_json::to_string(&(&e.output, &e.comp)).unwrap();
        for word in ["\"head\"", "\"heads\"", "\"head_moves\"", "\"turns\"", "\"axis\"", "\"places\"", "\"gobos_off\""] {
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
        // (Blackout comes first, as with every other test of a light.)
        e.hand.set_blackout(true);
        run(&mut e, 2);
        assert!((0..EXAMPLES).all(|i| sent(&e, i, 4) == 0), "dark while they are aimed");
        e.hand.set_blackout(false);
        run(&mut e, 2);
        assert!(sent(&e, 1, 4) > 0);
        e.heads.aiming = None;
        run(&mut e, 2);
        assert!(e.lights[first + 1][0] != [255; 3] || e.lights[first][0] != [0; 3]);
    }

    /// They go by how bright the other lights were in the last frame, and a
    /// light being tested was one of those: all of them flashed when it ended.
    #[test]
    fn they_do_not_flash_when_a_light_test_ends() {
        let mut e = engine();
        e.comp.master = 0.0;
        run(&mut e, 44);
        for tested in 0..e.output.fixtures.len() - EXAMPLES {
            e.hand.put_test(Some(crate::engine::FixtureTest::new(tested)));
            run(&mut e, 3);
            assert!(e.lights[tested].iter().flatten().any(|v| *v > 0));
            e.hand.stop_test();
            run(&mut e, 1);
            assert!(e.lights.iter().flatten().flatten().all(|v| *v == 0), "after {tested}: {:?}", (0..EXAMPLES).map(|i| sent(&e, i, 4)).collect::<Vec<_>>());
        }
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

    /// Heads with a colour wheel, in place of the example ones.
    fn with_a_wheel(e: &mut Engine) -> usize {
        use lumen_fixtures::{ChannelFn, Places};
        let ty = e.output.types.last_mut().unwrap();
        let slots = ty.slots.as_mut().unwrap();
        slots.retain(|s| !matches!(s.func, ChannelFn::Red | ChannelFn::Green | ChannelFn::Blue));
        let mut wheel = slots.last().unwrap().clone();
        (wheel.name, wheel.places) = ("Colour".into(), Some(Places::Colours(vec![(0, [255; 3]), (10, [255, 0, 0]), (20, [0, 0, 255]), (30, [255, 255, 0])])));
        slots.push(wheel);
        slots.len() - 1
    }

    fn sent(e: &Engine, head: usize, channel: usize) -> u8 {
        let lv = e.output.lumiverses.len() - 1;
        let first = e.output.fixtures.len() - EXAMPLES;
        e.dmx[&(lv, e.output.lumiverses[lv].universe)][e.output.fixtures[first + head].address as usize - 1 + channel]
    }

    /// A head that can't mix a colour stayed white, whatever the look.
    #[test]
    fn a_head_with_a_wheel_shows_the_colour_nearest_to_the_looks() {
        let mut e = engine();
        let wheel = with_a_wheel(&mut e);
        e.comp.director.palettes = false;
        let first = e.output.fixtures.len() - EXAMPLES;
        for (palette, want, colour) in [([0.1, 0.0, 1.0], 20, [0.0, 0.0, 1.0]), ([1.0, 0.1, 0.05], 10, [1.0, 0.0, 0.0]), ([0.9, 0.9, 1.0], 0, [1.0; 3])] {
            let active = e.comp.palettes.active;
            e.comp.palettes.list[active].colors = [palette; 4];
            run(&mut e, 44 * 6);
            assert_eq!(sent(&e, 0, wheel), want);
            // And the picture shows what the real one will: that colour, and no other.
            let shown = e.heads.now.colour(first, Rgba::rgb(0.5, 0.5, 0.5));
            let most = shown.r.max(shown.g).max(shown.b).max(1e-3);
            assert_eq!([shown.r / most, shown.g / most, shown.b / most].map(|v| v.round()), colour);
        }
        // Your own layers light them: then it goes by what is on the canvas there.
        e.comp.director.on = false;
        let mut l = lumen_core::Layer::new("Red", 1);
        l.clips[0] = Some(lumen_core::Clip::new("Red", lumen_core::Generator::Solid { color: lumen_core::Paint::Rgb([1.0, 0.0, 0.0]) }));
        l.active = Some(0);
        e.comp.layers = vec![l];
        run(&mut e, 10);
        assert_eq!(sent(&e, 0, wheel), 10);
    }

    #[test]
    fn a_move_with_gobos_takes_the_next_one_that_is_ticked_each_time() {
        use lumen_core::heads::{set_say, MoveSay};
        let mut e = engine();
        set_say(&mut e.comp.director.head_moves, Move::Wave, MoveSay { gobos: true, ..Move::Wave.usual() });
        e.output.types.last_mut().unwrap().gobos_off = vec![1, 3, 5];
        run(&mut e, 10);
        let mut seen = Vec::new();
        for _ in 0..4 {
            let beat = e.comp.beat;
            e.heads.picker.by_hand(Move::Wave, beat);
            run(&mut e, 4);
            seen.push(sent(&e, 0, 8));
        }
        seen.sort();
        assert_eq!(seen[0] / 16 % 2, 1, "{seen:?}");
        assert_eq!(seen.iter().collect::<std::collections::BTreeSet<_>>().len(), 3, "first, third and fifth, and round again: {seen:?}");
        let beat = e.comp.beat;
        e.heads.picker.by_hand(Move::Circle, beat);
        run(&mut e, 4);
        assert_eq!(sent(&e, 0, 8), 0, "open again");
    }

    #[test]
    fn they_strobe_when_the_move_says_so_and_never_with_flash_safe_on() {
        use lumen_core::heads::{set_say, MoveSay, Strobes};
        let mut e = engine();
        set_say(&mut e.comp.director.head_moves, Move::Wave, MoveSay { strobe: Strobes::All, ..Move::Wave.usual() });
        run(&mut e, 44 * 6);
        let beat = e.comp.beat;
        e.heads.picker.by_hand(Move::Wave, beat);
        e.comp.director.flash_safe = true;
        run(&mut e, 4);
        assert_eq!(sent(&e, 0, 9), 0);
        e.comp.director.flash_safe = false;
        run(&mut e, 4);
        assert_eq!(sent(&e, 0, 9), 180, "with its own shutter, and its light steady");
        // One without a strobe: its light goes on and off, ten times a second.
        e.output.types.last_mut().unwrap().slots.as_mut().unwrap()[9].places = None;
        let lit: Vec<bool> = (0..44).map(|_| { run(&mut e, 1); sent(&e, 0, 4) > 0 }).collect();
        let flashes = lit.windows(2).filter(|w| !w[0] && w[1]).count();
        assert!((9..=11).contains(&flashes), "{flashes} in a second: {lit:?}");
        e.hand.set_blackout(true);
        run(&mut e, 2);
        assert_eq!((sent(&e, 0, 9), sent(&e, 0, 4)), (0, 0));
    }
}
