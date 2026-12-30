//! Auto's own layers. Each thing it plays (a wash, accents, and movement for
//! each group of lights) has a slot, and a slot has a pair of layers: the new
//! effect fades in on one while the old one fades out on the other.

use super::turns::{shape_of, StandIns};
use super::energy::way_up;
use super::{DirectorSettings, Input};
use crate::blend::BlendMode;
use crate::choreography::{self, BeforeDrop, Turned};
use crate::composition::{Clip, Layer};
use crate::fx::{registry, LibraryClip};
use crate::generator::Generator;
use crate::modifiers::{Mirror, Modifiers};
use crate::playbook::{self, Look, Ramp};
use crate::roles::StageRole;
use crate::scenes::{self, Role};
use crate::sections::Section;
use crate::stage_look::StageLook;
use std::collections::BTreeMap;

/// Beats a look takes that comes at once.
const AT_ONCE_BEATS: f32 = 0.25;

#[derive(Clone, Debug)]
pub(super) struct Slot {
    pub role: Role,
    pub group: Option<String>,
    /// Which layer of the pair is showing the current effect.
    pub cur: usize,
    pub fade: f32,
    fade_beats: f32,
    pub name: String,
    /// The unscaled effect, and the ramp that speeds it up or brightens it.
    pub base: Option<crate::generator::Generator>,
    ramp: Ramp,
    move_level: f32,
    pub speed: f32,
    /// Half a cycle behind the other half of its pair.
    answers: bool,
    /// Which of the two layers has a piece of one of the stage's own looks on it.
    pub piece: [bool; 2],
}

impl Slot {
    fn new(role: Role, group: Option<String>) -> Self {
        Slot { role, group, cur: 0, fade: 1.0, fade_beats: 1.0, name: String::new(), base: None, ramp: Ramp::NONE, move_level: 1.0, speed: 1.0, answers: false, piece: [false; 2] }
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Slots {
    slots: Vec<Slot>,
    /// Those of the right halves of pairs.
    rights: Vec<usize>,
    /// The movement of the look that is on: what it was written for leads.
    lead: Option<&'static str>,
    /// How far each group with rules is on in this part of the song.
    pub group_on: BTreeMap<String, f32>,
}

impl std::ops::Deref for Slots {
    type Target = [Slot];
    fn deref(&self) -> &[Slot] {
        &self.slots
    }
}

/// What goes for all of them just now.
pub(super) struct Light {
    pub energy: f32,
    /// How far Auto steps back under a layer of the DJ's own.
    pub duck: f32,
    /// How far a build-up has climbed.
    pub climb: f32,
    /// How hard a drop that has just landed hits.
    pub impact: Option<f32>,
    /// How far out the bass is.
    pub bass_out: f32,
    /// How dark it is before a drop.
    pub dark: f32,
}

/// How bright each part of a drop's look is, for how big the drop is. The
/// ones before the biggest hold back what lies under everything, so the effect
/// stands out on a dark rig and its kicks land as hard as ever; the biggest
/// fills the rig. (With all of it only a little dimmer, a track's three drops
/// were within a tenth of each other, which nobody sees.)
fn drop_level(level: f32, role: Role, size: Option<f32>) -> f32 {
    match (size, role) {
        // (Less of what lies under it all: at full, the kicks had nothing left to stand out from.)
        (Some(s), Role::Wash) if s >= 1.0 => level + (1.0 - level) * 0.2,
        (Some(s), _) if s >= 1.0 => level + (1.0 - level) * 0.6,
        (Some(s), Role::Wash) => level * (0.15 + 0.6 * s),
        (Some(s), Role::Motion) => level * (0.7 + 0.3 * s),
        _ => level,
    }
}

/// With the bass out (0: all there, 1: gone) the lights are low and tense:
/// what lies under it all nearly goes, and what moves with the tune stays.
fn without_bass(role: Role, out: f32) -> f32 {
    1.0 - out.clamp(0.0, 1.0)
        * match role {
            Role::Wash => 0.85,
            Role::Motion => 0.5,
            Role::Accent => 0.7,
        }
}

/// How bright the eyes are while they are all there is.
pub(super) const EYES: f32 = 0.9;

/// How much the groups an effect wasn't written for join in, of the ones it
/// was: hardly in a small drop, and the whole rig leads in the biggest.
const SUPPORT: f32 = 0.4;
fn drop_support(size: Option<f32>) -> f32 {
    match size {
        Some(s) if s >= 1.0 => 1.0,
        Some(s) => SUPPORT * s,
        None => SUPPORT,
    }
}

fn role_gain(r: Role) -> f32 {
    match r {
        Role::Wash => 0.55,
        Role::Motion => 0.9,
        Role::Accent => 0.8,
    }
}

fn role_fade(r: Role) -> f32 {
    match r {
        Role::Wash => 2.0,
        Role::Motion => 1.0,
        Role::Accent => 0.5,
    }
}

/// What is on this layer strobes.
fn strobes(l: &Layer) -> bool {
    l.active.is_some()
        && l.clip().is_some_and(|c| match &c.generator {
            Generator::Library(f) => registry::ready(&f.id).is_some_and(|e| e.tags.strobe),
            g => scenes::tags_for(&scenes::name(g)).strobe,
        })
}

/// The look's motion for one group: as written, or (when it wouldn't read
/// on the group's shape) the nearest effect in energy that does.
fn fit_shape(s: &DirectorSettings, m: playbook::Move, shape: crate::shape::Shape, section: Section) -> playbook::Move {
    use crate::shape::suits;
    let bank = scenes::bank();
    let strip = |name: &str| bank.iter().find(|sc| sc.name == name).is_some_and(|sc| sc.generator.is_strip());
    if suits(m.effect, strip(m.effect), shape) {
        return m;
    }
    let mid = |e: (f32, f32)| (e.0 + e.1) / 2.0;
    let want = mid(scenes::tags_for(m.effect).energy);
    bank.iter()
        .filter(|sc| {
            let t = scenes::tags_for(&sc.name);
            t.role == scenes::Role::Motion
                && t.suits(section)
                && !(s.flash_safe && t.strobe)
                && !s.off_effects.contains(&sc.name)
                && suits(&sc.name, sc.generator.is_strip(), shape)
        })
        .min_by(|a, b| {
            let da = (mid(scenes::tags_for(&a.name).energy) - want).abs();
            let db = (mid(scenes::tags_for(&b.name).energy) - want).abs();
            da.total_cmp(&db).then_with(|| a.name.cmp(&b.name))
        })
        .map_or(m, |sc| playbook::Move { effect: sc.name.as_str(), ..m })
}

/// Speed an effect up for a build-up. With flash-safe on, what goes on and
/// off over all its lights at once does so once a beat at most, and an
/// effect file is only as fast as it was checked at. (What runs along the
/// lights is on a few of them at a time: that may go as fast as it likes.)
fn at_most(s: &DirectorSettings, g: &Generator, f: f32) -> f32 {
    let most = match g {
        _ if !s.flash_safe => return f,
        Generator::BeatPulse { per_beat, .. } | Generator::Burst { per_beat, .. } => 1.0 / per_beat.max(0.01),
        // (On and off again in two of its swaps.)
        Generator::Checker { beats, .. } => 2.0 * beats,
        Generator::Library(_) => 1.0,
        _ => return f,
    };
    f.min(most)
}

impl Slots {
    /// None yet, for the track coming in under this one: but a group that is off for this one starts off.
    pub fn beside(&self) -> Slots {
        Slots { group_on: self.group_on.clone(), ..Default::default() }
    }

    pub fn clear(&mut self) {
        self.slots.clear();
    }

    /// The layers this stage needs, a pair for each slot; kept as they are
    /// while the groups stay the same. True when they were made anew, empty.
    pub fn set_up(&mut self, s: &DirectorSettings, inp: &Input, auto: &mut Vec<Layer>) -> bool {
        // Which layers Auto needs: a wash and accents over everything, and
        // motion per group (or over everything when there are no groups).
        let mut wanted: Vec<(Role, Option<String>)> = vec![(Role::Wash, None), (Role::Accent, None)];
        let groups: Vec<&String> = inp.groups.iter().filter(|g| !s.off_groups.contains(g)).collect();
        if groups.is_empty() {
            wanted.push((Role::Motion, None));
        } else {
            for g in groups {
                wanted.push((Role::Motion, Some(g.clone())));
            }
            // Focal points get an accent of their own.
            for g in inp.roles.direct(StageRole::Eyes, inp.groups).into_iter().filter(|g| !s.off_groups.contains(g)) {
                wanted.push((Role::Accent, Some(g)));
            }
        }
        self.rights = wanted.iter().enumerate().filter(|(_, w)| w.1.as_ref().is_some_and(|g| inp.roles.get(g) == Some(StageRole::Right))).map(|x| x.0).collect();
        let same = self.slots.len() == wanted.len() && self.slots.iter().zip(&wanted).all(|(a, b)| a.role == b.0 && a.group == b.1);
        if !same {
            auto.clear();
            self.slots = wanted.into_iter().map(|(r, g)| Slot::new(r, g)).collect();
            for sl in &self.slots {
                for ab in ["A", "B"] {
                    let label = match &sl.group {
                        Some(g) => format!("Auto {} {} {}", sl.role.name(), g, ab),
                        None => format!("Auto {} {}", sl.role.name(), ab),
                    };
                    let mut l = Layer::new(label, 1);
                    l.blend = BlendMode::Add;
                    l.opacity = 0.0;
                    l.target = sl.group.clone();
                    auto.push(l);
                }
            }
            // And the eyes by themselves, for the moment before a drop.
            for g in inp.roles.direct(StageRole::Eyes, inp.groups).into_iter().filter(|g| !s.off_groups.contains(g)) {
                let mut l = Layer::new(format!("Auto Eyes {g}"), 1);
                l.blend = BlendMode::Add;
                l.opacity = 0.0;
                l.clips[0] = Some(Clip::new("Solid", Generator::Solid { color: crate::palette::Paint::WHITE }));
                l.target = Some(g);
                auto.push(l);
            }
        }
        !same
    }

    /// A look on the slots: each role gets its move, crossfading from what it
    /// was playing. `stand_ins`: the effect files in place of its own effects.
    /// `own`: it is this one of the stage's own.
    #[allow(clippy::too_many_arguments)]
    pub fn put(&mut self, s: &DirectorSettings, look: &'static Look, stand_ins: &StandIns, own: Option<&StageLook>, at_once: bool, inp: &Input, auto: &mut [Layer], beat: f64) {
        self.lead = look.motion.map(|m| m.effect);
        for si in 0..self.slots.len() {
            let role = self.slots[si].role;
            let mv = match role {
                Role::Wash => look.wash,
                Role::Motion => look.motion,
                Role::Accent => look.accent,
            };
            let mv = match (role, shape_of(&self.slots[si], inp)) {
                (Role::Motion, Some(sh)) => mv.map(|m| fit_shape(s, m, sh, inp.section)),
                _ => mv,
            };
            let new = 1 - self.slots[si].cur;
            let gen = mv.and_then(|m| playbook::generator_for(&m, inp.drops, inp.section).map(|g| (m, g, m.effect.to_string())));
            let gen = match (gen, &stand_ins[si]) {
                (Some((m, mut own, _)), Some(e)) => {
                    let mut c = LibraryClip::new(e);
                    c.color = own.paint_mut().map_or(crate::palette::Paint::Slot(m.slot), |p| *p);
                    Some((m, Generator::Library(c), e.name.clone()))
                }
                // By itself: the look has nothing here.
                (None, Some(e)) => Some((playbook::Move { effect: "", slot: 0, level: 1.0, ramp: Ramp::NONE }, Generator::Library(LibraryClip::new(e)), e.name.clone())),
                (g, _) => g,
            };
            // One of the stage's own: this group's piece of it, just as it was made.
            let piece = own.filter(|_| role == Role::Motion).and_then(|l| l.piece(self.slots[si].group.as_deref()?));
            self.slots[si].piece[new] = piece.is_some();
            let gen = match piece.and_then(|p| Some((p, p.as_move(inp.section)?))) {
                Some((p, m)) => p.generator(inp.section).map(|g| {
                    let name = scenes::name(&g);
                    (m, g, name)
                }),
                None => gen,
            };
            let l = &mut auto[si * 2 + new];
            let sl = &mut self.slots[si];
            match gen {
                Some((m, g, name)) => {
                    sl.base = Some(g.clone());
                    sl.ramp = m.ramp;
                    sl.move_level = m.level;
                    sl.speed = m.ramp.speed_at(0.0);
                    sl.speed = at_most(s, &g, sl.speed);
                    let g = if m.ramp.is_none() { g } else { playbook::scale_speed(&g, sl.speed) };
                    l.clips[0] = Some(Clip::new(name.clone(), g));
                    l.active = Some(0);
                    l.mirrored = false;
                    // (From a whole beat: a look put on between two, for another track or by hand, pulsed between them ever after.)
                    l.trigger_beat = beat.round();
                    // The right half of a pair answers the left, half a cycle behind.
                    sl.answers = role == Role::Motion && sl.group.as_ref().is_some_and(|g| inp.roles.get(g) == Some(StageRole::Right));
                    if sl.answers {
                        l.trigger_beat = beat.round() - 2.0;
                    }
                    sl.name = name;
                }
                None => {
                    l.clips[0] = None;
                    l.active = None;
                    sl.base = None;
                    sl.ramp = Ramp::NONE;
                    sl.move_level = 1.0;
                    sl.name = "—".into();
                }
            }
            sl.cur = new;
            sl.fade = 0.0;
            sl.fade_beats = if at_once { AT_ONCE_BEATS } else { role_fade(role) };
        }
    }

    /// The `n`th change of a look in a long drop: what each slot then plays.
    /// None when nothing of it would be seen.
    pub fn turned(&self, n: u8) -> Option<Vec<Option<Turned>>> {
        let new: Vec<Option<Turned>> = self
            .slots
            .iter()
            .map(|sl| {
                let g = sl.base.as_ref()?;
                match n {
                    1 if sl.role == Role::Accent => None,
                    1 => choreography::turned(g),
                    _ => choreography::recoloured(g).map(|generator| Turned { generator, mirror: false, shift: 0.0 }),
                }
            })
            .collect();
        // (What moves has to be the one that changes.)
        self.slots.iter().zip(&new).any(|(sl, t)| sl.role == Role::Motion && t.is_some()).then_some(new)
    }

    /// It melts over to that like any change, and goes on from where it was.
    pub fn turn(&mut self, new: Vec<Option<Turned>>, auto: &mut [Layer]) {
        for (si, t) in new.into_iter().enumerate() {
            let Some(t) = t else { continue };
            let sl = &mut self.slots[si];
            let (old, new) = (si * 2 + sl.cur, si * 2 + 1 - sl.cur);
            let (beat, mirrored) = (auto[old].trigger_beat - t.shift, auto[old].mirrored != t.mirror);
            let g = if sl.ramp.is_none() { t.generator.clone() } else { playbook::scale_speed(&t.generator, sl.speed) };
            let l = &mut auto[new];
            l.clips[0] = Some(Clip::new(sl.name.clone(), g));
            (l.active, l.trigger_beat, l.mirrored) = (Some(0), beat, mirrored);
            sl.base = Some(t.generator);
            sl.cur = 1 - sl.cur;
            sl.fade = 0.0;
            sl.fade_beats = role_fade(sl.role);
        }
    }

    /// What was just put on comes in over this many beats.
    pub fn melt_over(&mut self, beats: f32) {
        self.slots.iter_mut().for_each(|sl| sl.fade_beats = beats);
    }

    /// The same, but nothing faster than it would by itself.
    pub fn melt_over_at_least(&mut self, beats: f32) {
        self.slots.iter_mut().for_each(|sl| sl.fade_beats = beats.max(role_fade(sl.role)));
    }

    /// How strongly a slot plays given the stage's roles: motion leads on the
    /// role its effect was written for and supports softly elsewhere; accents
    /// gather on the eyes. Without roles every slot plays fully.
    fn support_gain(&self, s: &DirectorSettings, sl: &Slot, inp: &Input) -> f32 {
        let roles = inp.roles;
        match sl.role {
            Role::Motion => {
                let (Some(g), Some(effect)) = (&sl.group, self.lead) else { return 1.0 };
                if roles.is_empty() {
                    return 1.0;
                }
                let lead = playbook::lead_for(effect);
                let mut set = roles.groups_for(lead, inp.groups);
                if lead == StageRole::Left {
                    set.extend(roles.groups_for(StageRole::Right, inp.groups));
                }
                set.retain(|g| s.group_rules.get(g).is_none_or(|r| r.motion && r.parts[inp.section.index()]));
                if set.is_empty() || set.contains(g) {
                    1.0
                } else {
                    drop_support(inp.drop)
                }
            }
            Role::Accent if sl.group.is_none() && roles.has(StageRole::Eyes, inp.groups) => 0.6,
            _ => 1.0,
        }
    }

    /// What is on top of the look showing, group by group: as it is set now, so
    /// a change is seen at once. (A look going out keeps what it had.) In one of
    /// the stage's own, a group's own go before those of the whole look.
    /// `own`: the one that is on, if it is one. `whole`: what the whole look has.
    pub fn modify(&mut self, s: &DirectorSettings, own: Option<&StageLook>, whole: Modifiers, auto: &mut [Layer]) {
        let of: Vec<Modifiers> = self.slots.iter().map(|sl| own.zip(sl.group.as_deref()).and_then(|(look, g)| look.piece(g)).map(|p| p.modifiers).filter(|m| !m.is_none()).unwrap_or(whole)).collect();
        for ((si, sl), m) in self.slots.iter_mut().enumerate().zip(of) {
            let l = &mut auto[si * 2 + sl.cur];
            l.modifiers = m;
            // (Mirrored, the two halves of a pair go together: neither answers the other.)
            let right = sl.role == Role::Motion && l.active.is_some() && self.rights.contains(&si);
            let answers = right && !matches!(m.mirror, Mirror::Sides | Mirror::Both);
            if answers != sl.answers {
                l.trigger_beat += if answers { -2.0 } else { 2.0 };
                sl.answers = answers;
            }
            l.flash_safe = s.flash_safe;
        }
    }

    /// Everything just put on as it is once faded in, at full energy.
    pub fn settled(&self, s: &DirectorSettings, inp: &Input, auto: &mut [Layer]) {
        let progress = way_up(inp, 1.0);
        for (si, sl) in self.slots.iter().enumerate() {
            let l = &mut auto[si * 2 + sl.cur];
            l.opacity = role_gain(sl.role) * sl.move_level * sl.ramp.level_at(progress) * self.support_gain(s, sl, inp);
            if let (Some(base), Some(c), false) = (&sl.base, l.clips[0].as_mut(), sl.ramp.is_none()) {
                c.generator = playbook::scale_speed(base, at_most(s, base, sl.ramp.speed_at(progress)));
            }
        }
    }

    /// Speed and brightness follow how far through the section we are.
    pub fn climb(&mut self, s: &DirectorSettings, progress: f32, auto: &mut [Layer], beat: f64) {
        for si in 0..self.slots.len() {
            let ramp = self.slots[si].ramp;
            if ramp.is_none() {
                continue;
            }
            let f = self.slots[si].base.as_ref().map_or(1.0, |g| at_most(s, g, ramp.speed_at(progress)));
            if (f - self.slots[si].speed).abs() > 0.04 {
                if let Some(base) = self.slots[si].base.clone() {
                    let (idx, old) = (si * 2 + self.slots[si].cur, self.slots[si].speed);
                    if let Some(c) = auto[idx].clips[0].as_mut() {
                        c.generator = playbook::scale_speed(&base, f);
                    }
                    // Keep the effect's phase where it was while it speeds up.
                    auto[idx].trigger_beat = beat - (beat - auto[idx].trigger_beat) * (old / f) as f64;
                    self.slots[si].speed = f;
                }
            }
        }
    }

    /// Flash-safe is a promise to the people in the room. However it got here,
    /// and be it only while it fades out: nothing that strobes stays on the
    /// lights. What is there instead comes at once.
    pub fn no_strobes(&mut self, auto: &mut [Layer]) {
        if auto.iter().any(strobes) {
            for l in auto.iter_mut().filter(|l| strobes(l)) {
                (l.active, l.opacity) = (None, 0.0);
            }
            self.melt_over(AT_ONCE_BEATS);
        }
    }

    /// How bright each is, `dbeat` beats on, and the crossfades.
    pub fn light(&mut self, s: &DirectorSettings, inp: &Input, h: &Light, dbeat: f32, auto: &mut [Layer]) {
        // Levels and the crossfade.
        for si in 0..self.slots.len() {
            let sl0 = &self.slots[si];
            let support = self.support_gain(s, sl0, inp);
            let mut level = h.energy.powf(0.8) * role_gain(sl0.role) * h.duck * sl0.move_level * sl0.ramp.level_at(h.climb) * support;
            level = drop_level(level, sl0.role, inp.drop);
            if let Some(k) = h.impact {
                // The impact: everything hits hard, easing down over the bar.
                level = level + (1.0 - level) * k * if sl0.role == Role::Motion { 0.4 } else { 1.0 };
            }
            level *= without_bass(sl0.role, h.bass_out) * (1.0 - h.dark);
            let sl = &mut self.slots[si];
            sl.fade = (sl.fade + dbeat / sl.fade_beats.max(0.01)).min(1.0);
            let (new, old) = (si * 2 + sl.cur, si * 2 + 1 - sl.cur);
            if auto[new].active.is_some() {
                auto[new].opacity = level * sl.fade;
            }
            if auto[old].active.is_some() {
                auto[old].opacity = level * (1.0 - sl.fade);
                if sl.fade >= 1.0 {
                    auto[old].active = None;
                    auto[old].opacity = 0.0;
                }
            }
        }
        let eyes = if s.before_drop == BeforeDrop::Eyes { h.dark * EYES * h.duck } else { 0.0 };
        for l in &mut auto[self.slots.len() * 2..] {
            l.opacity = eyes;
            l.active = (eyes > 0.0).then_some(0);
        }
    }

    /// What each is doing: what it is, and the effect's name.
    pub fn now(&self, auto: &[Layer]) -> Vec<(String, String)> {
        self
            .slots
            .iter()
            .enumerate()
            .map(|(si, sl)| {
                let what = match &sl.group {
                    Some(g) => format!("{} · {}", sl.role.name(), g),
                    None => sl.role.name().to_string(),
                };
                // (Kept off this group: it does nothing there.)
                let off = sl.group.as_deref().is_some_and(|g| auto[si * 2 + sl.cur].on_groups(&|x| x == g).0 <= 0.0);
                (what, if off { "—".into() } else { sl.name.clone() })
            })
            .collect()
    }
}
