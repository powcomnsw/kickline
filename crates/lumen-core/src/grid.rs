//! Putting your own layers in order: a clip dragged to another slot, a layer
//! moved up or down, columns added and taken away. What is playing goes on
//! playing, wherever it went: the lights don't show that anything was tidied.

use crate::composition::{Clip, Composition};
use crate::sections::LayerLook;

/// Where a clip is: its layer, and its column.
pub type Slot = (usize, usize);

/// The most columns there can be.
pub const MOST_COLUMNS: usize = 32;

/// A number no other layer or clip has, in this show or another: what is
/// said about a clip (in a cue, or by an undo) finds it wherever it is dragged.
pub fn fresh_id() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::OnceLock;
    static START: OnceLock<u64> = OnceLock::new();
    static NEXT: AtomicU64 = AtomicU64::new(1);
    // (53 bits: any program that reads the file gets the whole number.)
    const BITS: u32 = 53;
    let start = *START.get_or_init(|| std::collections::hash_map::RandomState::new().build_hasher().finish() >> (64 - BITS));
    ((start + NEXT.fetch_add(1, Ordering::Relaxed)) & ((1 << BITS) - 1)).max(1)
}

impl Composition {
    pub fn clip_at(&self, s: Slot) -> Option<&Clip> {
        self.layers.get(s.0)?.clips.get(s.1)?.as_ref()
    }

    /// Drag a clip to another slot; one that is there comes back in its place.
    /// One that plays goes on playing where it now is, from where it had got
    /// to. (On a layer that is playing something else, that goes on instead.)
    pub fn move_clip(&mut self, from: Slot, to: Slot) -> bool {
        if from == to || self.clip_at(from).is_none() || self.layers.get(to.0).is_none_or(|l| to.1 >= l.clips.len()) {
            return false;
        }
        let ((a, i), (b, j)) = (from, to);
        if a == b {
            let l = &mut self.layers[a];
            l.clips.swap(i, j);
            let now = |c: usize| if c == i { j } else if c == j { i } else { c };
            l.active = l.active.map(now);
            for k in &mut l.looks {
                if let LayerLook::Play(c) = k {
                    *c = now(*c);
                }
            }
            return true;
        }
        let gone = self.layers[a].clips[i].take();
        let back = std::mem::replace(&mut self.layers[b].clips[j], gone);
        self.layers[a].clips[i] = back;
        // What each was playing, and since when, goes with the clip.
        let playing = |l: &crate::composition::Layer, c: usize| (l.active == Some(c)).then_some((l.trigger_beat, l.released_at));
        let (went, came) = (playing(&self.layers[a], i), playing(&self.layers[b], j));
        for (l, c, left, arrives) in [(a, i, went, came), (b, j, came, went)] {
            let l = &mut self.layers[l];
            if left.is_some() {
                (l.active, l.released_at) = (None, None);
            }
            if let Some((since, released)) = arrives.filter(|_| l.active.is_none()) {
                (l.active, l.trigger_beat, l.released_at) = (Some(c), since, released);
            }
            for k in &mut l.looks {
                if *k == LayerLook::Play(c) {
                    *k = LayerLook::Keep;
                }
            }
        }
        true
    }

    /// The same with a key held: a copy goes there, into an empty slot only.
    pub fn copy_clip(&mut self, from: Slot, to: Slot) -> bool {
        let Some(clip) = self.clip_at(from).cloned() else { return false };
        match self.layers.get_mut(to.0).and_then(|l| l.clips.get_mut(to.1)) {
            Some(slot @ None) => {
                *slot = Some(Clip { id: fresh_id(), ..clip });
                true
            }
            _ => false,
        }
    }

    /// Put a layer in the gap `to`, counted from the top as the layers are
    /// now: 0 is over the first. Its new place, or None if it stays where it is.
    pub fn move_layer(&mut self, from: usize, to: usize) -> Option<usize> {
        if from >= self.layers.len() || to == from || to == from + 1 {
            return None;
        }
        let to = if to > from { to - 1 } else { to }.min(self.layers.len() - 1);
        let l = self.layers.remove(from);
        self.layers.insert(to, l);
        Some(to)
    }

    /// An empty column, at this place on every layer.
    pub fn add_column(&mut self, at: usize) -> bool {
        if self.columns >= MOST_COLUMNS {
            return false;
        }
        let at = at.min(self.columns);
        for l in &mut self.layers {
            // (One that has fewer than the others gets them first.)
            l.clips.resize(self.columns, None);
            l.clips.insert(at, None);
            let now = |c: usize| if c >= at { c + 1 } else { c };
            l.active = l.active.map(now);
            for k in &mut l.looks {
                if let LayerLook::Play(c) = k {
                    *c = now(*c);
                }
            }
        }
        self.columns += 1;
        true
    }

    /// Take a column away, with the clips in it. The last one stays.
    pub fn remove_column(&mut self, at: usize) -> bool {
        if self.columns <= 1 || at >= self.columns {
            return false;
        }
        for l in &mut self.layers {
            l.clips.resize(self.columns, None);
            l.clips.remove(at);
            if l.active == Some(at) {
                (l.active, l.released_at) = (None, None);
            }
            l.active = l.active.map(|c| if c > at { c - 1 } else { c });
            for k in &mut l.looks {
                match k {
                    LayerLook::Play(c) if *c == at => *k = LayerLook::Keep,
                    LayerLook::Play(c) if *c > at => *c -= 1,
                    _ => {}
                }
            }
        }
        self.columns -= 1;
        true
    }

    /// What plays, by its number: the clip, on which layer, since which beat.
    fn playing_now(&self) -> Vec<Playing> {
        self.layers.iter().filter_map(|l| Some(Playing { layer: l.id, clip: l.clip()?.id, column: l.active?, since: l.trigger_beat, released: l.released_at })).collect()
    }

    /// Let what plays in `before` go on playing here, in another copy of the
    /// same show (undo, redo): each clip where it is in this one.
    pub(crate) fn play_on(&mut self, before: &Composition) {
        let was = before.playing_now();
        let here: Vec<u64> = self.layers.iter().flat_map(|l| l.clips.iter().flatten().map(|c| c.id)).collect();
        for l in &mut self.layers {
            let of = |p: &Playing| l.clips.iter().position(|c| c.as_ref().is_some_and(|c| c.id == p.clip)).map(|c| (c, p.since, p.released));
            let own = was.iter().find(|p| p.layer == l.id);
            // Its own clip where that is now; else one that came here from another layer; else, where
            // the clip itself was changed for another, what is in the slot.
            let on = own.and_then(of).or_else(|| was.iter().find_map(of)).or_else(|| {
                let p = own.filter(|p| !here.contains(&p.clip))?;
                l.clips.get(p.column)?.as_ref()?;
                Some((p.column, p.since, p.released))
            });
            l.active = on.map(|o| o.0);
            l.waiting = None;
            l.released_at = on.and_then(|o| o.2);
            if let Some((_, since, _)) = on {
                l.trigger_beat = since;
            }
        }
    }
}

/// A clip that is playing.
struct Playing {
    layer: u64,
    clip: u64,
    column: usize,
    since: f64,
    released: Option<f64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composition::Layer;
    use crate::{Generator, Paint};

    /// Three layers of four columns: clips a0 a1 on the top one, b0 on the
    /// next, c0 c2 on the last. a1 and c0 play, from beats 4 and 8.
    fn show() -> Composition {
        let mut c = Composition::new(4, 4, 4);
        for (name, at) in [("a", vec![0, 1]), ("b", vec![0]), ("c", vec![0, 2])] {
            let mut l = Layer::new(name, 4);
            for i in at {
                l.clips[i] = Some(Clip::new(format!("{name}{i}"), Generator::Solid { color: Paint::Slot(0) }));
            }
            c.layers.push(l);
        }
        c.beat = 4.0;
        c.trigger(0, 1);
        c.beat = 8.0;
        c.trigger(2, 0);
        c.beat = 11.0;
        c
    }

    fn names(c: &Composition, l: usize) -> Vec<&str> {
        c.layers[l].clips.iter().map(|x| x.as_ref().map_or("-", |x| x.name.as_str())).collect()
    }

    /// What each layer plays, and since when.
    fn playing(c: &Composition) -> Vec<Option<(&str, f64)>> {
        c.layers.iter().map(|l| l.clip().map(|x| (x.name.as_str(), l.trigger_beat))).collect()
    }

    #[test]
    fn a_clip_dragged_along_its_layer_plays_on_without_starting_again() {
        let mut c = show();
        assert!(c.move_clip((0, 1), (0, 3)));
        assert_eq!(names(&c, 0), ["a0", "-", "-", "a1"]);
        assert_eq!(playing(&c)[0], Some(("a1", 4.0)));
        // Onto another clip, they change places.
        assert!(c.move_clip((0, 3), (0, 0)));
        assert_eq!(names(&c, 0), ["a1", "-", "-", "a0"]);
        assert_eq!(playing(&c)[0], Some(("a1", 4.0)));
    }

    #[test]
    fn a_clip_dragged_to_another_layer_takes_its_playing_with_it() {
        // Onto a layer where nothing plays: it plays on there.
        let mut c = show();
        assert!(c.move_clip((0, 1), (1, 1)));
        assert_eq!(playing(&c), [None, Some(("a1", 4.0)), Some(("c0", 8.0))]);
        // Onto one that is playing something: that one plays on, and this one waits its turn.
        let mut c = show();
        assert!(c.move_clip((0, 1), (2, 3)));
        assert_eq!(playing(&c), [None, None, Some(("c0", 8.0))]);
        // Two that both play change places: both play on.
        let mut c = show();
        assert!(c.move_clip((0, 1), (2, 0)));
        assert_eq!(playing(&c), [Some(("c0", 8.0)), None, Some(("a1", 4.0))]);
        // One that wasn't playing doesn't start by being moved.
        let mut c = show();
        assert!(c.move_clip((0, 0), (1, 2)));
        assert_eq!(playing(&c), [Some(("a1", 4.0)), None, Some(("c0", 8.0))]);
    }

    #[test]
    fn nothing_happens_when_there_is_no_clip_or_no_such_slot() {
        let mut c = show();
        assert!(!c.move_clip((0, 2), (0, 0)), "an empty slot can't be dragged");
        assert!(!c.move_clip((0, 0), (0, 0)));
        assert!(!c.move_clip((0, 0), (3, 0)));
        assert!(!c.move_clip((0, 0), (0, 4)));
        assert_eq!(names(&c, 0), ["a0", "a1", "-", "-"]);
    }

    /// Which clip a layer plays in each part of the song is kept by column.
    #[test]
    fn a_parts_clip_is_still_the_one_that_was_chosen() {
        let mut c = show();
        c.layers[0].looks = [LayerLook::Play(0), LayerLook::Play(1), LayerLook::Stop, LayerLook::Keep, LayerLook::Play(1)];
        c.move_clip((0, 1), (0, 0));
        assert_eq!(c.layers[0].looks, [LayerLook::Play(1), LayerLook::Play(0), LayerLook::Stop, LayerLook::Keep, LayerLook::Play(0)]);
        // On another layer now: this layer has none for that part, rather than whatever came in its place.
        c.move_clip((0, 0), (2, 0));
        assert_eq!(c.layers[0].looks, [LayerLook::Play(1), LayerLook::Keep, LayerLook::Stop, LayerLook::Keep, LayerLook::Keep]);
    }

    #[test]
    fn a_copy_goes_into_an_empty_slot_only_and_is_a_clip_of_its_own() {
        let mut c = show();
        assert!(c.copy_clip((0, 1), (1, 1)));
        assert_eq!((names(&c, 0)[1], names(&c, 1)[1]), ("a1", "a1"));
        assert_ne!(c.clip_at((0, 1)).unwrap().id, c.clip_at((1, 1)).unwrap().id);
        assert_eq!(playing(&c)[1], None, "a copy waits to be clicked");
        assert!(!c.copy_clip((0, 1), (2, 0)), "nothing is written over");
        assert_eq!(names(&c, 2)[0], "c0");
    }

    #[test]
    fn a_layer_moves_between_two_others_with_all_it_has() {
        let mut c = show();
        // (`to` counts the gaps between the layers as they are now, from the top.)
        assert_eq!(c.move_layer(0, 3), Some(2));
        assert_eq!(c.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["b", "c", "a"]);
        assert_eq!(playing(&c), [None, Some(("c0", 8.0)), Some(("a1", 4.0))]);
        assert_eq!(c.move_layer(2, 0), Some(0));
        assert_eq!(c.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
        // Dropped where it was, on either side: nothing changes.
        assert_eq!(c.move_layer(1, 1), None);
        assert_eq!(c.move_layer(1, 2), None);
        assert_eq!(c.move_layer(5, 0), None);
    }

    #[test]
    fn columns_come_and_go_and_what_plays_stays() {
        let mut c = show();
        c.layers[2].looks[0] = LayerLook::Play(2);
        assert!(c.add_column(1));
        assert_eq!(c.columns, 5);
        assert_eq!(names(&c, 0), ["a0", "-", "a1", "-", "-"]);
        assert_eq!(names(&c, 2), ["c0", "-", "-", "c2", "-"]);
        assert_eq!(c.layers[2].looks[0], LayerLook::Play(3));
        assert_eq!(playing(&c), [Some(("a1", 4.0)), None, Some(("c0", 8.0))]);
        assert!(c.remove_column(0));
        assert_eq!(names(&c, 0), ["-", "a1", "-", "-"]);
        assert_eq!(playing(&c), [Some(("a1", 4.0)), None, None], "the one that went stops");
        assert_eq!(c.layers[2].looks[0], LayerLook::Play(2));
        assert!(c.remove_column(2));
        assert_eq!(c.layers[2].looks[0], LayerLook::Keep, "its clip went with the column");
        while c.columns > 1 {
            assert!(c.remove_column(0));
        }
        assert!(!c.remove_column(0), "one column stays");
        while c.add_column(c.columns) {}
        assert_eq!(c.columns, MOST_COLUMNS);
        assert!(c.layers.iter().all(|l| l.clips.len() == MOST_COLUMNS));
    }

    /// Undo puts an older copy of the show in place while it runs. A layer
    /// dragged up, then taken back: each layer has to go on with its own clip,
    /// not the one that stood in its place.
    #[test]
    fn undoing_a_drag_leaves_what_plays_playing() {
        let mut c = show();
        let before = c.clone();
        c.move_layer(2, 0);
        c.replace_show(before.clone());
        assert_eq!(playing(&c), [Some(("a1", 4.0)), None, Some(("c0", 8.0))]);
        c.move_clip((0, 1), (0, 3));
        c.replace_show(before.clone());
        assert_eq!(playing(&c)[0], Some(("a1", 4.0)));
        c.move_clip((0, 1), (1, 1));
        c.replace_show(before);
        assert_eq!(playing(&c), [Some(("a1", 4.0)), None, Some(("c0", 8.0))]);
    }

    #[test]
    fn every_clip_and_layer_has_a_number_of_its_own_and_keeps_it_when_saved() {
        let ids: std::collections::BTreeSet<u64> = (0..5000).map(|_| fresh_id()).collect();
        assert_eq!(ids.len(), 5000);
        assert!(ids.iter().all(|i| *i > 0 && *i < 1 << 53));
        let c = show();
        let text = serde_json::to_string(&c).unwrap();
        let back: Composition = serde_json::from_str(&text).unwrap();
        assert_eq!(back.layers[0].id, c.layers[0].id);
        assert_eq!(back.clip_at((0, 1)).unwrap().id, c.clip_at((0, 1)).unwrap().id);
        // A show saved before there were numbers gets them as it opens.
        let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
        for l in v["layers"].as_array_mut().unwrap() {
            l.as_object_mut().unwrap().remove("id");
            for x in l["clips"].as_array_mut().unwrap().iter_mut().filter_map(|x| x.as_object_mut()) {
                x.remove("id");
            }
        }
        let old: Composition = serde_json::from_value(v).unwrap();
        assert_ne!(old.layers[0].id, old.layers[1].id);
        assert_ne!(old.clip_at((0, 0)).unwrap().id, old.clip_at((0, 1)).unwrap().id);
    }
}
