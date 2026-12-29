//! What Auto may do on one group of lights: the DJ's rules for it. The looks
//! are picked as ever; what a rule keeps from a group isn't seen there.

use super::{Director, DirectorSettings, Input, Role};
use crate::composition::Layer;
use crate::sections::Section;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// The rules for one group. As they are to begin with, there are none.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GroupRules {
    /// What may light it: washes, movement, hits on the drums.
    pub wash: bool,
    pub motion: bool,
    pub accent: bool,
    /// The parts of a song it plays in, as `Section::ALL`.
    pub parts: [bool; 5],
    /// Always in the colours of this palette. None: in the look's.
    pub palette: Option<String>,
    /// As bright as it gets (0..1).
    pub brightest: f32,
}

impl Default for GroupRules {
    fn default() -> Self {
        GroupRules { wash: true, motion: true, accent: true, parts: [true; 5], palette: None, brightest: 1.0 }
    }
}

impl GroupRules {
    /// How many things they say.
    pub fn count(&self) -> usize {
        let not = [!self.wash, !self.motion, !self.accent, self.parts.contains(&false), self.palette.is_some(), self.brightest < 0.995];
        not.iter().filter(|n| **n).count()
    }

    fn may(&self, role: Role) -> bool {
        match role {
            Role::Wash => self.wash,
            Role::Motion => self.motion,
            Role::Accent => self.accent,
        }
    }
}

/// How one of Auto's layers is on a group of lights, where that isn't as on the others.
#[derive(Clone, Debug, PartialEq)]
pub struct There {
    pub group: String,
    /// How much of it there is.
    pub level: f32,
    /// Another palette, by name.
    pub palette: Option<String>,
}

/// For a layer: every group that has rules.
pub type ByGroup = Arc<Vec<There>>;

impl DirectorSettings {
    /// The rules for a group.
    pub fn rules(&self, group: &str) -> GroupRules {
        let mut r = self.group_rules.get(group).cloned().unwrap_or_default();
        // (The older way to say "no movement here".)
        r.motion &= !self.off_groups.iter().any(|g| g == group);
        r
    }

    pub fn set_rules(&mut self, group: &str, r: GroupRules) {
        self.off_groups.retain(|g| g != group);
        if r == GroupRules::default() {
            self.group_rules.remove(group);
        } else {
            self.group_rules.insert(group.to_string(), r);
        }
    }

    /// A group has another name: what was said about it goes with it.
    pub fn rename_group(&mut self, from: &str, to: &str) {
        crate::stage_look::rename_group(&mut self.stage_looks, from, to);
        if let Some(r) = self.group_rules.remove(from) {
            self.group_rules.insert(to.to_string(), r);
        }
        for g in self.off_groups.iter_mut().filter(|g| *g == from) {
            *g = to.to_string();
        }
    }
}

/// What a layer of Auto's is, for the rules.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Of(Role),
    /// A piece of one of the stage's own looks: the DJ said himself what this group does in it.
    Piece,
    /// The eyes by themselves, before a drop.
    Eyes,
}

const KINDS: [Kind; 5] = [Kind::Of(Role::Wash), Kind::Of(Role::Motion), Kind::Of(Role::Accent), Kind::Piece, Kind::Eyes];

impl Director {
    /// Tell every layer what it is on the groups that have rules. The part of
    /// the song is the one the look showing is for, so that a group goes off
    /// and comes on with the look: at once in a drop or a pause, else over a beat.
    pub(super) fn by_the_rules(&mut self, s: &DirectorSettings, inp: &Input, dbeat: f32, auto: &mut [Layer]) {
        if s.group_rules.is_empty() {
            if auto.iter().any(|l| !l.by_group.is_empty()) {
                auto.iter_mut().for_each(|l| l.by_group = Default::default());
            }
            self.group_on.clear();
            return;
        }
        let part = self.shown.unwrap_or(inp.section);
        let at_once = matches!(part, Section::Pause | Section::Drop);
        let mut lists: [Vec<There>; KINDS.len()] = Default::default();
        for (group, r) in s.group_rules.iter().filter(|(g, _)| inp.groups.contains(g)) {
            let want = if inp.idle || r.parts[part.index()] { 1.0f32 } else { 0.0 };
            let on = self.group_on.entry(group.clone()).or_insert(want);
            *on = if at_once { want } else { *on + (want - *on).clamp(-dbeat, dbeat) };
            for (kind, list) in KINDS.iter().zip(&mut lists) {
                let level = match kind {
                    Kind::Of(role) => if r.may(*role) { *on } else { 0.0 },
                    Kind::Piece => 1.0,
                    Kind::Eyes => *on,
                };
                let (level, palette) = (level * r.brightest.clamp(0.0, 1.0), r.palette.clone().filter(|_| *kind != Kind::Eyes));
                list.push(There { group: group.clone(), level, palette });
            }
        }
        let lists = lists.map(Arc::new);
        let slots = self.slots.len();
        for (i, l) in auto.iter_mut().enumerate() {
            let kind = if i >= slots * 2 { Kind::Eyes } else if self.slots[i / 2].piece[i % 2] { Kind::Piece } else { Kind::Of(self.slots[i / 2].role) };
            l.by_group = KINDS.iter().position(|k| *k == kind).map(|k| lists[k].clone()).unwrap_or_default();
        }
    }
}

impl Layer {
    /// How much of it there is on lights that are in these groups, and the
    /// palette it has there if that is another.
    pub fn on_groups(&self, are_in: &dyn Fn(&str) -> bool) -> (f32, Option<&str>) {
        let mut out = (1.0, None);
        for t in self.by_group.iter().filter(|t| are_in(&t.group)) {
            out = (out.0 * t.level, out.1.or(t.palette.as_deref()));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{looks_of, Rig};
    use super::*;
    use crate::playbook;
    use crate::sections::Section::*;
    use crate::stage_look::StageLook;

    fn stage(rules: GroupRules) -> Rig {
        let mut r = Rig::new();
        r.groups = ["Body", "Eyes"].map(String::from).to_vec();
        r.s.set_rules("Eyes", rules);
        r
    }

    /// The most light one role can give a group, by the layers that are on.
    fn most(r: &Rig, role: Role, group: &str) -> f32 {
        let lit = |i: usize, l: &Layer| {
            let sl = &r.d.slots[i / 2];
            let aimed = sl.group.as_deref().is_none_or(|g| g == group);
            if sl.role == role && aimed && l.active.is_some() { l.opacity * l.on_groups(&|g| g == group).0 } else { 0.0 }
        };
        r.auto.iter().take(r.d.slots.len() * 2).enumerate().map(|(i, l)| lit(i, l)).fold(0.0, f32::max)
    }

    #[test]
    fn a_group_can_be_kept_free_of_washes_movement_or_hits() {
        for (role, rules) in [(Role::Wash, GroupRules { wash: false, ..Default::default() }), (Role::Motion, GroupRules { motion: false, ..Default::default() }), (Role::Accent, GroupRules { accent: false, ..Default::default() })] {
            let mut r = stage(rules);
            // (A look that has all three.)
            let all = playbook::looks_for(Drop).find(|l| l.wash.is_some() && l.motion.is_some() && l.accent.is_some() && !l.strobe()).unwrap().id;
            r.s.off_looks = playbook::looks_for(Drop).map(|l| l.id.to_string()).filter(|l| l != all).collect();
            r.play(Drop, 8);
            for x in [Role::Wash, Role::Motion, Role::Accent] {
                assert!(most(&r, x, "Body") > 0.1, "{} on the others", x.name());
                assert_eq!(most(&r, x, "Eyes") > 0.0, x != role, "{} on the eyes, with {} kept off", x.name(), role.name());
            }
        }
    }

    #[test]
    fn a_group_can_sit_out_parts_of_the_song() {
        let mut parts = [false; 5];
        (parts[BuildUp.index()], parts[Drop.index()]) = (true, true);
        let mut r = stage(GroupRules { parts, ..Default::default() });
        let light = |r: &Rig, g: &str| [Role::Wash, Role::Motion, Role::Accent].map(|x| most(r, x, g)).into_iter().fold(0.0, f32::max);
        r.play(Groove, 8);
        assert!(light(&r, "Body") > 0.1 && light(&r, "Eyes") == 0.0);
        r.play(Drop, 1);
        assert!(light(&r, "Eyes") > 0.5, "at once in the drop");
        // Back in the groove it goes out with the look, gently, and not in one step.
        r.play(Groove, 2);
        let (mut was, mut steepest) = (light(&r, "Eyes"), 0.0f32);
        assert!(was > 0.2, "the drop's look is still there: {was}");
        for n in 0..80 {
            r.step(Groove, 2 + n / 20);
            let now = light(&r, "Eyes");
            steepest = steepest.max(was - now);
            was = now;
        }
        assert!(was == 0.0 && steepest < 0.15, "{was} {steepest}");
    }

    #[test]
    fn a_group_can_have_colours_and_a_brightness_of_its_own() {
        let mut r = stage(GroupRules { palette: Some("Ice".into()), brightest: 0.5, ..Default::default() });
        r.play(Drop, 8);
        for l in r.auto.iter().filter(|l| l.active.is_some()) {
            assert_eq!(l.on_groups(&|g| g == "Eyes"), (0.5, Some("Ice")));
            assert_eq!(l.on_groups(&|g| g == "Body"), (1.0, None));
        }
        // Without rules nothing is said at all.
        r.s.set_rules("Eyes", GroupRules::default());
        r.play(Drop, 1);
        assert!(r.s.group_rules.is_empty() && r.auto.iter().all(|l| l.by_group.is_empty()));
    }

    /// A look the DJ made for this stage says what each group does in it. The
    /// rules are about what Auto comes up with; only the colours and the
    /// brightness go for both.
    #[test]
    fn a_look_made_for_the_stage_plays_as_it_was_made() {
        let mut r = stage(GroupRules { motion: false, parts: [false; 5], brightest: 0.8, ..Default::default() });
        r.s.stage_looks = vec![StageLook::new("wink", "Wink", Drop, &[("Eyes", "Bass bloom", 0, 1.0)])];
        assert_eq!(looks_of(&mut r, Drop, 1), ["stage:wink"]);
        let l = r.auto.iter().find(|l| l.active.is_some() && l.target.as_deref() == Some("Eyes")).unwrap();
        assert_eq!(l.on_groups(&|g| g == "Eyes").0, 0.8);
        // The next one is Kickline's again.
        assert!(looks_of(&mut r, Drop, 1)[0].starts_with("drop-"));
        assert_eq!(most(&r, Role::Motion, "Eyes"), 0.0);
    }

    /// Movement leads on the group that carries it. If that one may not move, all the others do in full.
    #[test]
    fn the_lead_goes_to_the_others_when_the_group_that_has_it_may_not_move() {
        use crate::roles::StageRole;
        let mut r = Rig::new();
        r.groups = ["Body", "Path"].map(String::from).to_vec();
        r.roles.set("Path", Some(StageRole::Path));
        let of = playbook::looks_for(Drop).find(|l| !l.strobe() && l.motion.is_some_and(|m| playbook::lead_for(m.effect) == StageRole::Path)).unwrap().id;
        r.s.off_looks = playbook::looks_for(Drop).map(|l| l.id.to_string()).filter(|l| l != of).collect();
        r.play(Drop, 8);
        let supports = most(&r, Role::Motion, "Body");
        r.s.set_rules("Path", GroupRules { motion: false, ..Default::default() });
        r.play_from(Drop, 8, 1);
        assert!(most(&r, Role::Motion, "Body") > supports * 1.3, "{} after {supports}", most(&r, Role::Motion, "Body"));
    }

    #[test]
    fn the_rules_are_saved_and_go_with_the_groups_name() {
        let mut s = DirectorSettings::default();
        assert!(!serde_json::to_string(&s).unwrap().contains("group_rules"));
        let rules = GroupRules { wash: false, palette: Some("Ice".into()), ..Default::default() };
        assert_eq!((GroupRules::default().count(), rules.count()), (0, 2));
        s.set_rules("Eyes", rules.clone());
        s.off_groups = vec!["Mouth".into()];
        let mut back: DirectorSettings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
        back.rename_group("Eyes", "Windows");
        back.rename_group("Mouth", "Door");
        assert_eq!((back.rules("Windows"), back.rules("Eyes")), (rules, GroupRules::default()));
        // "Keep Auto's motion off this group", as it was said before there were rules.
        assert!(!back.rules("Door").motion && back.rules("Mouth").motion);
        back.set_rules("Door", GroupRules::default());
        assert!(back.off_groups.is_empty());
    }
}
