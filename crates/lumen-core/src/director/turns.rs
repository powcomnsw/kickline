//! Whose turn it is among what isn't Kickline's own: effect files, and the
//! looks made for this stage. No chance in it, so a show without any of them
//! plays just what it did.

use super::slots::Slot;
use super::{DirectorSettings, Input};
use crate::fx::{registry, EffectFile};
use crate::playbook::{Look, Often};
use crate::scenes::Role;
use crate::sections::Section;
use crate::shape::Shape;
use crate::stage_look::StageLook;
use std::sync::Arc;

/// The stage's own looks have one turn in this many in their part of the song:
/// often enough to be this stage's, seldom enough to stay special.
const STAGE_ONE_IN: u32 = 3;
/// Effect files stand in for a look's own effects in one change in this many, for each role.
const FILE_ONE_IN: u32 = 3;

/// May Auto play this effect file at all just now?
pub(super) fn may_file(s: &DirectorSettings, e: &EffectFile) -> bool {
    s.library_effects.contains(&e.id) && !(s.flash_safe && e.tags.strobe)
}

/// May Auto play this one of the stage's own just now?
pub(super) fn may_own(s: &DirectorSettings, l: &StageLook, inp: &Input) -> bool {
    l.on && l.fits(inp.groups) && !(s.flash_safe && l.strobe())
}

/// The shape of the lights this slot is for, where that is known.
pub(super) fn shape_of(sl: &Slot, inp: &Input) -> Option<Shape> {
    sl.group.as_ref().and_then(|g| inp.shapes.iter().find(|(n, _)| n == g)).map(|x| x.1)
}

/// The slot is one of the role this file is for, and its lights show it.
fn shows(sl: &Slot, e: &EffectFile, inp: &Input) -> bool {
    sl.role == e.tags.role && e.fits(shape_of(sl, inp).unwrap_or(Shape::Mixed))
}

/// Is there anything on this stage it can be made out on?
pub(super) fn reads(slots: &[Slot], e: &EffectFile, inp: &Input) -> bool {
    slots.iter().any(|sl| shows(sl, e, inp))
}

/// The effect files that stand in, slot by slot.
pub(super) type StandIns = Vec<Option<Arc<EffectFile>>>;

/// An effect file playing by itself: on every slot of its role it reads on
/// (or, chosen by hand where it reads on none, on all of them: it was asked for).
pub(super) fn by_itself(slots: &[Slot], e: &Arc<EffectFile>, inp: &Input) -> StandIns {
    let anywhere = reads(slots, e, inp);
    slots.iter().map(|sl| (shows(sl, e, inp) || !anywhere && sl.role == e.tags.role).then(|| e.clone())).collect()
}

/// What stood in for a look: the part, the look, and an effect's id for each slot.
type Stood = (Section, &'static str, Vec<Option<String>>);

#[derive(Clone, Debug, Default)]
pub(super) struct FileTurns {
    /// Changes so far that one could have stood in for, by role.
    waited: [u32; 3],
    /// Whose turn is next, by role.
    next: [usize; 3],
    /// Which one plays by itself next, part by part.
    alone: [usize; 5],
    /// The last few looks one stood in for.
    stood: Vec<Stood>,
}

impl FileTurns {
    /// The one to play by itself in this part, when no built-in look may: the
    /// ticked ones that suit the part and read on the stage take turns.
    /// (Wherever the files are ticked, "Auto plays what is on" has to hold.)
    pub fn alone(&mut self, s: &DirectorSettings, slots: &[Slot], inp: &Input) -> Option<Arc<EffectFile>> {
        let fits: Vec<Arc<EffectFile>> = ready(s).filter(|e| e.tags.suits(inp.section) && reads(slots, e, inp)).collect();
        if fits.is_empty() {
            return None;
        }
        let n = &mut self.alone[inp.section.index()];
        *n += 1;
        Some(fits[(*n - 1) % fits.len()].clone())
    }

    /// Those standing in for this look's own effects. The ones ticked take
    /// turns, one role at a time, so they never pile up and slow the lights.
    /// `back`: the look was on a moment ago, and has what stood in for it then.
    pub fn stand_in(&mut self, s: &DirectorSettings, look: &'static Look, slots: &[Slot], inp: &Input, back: bool) -> StandIns {
        let mut out = vec![None; slots.len()];
        // (In an order of the DJ's own they have turns of their own.)
        if s.library_effects.is_empty() || inp.idle || s.own_order[inp.section.index()].on {
            return out;
        }
        let ready: Vec<Arc<EffectFile>> = ready(s).collect();
        if let Some((_, _, ids)) = self.stood.iter().rev().find(|x| back && x.0 == inp.section && x.1 == look.id) {
            for (o, id) in out.iter_mut().zip(ids) {
                *o = id.as_ref().and_then(|id| ready.iter().find(|e| e.id == *id)).cloned();
            }
            return out;
        }
        let mut standing = false;
        for (r, (role, has)) in [(Role::Wash, look.wash.is_some()), (Role::Motion, look.motion.is_some()), (Role::Accent, look.accent.is_some())].into_iter().enumerate() {
            if !has {
                continue;
            }
            let fits: Vec<&Arc<EffectFile>> = ready.iter().filter(|e| e.tags.role == role && e.tags.suits(inp.section) && reads(slots, e, inp)).collect();
            if fits.is_empty() {
                continue;
            }
            self.waited[r] += 1;
            if self.waited[r] < FILE_ONE_IN || standing {
                continue;
            }
            self.waited[r] = 0;
            standing = true;
            let from = self.next[r];
            self.next[r] += 1;
            for (o, sl) in out.iter_mut().zip(slots) {
                *o = o.take().or_else(|| (0..fits.len()).map(|k| fits[(from + k) % fits.len()]).find(|e| shows(sl, e, inp)).cloned());
            }
        }
        self.stood.push((inp.section, look.id, out.iter().map(|e| e.as_ref().map(|e| e.id.clone())).collect()));
        if self.stood.len() > 4 {
            self.stood.remove(0);
        }
        out
    }
}

/// The effect files that may play, in the order they were ticked.
fn ready(s: &DirectorSettings) -> impl Iterator<Item = Arc<EffectFile>> + '_ {
    s.library_effects.iter().filter_map(|id| registry::ready(id)).filter(|e| may_file(s, e))
}

/// Looks each part has had, and those of the stage's own among them.
#[derive(Clone, Debug, Default)]
pub(super) struct StageTurns([(u32, usize); 5]);

impl StageTurns {
    /// The stage's own look to play in this part, when it is its turn: the
    /// first, and then one in `STAGE_ONE_IN`. `last_resort`: nothing else may play.
    pub fn due(&mut self, s: &DirectorSettings, inp: &Input, last_resort: bool) -> Option<StageLook> {
        let mut fits: Vec<&StageLook> = s.stage_looks.iter().filter(|l| l.section == inp.section && may_own(s, l, inp)).collect();
        if !inp.steady && !last_resort {
            fits.retain(|l| !l.needs_beat());
        }
        // (When nothing else may play, one that is for other drops still does.)
        if inp.section == Section::Drop && !(last_resort && fits.iter().all(|l| !l.drops.suit(inp.drop))) {
            fits.retain(|l| l.drops.suit(inp.drop));
        }
        if fits.is_empty() {
            return None;
        }
        // One to play more has a second turn, after all the others have had
        // theirs; with only such ones, they have every other turn of the part.
        let is = |often: Often| fits.iter().filter(|l| l.often() == often).copied().collect::<Vec<_>>();
        let (more, less) = (is(Often::More), is(Often::Less));
        let all_more = more.len() == fits.len();
        let mut turns: Vec<Option<&StageLook>> = fits.iter().copied().map(Some).collect();
        if !all_more {
            turns.extend(more.iter().copied().map(Some));
        }
        // One to play less gives every other of its turns to Kickline's looks.
        if !less.is_empty() && !last_resort {
            let again: Vec<_> = turns.iter().map(|t| t.filter(|l| l.often() != Often::Less)).collect();
            turns.extend(again);
        }
        let (had, own) = &mut self.0[inp.section.index()];
        if !last_resort {
            *had += 1;
            if (*had - 1) % if all_more { 2 } else { STAGE_ONE_IN } != 0 {
                return None;
            }
        }
        *own += 1;
        turns[(*own - 1) % turns.len()].cloned()
    }
}
