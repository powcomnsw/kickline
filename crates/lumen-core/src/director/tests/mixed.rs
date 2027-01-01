//! Auto with everything thrown together at random: settings, songs and presses
//! in ways nobody would think of trying. What was promised holds all the same.
//!
//! (Four of the six faults an audit found in December 2026 were two features
//! that got in each other's way. Each had its tests, and passed them.)
//!
//! One that fails says its number and what was done. That one alone again:
//! `MIX=1234 cargo test -p lumen-core whatever_is_mixed -- --nocapture`, and
//! many more than usual: `MIXES=20000 cargo test --release …`.

use super::super::order::OwnOrder;
use super::*;
use crate::choreography::BeforeDrop;
use crate::playbook::Drops;
use crate::scenes;
use crate::stage_look::{StageLook, PREFIX};
use Section::*;

/// Throws the same numbers every time.
struct Dice(u64);

impl Dice {
    fn new(n: u64) -> Dice {
        Dice((n + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15))
    }

    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 33) as usize % n
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    fn share(&mut self) -> f32 {
        self.below(1001) as f32 / 1000.0
    }

    fn of<T: Clone>(&mut self, v: &[T]) -> T {
        v[self.below(v.len())].clone()
    }

    /// Some of these, mixed up.
    fn some(&mut self, v: &[String], at_most: usize) -> Vec<String> {
        let mut v = v.to_vec();
        (0..self.below(at_most + 1).min(v.len())).map(|_| v.remove(self.below(v.len()))).collect()
    }
}

pub(super) const GROUPS: [&str; 6] = ["Head", "Eye left", "Eye right", "Mouth", "Brow left", "Brow right"];
/// Effect files: id, the parts it suits, whether it strobes.
pub(super) const FILES: [(&str, &str, &str, &str, bool); 3] = [("waves", "motion", ANY, PANEL, false), ("sparks", "accent", ANY, PANEL, false), ("blinder", "motion", ANY, PANEL, true)];

pub(super) struct Mixed {
    pub(super) r: Rig,
    d: Dice,
    pub(super) part: Section,
    beats_in: u32,
    part_beats: u32,
    /// Something is done about once in so many beats. (Some of what goes wrong needs a while with nothing.)
    every: usize,
    /// What was done, for one that fails.
    done: Vec<String>,
    /// The look of each part that had the last turn in its order.
    had: [Option<String>; 5],
    changed_at: f64,
    /// When each part was left.
    left_at: [f64; 5],
}

impl Mixed {
    pub(super) fn new(n: u64) -> Mixed {
        let mut d = Dice::new(n);
        let mut r = Rig::new();
        r.d.seed(n);
        r.s = DirectorSettings { on: true, ..Default::default() };
        r.groups = d.some(&GROUPS.map(String::from), 6);
        let mut m = Mixed { r, d, part: Groove, beats_in: 0, part_beats: 32, every: 6, done: vec![], had: Default::default(), changed_at: 0.0, left_at: [f64::MIN; 5] };
        for _ in 0..m.d.below(12) {
            m.set_something();
        }
        // One in three goes by an order of his own, in every part.
        if m.d.one_in(3) {
            for part in Section::ALL {
                m.order(part);
            }
        }
        m.every = m.d.of(&[4, 8, 16, 40, 100]);
        m
    }

    fn say(&mut self, what: impl std::fmt::Display) {
        self.done.push(format!("beat {:.1}: {what}", self.r.beat));
    }

    fn everything_for(&self, part: Section) -> Vec<String> {
        self.r.s.in_order(part)
    }

    fn order(&mut self, part: Section) {
        let all = self.everything_for(part);
        let o = &mut self.r.s.own_order[part.index()];
        *o = OwnOrder { on: !self.d.one_in(5), list: self.d.some(&all, all.len()) };
        let said = format!("own order of {part:?} {}: {:?}", o.on, o.list);
        self.say(said);
    }

    /// One setting, as the pages can change it.
    fn set_something(&mut self) {
        let part = self.d.of(&Section::ALL);
        let all = self.everything_for(part);
        let s = &mut self.r.s;
        let d = &mut self.d;
        let said = match d.below(18) {
            0 => {
                s.flash_safe = !s.flash_safe;
                format!("Flash-safe {}", s.flash_safe)
            }
            1 => {
                s.energy = d.share();
                format!("energy {}", s.energy)
            }
            2 => {
                s.genre = d.of(&Genre::ALL);
                format!("{:?}", s.genre)
            }
            3 => {
                s.change_bars = d.of(&[1, 2, 4, 8, 16]);
                format!("change_bars {}", s.change_bars)
            }
            4 => {
                s.before_drop = d.of(&[BeforeDrop::Nothing, BeforeDrop::Dark, BeforeDrop::Eyes]);
                s.before_drop_beats = d.of(&[1, 2, 4, 8]);
                format!("before a drop {:?} {}", s.before_drop, s.before_drop_beats)
            }
            5 => {
                s.drops_develop = !s.drops_develop;
                format!("long drops develop {}", s.drops_develop)
            }
            6 => {
                s.track_theme = !s.track_theme;
                format!("themes {}", s.track_theme)
            }
            7 => {
                s.palettes = !s.palettes;
                format!("colours by itself {}", s.palettes)
            }
            8 | 9 => return self.order(part),
            10 | 11 => {
                let looks: Vec<String> = all.iter().filter(|l| !l.contains(':')).cloned().collect();
                s.off_looks = d.some(&looks, looks.len());
                format!("switched off: {:?}", s.off_looks)
            }
            12 => {
                let looks: Vec<String> = all.iter().filter(|l| !l.contains(':')).cloned().collect();
                (s.fav_looks, s.less_looks) = (d.some(&looks, 3), d.some(&looks, 3));
                format!("more of {:?}, less of {:?}", s.fav_looks, s.less_looks)
            }
            13 => {
                let looks: Vec<String> = playbook::looks_for(Drop).map(|l| l.id.to_string()).collect();
                s.drop_looks = d.some(&looks, 6).into_iter().map(|l| (l, d.of(&[Drops::Any, Drops::NotBiggest, Drops::OnlyBiggest]))).collect();
                format!("in which drops: {:?}", s.drop_looks)
            }
            14 => {
                s.library_effects = d.some(&FILES.map(|f| f.0.to_string()), 3);
                format!("effect files {:?}", s.library_effects)
            }
            15 | 16 => {
                let effects = ["Kick flash", "Beat pulse", "Breathe", "Solid", "Strobe", "Meteor"];
                let pieces: Vec<(&str, &str, u8, f32)> = (0..1 + d.below(4)).map(|_| (d.of(&GROUPS), d.of(&effects), d.below(4) as u8, 0.3 + 0.7 * d.share())).collect();
                let id = d.of(&["a", "b", "c", "d"]);
                s.stage_looks.retain(|l| l.id != id);
                let mut l = StageLook::new(id, id, part, &pieces);
                l.on = !d.one_in(5);
                l.drops = d.of(&[Drops::Any, Drops::NotBiggest, Drops::OnlyBiggest]);
                s.stage_looks.push(l);
                format!("a look of the stage's own, {id} for {part:?}: {pieces:?}")
            }
            _ => {
                let looks: Vec<String> = playbook::calm_looks().map(|l| l.id.to_string()).collect();
                s.calm_looks = d.some(&looks, 4);
                format!("between tracks {:?}", s.calm_looks)
            }
        };
        self.say(said);
    }

    /// Something the DJ or the music does.
    fn do_something(&mut self) {
        match self.d.below(18) {
            0..=2 => self.set_something(),
            16 | 17 => {
                self.r.s.flash_safe = !self.r.s.flash_safe;
                self.say(format!("Flash-safe {}", self.r.s.flash_safe));
                if !self.r.s.flash_safe && self.d.one_in(2) {
                    let what = self.d.of(&["drop-strobe", "drop-strobe-rainbow", "build-strobe", "fx:blinder"]);
                    self.r.d.preview = Some(what.into());
                    self.say(format!("tried by hand: {what}"));
                }
            }
            3 | 4 => {
                self.r.d.hold(!self.r.d.held());
                self.say(format!("Hold {}", self.r.d.held()));
            }
            5 | 6 => {
                self.r.d.skip = true;
                self.say("Skip");
            }
            7 => {
                let part = self.d.of(&Section::ALL);
                let own: Vec<String> = self.r.s.stage_looks.iter().map(|l| l.engine_id()).collect();
                let what = if !own.is_empty() && self.d.one_in(2) { self.d.of(&own) } else { self.d.of(&self.everything_for(part)) };
                self.r.d.preview = Some(what.clone());
                self.say(format!("tried by hand: {what}"));
            }
            8 => {
                // (As the button does it.)
                let now = self.r.d.look_name.clone();
                if playbook::find(&now).is_some() && !self.r.s.off_looks.contains(&now) {
                    self.r.s.off_looks.push(now.clone());
                    self.say(format!("Never use {now}"));
                }
            }
            9 => {
                self.r.steady = !self.r.steady;
                self.say(format!("the beat is sure {}", self.r.steady));
            }
            10 => {
                self.r.idle = !self.r.idle;
                self.say(format!("between tracks {}", self.r.idle));
            }
            11 => {
                self.r.user = !self.r.user;
                self.say(format!("a layer of his own plays {}", self.r.user));
            }
            12 => {
                self.r.groups = self.d.some(&GROUPS.map(String::from), 6);
                self.say(format!("groups {:?}", self.r.groups));
            }
            13 => {
                self.r.drops = 0;
                self.r.d.new_track(self.d.of(&[2.0, 8.0, 32.0]));
                self.say("the next track");
            }
            14 => {
                let on = self.d.one_in(2);
                self.r.d.mixing(on);
                self.say(format!("in a mix {on}"));
            }
            _ => {
                self.r.d.hit();
                self.say("a hit");
            }
        }
    }

    fn next_part(&mut self) {
        let next = match self.part {
            Groove => vec![Melodic, BuildUp, Drop, Pause],
            Melodic => vec![BuildUp, Groove, Pause],
            BuildUp => vec![Drop, Drop, Pause, Melodic],
            Pause => vec![Drop, Groove, BuildUp],
            Drop => vec![Groove, Melodic, Pause, BuildUp],
        };
        self.left_at[self.part.index()] = self.r.beat;
        self.part = self.d.of(&next);
        self.beats_in = 0;
        self.part_beats = match self.part {
            Pause => self.d.of(&[1, 2, 4, 8]),
            Drop => self.d.of(&[8, 32, 64, 128]),
            _ => self.d.of(&[3, 16, 32, 64]),
        };
        let known = self.d.one_in(2);
        self.r.drop = (self.part == Drop && known).then(|| self.d.of(&[0.5, 0.8, 1.0]));
        self.r.drops += (self.part == Drop) as u32;
        self.r.part_ahead = known.then_some(self.part_beats as f32 / 4.0);
        self.r.drop_ahead = None;
        self.say(format!("{:?} for {} beats{}", self.part, self.part_beats, if known { ", known beforehand" } else { "" }));
    }

    /// May Auto play this now? Said here in the DJ's terms, not asked of Auto.
    /// `rather`: nor is there anything else against it.
    fn may(&self, what: &str, rather: bool) -> bool {
        let s = &self.r.s;
        let drop = |d: Drops| !rather || self.part != Drop || d.suit(self.r.drop);
        if let Some(own) = what.strip_prefix(PREFIX) {
            return s.stage_looks.iter().any(|l| l.id == own && l.on && l.pieces.iter().any(|p| self.r.groups.contains(&p.group)) && !(s.flash_safe && l.strobe()) && (!rather || self.r.steady || !l.needs_beat()) && drop(l.drops));
        }
        if let Some(file) = what.strip_prefix("fx:") {
            return s.library_effects.iter().any(|e| e == file) && !(s.flash_safe && FILES.iter().any(|f| f.0 == file && f.4));
        }
        let Some(l) = playbook::find_any(what) else { return false };
        !s.off_looks.iter().any(|o| o == what) && !(s.flash_safe && l.strobe()) && (!rather || self.r.steady || !l.needs_beat()) && drop(s.drops(l))
    }

    /// A twentieth of a beat, and whether every promise was kept.
    fn step_and(&mut self, look: impl FnMut(&Rig, &Input)) -> Result<(), String> {
        let (was, held, idle_was, asked, picks) = (self.r.d.look_name.clone(), self.r.d.held(), self.r.d.stand.calm(), self.r.d.preview.clone(), self.r.d.picked);
        // (Nor has one of the effect files in it been unticked.)
        let files_there = self.r.d.slots.iter().all(|s| !matches!(&s.base, Some(Generator::Library(f)) if !self.may(&format!("fx:{}", f.id), true)));
        let was_ok = (self.may(&was, true) || idle_was) && files_there;
        let may_stay = (self.may(&was, false) || idle_was) && files_there;
        self.r.step_and(self.part, self.beats_in, look);
        let (now, why) = (self.r.d.look_name.clone(), self.r.d.why());
        let by_hand = asked.is_some() && why == "asked for by hand";

        // Something always plays (but for a look that is meant to be dark), and
        // Flash-safe keeps out what strobes, whoever asked for it.
        let dark = playbook::find_any(&now).is_some_and(|l| l.moves().next().is_none());
        if !dark && self.r.auto.iter().all(|l| l.active.is_none()) {
            return Err(format!("nothing plays at all, with {now} on"));
        }
        if self.r.s.flash_safe {
            // (What is on the lights, not what it is called.)
            let strobes = |l: &&Layer| l.active.is_some() && l.opacity > 0.0 && l.clips.iter().flatten().any(|c| scenes::tags_for(&c.name).strobe || matches!(&c.generator, Generator::Library(f) if FILES.iter().any(|x| x.0 == f.id && x.4)));
            if let Some(l) = self.r.auto.iter().find(strobes) {
                return Err(format!("{:?} strobes at {:.2}, with Flash-safe on and {now} playing", l.clips[0].as_ref().map(|c| &c.name), l.opacity));
            }
        }
        // (Picked again while it is on: it has had its turn all the same.)
        if now == was && self.r.d.picked == picks {
            return Ok(());
        }
        let since = self.r.beat - self.changed_at;
        self.changed_at = self.r.beat;
        self.say(format!("   {was} -> {now} ({why})"));
        // Hold keeps the look, as long as it may be played and the music goes on.
        if now != was && held && !by_hand && may_stay && !was.is_empty() && idle_was == self.r.idle && !self.r.idle {
            return Err(format!("{was} was held, and {now} came ({why})"));
        }
        if !self.r.idle && !by_hand && !self.may(&now, false) && self.everything_for(self.part).iter().any(|l| self.may(l, false)) {
            return Err(format!("{now} came ({why}), which may not play: others may"));
        }
        // In an order of his own: the next in it, and none left out without a
        // reason. (Back in a part left a moment ago, the look it had goes on.)
        let had = self.had[self.part.index()].as_deref() == Some(&now);
        // (Auto counts from its own step, a twentieth of a beat after the part went.)
        let back = why == "back to the part before" || had && self.r.beat - self.left_at[self.part.index()] < BACK_BEATS + 0.1;
        if !self.r.idle && !by_hand && self.r.s.own_order[self.part.index()].on && !back {
            let all = self.everything_for(self.part);
            let from = self.had[self.part.index()].as_ref().and_then(|h| all.iter().position(|x| x == h)).map_or(0, |i| i + 1);
            let turn = |rather: bool| (0..all.len()).map(|k| &all[(from + k) % all.len()]).find(|l| self.may(l, rather));
            if let Some(due) = turn(true).or_else(|| turn(false)).filter(|due| **due != now) {
                return Err(format!("{due} was due in his own order, and {now} came ({why}); had {:?} of {all:?}", self.had[self.part.index()]));
            }
        }
        // It doesn't flicker from one to the next.
        if now != was && !self.r.idle && since < 2.0 && matches!(why, "its bars were up" | "the beat is unsure" | "switched off") && was_ok {
            return Err(format!("{was} had only {since:.2} beats ({why})"));
        }
        // (One that was tried by hand has had its turn, between tracks too.)
        if (!self.r.idle || by_hand) && self.everything_for(self.part).contains(&now) {
            self.had[self.part.index()] = Some(now);
        }
        Ok(())
    }

    /// `beats` of it. What went wrong, if something did.
    fn play(&mut self, beats: u32) -> Result<(), String> {
        self.play_and(beats, |_, _| {})
    }

    pub(super) fn play_and(&mut self, beats: u32, mut look: impl FnMut(&Rig, &Input)) -> Result<(), String> {
        for _ in 0..beats {
            if self.beats_in >= self.part_beats {
                self.next_part();
            }
            if self.d.one_in(self.every) {
                self.do_something();
            }
            for _ in 0..20 {
                self.step_and(&mut look)?;
            }
            self.beats_in += 1;
        }
        Ok(())
    }
}

#[test]
fn whatever_is_mixed_auto_keeps_its_promises() {
    let _t = files(&FILES);
    let number = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok());
    let (one, many) = (number("MIX"), number("MIXES").unwrap_or(200));
    let mut wrong: std::collections::BTreeMap<String, (usize, u64, String)> = Default::default();
    for n in one.map_or(0..many, |n| n..n + 1) {
        let mut m = Mixed::new(n);
        if let Err(e) = m.play(400) {
            // (The same fault again and again is counted, not said again.)
            let kind: String = e.split(['(', ';']).next_back().unwrap_or("").chars().take(40).collect();
            let last = m.done.len().saturating_sub(if one.is_some() { 400 } else { 14 });
            wrong.entry(kind).or_insert_with(|| (0, n, format!("{e}\n  {}", m.done[last..].join("\n  ")))).0 += 1;
        }
    }
    let said: Vec<String> = wrong.values().map(|(times, n, e)| format!("{times} times, first in mix {n}: {e}")).collect();
    assert!(wrong.is_empty(), "\n{}", said.join("\n\n"));
}
