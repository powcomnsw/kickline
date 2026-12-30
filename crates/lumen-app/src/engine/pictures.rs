//! What the lights would show with something else on: an effect, a look, a
//! cue. For the pictures on the pages; nothing is sent.

use super::*;

impl Engine {
    /// What every light would show with only this effect playing. Nothing is sent.
    pub fn lights_for(&self, p: &lumen_core::fx::Player) -> Vec<Vec<[u8; 3]>> {
        let mut picture = Frame::black(self.comp.width, self.comp.height);
        if !p.effect.is_strip() {
            p.draw(&mut picture);
        }
        let out = std::cell::RefCell::new(self.output.fixtures.iter().map(|f| vec![[0u8; 3]; self.output.types.get(f.type_id).map_or(0, |t| t.pixel_count())]).collect::<Vec<_>>());
        self.output.render_dmx_each(&|_| &picture, &|px, sampled| {
            let c = if p.effect.is_strip() {
                let flip = self.output.fixtures.get(px.fixture).is_some_and(|f| f.path_reverse);
                p.shade(if flip { StripPixel { x: 1.0 - px.x, ..px } } else { px })
            } else {
                sampled
            };
            let c = Rgba { r: c.r * c.a, g: c.g * c.a, b: c.b * c.a, a: 1.0 };
            if let Some(l) = out.borrow_mut().get_mut(px.fixture).and_then(|l| l.get_mut(px.index)) {
                *l = c.to_u8();
            }
            c
        });
        out.into_inner()
    }

    /// What every light would show if Auto played this look (by its id) or
    /// effect file ("fx:<id>") by itself in this part of a song: the same
    /// layers, groups and mapping as the real thing, at full brightness.
    /// `since` is the beat it started on. Nothing is sent, and nothing that is
    /// playing changes.
    pub fn lights_of(&self, what: &str, section: lumen_core::Section, since: f64) -> Vec<Vec<[u8; 3]>> {
        self.lights_with(section, &|s, input| lumen_core::Director::picture(s, what, input, since).unwrap_or_default())
    }

    /// The same for one of the stage's own looks, saved or still being made.
    pub fn lights_of_look(&self, look: &lumen_core::stage_look::StageLook, since: f64) -> Vec<Vec<[u8; 3]>> {
        self.lights_with(look.section, &|s, input| lumen_core::Director::picture_of(s, look, input, since))
    }

    pub(super) fn lights_with(&self, section: lumen_core::Section, layers: &dyn Fn(&lumen_core::DirectorSettings, &lumen_core::director::Input) -> Vec<lumen_core::Layer>) -> Vec<Vec<[u8; 3]>> {
        let (groups, shapes) = (self.output.group_names(), group_shapes(&self.output));
        let input = lumen_core::director::Input {
            audio: &self.comp.audio,
            beat: self.comp.beat,
            section,
            // Half way through: a build-up is seen on its way up.
            beats_in: 16,
            groups: &groups,
            user_playing: false,
            phrase: Default::default(),
            steady: true,
            drops: self.comp.memory.drops,
            roles: &self.output.roles,
            idle: false,
            drop: None,
            part_ahead: None,
            drop_ahead: None,
            shapes: &shapes,
        };
        self.lights_of_layers(layers(&self.comp.director, &input), self.comp.palettes.clone(), 1.0)
    }

    /// What every light would show with this cue on. (Auto's part of it can't
    /// be known: a cue where only Auto plays is shown by its colours.)
    pub fn lights_of_cue(&self, cue: &lumen_core::cues::Cue) -> Vec<Vec<[u8; 3]>> {
        use lumen_core::{Clip, Generator, Layer};
        let mut palettes = self.comp.palettes.clone();
        if let Some(p) = palettes.list.iter().position(|p| p.name == cue.palette) {
            palettes.active = p;
        }
        palettes.settle();
        let mut layers = Vec::new();
        if cue.plays == lumen_core::cues::Plays::Auto {
            let mut wash = Layer::new("Colours", 1);
            wash.clips[0] = Some(Clip::new("Colours", Generator::PaletteWash { beats_per_cycle: 16.0 }));
            (wash.active, wash.opacity) = (Some(0), 0.7);
            layers.push(wash);
        } else {
            for l in &self.comp.layers {
                let Some(was) = cue.layers.iter().find(|x| x.layer == l.id && x.clip.is_some()) else { continue };
                let mut l = l.clone();
                l.active = l.clips.iter().position(|c| c.as_ref().map(|c| c.id) == was.clip);
                (l.opacity, l.bypass, l.solo, l.trigger_beat, l.released_at, l.ran) = (was.level, was.muted, false, 0.0, None, None);
                layers.push(l);
            }
        }
        // (At one in ten the picture would be black: it says what the cue is, not how bright.)
        self.lights_of_layers(layers, palettes, cue.master.max(0.35))
    }

    pub(super) fn lights_of_layers(&self, layers: Vec<lumen_core::Layer>, palettes: lumen_core::Palettes, master: f32) -> Vec<Vec<[u8; 3]>> {
        let mut show = Composition::new(self.comp.width, self.comp.height, 1);
        show.auto = layers;
        show.stage_mid = stage_mid(&self.output);
        show.palettes = palettes;
        show.master = master;
        (show.knobs, show.last_hits) = (self.comp.knobs.clone(), self.comp.last_hits);
        show.audio = self.comp.audio;
        (show.beat, show.bpm) = (self.comp.beat, self.comp.bpm);
        // (A picture has no moment before it to leave trails: those are drawn first.)
        let (mut glow, (all, of)) = (Glow::new(), show.trails());
        let longest = of.iter().map(|t| t.1).fold(all, f32::max);
        let steps = if longest > 0.0 { 6 } else { 0 };
        let apart_s = longest * 0.13;
        let mut lights = Vec::new();
        for k in (0..=steps).rev() {
            show.beat = self.comp.beat - k as f64 * apart_s as f64 * self.comp.bpm / 60.0;
            // Not timed: a picture mustn't get an effect switched off as too slow.
            let mut drawn = lumen_core::Drawn::default();
            let main = show.render_drawn(&|_| None, &mut drawn);
            lights = onto_the_lights(&self.output, &show, &main, &show.strip_stage(), &mut drawn, &|_| None, Some((&mut glow, apart_s)), &Default::default()).1;
        }
        lights
    }
}
