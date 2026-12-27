//! Playing an effect file: on the canvas, or light by light along strips.

use super::file::{Colour, EffectFile, CANVAS, COMMON, MAX_INPUTS, STRIP, WRAP};
use super::formula::BLOCK;
use super::registry;
use crate::audio::{AudioBand, AudioBands};
use crate::color::hsv_to_rgb;
use crate::frame::{Frame, Rgba};
use crate::palette::{Paint, Rgb};
use crate::strip::StripPixel;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

fn one() -> f32 {
    1.0
}

/// A clip that plays an effect file. The show keeps this, not the file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LibraryClip {
    pub id: String,
    /// Kept so a missing effect can still be named.
    pub name: String,
    /// It runs along strips (also kept for when the file is missing).
    #[serde(default)]
    pub strip: bool,
    pub color: Paint,
    /// Only sliders that were moved: the others follow the file when it changes.
    #[serde(default)]
    pub settings: BTreeMap<String, f32>,
    /// How fast it runs against the clip's beat.
    #[serde(default = "one")]
    pub rate: f32,
}

impl LibraryClip {
    pub fn new(e: &EffectFile) -> Self {
        LibraryClip {
            id: e.id.clone(),
            name: e.name.clone(),
            strip: e.is_strip(),
            color: Paint::Slot(0),
            settings: BTreeMap::new(),
            rate: 1.0,
        }
    }

    /// Everything needed to draw it now; `None` when the file is missing or
    /// switched off, and the clip is dark.
    pub fn player(&self, beat: f64, audio: &AudioBands, palette: &[Rgb; 4]) -> Option<Player> {
        // A file that changed kind since the show was made can't be drawn the old way.
        let e = registry::ready(&self.id).filter(|e| e.is_strip() == self.strip)?;
        Some(Player::new(e, &self.settings, self.color, beat * self.rate as f64, audio, palette))
    }
}

/// An effect from the maker being tried on the lights. It isn't a file yet, so
/// it isn't in the registry.
#[derive(Clone, Debug)]
pub struct Trial {
    pub effect: Arc<EffectFile>,
    pub color: Paint,
}

impl Trial {
    pub fn player(&self, beat: f64, audio: &AudioBands, palette: &[Rgb; 4]) -> Player {
        Player::new(self.effect.clone(), &BTreeMap::new(), self.color, beat, audio, palette)
    }
}

/// One effect at one moment.
#[derive(Clone, Debug)]
pub struct Player {
    pub effect: Arc<EffectFile>,
    inputs: [f32; MAX_INPUTS],
    color: Rgb,
    palette: [Rgb; 4],
}

impl Player {
    pub fn new(effect: Arc<EffectFile>, settings: &BTreeMap<String, f32>, color: Paint, beat: f64, audio: &AudioBands, palette: &[Rgb; 4]) -> Self {
        let mut inputs = [0.0; MAX_INPUTS];
        let hits = |b: AudioBand| b.hit_slot().map_or(0.0, |s| (audio.hits[s] % WRAP as u64) as f32);
        use AudioBand::*;
        let common: [f32; COMMON.len()] = [
            beat.rem_euclid(WRAP as f64) as f32,
            audio.get(Kick),
            audio.get(Snare),
            audio.get(HiHat),
            audio.get(Sub),
            audio.get(Bass),
            audio.get(LowMid),
            audio.get(HighMid),
            audio.get(High),
            hits(Kick),
            hits(Snare),
            hits(HiHat),
        ];
        inputs[..COMMON.len()].copy_from_slice(&common);
        let from = COMMON.len() + if effect.is_strip() { STRIP.len() } else { CANVAS.len() };
        for (i, s) in effect.settings.iter().enumerate() {
            let v = settings.get(&s.id).copied().filter(|v| v.is_finite()).unwrap_or(s.default);
            inputs[from + i] = v.clamp(s.min, s.max);
        }
        Player { effect, inputs, color: color.resolve(palette), palette: *palette }
    }

    fn colour(&self, light: f32, colour: f32) -> Rgba {
        let a = light.clamp(0.0, 1.0);
        if a <= 0.0 {
            return Rgba::TRANSPARENT;
        }
        let [r, g, b] = match self.effect.colour {
            Colour::Clip => self.color,
            Colour::Hue => hsv_to_rgb(colour, 1.0, 1.0),
            Colour::Palette => {
                let x = colour.rem_euclid(1.0) * 4.0;
                let i = x as usize % 4;
                let (p, q, k) = (self.palette[i], self.palette[(i + 1) % 4], x.fract());
                std::array::from_fn(|c| p[c] + (q[c] - p[c]) * k)
            }
        };
        Rgba { r, g, b, a }
    }

    /// Draw it across the frame's area.
    pub fn draw(&self, frame: &mut Frame) {
        let (w, h) = (frame.width, frame.height);
        let [x0, y0, x1, y1] = frame.area;
        let (aw, ah) = ((x1 - x0).max(1e-4), (y1 - y0).max(1e-4));
        // Only the area, and one more pixel all round so lights on its edge are lit.
        let span = |lo: f32, hi: f32, n: usize| {
            let from = ((lo * n as f32).floor() - 1.0).clamp(0.0, n as f32) as usize;
            let to = ((hi * n as f32).ceil() + 1.0).clamp(0.0, n as f32) as usize;
            from..to.max(from)
        };
        let (cols, rows) = (span(x0, x1, w), span(y0, y1, h));
        let mut ins = [[0.0f32; BLOCK]; MAX_INPUTS];
        for (slot, v) in ins.iter_mut().zip(self.inputs) {
            *slot = [v; BLOCK];
        }
        let (u, v) = (COMMON.len(), COMMON.len() + 1);
        let mut out = [[0.0f32; BLOCK]; 2];
        let mut at = [0usize; BLOCK];
        let mut n = 0;
        let warp = frame.warp;
        let mut flush = |ins: &[[f32; BLOCK]; MAX_INPUTS], at: &[usize]| {
            self.effect.program.run_block(ins, &mut out);
            for (i, p) in at.iter().enumerate() {
                frame.pixels[*p] = self.colour(out[0][i], out[1][i]);
            }
        };
        for y in rows {
            for x in cols.clone() {
                let at_uv = warp.at((((x as f32 + 0.5) / w as f32 - x0) / aw).clamp(0.0, 1.0), (((y as f32 + 0.5) / h as f32 - y0) / ah).clamp(0.0, 1.0));
                (ins[u][n], ins[v][n]) = (at_uv.0.clamp(0.0, 1.0), at_uv.1.clamp(0.0, 1.0));
                at[n] = y * w + x;
                n += 1;
                if n == BLOCK {
                    flush(&ins, &at);
                    n = 0;
                }
            }
        }
        if n > 0 {
            flush(&ins, &at[..n]);
        }
    }

    /// Colour and coverage (alpha) of one light on a strip.
    pub fn shade(&self, p: StripPixel) -> Rgba {
        let mut ins = self.inputs;
        let own: [f32; STRIP.len()] = [p.x.clamp(0.0, 1.0), p.y.clamp(0.0, 1.0), p.fixture as f32, p.fixtures as f32, p.index as f32, p.count as f32];
        ins[COMMON.len()..COMMON.len() + STRIP.len()].copy_from_slice(&own);
        let mut out = [0.0; 2];
        self.effect.program.run(&ins, &mut out);
        self.colour(out[0], out[1])
    }

    /// How long working out this many strip lights takes, judged from a few of them.
    pub fn time_ms(&self, lights: usize) -> f32 {
        const SOME: usize = 32;
        let t = std::time::Instant::now();
        for i in 0..SOME {
            std::hint::black_box(self.shade(StripPixel { fixture: 0, fixtures: 1, index: i, count: SOME, x: i as f32 / SOME as f32, y: 0.0 }));
        }
        t.elapsed().as_secs_f32() * 1000.0 * lights as f32 / SOME as f32
    }
}

#[cfg(test)]
mod tests {
    use super::super::file::RIPPLES;
    use super::*;
    use crate::composition::{Clip, Composition};
    use crate::generator::Generator;

    const P: [Rgb; 4] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 1.0, 1.0]];

    fn load(texts: &[&str]) {
        registry::replace_all(texts.iter().map(|t| EffectFile::read(t).unwrap()).collect());
    }
    fn clip(text: &str) -> LibraryClip {
        LibraryClip::new(&EffectFile::read(text).unwrap())
    }
    fn draw(c: &LibraryClip, beat: f64, area: [f32; 4]) -> Frame {
        let mut f = Frame::transparent(32, 18);
        f.area = area;
        Generator::Library(c.clone()).render(&mut f, beat, &AudioBands::default(), &P);
        f
    }
    fn strip(brightness: &str) -> String {
        RIPPLES
            .replace("\"id\": \"ripples\"", "\"id\": \"run\"")
            .replace("\"canvas\"", "\"strip\"")
            .replace("len(u - 0.5, v - 0.5)", "x")
            .replace("smooth(0.2, 1, sin((d * rings - beat) * 2 * pi)) * (1 - d)", brightness)
    }
    const FULL: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

    #[test]
    fn a_library_effect_draws_and_moves() {
        let _t = registry::test_turn();
        load(&[RIPPLES]);
        let (a, b) = (draw(&clip(RIPPLES), 0.0, FULL), draw(&clip(RIPPLES), 0.5, FULL));
        let lit = |f: &Frame| f.pixels.iter().filter(|p| p.a > 0.2).count();
        assert!(lit(&a) > 20 && lit(&b) > 20, "{} {}", lit(&a), lit(&b));
        assert!(a.pixels.iter().zip(&b.pixels).filter(|(p, q)| (p.a - q.a).abs() > 0.2).count() > 20);
        // `rate` runs it faster.
        let fast = LibraryClip { rate: 2.0, ..clip(RIPPLES) };
        assert_eq!(draw(&fast, 0.25, FULL).pixels, b.pixels);
    }

    #[test]
    fn it_stays_inside_its_group() {
        let _t = registry::test_turn();
        load(&[RIPPLES]);
        let f = draw(&clip(RIPPLES), 0.0, [0.0, 0.0, 0.5, 1.0]);
        for y in 0..18 {
            assert!((18..32).all(|x| f.get(x, y).a == 0.0));
        }
        assert!((0..16).any(|x| f.get(x, 9).a > 0.0));
        // An area off the canvas is no trouble.
        draw(&clip(RIPPLES), 0.0, [1.2, -0.5, 1.4, -0.2]);
    }

    #[test]
    fn a_missing_or_switched_off_effect_is_dark() {
        let _t = registry::test_turn();
        load(&[RIPPLES]);
        let gone = LibraryClip { id: "gone".into(), ..clip(RIPPLES) };
        assert!(draw(&gone, 0.0, FULL).pixels.iter().all(|p| p.a == 0.0));
        registry::switch_off("ripples", "x");
        assert!(draw(&clip(RIPPLES), 0.0, FULL).pixels.iter().all(|p| p.a == 0.0));
        // Now a strip effect under the same id: the canvas clip goes dark, not wrong.
        load(&[&strip("x").replace("\"id\": \"run\"", "\"id\": \"ripples\"")]);
        assert!(draw(&clip(RIPPLES), 0.0, FULL).pixels.iter().all(|p| p.a == 0.0));
    }

    #[test]
    fn a_show_keeps_a_missing_effect() {
        let mut c = clip(RIPPLES);
        c.id = "gone".into();
        c.settings.insert("rings".into(), 5.0);
        let mut show = Composition::new(4, 4, 1);
        show.layers.push(crate::composition::Layer::new("L", 1));
        show.layers[0].clips[0] = Some(Clip::new("Mine", Generator::Library(c.clone())));
        let back: Composition = serde_json::from_str(&serde_json::to_string(&show).unwrap()).unwrap();
        assert_eq!(back.layers[0].clips[0].as_ref().unwrap().generator, Generator::Library(c));
    }

    #[test]
    fn a_show_saved_by_v0_14_still_opens_and_looks_the_same() {
        // Saved by v0.14.0 itself: its demo show, and what it drew at beat 1.3.
        let show: Composition = serde_json::from_str(include_str!("../../testdata/show_v0.14.0.json")).unwrap();
        let drew: Vec<[u8; 3]> = serde_json::from_str(include_str!("../../testdata/drew_v0.14.0.json")).unwrap();
        let mut show = show;
        for l in 0..show.layers.len() {
            show.trigger(l, 1);
        }
        show.beat = 1.3;
        assert_eq!(show.render().pixels.iter().map(|p| p.to_u8()).collect::<Vec<_>>(), drew);
        assert!(drew.iter().any(|p| *p != [0, 0, 0]));
    }

    #[test]
    fn settings_outside_the_range_are_held() {
        let _t = registry::test_turn();
        load(&[RIPPLES]);
        let with = |v: f32| {
            let mut c = clip(RIPPLES);
            c.settings.insert("rings".into(), v);
            draw(&c, 0.3, FULL).pixels
        };
        assert_eq!(with(99.0), with(6.0));
        assert_ne!(with(6.0), with(3.0));
        assert_eq!(with(f32::NAN), with(3.0));
    }

    #[test]
    fn swapped_or_removed_while_playing() {
        let _t = registry::test_turn();
        load(&[RIPPLES]);
        let go = std::sync::atomic::AtomicBool::new(true);
        std::thread::scope(|s| {
            s.spawn(|| {
                while go.load(std::sync::atomic::Ordering::Relaxed) {
                    load(&[]);
                    load(&[&RIPPLES.replace("rings", "circles")]);
                    load(&[RIPPLES]);
                }
            });
            let c = clip(RIPPLES);
            for i in 0..2000 {
                draw(&c, i as f64 * 0.1, FULL);
                registry::note_time("ripples", 0.1);
            }
            go.store(false, std::sync::atomic::Ordering::Relaxed);
        });
    }

    #[test]
    fn strip_effects_run_along_each_strip() {
        let _t = registry::test_turn();
        let text = strip("x");
        load(&[&text]);
        let mut show = Composition::new(4, 4, 1);
        show.layers.push(crate::composition::Layer::new("L", 1));
        show.layers[0].clips[0] = Some(Clip::new("Run", Generator::Library(clip(&text))));
        show.trigger(0, 0);
        assert!(show.render().pixels.iter().all(|p| p.r + p.g + p.b == 0.0)); // nothing on the canvas
        let stage = show.strip_stage();
        assert!(!stage.is_empty());
        let at = |x: f32| {
            let c = stage.shade(Rgba::BLACK, StripPixel { fixture: 0, fixtures: 1, index: 0, count: 10, x, y: 0.0 });
            c.r + c.g + c.b
        };
        assert_eq!(at(0.0), 0.0);
        assert!(at(1.0) > 0.9 && at(0.5) > 0.2 && at(0.5) < at(1.0));
        // Missing: no pass at all, so the lights below show through.
        load(&[]);
        assert!(show.strip_stage().is_empty());
    }

    #[test]
    fn a_slow_strip_effect_is_switched_off() {
        let _t = registry::test_turn();
        let text = strip("x");
        load(&[&text]);
        let mut show = Composition::new(4, 4, 1);
        show.layers.push(crate::composition::Layer::new("L", 1));
        show.layers[0].clips[0] = Some(Clip::new("Run", Generator::Library(clip(&text))));
        show.trigger(0, 0);
        for _ in 0..registry::SLOW_IN_A_ROW {
            let mut drawn = Default::default();
            show.strip_stage().time(&|_| 1_000_000_000, &mut drawn); // no Mac could do a billion lights in time
            drawn.judge();
        }
        assert!(matches!(registry::get("run"), registry::State::Off { .. }));
    }

    #[test]
    fn pictures_of_one_moment_share_what_was_drawn_and_look_the_same() {
        let _t = registry::test_turn();
        load(&[RIPPLES]);
        let mut show = Composition::new(16, 9, 1);
        for target in [None, Some("arm".to_string())] {
            let mut l = crate::composition::Layer::new("L", 1);
            l.clips[0] = Some(Clip::new("R", Generator::Library(clip(RIPPLES))));
            l.active = Some(0);
            l.target = target;
            show.layers.push(l);
        }
        show.beat = 0.3;
        let area = |g: &str| (g == "arm").then_some([0.5, 0.0, 1.0, 1.0]);
        let mut drawn = Default::default();
        let first = show.render_drawn(&|_| None, &mut drawn);
        let second = show.render_drawn(&area, &mut drawn);
        assert_eq!(first.pixels, show.render().pixels);
        assert_eq!(second.pixels, show.render_with(&area).pixels);
        assert_ne!(first.pixels, second.pixels);
    }

    #[test]
    fn an_effect_is_judged_by_all_it_took_in_the_tick() {
        let _t = registry::test_turn();
        let other = RIPPLES.replace("\"id\": \"ripples\"", "\"id\": \"other\"");
        let off = |id: &str| matches!(registry::get(id), registry::State::Off { .. });
        let ticks = |n: u32, took: &[(&str, f32)]| {
            for _ in 0..n {
                let mut d = crate::composition::Drawn::default();
                took.iter().for_each(|(id, ms)| d.took(id, *ms));
                d.judge();
            }
        };
        let fresh = || {
            load(&[]);
            load(&[RIPPLES, &other]);
        };
        // Slow on one layer, quick on another: still slow.
        fresh();
        ticks(registry::SLOW_IN_A_ROW, &[("ripples", 9.0), ("ripples", 0.5)]);
        assert!(off("ripples"));
        // Many quick draws, one for each group.
        fresh();
        ticks(registry::SLOW_IN_A_ROW, &[("ripples", 0.3); 12]);
        assert!(off("ripples"));
        // It takes a second, however often it draws.
        fresh();
        ticks(registry::SLOW_IN_A_ROW - 1, &[("ripples", 2.5); 4]);
        assert!(!off("ripples"));
        // Each is quick enough, but not together: only the slowest goes.
        fresh();
        ticks(registry::SLOW_IN_A_ROW, &[("ripples", 1.9), ("other", 1.8)]);
        assert!(off("ripples") && !off("other"));
    }

    #[test]
    fn a_trial_plays_instead_of_the_show_and_isnt_saved() {
        let _t = registry::test_turn();
        load(&[]);
        let mut show = Composition::demo();
        (0..show.layers.len()).for_each(|l| show.trigger(l, 1));
        let before = show.render();
        let trial = |text: &str| Some(Trial { effect: Arc::new(EffectFile::read(text).unwrap()), color: Paint::WHITE });
        show.trial = trial(RIPPLES);
        let during = show.render();
        assert_ne!(during.pixels, before.pixels);
        assert!(show.strip_stage().is_empty());
        let saved: Composition = serde_json::from_str(&serde_json::to_string(&show).unwrap()).unwrap();
        assert!(saved.trial.is_none());
        // One that runs along strips: the canvas is dark under it.
        show.trial = trial(&strip("x"));
        assert!(show.render().pixels.iter().all(|p| p.r + p.g + p.b == 0.0));
        assert!(!show.strip_stage().is_empty());
        show.trial = None;
        assert_eq!(show.render().pixels, before.pixels);
    }

    #[test]
    fn colours_come_from_the_clip_the_palette_or_the_rainbow() {
        let _t = registry::test_turn();
        let colour = |c: &str| {
            load(&[&RIPPLES.replace("{ \"palette\": \"d\" }", c).replace("smooth(0.2, 1, sin((d * rings - beat) * 2 * pi)) * (1 - d)", "1")]);
            let mut k = clip(RIPPLES);
            k.color = Paint::Slot(1);
            let p = draw(&k, 0.0, FULL).pixels[40];
            [p.r, p.g, p.b]
        };
        assert_eq!(colour("null"), P[1]);
        assert_eq!(colour("{ \"palette\": \"0.5\" }"), P[2]);
        assert_eq!(colour("{ \"palette\": \"-0.75\" }"), P[1]);
        assert_eq!(colour("{ \"hue\": \"0\" }"), [1.0, 0.0, 0.0]);
    }
}
