//! Looks in an order of the DJ's own: in a part of the song Auto plays them
//! one after another and then round again, in place of dealing them mixed up.

use super::pick;
use super::turns::{may_file, may_own, reads};
use super::{Director, DirectorSettings, Input};
use crate::fx::{registry, EffectFile};
use crate::playbook::{self, Drops, Look};
use crate::sections::Section;
use crate::stage_look::{self, StageLook};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// The order the DJ gave the looks of one part of the song.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnOrder {
    /// Auto goes by it. (Off, it is kept for another time.)
    pub on: bool,
    /// As the engine calls them: a look's id, "stage:<id>" or "fx:<id>".
    pub list: Vec<String>,
}

impl OwnOrder {
    pub(super) fn none(all: &[OwnOrder; 5]) -> bool {
        all.iter().all(|o| *o == OwnOrder::default())
    }
}

/// What Auto puts on next.
pub(super) enum Turn {
    Look(&'static Look),
    Own(StageLook),
    File(Arc<EffectFile>),
}

impl Turn {
    /// As the engine calls it.
    pub(super) fn id(&self) -> String {
        match self {
            Turn::Look(l) => l.id.to_string(),
            Turn::Own(l) => l.engine_id(),
            Turn::File(e) => format!("fx:{}", e.id),
        }
    }
}

impl DirectorSettings {
    /// Everything there is for a part of the song, on or off, in the DJ's
    /// order. What he hasn't placed (something new) comes last, as it always stood.
    pub fn in_order(&self, part: Section) -> Vec<String> {
        let own = self.stage_looks.iter().filter(|l| l.section == part).map(StageLook::engine_id);
        let looks = playbook::looks_for(part).map(|l| l.id.to_string());
        let files = registry::all();
        let files = files.iter().filter(|e| e.tags.suits(part)).map(|e| format!("fx:{}", e.id));
        let all: Vec<String> = own.chain(looks).chain(files).collect();
        let placed = &self.own_order[part.index()].list;
        let mut out: Vec<String> = placed.iter().filter(|x| all.contains(x)).cloned().collect();
        out.extend(all.into_iter().filter(|x| !placed.contains(x)));
        out
    }

    /// Move one to just before another in a part's order, or to the end.
    pub fn move_before(&mut self, part: Section, what: &str, before: Option<&str>) {
        let mut all = self.in_order(part);
        let Some(from) = all.iter().position(|x| x == what).filter(|_| before != Some(what)) else { return };
        let what = all.remove(from);
        let to = before.and_then(|b| all.iter().position(|x| x == b)).unwrap_or(all.len());
        all.insert(to, what);
        self.own_order[part.index()].list = all;
    }
}

impl Director {
    /// The next in the DJ's own order for this part of the song: the first
    /// after the one that had the last turn that may play now. None when the
    /// part has no such order, or nothing in it may play.
    pub(super) fn next_in_order(&self, s: &DirectorSettings, inp: &Input) -> Option<Turn> {
        let part = inp.section.index();
        if !s.own_order[part].on {
            return None;
        }
        let all = s.in_order(inp.section);
        let from = self.had[part].as_ref().and_then(|had| all.iter().position(|x| x == had)).map_or(0, |i| i + 1);
        let next = |strict: bool| (0..all.len()).find_map(|k| self.may_play(s, inp, &all[(from + k) % all.len()], strict));
        // (Rather one that wants a beat, or is for other drops, than none.)
        next(true).or_else(|| next(false))
    }

    /// Whether the DJ's own order has another look to go on to than the one showing.
    pub(super) fn another_in_order(&self, s: &DirectorSettings, inp: &Input) -> bool {
        self.next_in_order(s, inp).is_some_and(|t| t.id() != self.look_name)
    }

    /// This one, if Auto may play it just now. `strict`: only with the beat it
    /// needs, and in a drop it is for.
    fn may_play(&self, s: &DirectorSettings, inp: &Input, what: &str, strict: bool) -> Option<Turn> {
        let steady = inp.steady || !strict;
        let drop = |d: Drops| !strict || inp.section != Section::Drop || d.suit(inp.drop);
        if let Some(own) = what.strip_prefix(stage_look::PREFIX) {
            let l = s.stage_looks.iter().find(|l| l.id == own)?;
            return (may_own(s, l, inp) && (steady || !l.needs_beat()) && drop(l.drops)).then(|| Turn::Own(l.clone()));
        }
        if let Some(file) = what.strip_prefix("fx:") {
            return registry::ready(file).filter(|e| may_file(s, e) && reads(&self.slots, e, inp)).map(Turn::File);
        }
        let l = playbook::find(what)?;
        (pick::may(s, l, steady) && drop(s.drops(l))).then_some(Turn::Look(l))
    }

    /// The look showing has had its turn in the order of this part.
    pub(super) fn had_its_turn(&mut self, s: &DirectorSettings, part: Section) {
        let had = &mut self.had[part.index()];
        if had.as_deref() != Some(&self.look_name) && s.in_order(part).contains(&self.look_name) {
            *had = Some(self.look_name.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{files, looks_of, Rig, ANY, PANEL};
    use super::*;
    use crate::sections::Section::*;

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    /// A stage whose drops go by an order, in it only these; all else as it
    /// comes with the app. (`Rig` has some of that off, and so hid a clash with it.)
    fn in_order(list: &[&str]) -> Rig {
        let mut r = Rig::new();
        r.s = DirectorSettings { on: true, flash_safe: false, ..Default::default() };
        r.s.own_order[Drop.index()] = OwnOrder { on: true, list: ids(list) };
        r.s.off_looks = playbook::looks_for(Drop).map(|l| l.id.to_string()).filter(|l| !list.contains(&l.as_str())).collect();
        r
    }

    #[test]
    fn they_play_from_the_first_to_the_last_and_round_again() {
        let _t = files(&[]);
        let mut r = in_order(&["drop-ring", "drop-flash", "drop-chase", "drop-bloom"]);
        let first = looks_of(&mut r, Drop, 6);
        assert_eq!(first, ["drop-ring", "drop-flash", "drop-chase", "drop-bloom", "drop-ring", "drop-flash"]);
        // Skip goes to the next one, and so does a long drop when its bars are up.
        r.d.skip = true;
        r.play_from(Drop, 8, 1);
        assert_eq!((r.d.look_name.as_str(), r.d.why()), ("drop-chase", "skip"));
        r.play_from(Drop, 32, 40);
        assert_eq!((r.d.look_name.as_str(), r.d.why()), ("drop-bloom", "its bars were up"));
        // The other parts are mixed up as ever.
        assert!(looks_of(&mut r, Groove, 4).iter().all(|l| l.starts_with("groove-")));
    }

    /// What a drop of `bars` bars plays, one look or change of it after another,
    /// and what Kickline said would come next.
    fn a_drop(r: &mut Rig, bars: u32) -> (Vec<(String, u8)>, Vec<&'static str>) {
        let (mut seen, mut said) = (Vec::new(), Vec::new());
        r.play(Pause, 8);
        for bar in 0..bars {
            r.play_from(Drop, bar * 4, 4);
            seen.push((r.d.look_name.clone(), r.d.turn()));
            said.extend(r.d.next_change(&r.s));
        }
        seen.dedup();
        said.dedup();
        (seen, said)
    }

    /// A long drop turned its look round and recoloured it before it went on to
    /// the next in the order: of four, two had a turn in 32 bars.
    #[test]
    fn a_long_drop_goes_on_to_the_next_in_it() {
        let _t = files(&[]);
        let mut r = in_order(&["drop-ring", "drop-flash", "drop-chase", "drop-bloom"]);
        assert!(r.s.drops_develop, "as it comes with the app");
        let (seen, said) = a_drop(&mut r, 40);
        assert_eq!(seen, ["drop-ring", "drop-flash", "drop-chase", "drop-bloom", "drop-ring"].map(|l| (l.to_string(), 0)));
        assert_eq!(said, [""; 0], "it says that another look comes next");
    }

    /// With nothing else to go on to, it changes the one it has, as without an order.
    #[test]
    fn a_long_drop_changes_the_only_look_there_is_for_it() {
        let _t = files(&[]);
        let changes = |seen: Vec<(String, u8)>| seen.into_iter().map(|(l, n)| (l == "drop-chase", n)).collect::<Vec<_>>();
        let mut r = in_order(&["drop-chase"]);
        let (seen, said) = a_drop(&mut r, 32);
        assert_eq!(changes(seen), [(true, 0), (true, 1), (true, 2), (true, 0)]);
        assert_eq!(said[..2], ["The other way round", "Other colours"]);
        // The others are kept for the biggest drop, and this isn't it.
        let mut r = in_order(&["drop-chase", "drop-bloom", "drop-ring"]);
        r.s.drop_looks.extend(["drop-bloom", "drop-ring"].map(|l| (l.to_string(), Drops::OnlyBiggest)));
        r.drop = Some(0.5);
        assert_eq!(changes(a_drop(&mut r, 32).0), [(true, 0), (true, 1), (true, 2), (true, 0)]);
    }

    #[test]
    fn what_may_not_play_is_passed_over_and_keeps_its_place() {
        let _t = files(&[]);
        let mut r = in_order(&["drop-flash", "drop-strobe", "drop-chase", "drop-bloom"]);
        r.s.flash_safe = true;
        assert!(playbook::find("drop-strobe").unwrap().strobe());
        r.s.off_looks.push("drop-chase".into());
        assert_eq!(looks_of(&mut r, Drop, 3), ["drop-flash", "drop-bloom", "drop-flash"]);
        r.s.off_looks.retain(|l| l != "drop-chase");
        assert_eq!(looks_of(&mut r, Drop, 2), ["drop-chase", "drop-bloom"]);
        // The one that is playing is switched off: on to the one after it.
        r.s.off_looks.push("drop-bloom".into());
        r.play_from(Drop, 8, 1);
        assert_eq!(r.d.look_name, "drop-flash");
        // Nothing left in it: Auto finds what it can, as without an order.
        r.s.off_looks = playbook::looks_for(Drop).map(|l| l.id.to_string()).collect();
        r.play_from(Drop, 9, 1);
        assert_eq!(r.d.look_name, "idle");
    }

    #[test]
    fn the_stages_own_and_effect_files_have_their_place_in_it() {
        let _t = files(&[("one", "motion", ANY, PANEL, false), ("two", "motion", ANY, PANEL, false)]);
        let mut r = in_order(&["fx:one", "drop-flash", "stage:fire", "drop-chase"]);
        r.groups = ids(&["Head"]);
        r.s.stage_looks = vec![StageLook::new("fire", "Fire breath", Drop, &[("Head", "Bass bloom", 0, 1.0)])];
        // (Two is installed, and not allowed.)
        r.s.library_effects = ids(&["one"]);
        assert_eq!(looks_of(&mut r, Drop, 5), ["fx:one", "drop-flash", "stage:fire", "drop-chase", "fx:one"]);
        // An effect file has its own turn: it doesn't stand in for part of a look as well.
        for _ in 0..8 {
            looks_of(&mut r, Drop, 1);
            assert!(r.d.look_name == "fx:one" || r.d.slots.iter().all(|sl| sl.name != "one"), "in {}", r.d.look_name);
        }
    }

    /// Kickline keeps its strongest looks for a track's biggest drop. In an
    /// order that would pass over half of them in most drops, and nobody asked for it.
    #[test]
    fn only_the_djs_own_say_about_the_drops_counts() {
        let _t = files(&[]);
        let strongest = playbook::looks_for(Drop).find(|l| l.strongest()).unwrap();
        let mut r = in_order(&["drop-flash", strongest.id, "drop-chase"]);
        r.drop = Some(0.5);
        assert_eq!(looks_of(&mut r, Drop, 3), ["drop-flash", strongest.id, "drop-chase"]);
        // What he says holds, even where Kickline would have said the same.
        r.s.set_drops(strongest, Drops::OnlyBiggest);
        assert_eq!(r.s.drops(strongest), Drops::OnlyBiggest);
        r.s.set_drops(strongest, Drops::Any);
        r.s.set_drops(playbook::find("drop-flash").unwrap(), Drops::OnlyBiggest);
        assert_eq!(looks_of(&mut r, Drop, 2), [strongest.id, "drop-chase"]);
        r.drop = Some(1.0);
        assert_eq!(looks_of(&mut r, Drop, 1), ["drop-flash"]);
        // With nothing for this drop, those for the others all the same, in the same order.
        r.drop = Some(0.5);
        r.s.drop_looks.extend([strongest.id, "drop-chase"].map(|l| (l.to_string(), Drops::OnlyBiggest)));
        assert_eq!(looks_of(&mut r, Drop, 7), [strongest.id, "drop-chase", "drop-flash", strongest.id, "drop-chase", "drop-flash", strongest.id]);
    }

    /// Like a list of songs: play the third by hand and the fourth comes after it.
    #[test]
    fn after_one_asked_for_by_hand_it_goes_on_from_there() {
        let _t = files(&[]);
        let mut r = in_order(&["drop-ring", "drop-flash", "drop-chase", "drop-bloom"]);
        looks_of(&mut r, Drop, 1);
        r.d.preview = Some("drop-chase".into());
        r.play_from(Drop, 8, 1);
        assert_eq!(r.d.look_name, "drop-chase");
        assert_eq!(looks_of(&mut r, Drop, 1), ["drop-bloom"]);
        // Not from one that isn't in it.
        r.d.preview = Some("groove-radar".into());
        r.play_from(Drop, 8, 1);
        assert_eq!(looks_of(&mut r, Drop, 1), ["drop-ring"]);
    }

    #[test]
    fn one_is_moved_and_what_is_new_comes_last() {
        let _t = files(&[]);
        let mut s = DirectorSettings::default();
        let all = s.in_order(Drop);
        assert_eq!(all, playbook::looks_for(Drop).map(|l| l.id.to_string()).collect::<Vec<_>>(), "to begin with, as they stand");
        s.move_before(Drop, &all[3], Some(&all[0]));
        assert_eq!(s.in_order(Drop)[..4], [&all[3], &all[0], &all[1], &all[2]].map(String::clone));
        s.move_before(Drop, &all[0], None);
        assert_eq!(s.in_order(Drop).last(), Some(&all[0]));
        let was = s.clone();
        s.move_before(Drop, &all[2], Some(&all[2]));
        s.move_before(Drop, "nothing", Some(&all[2]));
        assert_eq!(s, was);
        // One made since then, and one that is gone.
        s.stage_looks.push(StageLook::new("fire", "Fire breath", Drop, &[]));
        s.own_order[Drop.index()].list.insert(0, "stage:gone".into());
        let now = s.in_order(Drop);
        assert_eq!((now.first(), now.last().map(String::as_str)), (Some(&all[3]), Some("stage:fire")));
        assert_eq!(now.len(), all.len() + 1);
    }

    /// The switch goes back to "Mixed up": what plays is what always played.
    #[test]
    fn an_order_that_is_off_changes_nothing() {
        let _t = files(&[]);
        let played = |list: &[&str]| {
            let mut r = in_order(&[]);
            r.s.off_looks.clear();
            r.s.own_order[Drop.index()] = OwnOrder { on: false, list: ids(list) };
            looks_of(&mut r, Drop, 12)
        };
        assert_eq!(played(&["drop-ring", "drop-flash"]), played(&[]));
    }

    #[test]
    fn it_is_saved_and_an_older_show_has_none() {
        let mut s = DirectorSettings::default();
        assert!(!serde_json::to_string(&s).unwrap().contains("own_order"));
        s.own_order[Drop.index()] = OwnOrder { on: true, list: ids(&["drop-ring"]) };
        let back: DirectorSettings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.own_order, s.own_order);
        assert!(OwnOrder::none(&serde_json::from_str::<DirectorSettings>("{}").unwrap().own_order));
    }
}
