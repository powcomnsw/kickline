//! Who has the lights. One at a time, and this is the only place that says who.
//!
//! (Each of them had its own way in, spread over the engine: a light test and a
//! sweep shone through Blackout, and a sweep over the light being tested.)

use super::*;

/// What can have the lights. Each match on this names them all, so that one
/// that is added can't be forgotten anywhere.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Who {
    /// Every light of Kickline's is out. (What a merged desk sends is the desk's: `sending`.)
    Blackout,
    /// One light has the stage for itself.
    Test,
    /// One output's universes are lit in turn. The other outputs go on with the show.
    Sweep,
    /// The player on the parts page, when nobody plays a set.
    Player,
    /// Auto and the layers. (And heads that are being aimed: `heads`.)
    #[default]
    Show,
}

impl Who {
    /// The first of these that wants the lights has them.
    pub const ORDER: [Who; 5] = [Who::Blackout, Who::Test, Who::Sweep, Who::Player, Who::Show];

    pub fn name(self) -> &'static str {
        match self {
            Who::Blackout => "blackout",
            Who::Test => "light test",
            Who::Sweep => "sweep",
            Who::Player => "player",
            Who::Show => "show",
        }
    }
}

impl Engine {
    /// (`player`: it would have the lights show something.)
    fn wants_the_lights(&self, who: Who, player: bool) -> bool {
        match who {
            Who::Blackout => self.blackout,
            Who::Test => self.test.is_some(),
            Who::Sweep => self.sweep.is_some(),
            Who::Player => self.set_playing().is_none() && player,
            Who::Show => true,
        }
    }

    /// Who has the lights now. What can't go on beside it ends, and doesn't
    /// come back by itself afterwards.
    fn settle_the_lights(&mut self, player: bool) -> Who {
        self.test = self.test.filter(|t| t.fixture < self.output.fixtures.len());
        self.sweep = self.sweep.filter(|s| s.lumiverse < self.output.lumiverses.len());
        // Of a test and a sweep the one started last goes on.
        if let (Some(t), Some(s)) = (self.test, self.sweep) {
            if t.started >= s.started { self.sweep = None } else { self.test = None }
        }
        // Blackout ends them both.
        if self.blackout {
            (self.test, self.sweep) = (None, None);
        }
        let who = Who::ORDER.into_iter().find(|w| self.wants_the_lights(*w, player)).unwrap_or_default();
        if std::mem::replace(&mut self.with, who) != who {
            log::info("lights", format!("now with the {}", who.name()));
        }
        who
    }

    /// Who had them in the last frame.
    pub fn who_has_the_lights(&self) -> Who {
        self.with
    }

    /// What the player on the parts page would have them show, if they are to follow it.
    fn players_lights(&self) -> Option<crate::listen::Now> {
        self.player.as_ref()?.upgrade()?.for_the_lights(Instant::now()).filter(|n| n.lights.len() == self.output.fixtures.len() && !n.dmx.is_empty())
    }

    pub(super) fn send_dmx(&mut self, drawn: &mut lumen_core::Drawn) {
        self.output.aspect = self.comp.width as f32 / self.comp.height as f32;
        let t = Instant::now();
        // Strip clips are laid over the mapped canvas per pixel.
        let stage = self.comp.strip_stage();
        let count = |group: Option<&str>| self.output.fixtures.iter().filter(|f| group.is_none_or(|g| f.groups.iter().any(|x| x == g))).map(|f| self.output.types.get(f.type_id).map_or(0, |t| t.pixel_count())).sum();
        stage.time(&count, drawn);
        let player = self.players_lights();
        let who = self.settle_the_lights(player.is_some());
        if who == Who::Blackout {
            self.glow.clear();
        }
        let test = self.test;
        let instead = |p: &StripPixel| match who {
            Who::Blackout => Some(Rgba::BLACK),
            Who::Test => test.map(|t| t.shows(p)),
            Who::Sweep | Who::Player | Who::Show => None,
        };
        (self.dmx, self.lights) = onto_the_lights(&self.output, &self.comp, &self.frame, &stage, drawn, &instead, Some((&mut self.glow, self.tick_s)), &self.heads.now);
        // (The light of a test says nothing about how bright the look is.)
        self.heads.seen(if who == Who::Test { &[] } else { &self.lights });
        match who {
            Who::Blackout | Who::Test | Who::Show => {}
            Who::Sweep => {
                if let Some(s) = self.sweep {
                    s.onto(&self.output, &mut self.dmx, &mut self.lights);
                }
            }
            Who::Player => {
                if let Some(n) = player {
                    (self.dmx, self.lights) = (n.dmx, n.lights);
                }
            }
        }
        Metrics::smooth(&mut self.metrics.dmx_ms, t.elapsed().as_secs_f32() * 1000.0);
        self.send_out();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestStep {
    Red,
    Green,
    Blue,
    White,
    Run,
}

impl TestStep {
    pub const ALL: [TestStep; 5] = [TestStep::Red, TestStep::Green, TestStep::Blue, TestStep::White, TestStep::Run];

    /// What the user should see on the real light right now.
    pub fn expect(self) -> &'static str {
        match self {
            TestStep::Red => "all RED",
            TestStep::Green => "all GREEN",
            TestStep::Blue => "all BLUE",
            TestStep::White => "all WHITE",
            TestStep::Run => "a white dot running away from the RED first pixel",
        }
    }

    pub fn wrong(self) -> &'static str {
        match self {
            TestStep::Red | TestStep::Green | TestStep::Blue => "Wrong colour? Change the colour order (e.g. GRB) in the fixture type.",
            TestStep::White => "Pinkish or bluish? Check the colour order or the white mode.",
            TestStep::Run => "Dot runs the wrong way? Tick Reverse. Starts in the middle? Check the address.",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FixtureTest {
    pub fixture: usize,
    pub started: Instant,
}

impl FixtureTest {
    pub const STEP: f32 = 1.5;

    pub fn new(fixture: usize) -> Self {
        FixtureTest { fixture, started: Instant::now() }
    }
    fn t(&self) -> f32 {
        self.started.elapsed().as_secs_f32() / Self::STEP
    }
    pub fn step(&self) -> TestStep {
        // The running dot gets two steps' time.
        let i = (self.t() as usize) % 6;
        TestStep::ALL[i.min(4)]
    }
    /// 0..1 progress through the running-dot step.
    pub fn phase(&self) -> f32 {
        let t = self.t() % 6.0;
        ((t - 4.0) / 2.0).clamp(0.0, 1.0)
    }

    /// What it has a pixel show: this light by turns red, green, blue, white
    /// and a dot that runs in wiring order, and all others dark.
    fn shows(&self, p: &StripPixel) -> Rgba {
        if p.fixture != self.fixture {
            return Rgba::BLACK;
        }
        let red = Rgba::rgb(1.0, 0.0, 0.0);
        match self.step() {
            TestStep::Red => red,
            TestStep::Green => Rgba::rgb(0.0, 1.0, 0.0),
            TestStep::Blue => Rgba::rgb(0.0, 0.0, 1.0),
            TestStep::White => Rgba::rgb(1.0, 1.0, 1.0),
            TestStep::Run => {
                // (The first pixel stays red.)
                let pos = (self.phase() * p.count as f32) as usize;
                if p.index == 0 {
                    red
                } else if p.index.abs_diff(pos) <= (p.count / 40).max(1) {
                    Rgba::rgb(1.0, 1.0, 1.0)
                } else {
                    Rgba::BLACK
                }
            }
        }
    }
}

/// Lights each universe of a lumiverse in turn, so you can see the cable,
/// controller and lights work before adding any fixtures.
#[derive(Clone, Copy, Debug)]
pub struct Sweep {
    pub lumiverse: usize,
    /// How many universes, starting at the lumiverse's own.
    pub count: u16,
    /// Value sent on every channel of the lit universe.
    pub level: u8,
    pub started: Instant,
    /// Stay on this one (manual stepping) instead of moving on by itself.
    pub hold: Option<u16>,
    /// Hold every channel on (true) or run a short chase across them (false).
    pub all: bool,
}

impl Sweep {
    pub const STEP: f32 = 1.5;

    pub fn new(lumiverse: usize, count: u16) -> Self {
        Sweep { lumiverse, count: count.max(1), level: 128, started: Instant::now(), hold: None, all: false }
    }
    /// The bytes for the lit universe. Chase: three channels at a time race
    /// across the universe, so no channel is held at a value (some fixtures
    /// treat a held value on a control channel as "reset" or "lamp off").
    pub fn frame(&self) -> [u8; UNIVERSE_SIZE] {
        if self.all {
            return [self.level; UNIVERSE_SIZE];
        }
        let mut u = [0u8; UNIVERSE_SIZE];
        let pos = ((self.started.elapsed().as_secs_f32() / 0.75).fract() * (UNIVERSE_SIZE - 3) as f32) as usize;
        for b in &mut u[pos..pos + 3] {
            *b = 255;
        }
        u
    }

    /// Offset (0-based) of the universe that's lit right now.
    pub fn current(&self) -> u16 {
        match self.hold {
            Some(h) => h % self.count,
            None => ((self.started.elapsed().as_secs_f32() / Self::STEP) as u16) % self.count,
        }
    }

    /// Its output gets nothing else: one universe lit, the others dark.
    fn onto(&self, o: &AdvancedOutput, dmx: &mut BTreeMap<(usize, u16), [u8; UNIVERSE_SIZE]>, lights: &mut [Vec<[u8; 3]>]) {
        let Some(base) = o.lumiverses.get(self.lumiverse).map(|l| l.first()) else { return };
        dmx.retain(|(lv, _), _| *lv != self.lumiverse);
        for k in 0..self.count {
            dmx.insert((self.lumiverse, base + k), if k == self.current() { self.frame() } else { [0; UNIVERSE_SIZE] });
        }
        // (What the look had for them isn't what they show.)
        for (_, l) in o.fixtures.iter().zip(lights).filter(|(f, _)| f.lumiverse == self.lumiverse) {
            l.fill([0; 3]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumen_core::{generator::Generator, palette::Paint, Clip, Layer};

    /// Green all over: the show. Two outputs: strips on the first, pars on the other.
    fn show() -> Engine {
        let mut c = Composition::new(32, 18, 1);
        let mut l = Layer::new("Green", 1);
        l.clips[0] = Some(Clip::new("Green", Generator::Solid { color: Paint::Rgb([0.0, 1.0, 0.0]) }));
        l.active = Some(0);
        c.layers = vec![l];
        let e = Engine::new(c, AdvancedOutput::demo());
        assert!((0..e.output.fixtures.len()).any(|i| on(&e, i) == 0) && (0..e.output.fixtures.len()).any(|i| on(&e, i) == 1));
        e
    }

    fn on(e: &Engine, fixture: usize) -> usize {
        e.output.fixtures[fixture].lumiverse
    }

    /// The colour a light has in the picture, and whether anything is sent on its output.
    fn seen(e: &Engine) -> Vec<([u8; 3], bool)> {
        let sent = |lv: usize| e.dmx.iter().filter(|((l, _), _)| *l == lv).any(|(_, u)| u.iter().any(|v| *v > 0));
        e.lights.iter().enumerate().map(|(i, l)| (l[0], sent(on(e, i)))).collect()
    }

    /// Whatever wants the lights, one has them: the first in the order. What
    /// they show is that one's, and what can't go on beside it has ended.
    #[test]
    fn one_has_the_lights_whatever_wants_them() {
        const PLAYERS: [u8; 3] = [9, 0, 200];
        for wants in 0..16u8 {
            for sweep_first in [false, true] {
                let mut e = show();
                let lights = e.output.fixtures.len();
                let player = Arc::new(crate::listen::Shown::default());
                e.player = Some(Arc::downgrade(&player));
                let [blackout, test, sweep, follow] = [1, 2, 4, 8].map(|k| wants & k > 0);
                let (early, late) = (Instant::now() - Duration::from_millis(900), Instant::now() - Duration::from_millis(300));
                e.blackout = blackout;
                e.test = test.then(|| FixtureTest { fixture: 0, started: if sweep_first { late } else { early } });
                e.sweep = sweep.then(|| Sweep { started: if sweep_first { early } else { late }, ..Sweep::new(0, 2) });
                player.follow.store(follow, Ordering::Relaxed);
                player.lights_for_test(crate::listen::Now { playing: true, lights: vec![vec![PLAYERS]; lights], dmx: [((0, 0), [77; UNIVERSE_SIZE])].into(), at: Some(Instant::now()), ..Default::default() });
                e.step(1.0 / 44.0, false, Instant::now());

                // (A test and a sweep: the one started last.)
                let (test, sweep) = (test && (!sweep || sweep_first), sweep && (!test || !sweep_first));
                let wanted = [blackout, test, sweep, follow, true];
                let who = Who::ORDER[wanted.iter().position(|w| *w).unwrap()];
                let what = format!("{who:?} of {wants:04b}, the sweep first {sweep_first}");
                assert_eq!(e.who_has_the_lights(), who, "{what}");
                assert_eq!((e.test.is_some(), e.sweep.is_some()), (test && !blackout, sweep && !blackout), "{what}: what goes on beside it");
                for (i, (colour, sent)) in seen(&e).into_iter().enumerate() {
                    let want = match who {
                        Who::Blackout => ([0; 3], false),
                        // (Red, for the first second and a half.)
                        Who::Test => (if i == 0 { [255, 0, 0] } else { [0; 3] }, on(&e, i) == 0),
                        Who::Sweep => (if on(&e, i) == 0 { [0; 3] } else { [0, 255, 0] }, true),
                        Who::Player => (PLAYERS, on(&e, i) == 0),
                        Who::Show => ([0, 255, 0], true),
                    };
                    assert_eq!((colour, sent), want, "{what}: light {i}");
                }
                // Blackout is over: the show, or the player. What was tested doesn't start again.
                if blackout {
                    e.blackout = false;
                    e.step(1.0 / 44.0, false, Instant::now());
                    assert_eq!(e.who_has_the_lights(), if follow { Who::Player } else { Who::Show }, "{what}, and then not");
                }
            }
        }
    }

    /// A light that is being tested is taken out of the show, or its output.
    #[test]
    fn a_test_of_what_is_not_there_any_more_is_over() {
        let mut e = show();
        e.test = Some(FixtureTest::new(e.output.fixtures.len() - 1));
        e.step(1.0 / 44.0, false, Instant::now());
        assert_eq!(e.who_has_the_lights(), Who::Test);
        e.output.fixtures.pop();
        e.step(1.0 / 44.0, false, Instant::now());
        assert!(e.test.is_none() && e.who_has_the_lights() == Who::Show);
        e.sweep = Some(Sweep::new(e.output.lumiverses.len(), 1));
        e.step(1.0 / 44.0, false, Instant::now());
        assert!(e.sweep.is_none() && e.who_has_the_lights() == Who::Show);
    }
}
