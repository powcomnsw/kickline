//! Everything that reaches the lights, thrown together at random: Auto, layers,
//! cues, Blackout, light tests, sweeps, heads being aimed, the player on the
//! parts page, and a stage that changes under them. What was promised holds.
//! (Auto's own rules are mixed in `lumen-core`, `director/tests/mixed.rs`.)
//!
//! One that fails says its number and what was done. That one alone again:
//! `MIX=1234 cargo test -p lumen-app whatever_is_on -- --nocapture`, and many
//! more than usual: `MIXES=5000 cargo test --release …`.

use super::*;
use crate::control;
use crate::heads::Aiming;
use lumen_core::controls::{Event, Target};
use lumen_core::generator::Generator;
use lumen_core::palette::Paint;
use lumen_core::{AudioBand, AutoMix, Clip, Genre, Layer, Section};

/// Throws the same numbers every time.
struct Dice(u64);

impl Dice {
    fn new(n: u64) -> Dice {
        Dice((n + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15))
    }

    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 33) as usize % n
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    fn share(&mut self) -> f32 {
        self.below(1001) as f32 / 1000.0
    }

    fn of<T: Clone>(&mut self, v: &[T]) -> T {
        v[self.below(v.len())].clone()
    }
}

const HZ: f64 = 44.0;
/// How many kinds of things `do_something` does.
const KINDS: usize = 41;
/// Channels of an example head that make light: its dimmer and its colours. (The strobe is the last.)
const HEAD_LIGHT: std::ops::Range<usize> = 4..8;
const HEAD_STROBE: usize = 9;

struct Mixed {
    e: Engine,
    d: Dice,
    t0: Instant,
    /// Seconds gone.
    s: f64,
    music: bool,
    /// The low end is in (or it is a breakdown), and the drums counted so far.
    bass: bool,
    hits: [u64; 5],
    player: Arc<crate::listen::Shown>,
    player_plays: bool,
    /// Something is done about once in so many seconds,
    every_s: f32,
    /// but nothing until then,
    not_before: f64,
    /// and half of what there is never, in this one: with everything on, little
    /// is seen of the rest.
    left_out: Vec<usize>,
    /// The show as it was a while ago, to go back to.
    saved: Option<String>,
    done: Vec<String>,
    /// How many frames the master has been down.
    down: u32,
    /// Since when there ought to be light, and the most there was since.
    lit_since: Option<(f64, u8)>,
    /// Everything sent so far as one number, and everything drawn.
    sent: [u64; 2],
}

impl Mixed {
    fn new(n: u64) -> Mixed {
        let mut d = Dice::new(n);
        let mut o = AdvancedOutput::demo();
        for (i, f) in o.fixtures.iter_mut().enumerate() {
            f.groups = vec![if i < 2 { "Strips" } else if i < 6 { "Pars" } else { "Matrix" }.to_string()];
        }
        if d.one_in(2) {
            crate::heads::put_examples(&mut o);
        }
        o.lumiverses.iter_mut().for_each(|l| l.enabled = true);
        let mut c = Composition::new(32, 18, 4);
        c.layers = (0..3).map(|i| Layer::new(format!("Layer {}", i + 1), 4)).collect();
        for l in 0..3 {
            for k in 0..4 {
                if !d.one_in(4) {
                    c.layers[l].clips[k] = Some(some_clip(&mut d));
                }
            }
        }
        c.director.on = !d.one_in(3);
        c.director.mix = d.of(&AutoMix::ALL);
        c.looks.auto = d.one_in(2);
        if d.one_in(2) {
            // Every move of the heads strobes, if it may.
            for m in lumen_core::heads::Move::ALL {
                c.director.head_moves.insert(m.id().to_string(), lumen_core::heads::MoveSay { strobe: lumen_core::heads::Strobes::All, ..m.usual() });
            }
        }
        c.bpm = d.of(&[90.0, 128.0, 150.0, 175.0]);
        let mut e = Engine::new(c, o);
        // (By the clock else: the same mix would never be the same twice.)
        e.heads.picker.seed(n + 1);
        let player = Arc::new(crate::listen::Shown::default());
        e.player = Some(Arc::downgrade(&player));
        let every_s = d.of(&[0.3, 1.0, 3.0]);
        let left_out = (0..KINDS).filter(|_| d.one_in(2)).collect();
        let mut m = Mixed { e, d, t0: Instant::now(), s: 0.0, music: false, bass: true, hits: [0; 5], player, player_plays: false, every_s, not_before: 0.0, left_out, saved: None, done: vec![], down: 0, lit_since: None, sent: [0xcbf2_9ce4_8422_2325; 2] };
        m.music(true);
        for _ in 0..m.d.below(24) {
            m.do_something();
        }
        m
    }

    fn say(&mut self, what: impl std::fmt::Display) {
        self.done.push(format!("{:.1} s: {what}", self.s));
    }

    fn music(&mut self, on: bool) {
        self.music = on;
        if on {
            self.e.set_audio(AudioSource::Live(AudioFeed::manual("loopback", 48_000, None)));
        } else {
            self.e.set_audio(AudioSource::Off);
        }
        self.say(if on { "music" } else { "the music stops" });
    }

    fn do_something(&mut self) {
        let fixtures = self.e.output.fixtures.len();
        let kind = self.d.below(KINDS);
        if self.left_out.contains(&kind) {
            return;
        }
        match kind {
            0..=2 => {
                let t = self.d.of(&[Target::Auto, Target::Drop, Target::Column(0), Target::Column(3), Target::Hold, Target::Style(0), Target::Style(3), Target::NextCue, Target::Cue(0), Target::Skip, Target::NeverUse]);
                control::apply(&mut self.e, Event::Press(t));
                if t == Target::Drop && self.d.one_in(2) {
                    control::apply(&mut self.e, Event::Release(t));
                }
                self.say(format!("{t:?}"));
            }
            3 | 4 => {
                control::apply(&mut self.e, Event::Press(Target::Blackout));
                self.say(format!("Blackout {}", self.e.hand.blackout()));
            }
            5 => {
                let t = self.d.of(&[Target::Master, Target::Left, Target::Centre, Target::Right, Target::Crossfade]);
                let x = self.d.of(&[0.0, 0.5, 1.0, 1.0]);
                control::apply(&mut self.e, Event::Set(t, x));
                self.say(format!("{t:?} {x}"));
            }
            6 | 7 => {
                self.e.hand.put_test((!self.d.one_in(3) && fixtures > 0).then(|| FixtureTest::new(self.d.below(fixtures))));
                self.say(format!("light test {:?}", self.e.hand.test().map(|t| t.fixture)));
            }
            8 => {
                let (lv, n) = (self.d.below(self.e.output.lumiverses.len()), 1 + self.d.below(4) as u16);
                self.e.hand.put_sweep((!self.d.one_in(3)).then(|| Sweep::new(lv, n)));
                self.say(format!("sweep {:?}", self.e.hand.sweep().as_ref().map(|s| (s.lumiverse, s.count))));
            }
            9 => {
                self.e.heads.aiming = self.d.one_in(2).then(|| Aiming { aims: vec![None; fixtures], only: None });
                self.say(format!("aiming the heads {}", self.e.heads.aiming.is_some()));
            }
            10..=12 => {
                let (l, k) = (self.d.below(self.e.comp.layers.len().max(1)), self.d.below(4));
                if self.d.one_in(3) { self.e.comp.stop(l) } else { self.e.comp.trigger(l, k) };
                self.say(format!("clip {k} of layer {l}: {:?}", self.e.comp.layers.get(l).and_then(|l| l.active)));
            }
            13 | 30 => {
                let l = self.d.below(3);
                if self.d.one_in(2) {
                    self.e.comp.solo(l, self.d.one_in(3));
                    self.say(format!("solo {l}: {:?}", self.e.comp.layers.iter().map(|l| l.solo).collect::<Vec<_>>()));
                } else if let Some(x) = self.e.comp.layers.get_mut(l) {
                    x.bypass = !x.bypass;
                    let said = format!("layer {l} muted {}", x.bypass);
                    self.say(said);
                }
            }
            14 | 15 => {
                let (part, beats) = (self.d.of(&Section::ALL), self.d.of(&[2, 8, 32, 64]));
                self.e.comp.sections.force(part, beats);
                self.say(format!("{part:?} for {beats} beats"));
            }
            16 => {
                self.e.comp.bpm = self.d.of(&[90.0, 128.0, 150.0, 175.0]);
                self.say(format!("{} BPM", self.e.comp.bpm));
            }
            17 | 33 => {
                self.music(!self.music);
                // (Between tracks begins only after a while, and is over soon if somebody keeps pressing things.)
                if !self.music && self.d.one_in(2) {
                    self.not_before = self.s + 16.0;
                }
            }
            34 | 37 => {
                self.bass = !self.bass;
                self.say(if self.bass { "the bass comes in" } else { "the bass goes out" });
            }
            38 | 39 => {
                // (As opening another show does it.)
                self.e.comp = serde_json::from_str(&serde_json::to_string(&self.e.comp).unwrap()).unwrap();
                self.say("the show is opened");
            }
            40 => {
                self.e.comp.looks.level = [0.8, 0.6, 0.9, 0.1, 1.0];
                self.e.comp.looks.auto = true;
                self.say("brightness by the part, as on the example stages");
            }
            18 => {
                let looks: Vec<&str> = lumen_core::playbook::LOOKS.iter().map(|l| l.id).collect();
                let id = self.d.of(&looks);
                self.e.play_scene(id);
                self.say(format!("scene {id}"));
            }
            19 => {
                self.player_plays = !self.player_plays;
                self.player.follow.store(self.d.one_in(2), Ordering::Relaxed);
                self.say(format!("the player plays {}, on the lights {}", self.player_plays, self.player.follow.load(Ordering::Relaxed)));
            }
            20 => {
                self.e.mix.decks_play = !self.e.mix.decks_play;
                self.say(format!("Mixxx plays {}", self.e.mix.decks_play));
            }
            21 => {
                self.e.comp.director.flash_safe = !self.e.comp.director.flash_safe;
                self.say(format!("Flash-safe {}", self.e.comp.director.flash_safe));
            }
            22 | 32 => {
                self.e.comp.director.mix = self.d.of(&AutoMix::ALL);
                self.e.comp.director.genre = self.d.of(&Genre::ALL);
                self.say(format!("{:?} {:?}", self.e.comp.director.mix, self.e.comp.director.genre));
            }
            23 => {
                self.e.comp.looks.auto = !self.e.comp.looks.auto;
                self.say(format!("brightness by the part {}", self.e.comp.looks.auto));
            }
            24 | 35 | 36 => {
                let (from, to) = (self.d.of(&["Strips", "Pars", "Matrix", "New"]), self.d.of(&["Strips", "Pars", "Matrix", "New", ""]));
                for f in &mut self.e.output.fixtures {
                    f.groups.iter_mut().filter(|g| *g == from).for_each(|g| *g = to.to_string());
                    f.groups.retain(|g| !g.is_empty());
                }
                self.say(format!("group {from} is now {to:?}"));
            }
            25 => {
                if self.d.one_in(2) && fixtures > 1 {
                    self.e.output.fixtures.remove(self.d.below(fixtures));
                } else if fixtures < 12 {
                    let f = self.d.of(&self.e.output.fixtures);
                    self.e.output.fixtures.push(f);
                }
                self.say(format!("{fixtures} lights are now {}", self.e.output.fixtures.len()));
            }
            26 | 27 | 31 => {
                if self.d.one_in(2) || self.e.comp.cues.is_empty() {
                    self.e.comp.save_cue();
                    self.say(format!("cue {} saved", self.e.comp.cues.len()));
                } else {
                    let i = self.d.below(self.e.comp.cues.len());
                    self.e.go_to_cue(i);
                    self.say(format!("cue {}", i + 1));
                }
            }
            28 => {
                self.e.comp.launch = self.d.of(&lumen_core::launch::Launch::ALL);
                self.say(format!("clips start {:?}", self.e.comp.launch));
            }
            _ => {
                // (As Undo does it.)
                if let Some(text) = self.saved.take() {
                    self.e.comp.replace_show(serde_json::from_str(&text).unwrap());
                    self.say("back to the show as it was");
                } else {
                    self.saved = Some(serde_json::to_string(&self.e.comp).unwrap());
                    self.say("(remembered)");
                }
            }
        }
    }

    /// Where a light's own channels are, if they are sent: only those that make light.
    fn light_of(&self, i: usize) -> Vec<u8> {
        let f = &self.e.output.fixtures[i];
        let t = &self.e.output.types[f.type_id];
        let first = self.e.output.lumiverses[f.lumiverse].first();
        let Some(u) = self.e.dmx.get(&(f.lumiverse, first)) else { return vec![] };
        let at = f.address as usize - 1;
        if t.slots.is_some() { u[at + HEAD_LIGHT.start..at + HEAD_LIGHT.end].to_vec() } else { u[at..at + t.footprint()].to_vec() }
    }

    fn step(&mut self) -> Result<(), String> {
        let beat = self.e.comp.beat;
        let hit = |every: f64, off: f64| (1.0 - ((beat + off).rem_euclid(every) * 4.0) as f32).max(0.0);
        let mut heard = AudioBands::default();
        if self.music {
            for (band, x) in [(AudioBand::Level, 0.6 + 0.2 * hit(1.0, 0.0)), (AudioBand::Bass, 0.4 + 0.4 * hit(1.0, 0.0)), (AudioBand::Kick, hit(1.0, 0.0)), (AudioBand::Snare, hit(2.0, 1.0)), (AudioBand::HiHat, hit(0.5, 0.25))] {
                heard.set(band, x);
            }
            // (By these it tells the parts of the song: how loud each really is.)
            let (kick, low) = (hit(1.0, 0.0), if self.bass { 1.0 } else { 0.05 });
            heard.raw = [0.15 + 0.2 * low, 0.35 * low * kick, 0.35 * low * (0.5 + 0.5 * kick), 0.2, 0.15, 0.12];
            let was = beat - self.e.comp.bpm / 60.0 / HZ;
            let on = |every: f64, off: f64| ((beat + off) / every).floor() > ((was + off) / every).floor();
            self.hits[0] += (self.bass && on(1.0, 0.0)) as u64;
            self.hits[1] += (self.bass && on(2.0, 1.0)) as u64;
            self.hits[2] += on(0.5, 0.25) as u64;
        }
        heard.hits = self.hits;
        self.e.bands_for_test = Some(heard);
        let now = self.t0 + Duration::from_secs_f64(self.s);
        let players: Vec<Vec<[u8; 3]>> = self.e.output.fixtures.iter().map(|_| vec![[9, 0, 200]; 2]).collect();
        self.player.lights_for_test(crate::listen::Now { playing: self.player_plays, lights: players.clone(), dmx: [((0, 0), [77; UNIVERSE_SIZE])].into(), at: Some(Instant::now()), ..Default::default() });
        self.e.step(1.0 / HZ, false, now);
        self.s += 1.0 / HZ;
        let sum = |to: &mut u64, b: &[u8]| b.iter().for_each(|x| *to = (*to ^ *x as u64).wrapping_mul(0x0000_0100_0000_01b3));
        // (A sweep goes by the real clock: never twice the same.)
        let swept = self.e.hand.sweep().map(|s| s.lumiverse);
        for ((l, u), data) in self.e.dmx.iter().filter(|((l, _), _)| Some(*l) != swept) {
            sum(&mut self.sent[0], &[*l as u8, *u as u8]);
            sum(&mut self.sent[0], data);
        }
        self.e.lights.iter().flatten().for_each(|rgb| sum(&mut self.sent[1], rgb));
        self.check(&players)
    }

    fn check(&mut self, players: &[Vec<[u8; 3]>]) -> Result<(), String> {
        let e = &self.e;
        let fixtures = e.output.fixtures.len();
        if e.lights.len() != fixtures {
            return Err(format!("{} lights drawn for {fixtures}", e.lights.len()));
        }
        if !e.frame.pixels.iter().all(|p| [p.r, p.g, p.b, p.a].iter().all(|x| x.is_finite())) {
            return Err("a colour that is no number".into());
        }
        let brightest = |i: usize| e.lights[i].iter().flatten().copied().max().unwrap_or(0);
        let follows = e.lights == players && e.dmx.len() == 1;
        // Blackout is dark, whatever else is on, and ends what is being tested.
        if e.hand.blackout() {
            if let Some(i) = (0..fixtures).find(|&i| brightest(i) > 0) {
                return Err(format!("light {i} shines at {} in a blackout", brightest(i)));
            }
            if let Some(i) = (0..fixtures).find(|&i| !follows && self.light_of(i).iter().any(|x| *x > 0)) {
                return Err(format!("light {i} is sent {:?} in a blackout", self.light_of(i)));
            }
            if follows || e.hand.test().is_some() || e.hand.sweep().is_some() {
                return Err("something is still being tested in a blackout".into());
            }
        }
        // A light being tested has the stage for itself.
        if let Some(t) = e.hand.test().filter(|t| t.fixture < fixtures) {
            if let Some(i) = (0..fixtures).find(|&i| i != t.fixture && brightest(i) > 0) {
                return Err(format!("light {i} shines while {} is tested", t.fixture));
            }
        }
        // The player has them only when nobody plays, and nothing is tested.
        if follows && (e.hand.test().is_some() || e.mix.decks_play) {
            return Err("the player has the lights over something that comes first".into());
        }
        // With the master down it is dark. (But for what is tested or aimed. And
        // the heads go by the other lights, a frame later.)
        let by_hand = e.hand.test().is_some() || e.hand.sweep().is_some() || e.heads.aiming.is_some() || follows;
        self.down = if e.comp.master == 0.0 && !by_hand { self.down + 1 } else { 0 };
        if self.down > 1 {
            if let Some(i) = (0..fixtures).find(|&i| brightest(i) > 0) {
                return Err(format!("light {i} shines at {} with the master down", brightest(i)));
            }
        }
        // Flash-safe: no head strobes.
        if e.comp.director.flash_safe && !follows && e.hand.sweep().is_none() {
            for f in e.output.fixtures.iter().filter(|f| e.output.types[f.type_id].slots.is_some()) {
                let u = e.dmx.get(&(f.lumiverse, e.output.lumiverses[f.lumiverse].first()));
                if u.is_some_and(|u| u[f.address as usize - 1 + HEAD_STROBE] > 0) {
                    return Err(format!("{} strobes, with Flash-safe on", f.name));
                }
            }
        }
        // A cue says "Now" only while going to it would change nothing of what is seen.
        if self.e.ticks.is_multiple_of(20) {
            for (i, cue) in e.comp.cues.iter().enumerate().filter(|(_, c)| e.comp.cue_is_on(c)) {
                let mut c = e.comp.clone();
                c.launch = lumen_core::launch::Launch::AtOnce;
                c.go_to_cue(i);
                if seen(&c) != seen(&e.comp) {
                    return Err(format!("{} is \"Now\", and going to it changes {:?} to {:?}", cue.name, seen(&e.comp), seen(&c)));
                }
            }
        }
        // While Auto has the lights and the music plays, it is never dark for long. Nor between tracks.
        // (A look for a drop may well go by the bass, and has none in a breakdown.)
        let c = &e.comp;
        let part = c.sections.current();
        let g = c.gains;
        let ought = c.director.on && c.director.mix == AutoMix::Alone && !e.hand.blackout() && !by_hand && c.master >= 0.5 && g.left.min(g.centre).min(g.right) >= 0.5 && c.director_rt.look_name != "pause-dark" && (c.idle || self.music && part != Section::Pause && (self.bass || part != Section::Drop));
        let most = (0..fixtures).map(brightest).max().unwrap_or(0);
        self.lit_since = if ought { Some(self.lit_since.map_or((self.s, most), |(since, m)| (since, m.max(most)))) } else { None };
        // (Slow breathe, the calmest there is, is down for a moment every eight beats.)
        if let Some((since, m)) = self.lit_since.filter(|(since, _)| self.s - since > if c.idle { 6.0 } else { 3.0 }) {
            if m < 16 {
                let (look, idle, level) = (&c.director_rt.look_name, c.idle, c.look_level);
                return Err(format!("dark since {since:.1} s: at most {m} of 255 ({look}, {part:?}, between tracks {idle}, level {level})"));
            }
            self.lit_since = Some((self.s, 0));
        }
        Ok(())
    }

    fn play(&mut self, seconds: f64) -> Result<(), String> {
        let end = self.s + seconds;
        while self.s < end {
            if self.s >= self.not_before && self.d.share() < 1.0 / (HZ as f32 * self.every_s) {
                self.do_something();
            }
            self.step()?;
        }
        self.wait(self.not_before - self.s)?;
        self.back_to_the_show()?;
        // Saved and opened again it is the same show.
        let p = crate::project::Project { composition: self.e.comp.clone(), output: self.e.output.clone() };
        let text = serde_json::to_value(&p).unwrap();
        let back: crate::project::Project = serde_json::from_value(text.clone()).map_err(|e| format!("doesn't open again: {e}"))?;
        if serde_json::to_value(&back).unwrap() != text {
            return Err("another show when it is opened again".into());
        }
        Ok(())
    }
}

impl Mixed {
    fn wait(&mut self, seconds: f64) -> Result<(), String> {
        let end = self.s + seconds;
        while self.s < end {
            self.step()?;
        }
        Ok(())
    }

    /// Whatever was done: put right by hand, as anyone would, the show goes on.
    fn back_to_the_show(&mut self) -> Result<(), String> {
        self.say("--- and back to the show");
        let moment = 3.5 / HZ;
        self.e.hand.set_blackout(true);
        self.wait(moment)?;
        self.e.hand.set_blackout(false);
        self.e.hand.put(None, None);
        self.e.heads.aiming = None;
        self.player.follow.store(false, Ordering::Relaxed);
        self.e.mix.decks_play = false;
        self.e.comp.master = 0.0;
        self.wait(moment)?;
        let g = &mut self.e.comp.gains;
        (self.e.comp.master, g.left, g.centre, g.right) = (1.0, 1.0, 1.0, 1.0);
        self.e.comp.director.mix = AutoMix::Alone;
        self.e.comp.director_rt.hold = false;
        self.e.set_auto(true);
        self.bass = true;
        if !self.music {
            self.music(true);
        }
        self.wait(5.0)?;
        // And something that must not put it out.
        match self.d.below(4) {
            0 => {
                self.e.output.fixtures.iter_mut().for_each(|f| f.groups = vec!["Another name".into()]);
                self.say("the groups have another name");
                self.wait(4.0)
            }
            1 => {
                self.e.comp = serde_json::from_str(&serde_json::to_string(&self.e.comp).unwrap()).unwrap();
                self.say("the show is opened");
                self.wait(4.0)
            }
            2 => {
                self.music(false);
                self.wait(IDLE_AFTER_S + 7.0)
            }
            _ => {
                // A cue is what plays, until something else hides it.
                let (l, k) = (self.d.below(3), self.d.below(3));
                self.e.comp.director.mix = AutoMix::Layered;
                self.e.comp.save_cue();
                if self.d.one_in(2) { self.e.comp.solo(l, false) } else { self.e.comp.layers[l].bypass = true };
                self.say(format!("a cue saved with Auto under the layers, then layer {l} solo {} or muted {}", self.e.comp.layers[l].solo, self.e.comp.layers[l].bypass));
                self.wait(0.5)?;
                self.e.comp.trigger(k, l);
                self.wait(0.5)
            }
        }
    }
}

fn some_clip(d: &mut Dice) -> Clip {
    let color = Paint::Slot(d.below(4) as u8);
    let g = match d.below(11) {
        0 => Generator::Solid { color },
        1 => Generator::Chase { color, width: 0.3, beats_per_cycle: 2.0 },
        2 => Generator::Plasma { scale: 1.0, speed: 1.0 },
        3 => Generator::AudioFlash { band: AudioBand::Kick, color },
        4 => Generator::BeatPulse { color, per_beat: 1.0, fade: 0.5 },
        5 => Generator::Bands,
        8..=10 => Generator::Strip(d.of(&lumen_core::strip::StripClip::presets()).1),
        6 => Generator::Rainbow { scale: 1.0, beats_per_cycle: 4.0 },
        _ => Generator::Strobe { color, per_beat: 4.0, duty: 0.5 },
    };
    Clip::new("Clip", g)
}

/// What is seen, wherever the faders are: Auto, and which clips.
fn seen(c: &Composition) -> (bool, Vec<(usize, usize)>) {
    let alone = c.director.on && c.director.mix == AutoMix::Alone;
    let auto = c.director.on && (alone || !c.soloed());
    (auto, c.layers.iter().enumerate().filter(|(_, l)| !alone && c.shows(l) && l.clip().is_some() && l.released_at.is_none()).map(|(i, l)| (i, l.active.unwrap())).collect())
}

/// For work on the inside of Auto and the engine that nobody should see: every
/// value sent to the lights over many random mixes, as a number for each, to
/// lay beside those from before the work.
///
/// `YARDSTICK=/tmp/before.txt cargo test --release -p lumen-app
/// everything_sent_in_numbers -- --ignored`, change something, the same to
/// another file, and `diff` the two.
#[test]
#[ignore = "for work on the inside: see above"]
fn everything_sent_in_numbers() {
    let to = std::env::var("YARDSTICK").expect("YARDSTICK=<a file to write to>");
    let many = std::env::var("MIXES").ok().and_then(|v| v.parse().ok()).unwrap_or(300);
    let mut out = String::new();
    for n in 0..many {
        let mut m = Mixed::new(n);
        let went = m.play(20.0);
        out += &format!("{n} sent {:016x} drawn {:016x} {}\n", m.sent[0], m.sent[1], went.err().unwrap_or_default());
    }
    std::fs::write(&to, out).unwrap();
}

#[test]
fn whatever_is_on_the_lights_do_as_promised() {
    let number = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok());
    let (one, many) = (number("MIX"), number("MIXES").unwrap_or(40));
    let mut wrong: std::collections::BTreeMap<String, (usize, u64, String)> = Default::default();
    for n in one.map_or(0..many, |n| n..n + 1) {
        let mut m = Mixed::new(n);
        if let Err(e) = m.play(12.0) {
            // (The same fault again and again is counted, not said again.)
            let kind: String = e.chars().filter(|c| c.is_alphabetic() || *c == ' ').take(60).collect();
            let last = m.done.len().saturating_sub(if one.is_some() { 400 } else { 14 });
            wrong.entry(kind).or_insert_with(|| (0, n, format!("{e}\n  {}", m.done[last..].join("\n  ")))).0 += 1;
        }
    }
    let said: Vec<String> = wrong.values().map(|(times, n, e)| format!("{times} times, first in mix {n}: {e}")).collect();
    assert!(wrong.is_empty(), "\n{}", said.join("\n\n"));
}
