//! Auto, step by step: what it does and doesn't, in the order it was learnt.

use super::*;
use crate::audio::AudioBand;
use crate::choreography::BeforeDrop;
use crate::generator::Generator;
use crate::palette::Paint;
use crate::playbook::{Drops, Often};

mod mixed;
mod yardstick;

pub(super) struct Rig {
    pub(super) d: Director,
    pub(super) s: DirectorSettings,
    pub(super) auto: Vec<Layer>,
    pub(super) pal: Palettes,
    audio: AudioBands,
    pub(super) beat: f64,
    pub(super) groups: Vec<String>,
    user: bool,
    phrase: crate::set::Phrase,
    steady: bool,
    drops: u32,
    pub(super) roles: crate::roles::RoleMap,
    pub(super) idle: bool,
    part_ahead: Option<f32>,
    drop_ahead: Option<f32>,
    pub(super) drop: Option<f32>,
    pub(super) shapes: Vec<(String, crate::shape::Shape)>,
}

impl Rig {
    pub(super) fn new() -> Self {
        let mut d = Director::default();
        d.seed(7);
        Rig { d, s: DirectorSettings { on: true, track_theme: false, drops_develop: false, ..Default::default() }, auto: Vec::new(), pal: Palettes::default(), audio: AudioBands::default(), beat: 0.0, groups: Vec::new(), user: false, phrase: Default::default(), steady: true, drops: 0, roles: Default::default(), idle: false, part_ahead: None, drop_ahead: None, drop: None, shapes: Vec::new() }
    }

    /// Play `beats` beats of a section (20 steps a beat). Returns the effect names seen.
    pub(super) fn play(&mut self, section: Section, beats: u32) -> Vec<String> {
        self.play_from(section, 0, beats)
    }

    /// The same, when `from` beats of it have already gone.
    pub(super) fn play_from(&mut self, section: Section, from: u32, beats: u32) -> Vec<String> {
        let mut seen: Vec<String> = Vec::new();
        for b in 0..beats * 20 {
            self.step(section, from + b / 20);
            for (_, n) in &self.d.now {
                if !n.is_empty() && !seen.contains(n) {
                    seen.push(n.clone());
                }
            }
        }
        seen
    }

    /// A twentieth of a beat.
    pub(super) fn step(&mut self, section: Section, beats_in: u32) {
        self.step_and(section, beats_in, |_, _| {});
    }

    /// The same, and a look at it with what it was told.
    pub(super) fn step_and(&mut self, section: Section, beats_in: u32, mut look: impl FnMut(&Rig, &Input)) {
        self.audio.set(AudioBand::Level, 0.7);
        self.phrase.update(self.beat, None, 4);
        let inp = Input { audio: &self.audio, beat: self.beat, section, beats_in, groups: &self.groups, user_playing: self.user, phrase: self.phrase, steady: self.steady, drops: self.drops, roles: &self.roles, idle: self.idle, part_ahead: self.part_ahead, drop_ahead: self.drop_ahead, drop: self.drop, shapes: &self.shapes };
        self.d.step(&self.s, &inp, &mut self.auto, &mut self.pal);
        look(self, &inp);
        self.beat += 0.05;
        if let Some(b) = &mut self.part_ahead {
            *b -= 0.05 / 4.0;
        }
        if let Some(b) = &mut self.drop_ahead {
            *b -= 0.05;
        }
    }
}

#[test]
fn builds_a_wash_accents_and_motion_pairs() {
    let mut r = Rig::new();
    r.play(Section::Groove, 2);
    assert_eq!(r.auto.len(), 6, "wash, accent, motion x2 layers each");
    assert_eq!(r.d.now.len(), 3);
    assert!(r.d.now.iter().all(|(_, n)| !n.is_empty()));
    // With groups, motion runs per group.
    r.groups = vec!["Left".into(), "Right".into()];
    r.play(Section::Groove, 1);
    assert_eq!(r.auto.len(), 8);
    assert_eq!(r.auto.iter().filter(|l| l.target.as_deref() == Some("Left")).count(), 2);
}

fn dragon(r: &mut Rig) {
    r.groups = ["Spine", "Head", "Eyes"].map(String::from).to_vec();
    r.s.flash_safe = false;
    r.s.stage_looks = vec![
        StageLook::new("fire", "Fire breath", Section::Drop, &[("Head", "Bass bloom", 0, 1.0), ("Eyes", "Kick flash", 3, 1.0)]),
        StageLook::new("wing", "Wing beat", Section::Groove, &[("Spine", "Meteor", 1, 0.8)]),
    ];
}

/// The looks a part gets, one after another: `n` times this part, a pause between.
pub(super) fn looks_of(r: &mut Rig, section: Section, n: usize) -> Vec<String> {
    (0..n)
        .map(|_| {
            r.play(Section::Pause, 8);
            r.play(section, 8);
            r.d.look_name.clone()
        })
        .collect()
}

/// The first drop is the stage's own, and then every third one.
#[test]
fn a_stages_own_looks_have_one_turn_in_three_in_their_part() {
    let mut r = Rig::new();
    dragon(&mut r);
    let drops = looks_of(&mut r, Section::Drop, 9);
    let own: Vec<usize> = drops.iter().enumerate().filter(|(_, n)| *n == "stage:fire").map(|x| x.0).collect();
    assert_eq!(own, [0, 3, 6], "{drops:?}");
    assert!(looks_of(&mut r, Section::Melodic, 6).iter().all(|n| !n.starts_with("stage:")), "it has none for that part");
}

/// Everything Auto lights but the eyes by themselves, and those.
fn light(r: &Rig) -> (f32, f32) {
    let n = r.d.slots.len() * 2;
    let of = |l: &[Layer]| l.iter().filter(|l| l.active.is_some()).map(|l| l.opacity).fold(0.0, f32::max);
    (of(&r.auto[..n]), of(&r.auto[n..]))
}

fn up_to_a_drop(r: &mut Rig, beats_left: f32) {
    (r.part_ahead, r.drop_ahead) = (Some(8.0), Some(32.0));
    r.play(Section::BuildUp, (32.0 - beats_left) as u32);
}

/// The build-up peaked on the drop itself, so the drop had nothing left to jump from.
#[test]
fn it_goes_dark_just_before_a_drop_and_the_drop_lights_it_at_once() {
    for beats in BeforeDrop::BEATS {
        let mut r = Rig::new();
        (r.s.before_drop, r.s.before_drop_beats) = (BeforeDrop::Dark, beats);
        up_to_a_drop(&mut r, beats as f32 + 1.0);
        r.play_from(Section::BuildUp, 31 - beats, 1);
        let full = light(&r).0;
        assert!(full > 0.5, "{beats}: up all the way to it: {full}");
        r.play_from(Section::BuildUp, 32 - beats, beats);
        assert_eq!(light(&r).0, 0.0, "{beats}");
        (r.part_ahead, r.drop_ahead, r.drop) = (None, None, Some(1.0));
        r.play(Section::Drop, 1);
        assert!(light(&r).0 > full, "{beats}: {} after {full}", light(&r).0);
    }
}

/// With eyes on the stage they are what is left, white; without, it is dark.
#[test]
fn only_the_eyes_are_left_before_a_drop() {
    for eyes in [true, false] {
        let mut r = Rig::new();
        r.groups = ["Head", "Eyes"].map(String::from).to_vec();
        if eyes {
            r.roles.set("Eyes", Some(crate::roles::StageRole::Eyes));
        }
        up_to_a_drop(&mut r, 1.0);
        assert_eq!(light(&r), (0.0, if eyes { slots::EYES } else { 0.0 }));
        (r.part_ahead, r.drop_ahead) = (None, None);
        r.play(Section::Drop, 1);
        assert_eq!(light(&r).1, 0.0);
    }
}

/// Turned back, or lost in the track: the lights don't wait in the dark for it.
#[test]
fn a_drop_that_does_not_come_brings_the_lights_back() {
    for what in ["turned back", "lost"] {
        let mut r = Rig::new();
        up_to_a_drop(&mut r, 1.0);
        assert_eq!(light(&r).0, 0.0);
        (r.part_ahead, r.drop_ahead) = if what == "lost" { (None, None) } else { (Some(6.0), Some(24.0)) };
        r.play_from(Section::BuildUp, 31, if what == "lost" { 3 } else { 1 });
        assert!(light(&r).0 > 0.5, "{what}: {}", light(&r).0);
    }
}

/// Off, held by hand, or with another track coming in, it plays on; and so
/// it does before any other part.
#[test]
fn it_only_goes_dark_when_it_should() {
    let on = |change: &dyn Fn(&mut Rig)| {
        let mut r = Rig::new();
        up_to_a_drop(&mut r, 3.0);
        change(&mut r);
        r.play_from(Section::BuildUp, 29, 2);
        light(&r).0
    };
    assert_eq!(on(&|_| {}), 0.0);
    assert!(on(&|r| r.s.before_drop = BeforeDrop::Nothing) > 0.5);
    assert!(on(&|r| r.d.hold(true)) > 0.5);
    assert!(on(&|r| r.d.mixing(true)) > 0.5);
    assert!(on(&|r| r.drop_ahead = None) > 0.5, "another part is next");
}

/// The next track was heard just then, and the lights flashed up a beat before the drop.
#[test]
fn a_mix_noticed_in_the_dark_does_not_end_it() {
    let mut r = Rig::new();
    up_to_a_drop(&mut r, 1.0);
    r.d.mixing(true);
    r.play_from(Section::BuildUp, 31, 1);
    assert_eq!(light(&r).0, 0.0);
}

/// A last kick in the gap used up the drop's own hit.
#[test]
fn a_kick_in_the_gap_is_not_the_drop() {
    let mut r = Rig::new();
    up_to_a_drop(&mut r, 1.0);
    r.d.hit();
    r.play_from(Section::BuildUp, 31, 1);
    assert_eq!(light(&r).0, 0.0);
    (r.part_ahead, r.drop_ahead) = (None, None);
    r.play(Section::Drop, 1);
    assert!(r.d.landing.impact_until > r.beat, "the drop hits");
}

/// Every eight bars a long drop swapped its look for one that had nothing to do with it.
#[test]
fn a_long_drop_turns_its_look_round_then_recolours_it_then_moves_on() {
    for off in ["drop-chase", "drop-bass-meter", "drop-bounce", "drop-bass-sweep"] {
        let mut r = Rig::new();
        r.s.drops_develop = true;
        r.s.off_looks = playbook::looks_for(Section::Drop).filter(|l| l.id != off && l.id != "drop-flash").map(|l| l.id.to_string()).collect();
        r.play(Section::Pause, 8);
        let mut seen: Vec<(String, u8)> = Vec::new();
        for bar in 0..32 {
            r.play_from(Section::Drop, bar * 4, 4);
            let now = (r.d.look_name.clone(), r.d.turn);
            if seen.last() != Some(&now) {
                seen.push(now);
            }
            assert!(light(&r).0 > 0.3, "never dark on the way: {}", light(&r).0);
        }
        let first = seen[0].0.clone();
        assert_eq!(seen[1..3], [(first.clone(), 1), (first.clone(), 2)], "{seen:?}");
        assert_ne!(seen[3].0, first, "{seen:?}");
    }
}

/// The effect goes on from where it was: only its direction or colour changes.
#[test]
fn a_turned_look_keeps_its_place_and_its_layers() {
    let mut r = Rig::new();
    r.s.drops_develop = true;
    r.d.preview = None;
    r.s.off_looks = playbook::looks_for(Section::Drop).filter(|l| l.id != "drop-chase").map(|l| l.id.to_string()).collect();
    r.play(Section::Drop, 28);
    let at = |r: &Rig| {
        let i = r.d.slots.iter().position(|s| s.role == Role::Motion).unwrap();
        let l = &r.auto[i * 2 + r.d.slots[i].cur];
        (l.trigger_beat, l.mirrored)
    };
    let was = at(&r);
    r.play_from(Section::Drop, 28, 8);
    assert_eq!(at(&r), (was.0, !was.1));
    // The next look isn't mirrored for that.
    r.play(Section::Pause, 8);
    r.play(Section::Groove, 8);
    assert!(r.auto.iter().filter(|l| l.active.is_some()).all(|l| !l.mirrored));
}

/// One tried by hand, and one of the stage's own, stay in the colours they were given.
#[test]
fn the_djs_own_look_is_turned_but_not_recoloured() {
    let mut r = Rig::new();
    dragon(&mut r);
    r.s.drops_develop = true;
    let spine = crate::stage_look::Piece { group: "Spine".into(), effect: "Meteor".into(), ..r.s.stage_looks[0].pieces[0].clone() };
    r.s.stage_looks[0].pieces.push(spine);
    r.play(Section::Pause, 8);
    let mut turns = Vec::new();
    for bar in 0..20 {
        r.play_from(Section::Drop, bar * 4, 4);
        if r.d.look_name == "stage:fire" && !turns.contains(&r.d.turn) {
            turns.push(r.d.turn);
        }
    }
    assert_eq!(turns, [0, 1]);
}

fn a_track(r: &mut Rig) -> Vec<(Section, String, usize)> {
    r.d.new_track(4.0);
    [Section::Groove, Section::Melodic, Section::BuildUp, Section::Drop, Section::Melodic, Section::Groove, Section::BuildUp, Section::Drop]
        .into_iter()
        .map(|s| {
            r.play(s, 32);
            (s, r.d.look_name.clone(), r.pal.active)
        })
        .collect()
}

/// Looks were shuffled, so nothing in a track had to do with anything else in it.
#[test]
fn a_tracks_parts_open_with_its_theme_and_its_colours_come_back() {
    let mut r = Rig::new();
    r.s.track_theme = true;
    let mut themes = Vec::new();
    for _ in 0..12 {
        let t = a_track(&mut r);
        let theme = r.d.theme().unwrap();
        let on = t.iter().filter(|(_, l, _)| playbook::find(l).is_some_and(|l| theme.has(l))).count();
        assert!(on >= 6, "{}: {on} of {}: {t:?}", theme.name(), t.len());
        for (i, j) in [(0, 5), (1, 4), (2, 6), (3, 7)] {
            assert_eq!(t[i].2, t[j].2, "the colours come back: {t:?}");
            assert_ne!(t[i].1, t[j].1, "but not the same look: {t:?}");
        }
        assert_ne!(themes.last(), Some(&theme), "another track, another theme");
        themes.push(theme);
    }
    themes.sort_by_key(|t| t.name());
    themes.dedup();
    assert_eq!(themes.len(), 4, "they all have their turn");
}

/// What is switched off stays off, theme or not.
#[test]
fn a_theme_never_plays_what_is_switched_off() {
    let mut r = Rig::new();
    r.s.track_theme = true;
    r.s.off_looks = playbook::LOOKS.iter().filter(|l| l.moves().any(|m| matches!(m.effect, "Radar" | "Chase" | "Meteor"))).map(|l| l.id.to_string()).collect();
    r.s.off_palettes = vec!["Fire".into(), "Ice".into()];
    for _ in 0..8 {
        for (_, l, p) in a_track(&mut r) {
            assert!(!r.s.off_looks.contains(&l), "{l}");
            assert!(!r.s.off_palettes.contains(&r.pal.list[p].name));
        }
    }
}

/// Shows saved before there were these open with them on.
#[test]
fn an_old_show_has_the_new_settings() {
    let s: DirectorSettings = serde_json::from_str("{}").unwrap();
    assert!((s.before_drop, s.before_drop_beats, s.drops_develop, s.track_theme) == (BeforeDrop::Eyes, 2, true, true));
}

/// Each group does what it was given; a group without a piece, and the whole stage, stay dark.
#[test]
fn a_stages_own_look_plays_each_groups_piece_and_nothing_else() {
    let mut r = Rig::new();
    dragon(&mut r);
    r.play(Section::Pause, 8);
    r.play(Section::Drop, 16);
    assert_eq!(r.d.look_name, "stage:fire");
    let lit: Vec<(Option<&str>, &str)> = r.auto.iter().filter(|l| l.active.is_some() && l.opacity > 0.05).map(|l| (l.target.as_deref(), l.clips[0].as_ref().unwrap().name.as_str())).collect();
    assert_eq!(lit, [(Some("Head"), "Bass bloom"), (Some("Eyes"), "Kick flash")]);
    // Its colours are its own: the second drop doesn't shift them.
    r.drops = 1;
    let paint = |r: &mut Rig| r.auto.iter_mut().find(|l| l.active.is_some() && l.target.as_deref() == Some("Eyes")).and_then(|l| l.clips[0].as_mut()?.generator.paint_mut().map(|p| *p));
    assert_eq!(paint(&mut r), Some(crate::palette::Paint::Slot(3)));
}

/// Loading another stage takes them away, and what is showing with them.
#[test]
fn a_stages_own_look_goes_when_it_is_off_or_the_stage_has_changed() {
    for change in [|r: &mut Rig| r.s.stage_looks.clear(), |r: &mut Rig| r.s.stage_looks[0].on = false, |r: &mut Rig| r.s.flash_safe = true] {
        let mut r = Rig::new();
        dragon(&mut r);
        r.s.stage_looks[0].pieces[1].effect = "Strobe".into();
        r.play(Section::Pause, 8);
        r.play(Section::Drop, 8);
        assert_eq!(r.d.look_name, "stage:fire");
        change(&mut r);
        r.play(Section::Drop, 1);
        assert!(!r.d.look_name.starts_with("stage:"), "{}", r.d.look_name);
        assert!(looks_of(&mut r, Section::Drop, 6).iter().all(|n| n != "stage:fire"));
    }
    // On a stage without its groups it never has a turn.
    let mut r = Rig::new();
    dragon(&mut r);
    r.groups = vec!["Bar".into()];
    assert!(looks_of(&mut r, Section::Drop, 6).iter().all(|n| n != "stage:fire"));
}

/// With every look of Kickline's own off for a part, the stage's own play all of it, and take turns.
#[test]
fn a_stages_own_looks_can_be_all_there_is_for_a_part() {
    let mut r = Rig::new();
    dragon(&mut r);
    r.s.stage_looks.push(StageLook::new("roar", "Roar", Section::Drop, &[("Head", "Bass throb", 1, 1.0)]));
    r.s.off_looks = playbook::looks_for(Section::Drop).map(|l| l.id.to_string()).collect();
    let seen = looks_of(&mut r, Section::Drop, 4);
    assert!(seen.iter().all(|n| n.starts_with("stage:")) && seen.windows(2).all(|w| w[0] != w[1]), "{seen:?}");
}

/// Tried from the page while it is still being made, whether or not it is on.
#[test]
fn a_stages_own_look_can_be_tried_before_it_is_saved() {
    let mut r = Rig::new();
    dragon(&mut r);
    r.play(Section::Groove, 8);
    r.d.draft = Some(StageLook { on: false, ..StageLook::new("new", "New one", Section::Drop, &[("Spine", "Chase", 2, 1.0)]) });
    r.d.preview = Some("stage:new".into());
    r.play(Section::Groove, 4);
    assert_eq!(r.d.look_name, "stage:new");
    assert!(r.d.trying());
}

/// Without any, Auto plays just what it did.
#[test]
fn a_stage_with_no_looks_of_its_own_plays_what_it_did() {
    let seen = |own: bool| {
        let mut r = Rig::new();
        dragon(&mut r);
        if own {
            r.s.stage_looks.iter_mut().for_each(|l| l.on = false);
        } else {
            r.s.stage_looks.clear();
        }
        [Section::Groove, Section::Drop].map(|s| looks_of(&mut r, s, 5))
    };
    assert_eq!(seen(true), seen(false));
}

/// A mix is part of the show: the next track brings a look and colours of
/// its own, whatever part it is in, and they come in over the beats given
/// (to the new track's bar line), the old look going out as they do.
#[test]
fn the_next_tracks_look_comes_in_over_the_mix() {
    let mut r = Rig::new();
    r.s.palettes = true;
    r.play(Section::Melodic, 24);
    let (old, colours, layers) = (r.d.look_name.clone(), r.pal.active, r.d.slots.iter().map(|s| s.cur).collect::<Vec<_>>());
    r.d.new_track(6.0);
    r.play_from(Section::Melodic, 24, 1);
    assert_ne!(r.d.look_name, old, "the same part, but another track");
    assert_eq!(r.d.why(), "the next track");
    assert_ne!(r.pal.active, colours);
    let lit = |r: &Rig, old: bool| (0..r.d.slots.len()).map(|i| r.auto[i * 2 + if old { layers[i] } else { 1 - layers[i] }].opacity).fold(0.0f32, f32::max);
    assert!(lit(&r, true) > 3.0 * lit(&r, false), "a beat in, mostly the old one: {} and {}", lit(&r, true), lit(&r, false));
    r.play_from(Section::Melodic, 25, 2);
    // (The two looks need not be equally bright.)
    assert!((0.4..2.5).contains(&(lit(&r, true) / lit(&r, false))), "half way: {} and {}", lit(&r, true), lit(&r, false));
    r.play_from(Section::Melodic, 27, 4);
    assert_eq!(lit(&r, true), 0.0, "landed");
    let landed = r.d.look_name.clone();
    r.play_from(Section::Melodic, 31, 4);
    assert_eq!(r.d.look_name, landed, "and it stays");
}

/// A drop is a drop, mix or not: it hits at once.
#[test]
fn a_track_that_comes_in_with_its_drop_hits_at_once() {
    let mut r = Rig::new();
    r.play(Section::Melodic, 24);
    r.d.new_track(6.0);
    r.play(Section::Drop, 1);
    assert!(r.d.slots.iter().all(|s| s.fade >= 1.0), "{:?}", r.d.slots.iter().map(|s| s.fade).collect::<Vec<_>>());
}

/// While the next track is coming in, the look isn't changed for having
/// had its time: the mix brings the next one. And a look held by hand stays.
#[test]
fn a_look_waits_for_the_mix() {
    let mut r = Rig::new();
    r.play(Section::Groove, 8);
    let look = r.d.look_name.clone();
    r.d.mixing(true);
    r.play_from(Section::Groove, 8, 160);
    assert_eq!(r.d.look_name, look);
    r.d.hold(true);
    r.d.new_track(6.0);
    r.play_from(Section::Groove, 168, 8);
    assert_eq!(r.d.look_name, look, "held");
    r.d.hold(false);
    r.d.mixing(false);
    r.play_from(Section::Groove, 176, 64);
    assert_ne!(r.d.look_name, look);
}

#[test]
fn a_change_is_a_crossfade() {
    let mut r = Rig::new();
    r.play(Section::Groove, 8);
    // Run until the motion slot swaps its effect, watching both layers.
    let first = r.d.now[2].1.clone();
    let mut both = false;
    for _ in 0..400 {
        r.play(Section::Groove, 1);
        let pair = &r.auto[4..6];
        if pair.iter().all(|l| l.active.is_some() && l.opacity > 0.01) {
            both = true;
            // The two opacities fade in opposite directions (sum stays near the level).
            let sum = pair[0].opacity + pair[1].opacity;
            assert!(sum > 0.1);
        }
        if r.d.now[2].1 != first && both {
            break;
        }
    }
    assert!(both, "never saw both layers lit during a change");
    assert_ne!(r.d.now[2].1, first);
}

#[test]
fn changes_only_on_bar_lines_and_not_too_often() {
    let mut r = Rig::new();
    r.play(Section::Groove, 4);
    let mut last = r.d.now.clone();
    let mut changes = 0;
    for _ in 0..64 {
        r.play(Section::Groove, 1);
        if r.d.now != last {
            changes += 1;
            // Landed on a beat that starts a bar (we step 20 times a beat).
            assert!((r.beat / 4.0).fract() < 0.3 || (r.beat / 4.0).fract() > 0.7, "beat {}", r.beat);
            last = r.d.now.clone();
        }
    }
    // 64 beats = 16 bars, motion every 4, wash every 8, accents every 2.
    assert!((2..=40).contains(&changes), "{changes} changes");
}

#[test]
fn flash_safe_never_strobes() {
    let mut r = Rig::new();
    let mut names = Vec::new();
    for _ in 0..40 {
        names.extend(r.play(Section::Drop, 8));
        names.extend(r.play(Section::BuildUp, 8));
    }
    assert!(!names.iter().any(|n| n == "Strobe"), "{names:?}");
    r.s.flash_safe = false;
    let mut names = Vec::new();
    for _ in 0..60 {
        names.extend(r.play(Section::Drop, 8));
        names.extend(r.play(Section::BuildUp, 8));
    }
    assert!(names.iter().any(|n| n == "Strobe"), "strobe never picked with flash-safe off");
}

#[test]
fn disabled_effects_and_groups_are_left_alone() {
    let mut r = Rig::new();
    r.groups = vec!["Left".into(), "Right".into()];
    r.s.off_groups = vec!["Right".into()];
    r.s.off_effects = vec!["Chase".into(), "Radar".into(), "Meteor".into()];
    let mut names = Vec::new();
    for _ in 0..40 {
        names.extend(r.play(Section::Groove, 8));
        names.extend(r.play(Section::Drop, 8));
    }
    assert!(!names.iter().any(|n| n == "Chase" || n == "Radar" || n == "Meteor"), "{names:?}");
    assert!(!r.auto.iter().any(|l| l.target.as_deref() == Some("Right")));
    assert!(r.auto.iter().any(|l| l.target.as_deref() == Some("Left")));
}

/// A group made, or taken away, while Auto plays: its layers are made
/// anew, and stayed empty until the next look came, bars later.
#[test]
fn the_look_stays_on_when_the_groups_change() {
    let mut r = Rig::new();
    r.groups = vec!["Left".into()];
    r.play(Section::Groove, 8);
    let look = r.d.look_name.clone();
    r.groups.push("Right".into());
    r.play_from(Section::Groove, 8, 1);
    assert!(r.auto.iter().any(|l| l.active.is_some() && l.opacity > 0.0), "the lights are dark");
    assert_eq!(r.d.look_name, look);
    assert!(r.auto.iter().any(|l| l.active.is_some() && l.target.as_deref() == Some("Right")));
}

#[test]
fn hold_freezes_the_look() {
    let mut r = Rig::new();
    r.play(Section::Groove, 8);
    r.d.hold(true);
    let frozen = r.d.now.clone();
    let pal = r.pal.active;
    r.play(Section::Drop, 32);
    r.play(Section::Melodic, 32);
    assert_eq!(r.d.now, frozen);
    assert_eq!(r.pal.active, pal);
    r.d.hold(false);
    r.play(Section::Drop, 16);
    assert_ne!(r.d.now, frozen);
}

#[test]
fn steps_back_while_the_user_plays() {
    let mut r = Rig::new();
    r.play(Section::Groove, 16);
    let level = |r: &Rig| r.auto.iter().map(|l| l.opacity).sum::<f32>();
    let before = level(&r);
    r.user = true;
    r.play(Section::Groove, 8);
    let ducked = level(&r);
    assert!(ducked < before * 0.7, "{ducked} vs {before}");
    r.user = false;
    r.play(Section::Groove, 8);
    assert!(level(&r) > ducked * 1.3);
}

#[test]
fn drop_is_brighter_than_a_breakdown_and_the_pause_is_dark() {
    let mut r = Rig::new();
    r.play(Section::Melodic, 16);
    let calm = r.d.energy();
    r.play(Section::Drop, 4);
    let loud = r.d.energy();
    assert!(loud > calm + 0.3, "{calm} {loud}");
    r.play(Section::Pause, 2);
    assert!(r.d.energy() < 0.25, "{}", r.d.energy());
    let lit: f32 = r.auto.iter().map(|l| l.opacity).sum();
    assert!(lit < 0.6, "{lit}");
}

#[test]
fn same_seed_same_show() {
    let run = || {
        let mut r = Rig::new();
        let mut v = Vec::new();
        for sec in [Section::Groove, Section::BuildUp, Section::Drop, Section::Melodic, Section::Drop] {
            v.extend(r.play(sec, 16));
        }
        (v, r.pal.active)
    };
    assert_eq!(run(), run());
}

/// Auto switched off and on again in the same part of a song left the
/// lights dark until the next change: the layers were emptied but the
/// look was still counted as showing, so none was picked.
#[test]
fn switched_off_and_on_again_auto_plays_at_once() {
    let mut r = Rig::new();
    r.play(Section::Groove, 4);
    r.s.on = false;
    r.play(Section::Groove, 1);
    r.s.on = true;
    r.play_from(Section::Groove, 5, 1);
    let playing = r.d.slots.iter().filter(|s| s.name != "—").count();
    assert!(playing > 0, "dark after switching Auto back on");
    assert!(r.auto.iter().any(|l| l.active.is_some()));
}

#[test]
fn switching_off_removes_the_layers() {
    let mut r = Rig::new();
    r.play(Section::Groove, 4);
    assert!(!r.auto.is_empty());
    r.s.on = false;
    r.play(Section::Groove, 1);
    assert!(r.auto.is_empty());
    assert!(r.d.now.is_empty());
}

#[test]
fn palette_follows_the_mood() {
    let mut r = Rig::new();
    let mut calm = [0u32; 8];
    let mut wild = [0u32; 8];
    for _ in 0..80 {
        r.play(Section::Melodic, 4);
        calm[r.pal.active] += 1;
        r.play(Section::Drop, 4);
        wild[r.pal.active] += 1;
    }
    let name = |i: usize| r.pal.list[i].name.clone();
    // Warm white and Ocean are calm colours, Police and Fire are not.
    let calm_hits = calm[7] + calm[6];
    let wild_hits = wild[7] + wild[6];
    assert!(calm_hits > wild_hits, "calm {calm:?} wild {wild:?} ({})", name(7));
}

#[test]
fn a_section_never_plays_the_same_look_twice_running() {
    let mut r = Rig::new();
    r.s.flash_safe = false;
    let mut drops = Vec::new();
    let mut grooves = Vec::new();
    for _ in 0..24 {
        r.play(Section::Drop, 8);
        drops.push(r.d.look_name.clone());
        r.play(Section::Groove, 8);
        grooves.push(r.d.look_name.clone());
    }
    for v in [&drops, &grooves] {
        for w in v.windows(2) {
            assert_ne!(w[0], w[1], "{v:?}");
        }
    }
    // Every drop look gets used before any is used again.
    let n = playbook::looks_for(Section::Drop).count();
    for round in drops.chunks(n).take(2) {
        let mut ids = round.to_vec();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), round.len(), "{round:?}");
    }
}

#[test]
fn build_ups_only_get_the_build_up_family_and_speed_up() {
    let mut r = Rig::new();
    r.s.flash_safe = false;
    for _ in 0..12 {
        r.play(Section::Groove, 4);
        r.play(Section::BuildUp, 2);
        assert!(r.d.look_name.starts_with("build-"), "{}", r.d.look_name);
    }
    // A build-up brightens and speeds up as it goes.
    r.play(Section::Groove, 4);
    r.play(Section::BuildUp, 2);
    let early: f32 = r.auto.iter().map(|l| l.opacity).sum();
    let speed_early = r.d.slots.iter().map(|s| s.speed).fold(0.0, f32::max);
    r.play(Section::BuildUp, 28);
    let late: f32 = r.auto.iter().map(|l| l.opacity).sum();
    let speed_late = r.d.slots.iter().map(|s| s.speed).fold(0.0, f32::max);
    assert!(late > early * 1.2, "{early} -> {late}");
    assert!(speed_late > speed_early * 1.5, "{speed_early} -> {speed_late}");
}

#[test]
fn a_drop_lands_with_an_impact_that_eases_off() {
    let mut r = Rig::new();
    r.play(Section::Groove, 16);
    // Step the first bar of the drop and measure the brightest moment against the settled look.
    let mut peak = 0.0f32;
    for b in 0..(4 * 20) {
        self_step(&mut r, Section::Drop, b / 20);
        peak = peak.max(r.auto.iter().map(|l| l.opacity).sum());
    }
    let mut settled = 0.0f32;
    for b in 0..(8 * 20) {
        self_step(&mut r, Section::Drop, 4 + b / 20);
        settled = r.auto.iter().map(|l| l.opacity).sum();
    }
    assert!(peak > settled * 1.15, "impact {peak} vs settled {settled}");
}

/// A drop confirmed by the sound (the track's waveform forecast it and the
/// bass landed) hits again even with the drop look already showing: the
/// lights were often on "drop" all through the build. One impact at a time.
#[test]
fn a_confirmed_hit_fires_the_impact_again_but_never_stacks() {
    let mut r = Rig::new();
    r.play(Section::Groove, 16);
    let total = |r: &Rig| r.auto.iter().map(|l| l.opacity).sum::<f32>();
    // Into the drop: its own impact runs for a bar. A hit in the middle of it changes nothing.
    for b in 0..40 {
        self_step(&mut r, Section::Drop, b / 20);
    }
    let ends = r.d.landing.impact_until;
    r.d.hit();
    self_step(&mut r, Section::Drop, 2);
    assert_eq!(r.d.landing.impact_until, ends, "an impact already running isn't stretched");
    // Long after it has settled, a hit lights it up again for a bar.
    for b in 0..(12 * 20) {
        self_step(&mut r, Section::Drop, 2 + b / 20);
    }
    let settled = total(&r);
    r.d.hit();
    self_step(&mut r, Section::Drop, 14);
    assert!(total(&r) > settled * 1.15, "hit {} vs settled {settled}", total(&r));
    for b in 0..(6 * 20) {
        self_step(&mut r, Section::Drop, 14 + b / 20);
    }
    assert!((total(&r) - settled).abs() < settled * 0.05, "and eases back: {} vs {settled}", total(&r));
    // Nothing to hit in a pause, and a hit asked for then isn't kept for later.
    r.d.hit();
    for b in 0..20 {
        self_step(&mut r, Section::Pause, b / 20);
    }
    let before = r.d.landing.impact_until;
    self_step(&mut r, Section::Groove, 0);
    assert_eq!(r.d.landing.impact_until, before);
}

/// From a set on the rig: by ear a part could come and go inside a
/// second (a drop left for the last beat of a gap, a big hit taken for a
/// drop), and every one of those picked a fresh look. A groove or a
/// breakdown now gets its look two beats in, so one that flickers by
/// changes nothing; the drop it came back to still hits.
#[test]
fn a_calm_part_that_flickers_by_does_not_change_the_look() {
    let mut r = Rig::new();
    r.play(Section::Groove, 8);
    r.play(Section::Drop, 16);
    let drop_look = r.d.look_name.clone();
    r.play(Section::Groove, 1);
    assert_eq!(r.d.look_name, drop_look, "a beat of groove");
    self_step(&mut r, Section::Drop, 0);
    assert_eq!(r.d.look_name, drop_look, "and back: the same look");
    assert!(r.d.landing.impact_until > r.beat, "the drop coming back hits");
    // One that stays gets its look two beats in.
    r.play(Section::Drop, 16);
    let drop_look = r.d.look_name.clone();
    r.play(Section::Melodic, 1);
    assert_eq!(r.d.look_name, drop_look);
    for b in 20..60 {
        self_step(&mut r, Section::Melodic, b / 20);
    }
    assert!(r.d.look_name.starts_with("melodic"), "{}", r.d.look_name);
}

/// From the same set: the music cut to silence four times in thirteen
/// seconds, and each time the groove came back with a different look.
/// Going back to a part left a few beats ago brings its look back:
/// after a short pause, and after a drop that was given up.
#[test]
fn going_back_to_a_part_just_left_brings_its_look_back() {
    let mut r = Rig::new();
    r.play(Section::Groove, 16);
    let groove_look = r.d.look_name.clone();
    r.play(Section::Pause, 2);
    assert!(r.d.look_name.starts_with("pause"), "{}", r.d.look_name);
    self_step(&mut r, Section::Groove, 0);
    assert_eq!(r.d.look_name, groove_look, "at once after the pause");
    r.play(Section::Groove, 16);
    let groove_look = r.d.look_name.clone();
    r.play(Section::Drop, 2);
    assert!(r.d.look_name.starts_with("drop"), "{}", r.d.look_name);
    r.play(Section::Groove, 4);
    assert_eq!(r.d.look_name, groove_look, "after a drop that was given up");
    // Longer away: a look of its own, as before.
    let mut fresh = 0;
    for _ in 0..6 {
        let before = r.d.look_name.clone();
        r.play(Section::Drop, 12);
        r.play(Section::Groove, 12);
        fresh += (r.d.look_name != before) as u32;
    }
    assert!(fresh >= 3, "{fresh} of 6 came back different");
}

/// By ear the hit lands the moment the low end does, and the drop's look
/// a beat or two later: one impact, not a second one when the look arrives.
#[test]
fn a_drop_arriving_just_after_its_hit_does_not_hit_twice() {
    let mut r = Rig::new();
    r.play(Section::Groove, 16);
    r.d.hit();
    self_step(&mut r, Section::Groove, 16);
    let ends = r.d.landing.impact_until;
    assert!(ends > r.beat, "the hit started an impact");
    for _ in 0..20 {
        self_step(&mut r, Section::Groove, 17);
    }
    self_step(&mut r, Section::Drop, 0);
    assert_eq!(r.d.landing.impact_until, ends, "the impact that is running goes on to its end");
    // With none running, the drop arriving is its own impact, as before.
    let mut r = Rig::new();
    r.play(Section::Groove, 16);
    self_step(&mut r, Section::Drop, 0);
    assert!(r.d.landing.impact_until > r.beat);
}

fn self_step(r: &mut Rig, section: Section, beats_in: u32) {
    r.audio.set(AudioBand::Level, 0.7);
    r.phrase.update(r.beat, None, 4);
    let inp = Input { audio: &r.audio, beat: r.beat, section, beats_in, groups: &r.groups, user_playing: r.user, phrase: r.phrase, steady: r.steady, drops: r.drops, roles: &r.roles, idle: r.idle, part_ahead: None, drop_ahead: None, drop: None, shapes: &r.shapes };
    r.d.step(&r.s, &inp, &mut r.auto, &mut r.pal);
    r.beat += 0.05;
}

#[test]
fn the_pause_is_dark_with_at_most_one_small_element() {
    let mut r = Rig::new();
    for _ in 0..10 {
        r.play(Section::Drop, 8);
        r.play(Section::Pause, 3);
        let lit = r.auto.iter().filter(|l| l.active.is_some() && l.opacity > 0.01).count();
        assert!(lit <= 1, "{lit} layers lit in the pause ({})", r.d.look_name);
        assert!(r.auto.iter().map(|l| l.opacity).sum::<f32>() < 0.2);
    }
}

#[test]
fn without_a_steady_beat_only_beat_free_looks_play() {
    let mut r = Rig::new();
    r.steady = false;
    r.s.flash_safe = false;
    for _ in 0..30 {
        for sec in [Section::Groove, Section::Melodic, Section::Drop] {
            r.play(sec, 8);
            let l = playbook::find(&r.d.look_name).unwrap();
            assert!(!l.needs_beat(), "{} needs the beat", l.id);
        }
        // A section with no beat-free look still plays something rather than going dark.
        r.play(Section::BuildUp, 8);
        assert!(r.auto.iter().any(|l| l.active.is_some() && l.opacity > 0.05));
    }
}

/// From a live report: every beat-free groove look was switched off, the
/// beat went unsure, and Auto changed look 261 times in 7 seconds.
#[test]
fn with_only_beat_looks_left_an_unsure_beat_doesnt_make_the_look_flicker() {
    let mut r = Rig::new();
    r.s.off_looks = playbook::looks_for(Section::Groove).filter(|l| !l.needs_beat()).map(|l| l.id.to_string()).collect();
    r.play(Section::Groove, 8);
    r.steady = false;
    let mut names = Vec::new();
    // 20 bars: changes on the 8-bar lines only (two or three), not every frame.
    for _ in 0..(4 * 20) {
        r.play(Section::Groove, 1);
        if names.last() != Some(&r.d.look_name) {
            names.push(r.d.look_name.clone());
        }
    }
    assert!(names.len() <= 4, "look changed {} times in 20 bars: {names:?}", names.len() - 1);
}

#[test]
fn looks_can_be_switched_off_and_every_section_keeps_one() {
    let mut r = Rig::new();
    r.s.off_looks = vec!["drop-flash".into(), "drop-burst".into()];
    let mut seen = std::collections::HashSet::new();
    for _ in 0..40 {
        r.play(Section::Drop, 8);
        r.play(Section::Groove, 8);
        seen.insert(r.d.look_name.clone());
    }
    assert!(!seen.contains("drop-flash") && !seen.contains("drop-burst"));
    // Even with all but one off, that one plays rather than nothing.
    let keep = "groove-sweep";
    r.s.off_looks = playbook::looks_for(Section::Groove).filter(|l| l.id != keep).map(|l| l.id.to_string()).collect();
    r.play(Section::Melodic, 8);
    r.play(Section::Groove, 8);
    assert_eq!(r.d.look_name, keep);
}

#[test]
fn a_long_section_moves_on_at_a_phrase_line() {
    let mut r = Rig::new();
    r.play(Section::Groove, 4);
    let first = r.d.look_name.clone();
    let mut changes = Vec::new();
    let mut last = first.clone();
    for _ in 0..(16 * 4) {
        r.play(Section::Groove, 1);
        if r.d.look_name != last {
            changes.push(r.beat);
            last = r.d.look_name.clone();
        }
    }
    assert!(!changes.is_empty(), "never moved on in 16 bars");
    for c in changes {
        let bar = (c / 4.0).round() as i64;
        assert_eq!(bar % 8, 0, "changed at beat {c}, not on an 8 bar line");
    }
}

#[test]
fn the_second_drop_paints_a_different_colour() {
    let slot_of = |drops: u32| {
        let m = playbook::find("drop-chase").unwrap().motion.unwrap();
        match playbook::generator_for(&m, drops, Section::Drop).unwrap() {
            Generator::Chase { color: Paint::Slot(s), .. } => s,
            g => panic!("{g:?}"),
        }
    };
    assert_ne!(slot_of(1), slot_of(2));
}

fn level_of(r: &Rig, group: &str, role: Role) -> f32 {
    let i = r.d.slots.iter().position(|s| s.role == role && s.group.as_deref() == Some(group)).expect("slot");
    let sl = &r.d.slots[i];
    r.auto[i * 2 + sl.cur].opacity
}

#[test]
fn motion_leads_on_the_role_it_was_written_for() {
    use crate::roles::StageRole;
    let mut r = Rig::new();
    r.groups = vec!["Edge".into(), "Panels".into()];
    r.roles.set("Edge", Some(StageRole::Path));
    r.roles.set("Panels", Some(StageRole::Fill));
    r.s.off_looks = crate::playbook::looks_for(Section::Groove).filter(|l| l.id != "groove-meteors").map(|l| l.id.to_string()).collect();
    r.play(Section::Groove, 8);
    assert_eq!(r.d.look_name, "groove-meteors");
    let (edge, panels) = (level_of(&r, "Edge", Role::Motion), level_of(&r, "Panels", Role::Motion));
    assert!(edge > panels * 1.5, "meteors run on the path: {edge} vs {panels}");
    assert!(panels > 0.0, "the panels still play, softly");
}

#[test]
fn without_roles_every_group_plays_the_motion_fully() {
    let mut r = Rig::new();
    r.groups = vec!["A".into(), "B".into()];
    r.s.off_looks = crate::playbook::looks_for(Section::Groove).filter(|l| l.id != "groove-meteors").map(|l| l.id.to_string()).collect();
    r.play(Section::Groove, 8);
    assert_eq!(level_of(&r, "A", Role::Motion), level_of(&r, "B", Role::Motion));
}

#[test]
fn accents_gather_on_the_eyes_when_the_stage_has_them() {
    use crate::roles::StageRole;
    let mut r = Rig::new();
    r.groups = vec!["Eye L".into(), "Eye R".into(), "Face".into()];
    r.roles.set("Eye L", Some(StageRole::Eyes));
    r.roles.set("Eye R", Some(StageRole::Eyes));
    r.play(Section::Groove, 8);
    let global = r.d.slots.iter().position(|s| s.role == Role::Accent && s.group.is_none()).unwrap();
    let global_op = r.auto[global * 2 + r.d.slots[global].cur].opacity;
    assert!(level_of(&r, "Eye L", Role::Accent) > global_op, "eyes get the full accent");
    assert!(r.d.slots.iter().filter(|s| s.role == Role::Accent && s.group.is_some()).count() == 2);
}

#[test]
fn the_right_half_of_a_pair_answers_the_left() {
    use crate::roles::StageRole;
    let mut r = Rig::new();
    r.groups = vec!["L".into(), "R".into()];
    r.roles.set("L", Some(StageRole::Left));
    r.roles.set("R", Some(StageRole::Right));
    r.s.off_looks = crate::playbook::looks_for(Section::Groove).filter(|l| l.id != "groove-sweep").map(|l| l.id.to_string()).collect();
    r.play(Section::Groove, 2);
    let t = |g: &str| {
        let i = r.d.slots.iter().position(|s| s.role == Role::Motion && s.group.as_deref() == Some(g)).unwrap();
        r.auto[i * 2 + r.d.slots[i].cur].trigger_beat
    };
    assert!((t("L") - t("R")).abs() > 1.0, "the right half is half a cycle behind");
    assert!(level_of(&r, "L", Role::Motion) > 0.0 && level_of(&r, "R", Role::Motion) > 0.0);
}

fn brightest(r: &Rig) -> f32 {
    r.auto.iter().filter(|l| l.active.is_some()).map(|l| l.opacity).fold(0.0, f32::max)
}

#[test]
fn when_the_music_stops_for_good_the_lights_idle_calmly_instead_of_going_dark() {
    let mut r = Rig::new();
    r.play(Section::Groove, 8);
    r.idle = true;
    r.play(Section::Pause, 12);
    assert_eq!(r.d.look_name, "idle");
    assert!(brightest(&r) > 0.12, "idle is dim but not dark: {}", brightest(&r));
    assert!(brightest(&r) < 0.6, "and calm: {}", brightest(&r));
}

#[test]
fn idle_ends_when_the_music_returns() {
    let mut r = Rig::new();
    r.idle = true;
    r.play(Section::Pause, 8);
    assert_eq!(r.d.look_name, "idle");
    r.idle = false;
    r.play(Section::Groove, 8);
    assert_ne!(r.d.look_name, "idle");
    assert!(brightest(&r) > 0.3);
}

#[test]
fn an_ordinary_pause_is_still_dark() {
    let mut r = Rig::new();
    r.play(Section::Groove, 8);
    r.play(Section::Pause, 8);
    assert_ne!(r.d.look_name, "idle");
    assert!(brightest(&r) < 0.12);
}

/// Library files as they are, for what plays between tracks.
fn library() -> std::sync::MutexGuard<'static, ()> {
    let t = registry::test_turn();
    registry::replace_all(vec![]);
    registry::replace_all([include_str!("../../../../effects/aurora.kickfx"), include_str!("../../../../effects/fire.kickfx"), include_str!("../../../../effects/lightning.kickfx")].iter().map(|x| EffectFile::read(x).unwrap()).collect());
    t
}

/// What plays while the music is off for `beats` beats, change by change: (look, beats it lasted).
fn between(r: &mut Rig, beats: u32) -> Vec<(String, u32)> {
    r.idle = true;
    let mut seen: Vec<(String, u32)> = Vec::new();
    for b in 0..beats {
        r.play_from(Section::Pause, b, 1);
        match seen.last_mut() {
            Some(l) if l.0 == r.d.look_name => l.1 += 1,
            _ => seen.push((r.d.look_name.clone(), 1)),
        }
    }
    seen
}

/// A show saved before there was a choice plays what it always did
/// between tracks: Slow breathe, all the way through.
#[test]
fn between_tracks_an_old_show_still_only_breathes() {
    let mut old = serde_json::to_value(DirectorSettings::default()).unwrap();
    old.as_object_mut().unwrap().remove("calm_looks").expect("saved with the show");
    let s: DirectorSettings = serde_json::from_value(old).unwrap();
    let mut r = Rig::new();
    r.s = DirectorSettings { on: true, ..s };
    r.play(Section::Groove, 8);
    assert_eq!(between(&mut r, 600), [("idle".to_string(), 600)]);
    assert_eq!(playing(&r), ["Breathe"]);
}

/// With several calm looks on, a long gap doesn't sit on one of them:
/// they take turns, slowly, and the next gap goes on with the next.
#[test]
fn calm_looks_take_turns_slowly_between_tracks() {
    let _t = library();
    let mut r = Rig::new();
    r.s.calm_looks = vec!["idle".into(), "melodic-plasma".into(), "fx:aurora".into()];
    r.play(Section::Groove, 8);
    let seen = between(&mut r, 500);
    let names: Vec<&str> = seen.iter().map(|s| s.0.as_str()).collect();
    assert_eq!(names, ["idle", "melodic-plasma", "fx:aurora", "idle"]);
    assert!(seen[..3].iter().all(|s| s.1.abs_diff(128) <= 1), "32 bars each: {seen:?}");
    r.idle = false;
    r.play(Section::Groove, 8);
    assert!(r.d.look_name.starts_with("groove"), "{}", r.d.look_name);
    assert_eq!(between(&mut r, 100)[0].0, "melodic-plasma");
    // Held, it stays.
    r.d.hold(true);
    assert_eq!(between(&mut r, 400).len(), 1);
}

/// Whatever the setting says, nothing that flashes, needs a beat or is
/// dark without music plays between tracks, and it is never nothing.
#[test]
fn only_calm_things_play_between_tracks_and_never_nothing() {
    let _t = library();
    for off in [vec![], vec!["drop-strobe", "groove-sweep", "pause-dark", "melodic-bands", "fx:fire", "fx:lightning", "fx:gone", "rubbish"]] {
        let mut r = Rig::new();
        r.s.flash_safe = false;
        r.s.calm_looks = off.iter().map(|s: &&str| s.to_string()).collect();
        r.play(Section::Groove, 8);
        assert_eq!(between(&mut r, 300), [("idle".to_string(), 300)], "{off:?}");
    }
}

/// Switching off the one that is playing moves on at once; one being
/// tried stays its time.
#[test]
fn switching_off_the_calm_look_that_plays_moves_on_at_once() {
    let _t = library();
    let mut r = Rig::new();
    r.s.calm_looks = vec!["melodic-plasma".into(), "fx:aurora".into()];
    r.play(Section::Groove, 8);
    assert_eq!(between(&mut r, 20)[0].0, "melodic-plasma");
    r.s.calm_looks.remove(0);
    assert_eq!(between(&mut r, 20), [("fx:aurora".to_string(), 20)]);
    r.d.preview = Some("idle".into());
    let seen = between(&mut r, 200);
    assert_eq!(seen[0].0, "idle");
    assert!(seen[0].1.abs_diff(128) <= 1 && seen[1].0 == "fx:aurora", "{seen:?}");
}

/// Effect files for Auto to use: `(id, role, parts, shapes, strobe)`.
pub(super) fn files(list: &[(&str, &str, &str, &str, bool)]) -> std::sync::MutexGuard<'static, ()> {
    use crate::fx::file::RIPPLES;
    let t = registry::test_turn();
    registry::replace_all(vec![]); // forget what another test switched off
    registry::replace_all(
        list.iter()
            .map(|(id, role, suits, shapes, strobe)| {
                let text = RIPPLES
                    .replace("\"ripples\"", &format!("\"{id}\""))
                    .replace("\"Ripples\"", &format!("\"{id}\""))
                    .replace("\"motion\"", &format!("\"{role}\""))
                    .replace("[\"groove\", \"drop\"]", suits)
                    .replace("[\"panel\", \"loop\"]", shapes)
                    .replace("\"strobe\": false", &format!("\"strobe\": {strobe}"));
                EffectFile::read(&text).unwrap()
            })
            .collect(),
    );
    t
}
pub(super) const ANY: &str = "[\"groove\", \"melodic\", \"build-up\", \"drop\"]";
pub(super) const PANEL: &str = "[\"panel\"]";

fn set(ticked: &[&str], looks: usize) -> (Rig, Vec<(String, String)>) {
    let mut r = Rig::new();
    r.s.library_effects = ticked.iter().map(|s| s.to_string()).collect();
    let mut motions = Vec::new();
    for i in 0..looks {
        r.play([Section::Groove, Section::Melodic, Section::BuildUp, Section::Drop][i % 4], 12);
        let m = r.d.slots.iter().find(|s| s.role == Role::Motion).unwrap().name.clone();
        motions.push((r.d.look_name.clone(), m));
    }
    (r, motions)
}

#[test]
fn nothing_ticked_changes_nothing() {
    let bare = {
        let _t = files(&[]);
        set(&[], 40).1
    };
    let _t = files(&[("one", "motion", ANY, PANEL, false), ("two", "wash", ANY, PANEL, false)]);
    assert_eq!(set(&[], 40).1, bare);
    // And ticked, the looks are still the same ones: only effects are swapped.
    let looks = |v: &[(String, String)]| v.iter().map(|x| x.0.clone()).collect::<Vec<_>>();
    assert_eq!(looks(&set(&["one", "two"], 40).1), looks(&bare));
}

#[test]
fn ticked_effects_take_every_third_turn_and_share() {
    let _t = files(&[("one", "motion", ANY, PANEL, false), ("two", "motion", ANY, PANEL, false), ("unticked", "motion", ANY, PANEL, false)]);
    let mut r = Rig::new();
    r.s.library_effects = vec!["one".into(), "two".into()];
    // Every change of the motion, as it happens (a part can bring two).
    let mut changes: Vec<String> = Vec::new();
    for i in 0..80 {
        for _ in 0..12 {
            r.play([Section::Groove, Section::Melodic, Section::BuildUp, Section::Drop][i % 4], 1);
            let sl = r.d.slots.iter().find(|s| s.role == Role::Motion).unwrap();
            if changes.last() != Some(&sl.name) {
                changes.push(sl.name.clone());
            }
        }
    }
    let n = |id: &str| changes.iter().filter(|x| *x == id).count();
    assert!(n("one") >= 5 && n("one").abs_diff(n("two")) <= 2, "{} {}", n("one"), n("two"));
    let share = (n("one") + n("two")) as f32 / changes.len() as f32;
    assert!((0.2..0.5).contains(&share), "{share}");
    assert_eq!(n("unticked"), 0);
}

/// The one page of Auto's effects promises that Auto plays what is on.
/// With every built-in look of a part off and effect files ticked, the
/// lights showed nothing in that part: a file could only stand in for
/// part of a look. Now the files play by themselves, taking turns.
#[test]
fn with_every_look_of_a_part_off_the_ticked_effect_files_play_by_themselves() {
    let _t = files(&[("one", "motion", ANY, PANEL, false), ("two", "wash", ANY, PANEL, false), ("unticked", "motion", ANY, PANEL, false), ("drops", "motion", "[\"drop\"]", PANEL, false)]);
    let mut r = Rig::new();
    r.s.library_effects = vec!["one".into(), "two".into(), "drops".into()];
    r.s.off_looks = playbook::looks_for(Section::Groove).map(|l| l.id.to_string()).collect();
    let mut looks = Vec::new();
    for _ in 0..6 {
        r.play(Section::Melodic, 8);
        assert!(r.d.look_name.starts_with("melodic"), "the other parts keep their looks: {}", r.d.look_name);
        let seen = r.play(Section::Groove, 16);
        looks.push(r.d.look_name.clone());
        let playing: Vec<&str> = r.d.slots.iter().map(|s| s.name.as_str()).filter(|n| *n != "—").collect();
        assert!(!playing.is_empty(), "the groove is dark");
        assert!(playing.iter().all(|n| ["one", "two"].contains(n)), "{playing:?} (seen {seen:?})");
    }
    assert!(looks.contains(&"fx:one".to_string()) && looks.contains(&"fx:two".to_string()), "they take turns: {looks:?}");
    assert!(looks.windows(2).all(|w| w[0] != w[1]), "{looks:?}");
}

/// With nothing at all allowed for a part, the lights idle calmly: they
/// used to stay on whatever the part before was showing.
#[test]
fn with_nothing_allowed_for_a_part_the_lights_idle() {
    let _t = files(&[]);
    let mut r = Rig::new();
    r.s.off_looks = playbook::looks_for(Section::Groove).map(|l| l.id.to_string()).collect();
    r.play(Section::Drop, 8);
    r.play(Section::Groove, 16);
    assert_eq!(r.d.look_name, "idle");
    let playing: Vec<&str> = r.d.slots.iter().map(|s| s.name.as_str()).filter(|n| *n != "—").collect();
    assert_eq!(playing, ["Breathe"]);
    // And the next part has its own looks again.
    r.play(Section::Drop, 8);
    assert!(r.d.look_name.starts_with("drop"), "{}", r.d.look_name);
}

/// "Skip this look" on the Play screen: another look of the part, now.
#[test]
fn skip_moves_on_to_another_look_at_once() {
    let mut r = Rig::new();
    r.play(Section::Groove, 9);
    let was = r.d.look_name.clone();
    r.d.skip = true;
    r.play(Section::Groove, 1);
    assert!(r.d.look_name.starts_with("groove") && r.d.look_name != was, "{was} -> {}", r.d.look_name);
    assert!(!r.d.skip, "asked once, done once");
    // Not while held: the hold is what the DJ asked for last.
    r.d.hold(true);
    let was = r.d.look_name.clone();
    r.d.skip = true;
    r.play(Section::Groove, 1);
    assert_eq!(r.d.look_name, was);
}

/// A recording has to say what changed the look: in the set of 24 December
/// two bursts of changes could have been the DJ on Skip or the engine, and
/// nothing in the file told which.
#[test]
fn every_change_of_look_says_why_it_came() {
    let mut r = Rig::new();
    r.s.flash_safe = false;
    r.play(Section::Groove, 4);
    assert_eq!((r.d.why(), r.d.picked), ("first look", 1));
    r.d.skip = true;
    r.play_from(Section::Groove, 4, 1);
    assert_eq!((r.d.why(), r.d.picked), ("skip", 2));
    r.play(Section::Drop, 1);
    assert_eq!((r.d.why(), r.d.picked), ("part change", 3));
    r.d.preview = Some("drop-chase".into());
    r.play_from(Section::Drop, 1, 1);
    assert_eq!((r.d.why(), r.d.picked), ("asked for by hand", 4));
    r.d.let_go();
    r.s.off_looks.push("drop-chase".into());
    r.play_from(Section::Drop, 2, 1);
    assert_eq!((r.d.why(), r.d.picked), ("switched off", 5));
    // Held through a change of part: the look comes when the hold goes.
    r.d.hold(true);
    r.play(Section::Melodic, 8);
    assert_eq!(r.d.picked, 5);
    r.d.hold(false);
    r.play_from(Section::Melodic, 8, 1);
    assert_eq!((r.d.why(), r.d.picked), ("hold released", 6));
    // Left alone in one long part, its bars run out.
    r.play_from(Section::Melodic, 9, 64);
    assert_eq!(r.d.why(), "its bars were up");
    assert!(r.d.picked > 6);
    // A part left for under two bars and come back to.
    let was = r.d.look_name.clone();
    r.play(Section::Pause, 3);
    assert_eq!(r.d.why(), "part change");
    r.play(Section::Melodic, 1);
    assert_eq!((r.d.why(), r.d.look_name.clone()), ("back to the part before", was));
    // The music stops for good, and starts again.
    r.idle = true;
    r.play_from(Section::Melodic, 1, 1);
    assert_eq!(r.d.why(), "between tracks");
    r.idle = false;
    r.play_from(Section::Melodic, 2, 1);
    assert_eq!(r.d.why(), "the music is back");
}

/// From the set of 24 December: five looks in 1.3 seconds at 0:19, and
/// six in 1.8 at 1:30, with nobody touching anything as far as the engine
/// goes. The track's bars lay half a bar off the count of beats, "a new
/// bar" came every few frames, and on an eight-bar line a look had had its
/// time again within a third of a second.
#[test]
fn a_look_has_its_time_when_the_bars_lie_half_a_bar_off_the_beat_count() {
    let mut r = Rig::new();
    r.s.genre = Genre::HardDance;
    let (mut last, mut changes) = (String::new(), Vec::new());
    for i in 0..(16 * 4 * 16) {
        let beat = 58.0 + i as f64 / 16.0;
        let hair = if i % 3 == 0 { 1e-9 } else { -1e-9 };
        r.phrase.update(beat, Some((beat - 2.0).rem_euclid(4.0) + hair), 4);
        let inp = Input { audio: &r.audio, beat, section: Section::BuildUp, beats_in: (i / 16) as u32, groups: &r.groups, user_playing: false, phrase: r.phrase, steady: true, drops: 0, roles: &r.roles, idle: false, part_ahead: None, drop_ahead: None, drop: None, shapes: &r.shapes };
        r.d.step(&r.s, &inp, &mut r.auto, &mut r.pal);
        if r.d.look_name != last {
            last = r.d.look_name.clone();
            changes.push(beat);
        }
    }
    assert!(changes.windows(2).all(|w| w[1] - w[0] >= 4.0 * r.s.min_bars() as f64), "looks changed at beats {changes:?}");
}

/// The Play screen says how many bars until the look changes: a look
/// stays its time and then changes on the next eight-bar line.
#[test]
fn the_bars_until_the_next_look_are_known() {
    let mut r = Rig::new();
    r.play(Section::Groove, 4);
    let first = r.d.look_name.clone();
    let said = r.d.next_in_bars.expect("a groove moves on");
    assert!((1..=16).contains(&said), "{said}");
    // Played on, the look changes that many bars later, give or take the bar under way.
    let mut bars = 0;
    while r.d.look_name == first && bars < 40 {
        r.play_from(Section::Groove, 4 + bars * 4, 4);
        bars += 1;
    }
    assert!(bars.abs_diff(said) <= 1, "said {said}, took {bars}");
    r.d.hold(true);
    r.play_from(Section::Groove, 200, 1);
    assert_eq!(r.d.next_in_bars, None, "held: it doesn't change");
}

/// How far a build-up's climb has got, beat by beat: 0 as it starts, 1 at its top.
fn climb_of(bars: u32, known: bool) -> Vec<f32> {
    let mut r = Rig::new();
    r.play(Section::Groove, 32);
    if known {
        r.part_ahead = Some(bars as f32);
    }
    (0..bars * 4)
        .map(|b| {
            r.play_from(Section::BuildUp, b, 1);
            r.d.energy.climb
        })
        .collect()
}

/// The climb took eight bars whatever the track did: a four-bar build-up
/// was cut off half way up, and a sixteen-bar one stood at its top for its
/// whole second half. Where the track's own parts say when the drop comes,
/// the lights get to the top with it.
#[test]
fn a_build_up_peaks_on_the_drop_however_long_it_is() {
    for bars in [2, 4, 8, 16, 32] {
        let c = climb_of(bars, true);
        let (half, end) = (c[c.len() / 2 - 1], *c.last().unwrap());
        assert!(end > 0.97, "{bars} bars: {end:.2} at the last beat");
        assert!((0.35..0.65).contains(&half), "{bars} bars: {half:.2} half way");
        assert!(c.windows(2).all(|w| w[1] >= w[0]), "{bars} bars: it never steps back {c:?}");
    }
}

/// By ear nothing says how long the build-up is: eight bars, as before.
#[test]
fn a_build_up_by_ear_climbs_for_eight_bars() {
    let c = climb_of(16, false);
    assert!((0.4..0.6).contains(&c[15]) && c[33] > 0.97, "{c:?}");
}

/// The place in the track can be confirmed, or lost, in the middle of a
/// build-up: the lights go on climbing from where they are, with no jump.
#[test]
fn a_climb_has_no_jump_when_the_track_is_recognised_half_way() {
    for (then, name) in [(Some(2.0), "found late"), (Some(24.0), "found early in a long one")] {
        let mut r = Rig::new();
        r.play(Section::BuildUp, 16);
        r.part_ahead = then;
        let mut was = r.d.energy.climb;
        for b in 16..23 {
            r.play_from(Section::BuildUp, b, 1);
            assert!((0.0..=0.13).contains(&(r.d.energy.climb - was)), "{name}: {was:.2} to {:.2} in a beat", r.d.energy.climb);
            was = r.d.energy.climb;
        }
    }
}

/// The light itself, not only the count: over a sixteen-bar build-up of a
/// known track it is still getting brighter in the last quarter.
#[test]
fn a_long_build_up_is_still_getting_brighter_at_its_end() {
    let mut r = Rig::new();
    r.s.palettes = false;
    r.play(Section::Groove, 32);
    r.part_ahead = Some(16.0);
    r.play_from(Section::BuildUp, 0, 32);
    let half = r.d.energy();
    r.play_from(Section::BuildUp, 32, 31);
    assert!(r.d.energy() > half + 0.08, "{half:.2} half way, {:.2} at the end", r.d.energy());
}

/// From the sets of 25 December: 14 times a look's time was up exactly one
/// bar before the part changed (Life Beyond Earth, It Goes Like That,
/// Awake Me), and the lights changed twice running. The next part was
/// known all along, from the track's own file: the look waits for it.
#[test]
fn a_look_does_not_change_just_before_the_part_does() {
    for (bars_left, waits) in [(1.0, true), (2.1, true), (3.9, true), (6.0, false)] {
        let mut r = Rig::new();
        // A look of its own, up to a bar before its time runs out on a line.
        r.play(Section::Groove, 4);
        while r.d.next_in_bars != Some(1) {
            r.play_from(Section::Groove, 40, 1);
        }
        let look = r.d.look_name.clone();
        // The line is at most a bar away, and the next part `bars_left` after it.
        let to_line = 1.0 - r.phrase.in_bar;
        r.part_ahead = Some(to_line + bars_left);
        r.play_from(Section::Groove, 41, 1);
        assert_eq!(r.d.next_in_bars.is_none(), waits, "{bars_left} bars before the part: it says {:?}", r.d.next_in_bars);
        r.play_from(Section::Groove, 42, 4);
        assert_eq!(r.d.look_name == look, waits, "a part {bars_left} bars after the line");
        if waits {
            r.part_ahead = None;
            r.play(Section::Drop, 1);
            assert_eq!(r.d.why(), "part change", "one change, with the part");
        }
    }
}

/// From the set recorded at 9:11 on 25 December: five times the colours
/// changed by themselves in the last bar before a part, which then brought
/// colours of its own. They wait for it, as the look does.
#[test]
fn colours_do_not_change_just_before_the_part_does() {
    for (part_ahead, waits) in [(Some(3.0), true), (Some(20.0), false), (None, false)] {
        let mut r = Rig::new();
        r.s.palettes = true;
        r.play(Section::Groove, 60);
        let was = r.d.track.coloured_at;
        // Their sixteen bars are up now.
        r.d.track.coloured_at = r.beat - 64.0;
        let due = r.d.track.coloured_at;
        r.part_ahead = part_ahead;
        r.play_from(Section::Groove, 60, 8);
        assert_eq!(r.d.track.coloured_at == due, waits, "part in {part_ahead:?} bars (last changed at beat {was})");
    }
}

/// "Change every 4 bars" really gave eight: a look only changes on an
/// eight-bar line, once it has had twice the setting (times the style's
/// pace). The control shows what comes out of that, for every style.
#[test]
fn the_bars_between_looks_said_are_the_bars_they_really_last() {
    for genre in Genre::ALL {
        for change_bars in [1, 4, 5, 6, 8, 11, 16, 32] {
            let mut r = Rig::new();
            r.s.genre = genre;
            r.s.change_bars = change_bars;
            let said = r.s.bars_between_looks();
            let bar = 4;
            let mut at: Vec<u32> = Vec::new();
            let mut last = String::new();
            for b in 0..said * 4 + 8 {
                r.play_from(Section::Groove, b * bar, bar);
                if r.d.look_name != last {
                    at.push(b);
                    last = r.d.look_name.clone();
                    // Just changed on its line: the countdown says the same number.
                    if at.len() > 1 {
                        assert!(r.d.next_in_bars.unwrap().abs_diff(said) <= 1, "{genre:?} {change_bars}: {:?} vs {said}", r.d.next_in_bars);
                    }
                }
            }
            // (The first runs from wherever the part began.)
            let lasted: Vec<u32> = at.windows(2).skip(1).map(|w| w[1] - w[0]).collect();
            assert!(!lasted.is_empty() && lasted.iter().all(|n| *n == said), "{genre:?} at {change_bars}: said {said}, lasted {lasted:?}");
        }
    }
}

/// Picking a number of bars: only those the style can really give are
/// offered, picking one gives it, and picking the one it already is
/// leaves the saved setting alone.
#[test]
fn every_number_of_bars_offered_can_be_had() {
    for genre in Genre::ALL {
        let mut s = DirectorSettings { genre, ..Default::default() };
        let offered = s.bars_offered();
        assert!(offered.len() >= 6 && offered.windows(2).all(|w| w[0] < w[1]), "{genre:?}: {offered:?}");
        for n in &offered {
            s.set_bars_between_looks(*n);
            assert_eq!(s.bars_between_looks(), *n, "{genre:?}");
            assert!((1..=32).contains(&s.change_bars));
        }
        for change_bars in 1..=32 {
            let mut s = DirectorSettings { genre, change_bars, ..Default::default() };
            assert!(offered.contains(&s.bars_between_looks()));
            s.set_bars_between_looks(s.bars_between_looks());
            assert_eq!(s.change_bars, change_bars, "{genre:?}: a saved show keeps its timing");
        }
    }
    // The default, and what it always gave.
    assert_eq!(DirectorSettings::default().bars_between_looks(), 8);
}

/// In a drop nothing changes for its first eight bars (sixteen counted at
/// half time), whatever the setting: the countdown has to know.
#[test]
fn the_countdown_in_a_drop_waits_as_long_as_the_drop_does() {
    for genre in [Genre::House, Genre::HipHop] {
        let mut r = Rig::new();
        r.s.genre = genre;
        r.s.change_bars = 2;
        r.play(Section::Drop, 6);
        let first = r.d.look_name.clone();
        let said = r.d.next_in_bars.unwrap();
        let mut bars = 0;
        while r.d.look_name == first && bars < 40 {
            r.play_from(Section::Drop, 6 + bars * 4, 4);
            bars += 1;
        }
        assert!(bars.abs_diff(said) <= 1, "{genre:?}: said {said}, took {bars}");
    }
}

/// A look to play more plays twice as often as the others of its part, and
/// still never twice running.
#[test]
fn a_look_to_play_more_plays_twice_as_often() {
    let mut r = Rig::new();
    r.s.flash_safe = false;
    r.s.fav_looks = vec!["groove-sweep".into()];
    let n = playbook::looks_for(Section::Groove).count();
    let mut grooves = Vec::new();
    for _ in 0..(n + 1) * 6 {
        r.play(Section::Drop, 8);
        r.play(Section::Groove, 8);
        grooves.push(r.d.look_name.clone());
    }
    let count = |id: &str| grooves.iter().filter(|g| *g == id).count();
    assert_eq!(count("groove-sweep"), 12, "{grooves:?}");
    assert_eq!(count("groove-meteors"), 6);
    assert!(grooves.windows(2).all(|w| w[0] != w[1]), "{grooves:?}");
}

/// The DJ takes the bass out: low, but never dark. Back in: all of it at once.
#[test]
fn the_lights_are_low_while_the_bass_is_out_and_hit_when_it_is_back() {
    let mut r = Rig::new();
    r.play(Section::Drop, 24);
    let light = |r: &Rig| r.auto.iter().filter(|l| l.active.is_some()).map(|l| l.opacity).sum::<f32>();
    let before = light(&r);
    r.d.bass_out = 1.0;
    r.play(Section::Drop, 4);
    let low = light(&r);
    assert!(low < before * 0.6 && low > before * 0.1, "{before} to {low}");
    r.d.bass_out = 0.0;
    r.d.hit();
    r.play(Section::Drop, 1);
    assert!(light(&r) > before, "{} after {before}", light(&r));
}

/// "2 - is it in the roadmap for user to control this sort of stuff?"
/// (Fire breath, nine of 24 drop looks in one set.)
#[test]
fn a_look_can_be_played_less() {
    let mut r = Rig::new();
    r.s.flash_safe = false;
    r.s.set_often("groove-sweep", Often::Less);
    let n = playbook::looks_for(Section::Groove).count();
    let mut grooves = Vec::new();
    for _ in 0..(2 * n - 1) * 4 {
        r.play(Section::Drop, 8);
        r.play(Section::Groove, 8);
        grooves.push(r.d.look_name.clone());
    }
    let count = |id: &str| grooves.iter().filter(|g| *g == id).count();
    assert_eq!((count("groove-sweep"), count("groove-meteors")), (4, 8), "{grooves:?}");
    assert!(grooves.windows(2).all(|w| w[0] != w[1]), "{grooves:?}");
    r.s.set_often("groove-sweep", Often::More);
    assert_eq!((r.s.often("groove-sweep"), r.s.less_looks.len()), (Often::More, 0));
    r.s.set_often("groove-sweep", Often::Normal);
    assert!(r.s.fav_looks.is_empty());
}

/// The same for one of the stage's own, which may be the only one its part
/// has: less is every sixth drop, more is every other one.
#[test]
fn a_stages_own_look_can_be_played_less_and_more() {
    for (often, at) in [(Often::Less, vec![0, 6]), (Often::Normal, vec![0, 3, 6]), (Often::More, vec![0, 2, 4, 6, 8])] {
        let mut r = Rig::new();
        dragon(&mut r);
        r.s.stage_looks[0].set_often(often);
        let drops = looks_of(&mut r, Section::Drop, 9);
        let own: Vec<usize> = drops.iter().enumerate().filter(|(_, n)| *n == "stage:fire").map(|x| x.0).collect();
        assert_eq!(own, at, "{often:?}");
    }
}

/// Fire breath opened the biggest drop of Mozart and of Fight For Something.
#[test]
fn a_drop_look_plays_in_the_drops_it_is_for() {
    let mut r = Rig::new();
    dragon(&mut r);
    r.s.stage_looks[0].drops = Drops::NotBiggest;
    r.s.set_drops(playbook::find("drop-ring").unwrap(), Drops::NotBiggest);
    r.s.set_drops(playbook::find("drop-chase").unwrap(), Drops::OnlyBiggest);
    let mut seen = |size: Option<f32>| -> Vec<String> {
        (0..24)
            .map(|_| {
                r.play(Section::Pause, 8);
                r.drop = size;
                r.play(Section::Drop, 8);
                r.drop = None;
                r.d.look_name.clone()
            })
            .collect()
    };
    let (small, big, by_ear) = (seen(Some(0.4)), seen(Some(1.0)), seen(None));
    let has = |l: &[String], id: &str| l.iter().any(|x| x == id);
    assert!(has(&small, "stage:fire") && has(&small, "drop-ring") && !has(&small, "drop-chase"), "{small:?}");
    assert!(!has(&big, "stage:fire") && !has(&big, "drop-ring") && has(&big, "drop-chase"), "{big:?}");
    assert!(["stage:fire", "drop-ring", "drop-chase", "drop-strobe"].iter().all(|id| has(&by_ear, id)), "by ear any drop has any of them: {by_ear:?}");
    // Back to Kickline's own pick: nothing is kept of it.
    r.s.set_drops(playbook::find("drop-ring").unwrap(), Drops::OnlyBiggest);
    assert_eq!(r.s.drop_looks.len(), 1);
}

/// Nothing left on for the biggest drop: it has what there is, and is never dark.
#[test]
fn a_drop_no_look_is_for_has_any_that_is_on() {
    let mut r = Rig::new();
    r.s.flash_safe = false;
    r.s.off_looks = playbook::looks_for(Section::Drop).filter(|l| l.strongest()).map(|l| l.id.to_string()).collect();
    let seen = drops_of(&mut r, &[0.4, 1.0, 1.0]);
    assert!(seen.iter().all(|x| !x.0.strongest() && x.1 > 0.0));
    // The same when only the stage's own are on.
    dragon(&mut r);
    r.s.stage_looks[0].drops = Drops::NotBiggest;
    r.s.off_looks = playbook::looks_for(Section::Drop).map(|l| l.id.to_string()).collect();
    r.play(Section::Pause, 8);
    r.drop = Some(1.0);
    r.play(Section::Drop, 8);
    assert_eq!(r.d.look_name, "stage:fire");
}

/// A show from before these settings opens, its stars as "More"; and one without them is saved as it was.
#[test]
fn a_show_from_before_keeps_its_stars() {
    let s: DirectorSettings = serde_json::from_str(r#"{"fav_looks":["drop-ring"],"stage_looks":[{"id":"fire","name":"Fire breath","section":"Drop","fav":true,"pieces":[]}]}"#).unwrap();
    assert_eq!((s.often("drop-ring"), s.stage_looks[0].often(), s.stage_looks[0].drops), (Often::More, Often::More, Drops::Any));
    let text = serde_json::to_string(&s).unwrap();
    assert!(!["less", "drop_looks", "\"drops\""].iter().any(|w| text.contains(w)), "{text}");
}

fn playing(r: &Rig) -> Vec<String> {
    r.d.slots.iter().map(|s| s.name.clone()).filter(|n| n != "—").collect()
}

/// "Try it on the lights now" with a look that is switched off: Auto took
/// it away again on the very next frame, so the DJ saw a flicker and no
/// more. What is tried stays until the next change Auto would make anyway.
#[test]
fn a_tried_look_stays_until_the_next_change_even_when_it_is_switched_off() {
    let mut r = Rig::new();
    r.s.off_looks = vec!["groove-radar".into(), "drop-chase".into()];
    r.play(Section::Groove, 12);
    r.d.preview = Some("groove-radar".into());
    // From bar 3 its eight bars are up at bar 11, and the next eight-bar line is bar 16.
    r.play_from(Section::Groove, 12, 50);
    assert_eq!(r.d.look_name, "groove-radar", "until its normal time is up");
    r.play_from(Section::Groove, 62, 4);
    assert!(r.d.look_name.starts_with("groove") && r.d.look_name != "groove-radar", "{}", r.d.look_name);
    // One for another part, tried in this one: until the part changes.
    r.d.preview = Some("drop-chase".into());
    r.play_from(Section::Groove, 66, 8);
    assert_eq!(r.d.look_name, "drop-chase");
    r.play(Section::Melodic, 4);
    assert!(r.d.look_name.starts_with("melodic"), "{}", r.d.look_name);
}

/// Flash-safe is a promise to the people in the room: trying a strobe
/// doesn't get round it, and switching it on ends a strobe being tried.
#[test]
fn a_strobe_cannot_be_tried_while_flash_safe_is_on() {
    let _t = files(&[("flash", "motion", ANY, PANEL, true)]);
    let mut r = Rig::new();
    r.play(Section::Drop, 6);
    let was = r.d.look_name.clone();
    for id in ["drop-strobe", "fx:flash"] {
        r.d.preview = Some(id.into());
        let seen = r.play_from(Section::Drop, 6, 1);
        assert_eq!(r.d.look_name, was);
        assert!(!seen.iter().any(|n| n == "Strobe" || n == "flash"), "{seen:?}");
    }
    r.s.flash_safe = false;
    for id in ["drop-strobe", "fx:flash"] {
        r.d.preview = Some(id.into());
        r.play_from(Section::Drop, 7, 2);
        assert_eq!(r.d.look_name, id);
        r.s.flash_safe = true;
        r.play_from(Section::Drop, 9, 1);
        assert_ne!(r.d.look_name, id);
        r.s.flash_safe = false;
    }
    // A look of the stage's own with a strobe in it, held too: it went on
    // until its bars were up. (Found by `mixed`, 30 December 2026.)
    dragon(&mut r);
    r.s.stage_looks[0].pieces[1].effect = "Strobe".into();
    for hold in [false, true] {
        r.s.flash_safe = false;
        r.d.hold(hold);
        r.d.preview = Some("stage:fire".into());
        r.play_from(Section::Drop, 7, 2);
        assert_eq!(r.d.look_name, "stage:fire");
        r.s.flash_safe = true;
        r.play_from(Section::Drop, 9, 1);
        assert_ne!(r.d.look_name, "stage:fire", "held {hold}");
    }
}

/// The strobe that Flash-safe ends doesn't go on while it fades out: up to
/// two beats of it, eight between tracks, and in a mix as long as the mix.
#[test]
fn a_strobe_is_gone_the_moment_flash_safe_is_pressed() {
    let _t = files(&[]);
    let strobing = |r: &Rig| r.auto.iter().filter(|l| l.active.is_some() && l.opacity > 0.0 && l.clips[0].as_ref().is_some_and(|c| c.name == "Strobe")).count();
    for (what, then) in [("playing", None), ("fading out in a mix", Some(32.0)), ("between tracks", None)] {
        let mut r = Rig::new();
        r.s.flash_safe = false;
        r.idle = what == "between tracks";
        r.play(Section::Groove, 8);
        r.d.preview = Some("drop-strobe".into());
        r.play_from(Section::Groove, 8, 2);
        if let Some(beats) = then {
            r.d.new_track(beats);
            r.play_from(Section::Groove, 10, 4);
        }
        assert!(strobing(&r) > 0, "{what}");
        r.s.flash_safe = true;
        r.step(Section::Groove, 14);
        assert_eq!(strobing(&r), 0, "{what}");
        // What comes in its place is there at once, not after a fade.
        r.play_from(Section::Groove, 14, 1);
        let lit = r.auto.iter().filter(|l| l.active.is_some()).map(|l| l.opacity).fold(0.0, f32::max);
        assert!(lit > 0.15, "{what}: {lit}");
    }
}

/// Tried by hand, one of the stage's own whose groups are then taken away
/// lit nothing any more, and stayed until its bars were up.
#[test]
fn a_stages_own_look_being_tried_gives_way_when_there_is_nothing_left_of_it() {
    let mut r = Rig::new();
    dragon(&mut r);
    r.play(Section::Drop, 6);
    r.d.preview = Some("stage:fire".into());
    r.play_from(Section::Drop, 6, 2);
    assert_eq!(r.d.look_name, "stage:fire");
    r.groups.retain(|g| g != "Eyes");
    r.play_from(Section::Drop, 8, 1);
    assert_eq!(r.d.look_name, "stage:fire", "the head is still there");
    r.groups = vec!["Bar".into()];
    r.play_from(Section::Drop, 9, 1);
    assert_ne!(r.d.look_name, "stage:fire");
    assert!(r.auto.iter().any(|l| l.active.is_some()));
}

/// The same button for an effect file: it plays by itself, ticked or not,
/// and also when it was written for shapes this stage doesn't have.
#[test]
fn a_tried_effect_file_plays_by_itself_until_the_next_change() {
    let _t = files(&[("one", "motion", ANY, PANEL, false), ("ticked", "wash", ANY, PANEL, false)]);
    let mut r = Rig::new();
    r.s.library_effects = vec!["ticked".into()];
    r.play(Section::Groove, 12);
    r.d.preview = Some("fx:one".into());
    r.play_from(Section::Groove, 12, 50);
    assert_eq!((r.d.look_name.as_str(), playing(&r)), ("fx:one", vec!["one".to_string()]));
    r.play_from(Section::Groove, 62, 4);
    assert!(r.d.look_name.starts_with("groove"), "{}", r.d.look_name);
    r.groups = vec!["dot".into()];
    r.shapes = vec![("dot".into(), crate::shape::Shape::Spot)];
    r.play(Section::Groove, 4);
    r.d.preview = Some("fx:one".into());
    r.play_from(Section::Groove, 4, 2);
    assert_eq!(playing(&r), ["one"]);
    // One that isn't there changes nothing.
    r.d.preview = Some("fx:gone".into());
    r.play_from(Section::Groove, 6, 1);
    assert_eq!(playing(&r), ["one"]);
}

/// "Never use" on something being tried: it goes at once, like any other.
#[test]
fn a_tried_look_can_be_let_go() {
    let mut r = Rig::new();
    r.s.off_looks = vec!["groove-radar".into()];
    r.play(Section::Groove, 12);
    r.d.preview = Some("groove-radar".into());
    r.play_from(Section::Groove, 12, 2);
    r.d.let_go();
    r.play_from(Section::Groove, 14, 1);
    assert_ne!(r.d.look_name, "groove-radar");
}

/// A short pause in a part where an effect file plays by itself: coming
/// back brought "its look" back, which has nothing of its own, and the
/// lights stayed dark until the next change.
#[test]
fn after_a_short_pause_the_effect_file_that_played_by_itself_is_back() {
    let _t = files(&[("one", "motion", ANY, PANEL, false), ("two", "motion", ANY, PANEL, false)]);
    let mut r = Rig::new();
    r.s.library_effects = vec!["one".into(), "two".into()];
    r.s.off_looks = playbook::looks_for(Section::Groove).map(|l| l.id.to_string()).collect();
    r.play(Section::Groove, 16);
    let was = (r.d.look_name.clone(), playing(&r));
    assert!(was.0.starts_with("fx:"));
    r.play(Section::Pause, 2);
    r.play(Section::Groove, 2);
    assert_eq!((r.d.look_name.clone(), playing(&r)), was);
}

#[test]
fn an_effect_file_only_plays_where_it_suits() {
    let _t = files(&[("groove", "motion", "[\"groove\"]", PANEL, false), ("flash", "motion", ANY, PANEL, true), ("accent", "accent", ANY, PANEL, false), ("off", "motion", ANY, PANEL, false)]);
    registry::switch_off("off", "x");
    let (_, m) = set(&["groove", "flash", "accent", "off", "not here"], 80);
    assert!(m.iter().any(|x| x.1 == "groove"));
    for (look, name) in &m {
        assert!(name != "groove" || look.starts_with("groove"), "{look}");
        assert!(!["flash", "accent", "off"].contains(&name.as_str()), "{name}");
    }
    // On a group of the wrong shape: never.
    let mut r = Rig::new();
    r.s.library_effects = vec!["groove".into()];
    r.groups = vec!["dot".into(), "wall".into()];
    r.shapes = vec![("dot".into(), crate::shape::Shape::Spot), ("wall".into(), crate::shape::Shape::Panel)];
    let mut wall = 0;
    for _ in 0..12 {
        r.play(Section::Groove, 12);
        let on = |g: &str| r.d.slots.iter().any(|s| s.group.as_deref() == Some(g) && s.name == "groove");
        assert!(!on("dot"));
        wall += on("wall") as u32;
        r.play(Section::Drop, 12);
    }
    assert!(wall > 1);
}

#[test]
fn going_back_brings_the_same_effect_file_back() {
    let _t = files(&[("one", "motion", ANY, PANEL, false), ("two", "motion", ANY, PANEL, false)]);
    let mut r = Rig::new();
    r.s.library_effects = vec!["one".into(), "two".into()];
    let motion = |r: &Rig| r.d.slots.iter().find(|s| s.role == Role::Motion).unwrap().name.clone();
    let mut seen = 0;
    for _ in 0..12 {
        r.play(Section::Groove, 12);
        let had = (r.d.look_name.clone(), motion(&r));
        r.play(Section::Drop, 2);
        r.play(Section::Groove, 4);
        assert_eq!((r.d.look_name.clone(), motion(&r)), had);
        seen += ["one", "two"].contains(&had.1.as_str()) as u32;
        r.play(Section::Melodic, 12);
    }
    assert!(seen > 0);
}

#[test]
fn one_taken_away_while_it_plays_makes_room() {
    let _t = files(&[("one", "motion", ANY, PANEL, false)]);
    let mut r = Rig::new();
    r.s.library_effects = vec!["one".into()];
    let motion = |r: &Rig| r.d.slots.iter().find(|s| s.role == Role::Motion).unwrap().name.clone();
    let mut i = 0;
    while { r.play([Section::Groove, Section::Drop][i % 2], 12); motion(&r) != "one" } {
        i += 1;
        assert!(i < 30);
    }
    registry::switch_off("one", "x");
    r.play([Section::Groove, Section::Drop][i % 2], 1);
    assert_ne!(motion(&r), "one");
}

#[test]
fn an_effect_file_runs_smoothly_through_a_build_up_and_flash_safe_caps_it() {
    let _t = files(&[("one", "motion", ANY, PANEL, false)]);
    for flash_safe in [true, false] {
        let mut r = Rig::new();
        r.s.flash_safe = flash_safe;
        r.s.library_effects = vec!["one".into()];
        let (mut fastest, mut builds) = (0.0f32, 0);
        for _ in 0..12 {
            r.play(Section::Groove, 12);
            let mut was: Option<(f64, f64, usize, f64)> = None;
            for b in 0..32 {
                r.play_from(Section::BuildUp, b, 1);
                let si = r.d.slots.iter().position(|s| s.role == Role::Motion).unwrap();
                let at = si * 2 + r.d.slots[si].cur;
                let Some(Generator::Library(c)) = r.auto[at].clips[0].as_ref().map(|c| &c.generator) else {
                    was = None;
                    continue;
                };
                builds += 1;
                fastest = fastest.max(c.rate);
                let phase = (r.beat - r.auto[at].trigger_beat) * c.rate as f64;
                if let Some((p, b, _, rate)) = was.filter(|w| w.2 == at) {
                    let went = phase - p;
                    // It only ever gets faster, so never less than at the last look.
                    assert!(went >= (r.beat - b) * rate * 0.99 && (!flash_safe || went <= (r.beat - b) * 1.01), "{went} in {} beats", r.beat - b);
                }
                was = Some((phase, r.beat, at, c.rate as f64));
            }
        }
        assert!(builds > 20, "{builds}");
        assert_eq!(fastest > 1.0, !flash_safe, "{fastest}");
    }
}

/// What flashes over all its lights keeps to the beat; what runs along
/// them goes on getting faster, and so does all of it without Flash-safe.
#[test]
fn with_flash_safe_a_build_up_never_pulses_more_than_once_a_beat() {
    let _t = files(&[]);
    for flash_safe in [true, false] {
        let mut r = Rig::new();
        r.s.flash_safe = flash_safe;
        r.play(Section::Groove, 8);
        r.play_from(Section::BuildUp, 0, 34);
        let (mut pulses, mut checks, mut runs) = (0.0f32, 0.0f32, 0.0f32);
        for id in ["build-chase", "build-burst", "build-checker"] {
            r.d.preview = Some(id.into());
            r.play_from(Section::BuildUp, 34, 2);
            for g in r.auto.iter().filter(|l| l.active.is_some()).filter_map(|l| l.clip()).map(|c| &c.generator) {
                match g {
                    Generator::BeatPulse { per_beat, .. } | Generator::Burst { per_beat, .. } => pulses = pulses.max(*per_beat),
                    Generator::Checker { beats, .. } => checks = checks.max(0.5 / beats),
                    Generator::Chase { beats_per_cycle, .. } => runs = runs.max(1.0 / beats_per_cycle),
                    _ => {}
                }
            }
        }
        assert!(runs > 1.1, "the runners get faster: {runs}");
        if flash_safe {
            assert!((0.99..=1.001).contains(&pulses) && (0.99..=1.001).contains(&checks), "{pulses} {checks}");
        } else {
            assert!(pulses > 2.0 && checks > 1.1, "{pulses} {checks}");
        }
    }
}

#[test]
fn a_look_shown_by_hand_is_shown_as_written() {
    let _t = files(&[("one", "motion", ANY, PANEL, false)]);
    let mut r = Rig::new();
    r.s.library_effects = vec!["one".into()];
    r.play(Section::Groove, 12);
    for l in playbook::looks_for(Section::Groove).filter(|l| l.motion.is_some()).take(6) {
        r.d.preview = Some(l.id.into());
        r.play(Section::Groove, 1);
        assert!(r.d.slots.iter().all(|s| s.name != "one"), "{}", l.id);
    }
}

#[test]
fn auto_gives_each_group_effects_that_read_on_its_shape() {
    use crate::shape::{suits, Shape};
    let strip = |name: &str| crate::scenes::bank().iter().find(|s| s.name == name).is_some_and(|s| s.generator.is_strip());
    let motion_on = |r: &Rig, g: &str| r.d.slots.iter().find(|s| s.role == Role::Motion && s.group.as_deref() == Some(g)).map(|s| s.name.clone()).unwrap();
    let mut r = Rig::new();
    r.groups = vec!["triangle".into(), "dot".into(), "rest".into()];
    r.shapes = vec![("triangle".into(), Shape::Loop), ("dot".into(), Shape::Spot), ("rest".into(), Shape::Mixed)];
    let (mut swapped, mut looks) = (0, 0);
    for _ in 0..30 {
        r.play(Section::Groove, 8);
        r.play(Section::Melodic, 8);
        let look = playbook::find(&r.d.look_name).unwrap();
        let Some(written) = look.motion.map(|m| m.effect) else { continue };
        looks += 1;
        let tri = motion_on(&r, "triangle");
        assert!(suits(&tri, strip(&tri), Shape::Loop), "{} on a loop in {}", tri, look.id);
        let dot = motion_on(&r, "dot");
        assert!(suits(&dot, strip(&dot), Shape::Spot), "{} on a spot in {}", dot, look.id);
        // A mixed group plays the look as written.
        assert_eq!(motion_on(&r, "rest"), written);
        if tri != written {
            swapped += 1;
        }
    }
    assert!(looks > 5 && swapped > 0, "{looks} looks, {swapped} swapped");
}

/// The looks and the light of a track's drops, one after another.
fn drops_of(r: &mut Rig, sizes: &[f32]) -> Vec<(&'static Look, f32)> {
    sizes
        .iter()
        .map(|size| {
            r.play(Section::Pause, 8);
            r.drop = Some(*size);
            r.play(Section::Drop, 24);
            let lit = r.auto.iter().map(|l| l.opacity).sum::<f32>();
            r.drop = None;
            (r.d.look.unwrap(), lit)
        })
        .collect()
}

/// Every drop had the same chance of the strobe and the same light: the
/// last one of a track was no bigger than its first.
#[test]
fn the_biggest_drop_has_the_strongest_looks_and_the_most_light() {
    let mut r = Rig::new();
    r.s.flash_safe = false;
    for _ in 0..4 {
        let seen = drops_of(&mut r, &[0.4, 0.8, 1.0]);
        let strong: Vec<bool> = seen.iter().map(|x| x.0.strongest()).collect();
        assert_eq!(strong, [false, false, true], "{:?}", seen.iter().map(|x| x.0.id).collect::<Vec<_>>());
        assert!(seen[0].1 < seen[1].1 && seen[1].1 < seen[2].1, "{:?}", seen.iter().map(|x| x.1).collect::<Vec<_>>());
    }
}

/// The groups an effect wasn't written for: hardly lit in a small drop, all of them in the biggest.
#[test]
fn the_whole_rig_leads_in_the_biggest_drop_only() {
    let support = |size: Option<f32>| {
        let mut r = Rig::new();
        r.groups = vec!["Spine".into(), "Belly".into()];
        r.roles.set("Spine", Some(crate::roles::StageRole::Path));
        r.roles.set("Belly", Some(crate::roles::StageRole::Fill));
        r.s.off_looks = playbook::LOOKS.iter().filter(|l| l.id != "drop-chase").map(|l| l.id.to_string()).collect();
        r.drop = size;
        r.play(Section::Drop, 24);
        let of = |g: &str| r.auto.iter().filter(|l| l.target.as_deref() == Some(g)).map(|l| l.opacity).fold(0.0, f32::max);
        of("Belly") / of("Spine")
    };
    assert!((support(None) - 0.4).abs() < 0.01, "as it was, where the drop isn't known");
    assert!(support(Some(0.4)) < 0.2 && support(Some(1.0)) > 0.99);
}

/// With only a few looks left on, no drop goes without one, and none is kept back.
#[test]
fn a_short_list_of_drop_looks_is_every_drops() {
    let mut r = Rig::new();
    r.s.flash_safe = false;
    r.s.off_looks = playbook::looks_for(Section::Drop).map(|l| l.id).filter(|id| !["drop-strobe", "drop-chase"].contains(id)).map(String::from).collect();
    let seen: Vec<&str> = drops_of(&mut r, &[0.4, 0.8, 1.0, 0.4, 0.8, 1.0]).iter().map(|x| x.0.id).collect();
    assert!(seen.windows(2).all(|w| w[0] != w[1]), "{seen:?}");
}

/// Hold kept 20 of 40 looks: the others need the beat, and when that was
/// unsure another came all the same.
#[test]
fn a_held_look_stays_when_the_beat_is_unsure() {
    for part in [Section::Groove, Section::Drop, Section::BuildUp, Section::Melodic] {
        for l in playbook::looks_for(part).filter(|l| !l.strobe()) {
            let mut r = Rig::new();
            r.s.off_looks = playbook::looks_for(part).filter(|x| x.id != l.id).map(|x| x.id.to_string()).collect();
            r.play(part, 6);
            assert_eq!(r.d.look_name, l.id);
            r.s.off_looks.clear();
            r.d.hold(true);
            r.steady = false;
            r.play(part, 40);
            assert_eq!(r.d.look_name, l.id, "{}", r.d.why());
            r.d.hold(false);
            r.play(part, 1);
            // (Where there is one that can do without.)
            let others = playbook::looks_for(part).any(|x| !x.needs_beat());
            assert_eq!(r.d.look_name == l.id, !l.needs_beat() || !others, "let go, it is as with any other");
        }
    }
}

/// What may not be seen goes, held or not.
#[test]
fn hold_does_not_keep_a_strobe_or_what_was_switched_off() {
    let mut r = Rig::new();
    r.s.flash_safe = false;
    r.play(Section::Drop, 2);
    r.d.preview = Some("drop-strobe".into());
    r.d.hold(true);
    r.play_from(Section::Drop, 2, 2);
    assert_eq!(r.d.look_name, "drop-strobe");
    r.s.flash_safe = true;
    r.play_from(Section::Drop, 4, 1);
    let now = r.d.look_name.clone();
    assert!(now != "drop-strobe" && r.d.held());
    r.s.off_looks.push(now.clone());
    r.play_from(Section::Drop, 5, 1);
    assert_ne!(r.d.look_name, now);
}

/// Held, and the music stopped: what came when it was back was Auto's own
/// pick, and that was held through every part.
#[test]
fn hold_ends_when_the_music_stops() {
    let mut r = Rig::new();
    r.play(Section::Groove, 8);
    r.d.hold(true);
    // (A moment of quiet isn't the end of it.)
    r.play(Section::Pause, 8);
    assert!(r.d.held());
    r.idle = true;
    r.play(Section::Pause, 8);
    assert!(!r.d.held());
    // A calm look can be held too, until there is music.
    r.d.hold(true);
    r.play(Section::Pause, 8);
    assert!(r.d.held());
    r.idle = false;
    r.play(Section::Groove, 8);
    assert!(!r.d.held());
    r.play(Section::Drop, 2);
    assert!(r.d.look_name.starts_with("drop"), "{}", r.d.look_name);
}
