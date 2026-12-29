//! Settings that move by themselves. A slider on a clip or a layer can be
//! moved by a wave on the beat, by the drums, by the sound, or by a knob on a
//! MIDI controller, between two values of your own.

use crate::audio::{AudioBand, AudioBands};
use crate::composition::{Clip, Composition, Layer};
use crate::controls::{Message, Source};
use crate::effect::Effect;
use crate::generator::Generator;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

/// The shapes a wave can have. All go from low to high and back in one cycle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    #[default]
    Smooth,
    Triangle,
    Up,
    Down,
    OnOff,
    /// Another value for each cycle, held for all of it.
    Random,
}

impl Shape {
    pub const ALL: [Shape; 6] = [Shape::Smooth, Shape::Triangle, Shape::Up, Shape::Down, Shape::OnOff, Shape::Random];

    pub fn name(self) -> &'static str {
        match self {
            Shape::Smooth => "Smooth, up and down",
            Shape::Triangle => "Straight, up and down",
            Shape::Up => "Up, then starts again",
            Shape::Down => "Down, then starts again",
            Shape::OnOff => "Low, then high",
            Shape::Random => "Somewhere else each time",
        }
    }

    /// Its height (0 to 1) this many cycles in.
    pub fn at(self, cycles: f64) -> f32 {
        let x = cycles.rem_euclid(1.0) as f32;
        match self {
            Shape::Smooth => 0.5 - 0.5 * (x * std::f32::consts::TAU).cos(),
            Shape::Triangle => 1.0 - (x * 2.0 - 1.0).abs(),
            Shape::Up => x,
            Shape::Down => 1.0 - x,
            Shape::OnOff => (x >= 0.5) as u8 as f32,
            Shape::Random => crate::generator::hash(cycles.floor() as i64 as u32, 77),
        }
    }
}

/// What moves a setting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum By {
    /// A wave that takes so many beats, in step with the bar.
    Wave { shape: Shape, beats: f32 },
    /// Up in `rise` beats on every kick, snare, hi-hat, beat or bar, and back down in `fall`.
    Hits { on: AudioBand, rise: f32, fall: f32 },
    /// As loud as a part of the sound.
    Sound { band: AudioBand },
    /// A knob, a fader or a pad. None: not chosen yet.
    Knob { source: Option<Source> },
}

/// A setting that moves by itself, between two values. (`from` may be the
/// larger one: then it goes down where the other would go up.)
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drive {
    pub by: By,
    pub from: f32,
    pub to: f32,
}

pub type Drives = BTreeMap<String, Drive>;

/// Where every knob that has been touched stands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Knobs(Arc<Vec<(Source, f32)>>);

/// The most that are remembered. (An OSC app can send any number of addresses.)
const MOST_KNOBS: usize = 512;

impl Knobs {
    pub fn heard(&mut self, m: &Message) {
        let (source, level) = (m.source(), m.level());
        let all = Arc::make_mut(&mut self.0);
        match all.iter().position(|k| k.0 == source) {
            Some(i) => all[i].1 = level,
            None if all.len() < MOST_KNOBS => all.push((source, level)),
            None => {}
        }
    }

    pub fn at(&self, s: &Source) -> Option<f32> {
        self.0.iter().find(|k| k.0 == *s).map(|k| k.1)
    }
}

/// When each kind of hit was last heard, by the beat.
#[derive(Clone, Copy, Debug)]
pub struct LastHits {
    seen: [u64; 5],
    at: [f64; 5],
}

impl Default for LastHits {
    fn default() -> Self {
        LastHits { seen: [0; 5], at: [f64::NEG_INFINITY; 5] }
    }
}

impl LastHits {
    pub(crate) fn update(&mut self, audio: &AudioBands, beat: f64, beats_per_bar: f64) {
        for (i, n) in audio.hits.iter().enumerate() {
            if *n != self.seen[i] {
                self.seen[i] = *n;
                // (The beat and the bar began on their line, not when it was noticed.)
                self.at[i] = match i {
                    3 => beat.floor(),
                    4 => (beat / beats_per_bar).floor() * beats_per_bar,
                    _ => beat,
                };
            }
            // The clock was set back: the hit isn't in the future.
            self.at[i] = self.at[i].min(beat);
        }
    }

    /// Beats since the last hit of this band.
    fn since(&self, band: AudioBand, beat: f64) -> f32 {
        band.hit_slot().map_or(f32::INFINITY, |s| (beat - self.at[s]) as f32)
    }
}

/// All that settings are moved by, at one moment.
#[derive(Clone, Debug, Default)]
pub struct Moment {
    pub beat: f64,
    pub audio: AudioBands,
    pub hits: LastHits,
    pub knobs: Knobs,
}

impl By {
    /// How far up it is, 0 to 1. None: a knob that hasn't been touched, so nobody knows.
    pub fn height(&self, now: &Moment) -> Option<f32> {
        match self {
            By::Wave { shape, beats } => Some(shape.at(now.beat / beats.max(0.0625) as f64)),
            By::Hits { on, rise, fall } => {
                let since = now.hits.since(*on, now.beat);
                if since < *rise {
                    return Some((since / rise).max(0.0));
                }
                let left = (1.0 - (since - rise) / fall.max(0.01)).clamp(0.0, 1.0);
                // (Fast at first and then slower, as light dies away.)
                Some(left * left)
            }
            By::Sound { band } => Some(now.audio.get(*band).clamp(0.0, 1.0)),
            By::Knob { source } => now.knobs.at(source.as_ref()?),
        }
    }
}

impl Drive {
    pub fn value(&self, now: &Moment) -> Option<f32> {
        Some(self.from + (self.to - self.from) * self.by.height(now)?)
    }
}

impl Composition {
    pub fn moment(&self) -> Moment {
        Moment { beat: self.beat, audio: self.audio, hits: self.last_hits, knobs: self.knobs.clone() }
    }
}

/// What a layer's own settings are called among its drives.
pub const LEVEL: &str = "level";
/// A clip's speed among its drives.
pub const SPEED: &str = "speed";
/// The slowest and the fastest a clip runs.
pub const SPEEDS: (f32, f32) = (0.0625, 16.0);

/// The number of a layer's effect among its drives.
pub fn effect_id(i: usize) -> String {
    format!("effect {i}")
}

/// How far a clip has run while its speed moves by itself: that can't be
/// worked out from when it started, so it is added up as it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ran {
    since: f64,
    beat: f64,
    pub local: f64,
}

impl Clip {
    /// Its effect as it is at this moment: the settings that move by themselves where they now are.
    pub fn now(&self, now: &Moment) -> Cow<'_, Generator> {
        if self.drives.keys().all(|k| k == SPEED) {
            return Cow::Borrowed(&self.generator);
        }
        let mut g = self.generator.clone();
        for (id, d) in self.drives.iter().filter(|(id, _)| *id != SPEED) {
            if let Some(v) = d.value(now) {
                g.set_param(id, v);
            }
        }
        Cow::Owned(g)
    }

    fn speed_now(&self, now: &Moment) -> f64 {
        self.drives.get(SPEED).and_then(|d| d.value(now)).unwrap_or(self.speed).clamp(SPEEDS.0, SPEEDS.1) as f64
    }
}

impl Layer {
    /// Its level at this moment.
    pub fn level(&self, now: &Moment) -> f32 {
        self.drives.get(LEVEL).and_then(|d| d.value(now)).map_or(self.opacity, |v| v.clamp(0.0, 1.0))
    }

    /// Its effects as they are at this moment.
    pub fn effects_now(&self, now: &Moment) -> Cow<'_, [Effect]> {
        let mut all = Cow::Borrowed(&self.effects[..]);
        for i in 0..self.effects.len() {
            if let Some(v) = self.drives.get(&effect_id(i)).and_then(|d| d.value(now)) {
                all.to_mut()[i].set_param(v);
            }
        }
        all
    }

    /// Take one of its effects away, with what moved it. The others keep theirs.
    pub fn remove_effect(&mut self, i: usize) {
        if i >= self.effects.len() {
            return;
        }
        self.effects.remove(i);
        self.drives.remove(&effect_id(i));
        for k in i..self.effects.len() {
            if let Some(d) = self.drives.remove(&effect_id(k + 1)) {
                self.drives.insert(effect_id(k), d);
            }
        }
    }

    /// Every frame: a clip whose speed moves by itself runs on by as much as it is now.
    pub(crate) fn run_on(&mut self, now: &Moment) {
        let since = self.trigger_beat;
        let Some(clip) = self.clip().filter(|c| c.drives.contains_key(SPEED)) else {
            self.ran = None;
            return;
        };
        let speed = clip.speed_now(now);
        self.ran = Some(match self.ran.filter(|r| r.since == since) {
            Some(r) => Ran { beat: now.beat, local: r.local + (now.beat - r.beat).clamp(0.0, 4.0) * speed, ..r },
            None => Ran { since, beat: now.beat, local: (now.beat - since).max(0.0) * speed },
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Paint;

    fn wave(shape: Shape, beats: f32, from: f32, to: f32) -> Drive {
        Drive { by: By::Wave { shape, beats }, from, to }
    }

    /// One layer that plays a white bar 0.2 wide, crossing in four beats.
    fn show() -> Composition {
        let mut c = Composition::new(100, 1, 1);
        let mut l = Layer::new("L", 1);
        l.clips[0] = Some(Clip::new("Bar", Generator::LeftRight { color: Paint::Rgb([1.0; 3]), beats: 4.0, width: 0.2 }));
        c.layers.push(l);
        c.bpm = 120.0;
        c.trigger(0, 0);
        c
    }

    fn step(c: &mut Composition, beats: f64, hits: [u64; 5]) {
        for _ in 0..(beats / 0.05).round() as usize {
            c.tick(0.05 * 60.0 / c.bpm);
            c.set_audio(AudioBands { hits, ..c.audio });
        }
    }

    fn lit(c: &Composition) -> usize {
        c.render().pixels.iter().filter(|p| p.r > 0.0).count()
    }

    #[test]
    fn a_wave_moves_a_setting_between_its_two_ends_in_step_with_the_beat() {
        let mut c = show();
        let width = |c: &Composition| c.layers[0].clip().unwrap().now(&c.moment()).params().iter().find(|p| p.id == "width").unwrap().value;
        assert_eq!(width(&c), 0.2);
        c.layers[0].clips[0].as_mut().unwrap().drives.insert("width".into(), wave(Shape::Smooth, 4.0, 0.1, 0.9));
        c.beat = 100.0;
        assert!((width(&c) - 0.1).abs() < 1e-4, "at the start of a bar it is at its low end");
        c.beat = 102.0;
        assert!((width(&c) - 0.9).abs() < 1e-4);
        // (The bar is half way across.)
        c.layers[0].trigger_beat = 101.0;
        let wide = lit(&c);
        c.layers[0].clips[0].as_mut().unwrap().drives.clear();
        assert!(wide > 2 * lit(&c), "the lights show it: {wide} and {}", lit(&c));
        // The other way round.
        assert!((wave(Shape::Up, 1.0, 0.8, 0.2).value(&Moment { beat: 7.5, ..Default::default() }).unwrap() - 0.5).abs() < 1e-6);
    }

    #[test]
    fn every_shape_stays_between_its_ends() {
        for s in Shape::ALL {
            let all: Vec<f32> = (0..400).map(|k| s.at(k as f64 / 80.0)).collect();
            assert!(all.iter().all(|v| (0.0..=1.0).contains(v)), "{s:?}");
            assert!(all.iter().cloned().fold(0.0, f32::max) - all.iter().cloned().fold(1.0, f32::min) > 0.4, "{s:?} moves");
        }
        assert_eq!(Shape::Random.at(3.1), Shape::Random.at(3.9), "one value for the whole of a cycle");
        assert_ne!(Shape::Random.at(3.1), Shape::Random.at(4.1));
    }

    #[test]
    fn a_hit_lifts_it_and_it_falls_back() {
        let mut c = show();
        let by = By::Hits { on: AudioBand::Kick, rise: 0.5, fall: 2.0 };
        step(&mut c, 1.0, [0; 5]);
        assert_eq!(by.height(&c.moment()), Some(0.0), "none has been heard yet");
        step(&mut c, 0.05, [1, 0, 0, 0, 0]);
        let mut seen = Vec::new();
        for _ in 0..60 {
            step(&mut c, 0.05, [1, 0, 0, 0, 0]);
            seen.push(by.height(&c.moment()).unwrap());
        }
        let top = seen.iter().position(|v| *v >= seen.iter().cloned().fold(0.0, f32::max)).unwrap();
        assert!((8..=11).contains(&top) && seen[top] > 0.9, "up in half a beat: {top}");
        assert!(seen[top..].windows(2).all(|w| w[1] <= w[0]));
        assert_eq!(*seen.last().unwrap(), 0.0);
        // Another before it is down starts again.
        step(&mut c, 0.05, [2, 0, 0, 0, 0]);
        step(&mut c, 0.5, [2, 0, 0, 0, 0]);
        assert!(by.height(&c.moment()).unwrap() > 0.9);
        // The beat is on its line, and at once with no rise.
        let beat = By::Hits { on: AudioBand::Beat, rise: 0.0, fall: 1.0 };
        c.beat = 50.0;
        c.set_audio(AudioBands::default());
        assert!(beat.height(&c.moment()).unwrap() > 0.99);
    }

    #[test]
    fn the_sound_and_a_knob_move_it_too() {
        let mut c = show();
        c.audio.set(AudioBand::Bass, 0.75);
        let bass = Drive { by: By::Sound { band: AudioBand::Bass }, from: 0.0, to: 0.4 };
        assert!((bass.value(&c.moment()).unwrap() - 0.3).abs() < 1e-6);
        let source = Source::Cc { channel: 0, number: 21 };
        let l = &mut c.layers[0];
        l.opacity = 0.7;
        l.drives.insert(LEVEL.into(), Drive { by: By::Knob { source: Some(source) }, from: 0.0, to: 1.0 });
        // A controller doesn't say where its knobs are until one is turned: until then it is as set by hand.
        assert_eq!(c.layers[0].level(&c.moment()), 0.7);
        c.knobs.heard(&Message::Cc { channel: 0, number: 21, value: 127 });
        c.knobs.heard(&Message::Cc { channel: 0, number: 22, value: 5 });
        assert_eq!(c.layers[0].level(&c.moment()), 1.0);
        c.knobs.heard(&Message::Cc { channel: 0, number: 21, value: 0 });
        assert_eq!(c.layers[0].level(&c.moment()), 0.0);
        assert_eq!(lit(&c), 0, "and the lights go with it");
        // Not learned yet.
        c.layers[0].drives.get_mut(LEVEL).unwrap().by = By::Knob { source: None };
        assert_eq!(c.layers[0].level(&c.moment()), 0.7);
    }

    /// The place in its cycle is worked out from the speed: moved, a clip
    /// would have leapt back and forth. It is added up instead.
    #[test]
    fn a_clip_whose_speed_moves_runs_on_without_a_leap() {
        let mut c = show();
        c.layers[0].clips[0].as_mut().unwrap().drives.insert(SPEED.into(), wave(Shape::Smooth, 2.0, 0.5, 2.0));
        let mut was = c.layers[0].local_beat(c.beat);
        let mut steps = Vec::new();
        for _ in 0..400 {
            step(&mut c, 0.05, [0; 5]);
            let is = c.layers[0].local_beat(c.beat);
            steps.push(is - was);
            was = is;
        }
        assert!(steps.iter().all(|s| (0.0249..=0.1001).contains(s)), "{steps:?}");
        assert!((was - 20.0 * 1.25).abs() < 0.3, "half of the way between, on the whole: {was}");
        // Clicked again it starts from the beginning.
        c.trigger(0, 0);
        step(&mut c, 0.05, [0; 5]);
        assert!(c.layers[0].local_beat(c.beat) < 0.2);
        // Set by hand again, it goes by its own speed as ever.
        c.layers[0].clips[0].as_mut().unwrap().drives.clear();
        step(&mut c, 2.0, [0; 5]);
        assert!((c.layers[0].local_beat(c.beat) - (c.beat - c.layers[0].trigger_beat)).abs() < 1e-9);
    }

    #[test]
    fn a_layers_effects_keep_their_own_when_one_goes() {
        let mut c = show();
        let l = &mut c.layers[0];
        l.effects = vec![Effect::Brightness(1.0), Effect::HueShift(0.0), Effect::Pulse { depth: 0.0, per_beat: 1.0 }];
        for (i, to) in [(0, 0.1), (2, 0.9)] {
            l.drives.insert(effect_id(i), wave(Shape::OnOff, 1.0, to, to));
        }
        l.remove_effect(0);
        assert_eq!(c.layers[0].effects_now(&c.moment()).as_ref(), [Effect::HueShift(0.0), Effect::Pulse { depth: 0.9, per_beat: 1.0 }]);
        c.layers[0].remove_effect(1);
        assert!(c.layers[0].drives.is_empty());
    }

    #[test]
    fn what_moves_is_saved_with_the_show_and_older_shows_open() {
        let mut c = show();
        let d = Drive { by: By::Knob { source: Some(Source::Osc("/x".into())) }, from: 0.2, to: 0.6 };
        c.layers[0].clips[0].as_mut().unwrap().drives.insert("width".into(), d.clone());
        let text = serde_json::to_string(&c).unwrap();
        let back: Composition = serde_json::from_str(&text).unwrap();
        assert_eq!(back.layers[0].clip().unwrap().drives["width"], d);
        assert!(!serde_json::to_string(&show()).unwrap().contains("drives"));
        // Undo leaves the knobs where they stand.
        c.knobs.heard(&Message::Osc { address: "/x".into(), value: 1.0 });
        c.replace_show(back);
        assert_eq!(d.value(&c.moment()), Some(0.6));
    }
}
