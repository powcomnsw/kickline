//! Cues: what plays now, saved under a name to come back to with one press.
//! A cue holds the clip on each of your layers with its level and its mute,
//! the colours, the master, and whether Auto played. They are in an order, so
//! that a set can be gone through with one button.

use crate::composition::Composition;
use crate::director::AutoMix;
use crate::grid::fresh_id;
use crate::launch::Next;
use serde::{Deserialize, Serialize};

/// Who had the lights.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Plays {
    /// Your layers: Auto was off.
    #[default]
    Mine,
    /// Your layers over Auto.
    Both,
    /// Auto alone.
    Auto,
}

/// One of your layers, as it was. (Layers and clips by their own numbers:
/// wherever they have been dragged since, they are found.)
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CueLayer {
    pub layer: u64,
    /// The clip that played, if one did.
    #[serde(default)]
    pub clip: Option<u64>,
    pub level: f32,
    #[serde(default)]
    pub muted: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cue {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub plays: Plays,
    pub layers: Vec<CueLayer>,
    /// The palette, by its name.
    #[serde(default)]
    pub palette: String,
    pub master: f32,
}

/// A cue that has been asked for and waits for the beat or the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CueWaits {
    pub cue: u64,
    pub(crate) asked: f64,
}

impl Composition {
    /// What plays now, as a cue.
    fn as_a_cue(&self, id: u64, name: String) -> Cue {
        let plays = match (self.director.on, self.director.mix) {
            (false, _) => Plays::Mine,
            (true, AutoMix::Layered) => Plays::Both,
            (true, AutoMix::Alone) => Plays::Auto,
        };
        let layers = self.layers.iter().map(|l| CueLayer { layer: l.id, clip: l.clip().filter(|_| l.released_at.is_none()).map(|c| c.id), level: l.opacity, muted: l.bypass });
        Cue { id, name, plays, layers: layers.collect(), palette: self.palettes.list.get(self.palettes.active).map_or(String::new(), |p| p.name.clone()), master: self.master }
    }

    /// Whether a cue is what plays: its clips, as far as they are seen, and its
    /// colours where Auto doesn't pick them. (Faders moved since don't make it
    /// another, nor do clips and colours that step on by themselves.)
    pub fn cue_is_on(&self, cue: &Cue) -> bool {
        let now = self.as_a_cue(0, String::new());
        let colours = now.plays != Plays::Mine || self.palettes.advance_on.is_some() || now.palette == cue.palette;
        let clips = || {
            now.layers.iter().zip(&self.layers).all(|(l, layer)| {
                // (One that was deleted since stays dark, as one that is muted does.)
                let there = |id: &u64| layer.clips.iter().flatten().any(|c| c.id == *id);
                let was = cue.layers.iter().find(|c| c.layer == l.layer && !c.muted).and_then(|c| c.clip).filter(there);
                let is = l.clip.filter(|_| self.shows(layer));
                if layer.advance_on.is_some() { is.is_some() == was.is_some() } else { is == was }
            })
        };
        // (A solo hides Auto too, where it plays with your layers.)
        let auto = now.plays != Plays::Both || !self.soloed();
        now.plays == cue.plays && colours && (now.plays == Plays::Auto || auto && clips())
    }

    /// Save what plays now, after the others.
    pub fn save_cue(&mut self) {
        let n = (1..).find(|n| !self.cues.iter().any(|c| c.name == format!("Cue {n}"))).unwrap_or(1);
        let cue = self.as_a_cue(fresh_id(), format!("Cue {n}"));
        self.cue_now = Some(cue.id);
        self.cues.push(cue);
    }

    /// Make a cue what plays now. It keeps its name and its place.
    pub fn update_cue(&mut self, i: usize) {
        let Some(old) = self.cues.get(i) else { return };
        let new = self.as_a_cue(old.id, old.name.clone());
        self.cue_now = Some(new.id);
        self.cues[i] = new;
    }

    /// Put a cue in the gap `to`, counted as they are now (0: before the first).
    pub fn move_cue(&mut self, from: usize, to: usize) {
        if from < self.cues.len() && to != from && to != from + 1 {
            let c = self.cues.remove(from);
            let to = if to > from { to - 1 } else { to };
            self.cues.insert(to.min(self.cues.len()), c);
        }
    }

    /// The cue after the one last gone to; the first when there was none, or after the last.
    pub fn next_cue(&self) -> Option<usize> {
        let now = self.cue_now.and_then(|id| self.cues.iter().position(|c| c.id == id));
        (!self.cues.is_empty()).then(|| now.map_or(0, |i| (i + 1) % self.cues.len()))
    }

    /// Bring a cue back: when `launch` says, all of it together.
    pub fn go_to_cue(&mut self, i: usize) {
        let Some(id) = self.cues.get(i).map(|c| c.id) else { return };
        match self.starts_now() {
            Some(late) => self.do_cue(id, late),
            None => {
                self.layers.iter_mut().for_each(|l| l.waiting = None);
                self.cue_waits = Some(CueWaits { cue: id, asked: self.beat });
            }
        }
    }

    pub(crate) fn do_cue(&mut self, id: u64, late: f64) {
        self.cue_waits = None;
        let Some(cue) = self.cues.iter().find(|c| c.id == id).cloned() else { return };
        self.cue_now = Some(id);
        self.director.on = cue.plays != Plays::Mine;
        match cue.plays {
            Plays::Both => self.director.mix = AutoMix::Layered,
            Plays::Auto => self.director.mix = AutoMix::Alone,
            Plays::Mine => {}
        }
        self.director_rt.hold = false;
        self.master = cue.master.clamp(0.0, 1.0);
        let now = self.palettes.list.get(self.palettes.active).map(|p| &p.name);
        if now != Some(&cue.palette) {
            if let Some(p) = self.palettes.list.iter().position(|p| p.name == cue.palette) {
                self.palettes.select(p, self.beat);
            }
        }
        for i in 0..self.layers.len() {
            let l = &mut self.layers[i];
            l.solo = false;
            let was = cue.layers.iter().find(|x| x.layer == l.id);
            if let Some(was) = was {
                (l.opacity, l.bypass) = (was.level.clamp(0.0, 1.0), was.muted);
            }
            let clip = was.and_then(|w| w.clip).and_then(|id| l.clips.iter().position(|c| c.as_ref().is_some_and(|c| c.id == id)));
            // (What plays already plays on.)
            if clip.is_none() || l.active != clip || l.released_at.is_some() {
                self.do_next(i, Next { clip, level: None }, late);
            } else {
                l.waiting = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composition::{Clip, Layer};
    use crate::{Generator, Launch, Paint};

    /// Two layers with three clips each; a0 plays on the first at 0.8, b1 on the second, muted.
    fn show() -> Composition {
        let mut c = Composition::new(4, 4, 3);
        for name in ["a", "b"] {
            let mut l = Layer::new(name, 3);
            for i in 0..3 {
                l.clips[i] = Some(Clip::new(format!("{name}{i}"), Generator::Solid { color: Paint::Slot(0) }));
            }
            c.layers.push(l);
        }
        c.beat = 10.0;
        c.trigger(0, 0);
        c.trigger(1, 1);
        c.layers[0].opacity = 0.8;
        c.layers[1].bypass = true;
        c.palettes.select(2, 10.0);
        c.master = 0.6;
        c
    }

    /// What there is to see of it.
    fn state(c: &Composition) -> (Vec<(Option<String>, f32, bool)>, usize, f32) {
        (c.layers.iter().map(|l| (l.clip().map(|x| x.name.clone()), l.opacity, l.bypass)).collect(), c.palettes.active, c.master)
    }

    fn change_everything(c: &mut Composition) {
        c.beat += 7.0;
        c.trigger(0, 2);
        c.stop(1);
        c.layers[0].opacity = 0.1;
        c.layers[1].bypass = false;
        c.palettes.select(0, c.beat);
        c.master = 1.0;
        c.solo(1, false);
    }

    /// Seen on the page: a cue went on saying "Now" after another column had
    /// been started. It is on while its clips and its colours are; a fader that
    /// is moved doesn't make it another. (In a cue that Auto plays, Auto picks
    /// the colours, and alone what plays as well.)
    #[test]
    fn a_cue_is_on_only_while_it_is_what_plays() {
        let mut c = show();
        c.save_cue();
        let on = |c: &Composition| c.cue_is_on(&c.cues[0]);
        assert!(on(&c));
        c.layers[0].opacity = 0.3;
        c.master = 0.9;
        assert!(on(&c), "brought down a little");
        c.trigger(0, 1);
        assert!(!on(&c), "another clip");
        c.go_to_cue(0);
        assert!(on(&c));
        c.palettes.select(0, c.beat);
        assert!(!on(&c), "other colours");
        c.go_to_cue(0);
        c.stop(0);
        assert!(!on(&c), "its clip stopped");
        c.go_to_cue(0);
        c.director.on = true;
        assert!(!on(&c), "Auto as well");
        c.director.mix = AutoMix::Alone;
        c.update_cue(0);
        c.palettes.select(1, c.beat);
        c.trigger(0, 2);
        assert!(on(&c), "Auto alone: the colours are its own, and the layers aren't seen");
        c.director.on = false;
        assert!(!on(&c));
        // A layer that steps to its next clip on every kick is still the cue's, and so are colours that go round.
        c.go_to_cue(0);
        c.director.on = false;
        c.trigger(0, 0);
        c.update_cue(0);
        c.layers[0].advance_on = Some(crate::AudioBand::Kick);
        c.trigger(0, 2);
        assert!(on(&c), "it steps by itself");
        c.palettes.advance_on = Some(crate::AudioBand::Bar);
        c.palettes.select(3, c.beat);
        assert!(on(&c), "and so do the colours");
        c.palettes.advance_on = None;
        assert!(!on(&c));
        c.update_cue(0);
        c.stop(0);
        assert!(!on(&c));
        c.layers[0].advance_on = None;
        // A clip of it that was deleted since stays dark, and it is on for all that.
        c.go_to_cue(0);
        c.director.on = false;
        c.trigger(0, 0);
        c.trigger(1, 1);
        c.update_cue(0);
        c.layers[1].clips[1] = None;
        c.go_to_cue(0);
        assert!(on(&c));
    }

    /// Every layer muted, and the cue said "Now" with nothing of it to see.
    /// What is muted is as good as stopped, and a solo mutes the others.
    #[test]
    fn a_cue_is_not_on_when_a_mute_or_a_solo_hides_it() {
        let mut c = show();
        // (The first layer plays, the second plays muted, the third plays nothing.)
        c.layers.push(Layer::new("c", 3));
        c.save_cue();
        let on = |c: &Composition| c.cue_is_on(&c.cues[0]);
        c.layers[0].bypass = true;
        assert!(!on(&c), "muted");
        c.go_to_cue(0);
        assert!(on(&c));
        c.solo(1, false);
        assert!(!on(&c), "the muted one soloed: dark");
        c.solo(1, false);
        c.solo(0, false);
        assert!(on(&c), "its only light soloed: nothing changes");
        c.solo(0, false);
        c.layers[1].bypass = false;
        assert!(!on(&c), "one more to see");
        c.go_to_cue(0);
        c.trigger(1, 0);
        assert!(on(&c), "another clip that nobody sees");
        c.layers[2].bypass = true;
        assert!(on(&c), "an empty layer muted");
        // With Auto beside your layers a solo hides Auto too. With Auto alone they aren't seen.
        c.director.on = true;
        c.director.mix = AutoMix::Layered;
        c.update_cue(0);
        assert!(on(&c));
        c.solo(0, false);
        assert!(!on(&c), "Auto is gone");
        c.director.mix = AutoMix::Alone;
        c.update_cue(0);
        c.layers.iter_mut().for_each(|l| l.bypass = !l.bypass);
        assert!(on(&c));
    }

    #[test]
    fn a_cue_brings_back_the_clips_their_levels_the_colours_and_the_master() {
        let mut c = show();
        let was = state(&c);
        c.save_cue();
        change_everything(&mut c);
        assert_ne!(state(&c), was);
        c.go_to_cue(0);
        assert_eq!(state(&c), was);
        assert!(!c.soloed(), "one layer left soloed would hide the rest of it");
        assert_eq!(c.cue_now, Some(c.cues[0].id));
        assert_eq!(c.layers[0].trigger_beat, 17.0, "its clips start with it");
    }

    #[test]
    fn a_clip_that_plays_already_plays_on() {
        let mut c = show();
        c.save_cue();
        c.beat = 15.0;
        c.layers[0].opacity = 0.2;
        c.go_to_cue(0);
        assert_eq!((c.layers[0].opacity, c.layers[0].trigger_beat), (0.8, 10.0));
    }

    /// Tidied up since: the cue still finds its clips. One that was deleted,
    /// or a layer that came later, stays dark rather than showing something else.
    #[test]
    fn a_cue_finds_its_clips_wherever_they_have_been_dragged() {
        let mut c = show();
        c.save_cue();
        c.move_clip((0, 0), (0, 2));
        c.move_layer(0, 2);
        c.add_column(0);
        let mut later = Layer::new("later", c.columns);
        later.clips[0] = Some(Clip::new("new", Generator::Solid { color: Paint::Slot(1) }));
        c.layers.insert(0, later);
        c.trigger(0, 0);
        c.trigger(1, 1);
        c.go_to_cue(0);
        let on: Vec<_> = c.layers.iter().map(|l| (l.name.as_str(), l.clip().map(|x| x.name.as_str()))).collect();
        assert_eq!(on, [("later", None), ("b", Some("b1")), ("a", Some("a0"))]);
        c.layers[2].clips[3] = None;
        c.trigger(2, 1);
        c.go_to_cue(0);
        assert_eq!(c.layers[2].active, None);
    }

    #[test]
    fn a_cue_knows_whether_auto_played() {
        let mut c = show();
        c.save_cue();
        c.director.on = true;
        c.save_cue();
        c.director.mix = AutoMix::Layered;
        c.save_cue();
        assert_eq!(c.cues.iter().map(|q| q.plays).collect::<Vec<_>>(), [Plays::Mine, Plays::Auto, Plays::Both]);
        c.director_rt.hold = true;
        c.go_to_cue(0);
        assert!(!c.director.on && !c.director_rt.hold);
        c.go_to_cue(1);
        assert_eq!((c.director.on, c.director.mix), (true, AutoMix::Alone));
        c.go_to_cue(2);
        assert_eq!((c.director.on, c.director.mix), (true, AutoMix::Layered));
    }

    #[test]
    fn next_goes_through_them_in_order_and_round_again() {
        let mut c = show();
        assert_eq!(c.next_cue(), None);
        for _ in 0..3 {
            c.save_cue();
        }
        assert_eq!(c.cues.iter().map(|q| q.name.as_str()).collect::<Vec<_>>(), ["Cue 1", "Cue 2", "Cue 3"]);
        assert_eq!(c.next_cue(), Some(0), "none has been called for yet");
        for want in [0, 1, 2, 0] {
            let i = c.next_cue().unwrap();
            assert_eq!(i, want);
            c.go_to_cue(i);
        }
        // Dragged about, the next is the one that now comes after it.
        c.move_cue(0, 3);
        assert_eq!(c.cues.iter().map(|q| q.name.as_str()).collect::<Vec<_>>(), ["Cue 2", "Cue 3", "Cue 1"]);
        assert_eq!(c.next_cue(), Some(0));
        // With one gone from the middle, its number is free for the next that is saved.
        c.cues.remove(1);
        c.save_cue();
        assert_eq!(c.cues.last().unwrap().name, "Cue 3");
    }

    #[test]
    fn a_cue_can_be_set_to_what_plays_now_and_keeps_its_name() {
        let mut c = show();
        c.save_cue();
        c.cues[0].name = "Doors".into();
        let id = c.cues[0].id;
        change_everything(&mut c);
        let now = state(&c);
        c.update_cue(0);
        assert_eq!((c.cues[0].name.as_str(), c.cues[0].id), ("Doors", id));
        c.trigger(1, 0);
        c.go_to_cue(0);
        assert_eq!(state(&c), now);
    }

    /// The whole cue goes over on the bar, not its colours first.
    #[test]
    fn a_cue_waits_for_the_bar_like_a_clip() {
        let mut c = show();
        let was = state(&c);
        c.save_cue();
        change_everything(&mut c);
        c.launch = Launch::Bar;
        c.bpm = 60.0;
        c.tick(1.5);
        let now = state(&c);
        c.go_to_cue(0);
        assert_eq!((state(&c), c.cue_waits.map(|w| w.cue)), (now, Some(c.cues[0].id)));
        for _ in 0..40 {
            c.tick(0.05);
        }
        assert_eq!((state(&c), c.cue_waits), (was, None));
        assert!((c.layers[0].trigger_beat - 20.0).abs() < 1e-6, "{}", c.layers[0].trigger_beat);
        // A clip clicked while a cue waits goes over with it, and on top of it.
        change_everything(&mut c);
        c.tick(1.0);
        c.go_to_cue(0);
        c.launch_clip(0, 1);
        for _ in 0..100 {
            c.tick(0.05);
        }
        assert_eq!((c.layers[0].clip().unwrap().name.as_str(), c.master), ("a1", 0.6));
    }

    #[test]
    fn cues_are_saved_with_the_show_and_older_shows_have_none() {
        let mut c = show();
        c.save_cue();
        let text = serde_json::to_string(&c).unwrap();
        let mut back: Composition = serde_json::from_str(&text).unwrap();
        assert_eq!(back.cues, c.cues);
        let was = state(&c);
        change_everything(&mut back);
        back.go_to_cue(0);
        assert_eq!(state(&back), was);
        let none = serde_json::to_string(&show()).unwrap();
        assert!(!none.contains("cues"));
        assert!(serde_json::from_str::<Composition>(&none).unwrap().cues.is_empty());
    }
}
