//! The numbers that can be set on an effect, each with its name and its
//! range: what the sliders on a clip show, and what can be moved by itself
//! (see `drive`).

use crate::effect::Effect;
use crate::generator::Generator;
use crate::strip::StripEffect;

#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub id: String,
    pub name: String,
    pub min: f32,
    pub max: f32,
    pub value: f32,
    /// Its slider is finer at the low end.
    pub log: bool,
    /// Whole numbers only.
    pub whole: bool,
    /// How fast it runs. Such a number isn't moved by itself: the effect's
    /// place in its cycle is worked out from it, and would jump about. (The clip's speed is.)
    pub rate: bool,
}

impl Param {
    fn new(id: &str, name: &str, (min, max): (f32, f32), value: f32) -> Param {
        Param { id: id.into(), name: name.into(), min, max, value, log: false, whole: false, rate: false }
    }

    /// Beats a cycle, or cycles a beat.
    fn rate(self) -> Param {
        Param { rate: true, ..self }
    }

    fn log(self) -> Param {
        Param { log: true, ..self }
    }

    fn whole(self) -> Param {
        Param { whole: true, ..self }
    }
}

/// Every number of an effect with its place in it: what lists them, and what sets one.
/// (One list for both, so that the two can't drift apart.)
type Each<'a> = &'a mut dyn FnMut(Param, &mut f32);

fn beats(id: &str, name: &str, v: f32) -> Param {
    Param::new(id, name, (0.25, 32.0), v).log().rate()
}

impl Generator {
    fn each(&mut self, f: Each) {
        let mut on = |p: Param, v: &mut f32| f(p, v);
        match self {
            Generator::Rainbow { scale, beats_per_cycle } => {
                on(Param::new("size", "size", (0.1, 4.0), *scale), scale);
                on(beats("beats", "beats per cycle", *beats_per_cycle), beats_per_cycle);
            }
            Generator::PaletteWash { beats_per_cycle } => on(beats("beats", "beats to drift", *beats_per_cycle), beats_per_cycle),
            Generator::Plasma { scale, speed } => {
                on(Param::new("size", "size", (0.1, 4.0), *scale), scale);
                on(Param::new("speed", "speed", (0.0, 4.0), *speed).rate(), speed);
            }
            Generator::Chase { width, beats_per_cycle, .. } => {
                on(Param::new("width", "width", (0.02, 1.0), *width), width);
                on(beats("beats", "beats per run", *beats_per_cycle), beats_per_cycle);
            }
            Generator::Strobe { per_beat, duty, .. } => {
                on(Param::new("per_beat", "flashes per beat", (0.25, 8.0), *per_beat).rate(), per_beat);
                on(Param::new("duty", "on time", (0.05, 0.95), *duty), duty);
            }
            Generator::Radar { beats_per_turn, tail, .. } => {
                on(beats("beats", "beats per turn", *beats_per_turn), beats_per_turn);
                on(Param::new("tail", "tail", (0.02, 1.0), *tail), tail);
            }
            Generator::LeftRight { beats: b, width, .. } | Generator::Scanner { beats: b, width, .. } => {
                on(beats("beats", "beats there and back", *b), b);
                on(Param::new("width", "width", (0.02, 1.0), *width), width);
            }
            Generator::Sweep { beats: b, width, .. } => {
                on(beats("beats", "beats per sweep", *b), b);
                on(Param::new("width", "width", (0.02, 1.0), *width), width);
            }
            Generator::Wipe { beats: b, .. } => on(beats("beats", "beats to fill and clear", *b), b),
            Generator::BeatPulse { per_beat, fade, .. } => {
                on(Param::new("per_beat", "pulses per beat", (0.25, 4.0), *per_beat).rate(), per_beat);
                on(Param::new("fade", "fade", (0.05, 1.0), *fade), fade);
            }
            Generator::Twinkle { density, per_beat, .. } => {
                on(Param::new("density", "how many", (0.05, 1.0), *density), density);
                on(Param::new("per_beat", "changes per beat", (0.25, 8.0), *per_beat).rate(), per_beat);
            }
            Generator::Breathe { beats: b, .. } => on(beats("beats", "beats per breath", *b), b),
            Generator::Checker { beats: b, .. } => on(beats("beats", "beats between swaps", *b), b),
            Generator::Burst { per_beat, .. } => on(Param::new("per_beat", "rings per beat", (0.25, 4.0), *per_beat).rate(), per_beat),
            Generator::Strip(sc) => {
                let run = |name: &str, max: f32, v: f32| Param::new("beats", name, (0.25, max), v).log().rate();
                let count = |name: &str, (min, max): (f32, f32), n: &mut u8, on: &mut dyn FnMut(Param, &mut f32)| {
                    let mut v = *n as f32;
                    on(Param::new("count", name, (min, max), v).whole(), &mut v);
                    *n = v.round().clamp(min, max) as u8;
                };
                match &mut sc.effect {
                    StripEffect::Meteor { beats, tail, .. } => {
                        on(run("beats per run", 16.0, *beats), beats);
                        on(Param::new("tail", "tail length", (0.05, 1.0), *tail), tail);
                    }
                    StripEffect::Fill { beats, .. } => on(run("beats to fill", 32.0, *beats), beats),
                    StripEffect::Segments { count: n, .. } => count("segments", (2.0, 16.0), n, &mut on),
                    StripEffect::Sparkle { density, .. } => on(Param::new("density", "density", (0.05, 1.0), *density), density),
                    StripEffect::Dashes { beats, count: n, .. } => {
                        count("dashes", (1.0, 32.0), n, &mut on);
                        on(run("beats per step", 16.0, *beats), beats);
                    }
                    StripEffect::Burst { .. } | StripEffect::Meter { .. } | StripEffect::Alternate { .. } => {}
                }
                on(Param::new("ripple", "ripple across strips (beats)", (0.0, 4.0), sc.stagger), &mut sc.stagger);
            }
            Generator::Library(c) => {
                let Some(e) = crate::fx::registry::ready(&c.id) else { return };
                for s in &e.settings {
                    let was = c.settings.get(&s.id).copied().unwrap_or(s.default);
                    let mut v = was;
                    let p = Param::new(&s.id, &s.name, (s.min, s.max), v);
                    // (A file says what a slider is called, not what it is.)
                    let rate = s.id == "speed" || s.name.to_lowercase().contains("beat");
                    on(Param { rate, ..p }, &mut v);
                    // Only written when it was moved: the others follow the file when it changes.
                    if v != was {
                        c.settings.insert(s.id.clone(), v);
                    }
                }
            }
            Generator::Solid { .. } | Generator::AudioFlash { .. } | Generator::Bands | Generator::Throb { .. } | Generator::Grow { .. } => {}
        }
    }

    /// Its numbers, in the order their sliders are shown.
    pub fn params(&self) -> Vec<Param> {
        let mut all = Vec::new();
        self.clone().each(&mut |p, _| all.push(p));
        all
    }

    /// Set one of them, kept within its range. False when it has no such number.
    pub fn set_param(&mut self, id: &str, to: f32) -> bool {
        let mut done = false;
        self.each(&mut |p, v| {
            if p.id == id && to.is_finite() {
                let x = to.clamp(p.min, p.max);
                *v = if p.whole { x.round() } else { x };
                done = true;
            }
        });
        done
    }
}

impl Effect {
    /// The one number of a layer's effect that is worth moving.
    pub fn param(&self) -> Option<Param> {
        Some(match self {
            Effect::Brightness(k) => Param::new("amount", "amount", (0.0, 2.0), *k),
            Effect::HueShift(h) => Param::new("amount", "amount", (0.0, 1.0), *h),
            Effect::Pulse { depth, .. } => Param::new("amount", "depth", (0.0, 1.0), *depth),
            Effect::AudioBrightness { amount, .. } | Effect::AudioHue { amount, .. } => Param::new("amount", "amount", (0.0, 1.0), *amount),
            Effect::Invert => return None,
        })
    }

    pub fn set_param(&mut self, to: f32) {
        let Some(p) = self.param() else { return };
        let x = to.clamp(p.min, p.max);
        match self {
            Effect::Brightness(k) | Effect::HueShift(k) | Effect::Pulse { depth: k, .. } | Effect::AudioBrightness { amount: k, .. } | Effect::AudioHue { amount: k, .. } => *k = x,
            Effect::Invert => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every number of every effect can be set by the name it is listed under,
    /// and stays within its slider.
    #[test]
    fn what_is_listed_can_be_set() {
        let mut numbers = 0;
        for (_, _, list) in crate::scenes::catalog() {
            for g in list {
                let all = g.params();
                for (i, p) in all.iter().enumerate() {
                    assert!(p.min < p.max && (p.min..=p.max).contains(&p.value), "{} {p:?}", g.kind_name());
                    assert!(!all[..i].iter().any(|q| q.id == p.id), "{} has two called {}", g.kind_name(), p.id);
                    let mut h = g.clone();
                    for (to, want) in [(p.min, p.min), (p.max, p.max), (p.max * 10.0, p.max), (-5.0, p.min)] {
                        assert!(h.set_param(&p.id, to));
                        assert_eq!(h.params()[i].value, want, "{} {}", g.kind_name(), p.id);
                    }
                    assert!(!h.set_param(&p.id, f32::NAN));
                    // Nothing else moves with it.
                    let others = |x: &Generator| x.params().into_iter().filter(|q| q.id != p.id).collect::<Vec<_>>();
                    assert_eq!(others(&h), others(&g));
                    numbers += 1;
                }
                assert!(!g.clone().set_param("no such", 1.0));
            }
        }
        assert!(numbers > 30, "{numbers}");
    }

    #[test]
    fn whole_numbers_stay_whole() {
        let mut g = crate::scenes::catalog().into_iter().flat_map(|c| c.2).find(|g| g.params().iter().any(|p| p.whole)).unwrap();
        g.set_param("count", 6.4);
        assert_eq!(g.params().iter().find(|p| p.id == "count").unwrap().value, 6.0);
    }

    #[test]
    fn a_layers_effect_has_one_number_to_move() {
        let mut e = Effect::Pulse { depth: 0.5, per_beat: 2.0 };
        e.set_param(3.0);
        assert_eq!(e, Effect::Pulse { depth: 1.0, per_beat: 2.0 });
        assert!(Effect::Invert.param().is_none());
    }
}
