//! The engine and the music: the beat, the followed track, the style, a set that ends.

use super::*;

/// A drop the track's waveform forecasts hits the moment its bass is
/// heard, with the place in the track known. The forecast alone does
/// nothing, and neither does the bass without the place.
#[test]
fn a_forecast_drop_hits_when_its_bass_lands() {
    use lumen_core::anlz::{Analysis, GridBeat};
    use lumen_core::AudioBand as B;
    let beat_s = 60.0 / 165.0;
    let bar_s = 4.0 * beat_s;
    let track = || {
        let grid: Vec<GridBeat> = (0..400).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 165.0, ms: (b as f64 * beat_s * 1000.0) as u32 }).collect();
        // Full for 8 bars, the bass held back for 8 (the build), full from bar 16.
        let col = |c: usize| c as f64 / 150.0 / bar_s;
        let low: Vec<u8> = (0..150 * 140).map(|c| if (8.0..16.0).contains(&col(c)) { 3 } else { 20 }).collect();
        crate::rekordbox::Loaded::new("77".into(), "Atlantis_320k".into(), Analysis { grid, phrases: None, wave: vec![20; 150 * 140], low })
    };
    let run = |bass_lands: bool, place_known: bool| {
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        e.comp.director.on = true;
        e.comp.director.genre = lumen_core::Genre::HardDance;
        e.comp.director.auto_style = false;
        let rb = std::sync::Arc::new(std::sync::Mutex::new(crate::rekordbox::Status::default()));
        e.rekordbox = Some(rb.clone());
        // (How loud full is, kept from before: else the build, the first thing heard, reads as full.)
        e.remember_heard_full(0.8 * 0.2);
        let t = track();
        assert!(t.cues.as_ref().is_some_and(|c| c.cues.iter().any(|c| (c.at - 16.0 * bar_s).abs() < 0.01)), "the waveform shows the drop at bar 16");
        let dt = 1.0 / 44.0;
        let mut part_at_drop = None;
        // From bar 11 to bar 18.
        for k in 0..(7.0 * bar_s / dt) as usize {
            let pos = 11.0 * bar_s + k as f64 * dt;
            let now = Instant::now();
            let fit = lumen_core::tracklock::Fit { end_s: pos as f32, score: 0.9, rival_beat: 0.1, rival_bar: 0.1, rival_place: 0.1 };
            let lock = crate::rekordbox::Lock { track: t.clone(), end_s: pos as f32, at: now, pitch: 1.0, fit, bar_known: true, place_known, confirmed: now, by_sound: false, from_deck: false, kicks: Default::default() };
            rb.lock().unwrap().lock = Some(lock.clone());
            e.track.lock = Some(lock);
            let dropped = bass_lands && pos >= 16.0 * bar_s;
            let mut a = AudioBands::default();
            let (sub, bass, level) = if dropped { (0.1, 0.1, 0.15) } else { (0.01, 0.01, 0.1) };
            a.raw[B::Sub.index()] = sub;
            a.raw[B::Bass.index()] = bass;
            a.raw[B::Level.index()] = level;
            a.values[B::Level.index()] = 0.8;
            a.values[B::Sub.index()] = if dropped { 0.8 } else { 0.25 };
            a.values[B::Bass.index()] = 0.6;
            a.values[B::High.index()] = 0.75;
            e.bands_for_test = Some(a);
            if part_at_drop.is_none() && pos >= 16.0 * bar_s - 2.0 * dt {
                part_at_drop = Some((e.comp.sections.current(), e.impacts));
            }
            e.step(dt, false, now);
        }
        (part_at_drop.unwrap(), e.impacts, e.comp.sections.current())
    };
    let ((before, hits_before), hits, after) = run(true, true);
    assert_eq!((before, hits_before), (lumen_core::Section::Melodic, 0), "the low end out (by ear a build-up is a breakdown), and nothing yet, going into the drop");
    assert_eq!((hits, after), (1, lumen_core::Section::Drop), "one hit as the bass lands");
    assert_eq!(run(false, true).1, 0, "the forecast alone never fires");
    assert_eq!(run(true, false).1, 0, "nor the bass without the place in the track");
}

/// With the place in the playing track known, and believed (what is
/// heard is as full as the track is there), the lights follow the
/// track's own parts, worked out ahead of time from its file: the
/// build-up shows as the build-up, and the drop lands on its bar.
#[test]
fn the_lights_follow_the_tracks_own_parts_while_the_place_is_believed() {
    use lumen_core::anlz::{Analysis, GridBeat};
    use lumen_core::trackparts::{BeatLevels, TrackParts};
    use lumen_core::{AudioBand as B, Section};
    let beat_s = 60.0 / 165.0;
    let bar_s = 4.0 * beat_s;
    // The track: full for 8 bars, the bass held back for 8 (the build), full from bar 16.
    let held_back = |bar: f64| (8.0..16.0).contains(&bar);
    let track = |measured: bool| {
        let grid: Vec<GridBeat> = (0..400).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 165.0, ms: (b as f64 * beat_s * 1000.0) as u32 }).collect();
        let low: Vec<u8> = (0..150 * 140).map(|c| if held_back(c as f64 / 150.0 / bar_s) { 3 } else { 20 }).collect();
        let beats: Vec<(f64, u16)> = grid.iter().map(|b| (b.ms as f64 / 1000.0, b.in_bar)).collect();
        let t = crate::rekordbox::Loaded::new("77".into(), "Atlantis_320k".into(), Analysis { grid, phrases: None, wave: vec![20; 150 * 140], low });
        if measured {
            let levels: Vec<BeatLevels> = (0..400).map(|b| if held_back(b as f64 / 4.0) { BeatLevels { kick: 0.3, bass: 0.1, mid: 0.6, high: 0.7, level: 0.4 } } else { BeatLevels { kick: 0.9, bass: 0.9, mid: 0.6, high: 0.7, level: 0.9 } }).collect();
            let parts = TrackParts::new(&beats, &levels).expect("parts");
            assert_eq!((parts.at(7.5 * bar_s), parts.at(8.5 * bar_s), parts.at(15.5 * bar_s), parts.at(16.5 * bar_s)), (Some(Section::Drop), Some(Section::BuildUp), Some(Section::BuildUp), Some(Section::Drop)));
            let _ = t.parts.set(std::sync::Arc::new(parts));
        }
        t
    };
    // Bars 1 to 19 of it. `heard_is_the_track`: the low end heard goes with the
    // track's (else a drop is heard all the way). Returns, at bar 4, whether the
    // place is believed; at bar 14, the part shown and whether the place is
    // believed; and the place in the track where the part turned to the drop last.
    let run_early = |measured: bool, heard_is_the_track: bool, rekordbox_now: &str, fire_early_ms: f32| {
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        e.sync.lookahead_ms = fire_early_ms;
        e.comp.director.on = true;
        e.comp.director.genre = lumen_core::Genre::HardDance;
        e.comp.director.auto_style = false;
        let rb = std::sync::Arc::new(std::sync::Mutex::new(crate::rekordbox::Status::default()));
        rb.lock().unwrap().recent.push(crate::rekordbox::Played { content_id: "77".into(), title: rekordbox_now.into(), bpm: 165.0, ..Default::default() });
        e.rekordbox = Some(rb.clone());
        let t = track(measured);
        let dt = 1.0 / 44.0;
        let (mut early, mut in_build, mut dropped_at, mut was) = (None, None, None, None);
        for k in 0..(18.0 * bar_s / dt) as usize {
            let pos = bar_s + k as f64 * dt;
            let now = Instant::now();
            let fit = lumen_core::tracklock::Fit { end_s: pos as f32, score: 0.9, rival_beat: 0.1, rival_bar: 0.1, rival_place: 0.1 };
            let lock = crate::rekordbox::Lock { track: t.clone(), end_s: pos as f32, at: now, pitch: 1.0, fit, bar_known: true, place_known: true, confirmed: now, by_sound: false, from_deck: false, kicks: Default::default() };
            rb.lock().unwrap().lock = Some(lock.clone());
            e.track.lock = Some(lock);
            let full = !heard_is_the_track || !held_back(pos / bar_s);
            let mut a = AudioBands::default();
            a.raw[B::Sub.index()] = if full { 0.1 } else { 0.012 };
            a.raw[B::Bass.index()] = if full { 0.1 } else { 0.012 };
            a.raw[B::Level.index()] = 0.15;
            // (Levelled, it all looks full.)
            a.values[B::Level.index()] = 0.8;
            a.values[B::Sub.index()] = 0.8;
            a.values[B::Bass.index()] = 0.6;
            a.values[B::High.index()] = 0.75;
            e.bands_for_test = Some(a);
            e.step(dt, false, now);
            let part = e.comp.sections.current();
            if early.is_none() && pos >= 4.0 * bar_s {
                early = Some(e.track.place_ok);
            }
            if in_build.is_none() && pos >= 14.0 * bar_s {
                in_build = Some((part, e.track.place_ok));
            }
            if part == Section::Drop && was != Some(Section::Drop) {
                dropped_at = Some(pos / bar_s);
            }
            was = Some(part);
        }
        (early.unwrap(), in_build.unwrap(), dropped_at.unwrap())
    };
    let run = |measured: bool, heard_is_the_track: bool, rekordbox_now: &str| run_early(measured, heard_is_the_track, rekordbox_now, 0.0);
    let (early, in_build, dropped_at) = run(true, true, "Atlantis_320k");
    assert!(early, "believed a couple of seconds in");
    assert_eq!(in_build, (Section::BuildUp, true), "the track's build-up, whatever the levelled sound says");
    assert!((16.0..16.02).contains(&dropped_at), "the drop lands on its bar: bar {dropped_at:.3}");
    // The lights fire early to make up for the output's delay: the move to the drop with them.
    let (.., dropped_at) = run_early(true, true, "Atlantis_320k", 60.0);
    let early_s = (16.0 - dropped_at) * bar_s;
    assert!((0.035..0.0605).contains(&early_s), "60 ms early (to within a frame): {early_s:.4} s");
    // The file not measured (yet, or not found): the live rules, as before.
    let (early, in_build, _) = run(false, true, "Atlantis_320k");
    assert!(early, "the place is believed all the same");
    assert_eq!(in_build.0, Section::BuildUp, "the track's waveform showed the bass going out with the rest still loud, and by ear the low end is out");
    // A drop heard all through the track's build: the place can't be right, and isn't followed.
    let (early, in_build, _) = run(true, false, "Atlantis_320k");
    assert!(early);
    assert_eq!(in_build, (Section::Drop, false), "not believed: the live rules again");
    // The place claimed is in the track before the newest rekordbox has logged: slower to be believed.
    let (early, ..) = run(true, true, "Another track");
    assert!(!early, "a claim on the older track has to agree for longer");
}

/// How loud "full" is outlasts a pause between tracks, and can be kept
/// from one launch to the next: a track that opens quietly is followed
/// from its first bars, where it used to be judged against nothing but
/// itself until its first drop had been heard.
#[test]
fn how_loud_full_is_outlasts_a_pause_and_a_restart() {
    use lumen_core::anlz::{Analysis, GridBeat};
    use lumen_core::trackparts::{BeatLevels, TrackParts};
    use lumen_core::{AudioBand as B, Section};
    let beat_s = 60.0 / 165.0;
    let bar_s = 4.0 * beat_s;
    // The track: full for 8 bars, the bass held back for 8 (the build), full from bar 16.
    let held_back = |bar: f64| (8.0..16.0).contains(&bar);
    let grid: Vec<GridBeat> = (0..400).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 165.0, ms: (b as f64 * beat_s * 1000.0) as u32 }).collect();
    let low: Vec<u8> = (0..150 * 140).map(|c| if held_back(c as f64 / 150.0 / bar_s) { 3 } else { 20 }).collect();
    let beats: Vec<(f64, u16)> = grid.iter().map(|b| (b.ms as f64 / 1000.0, b.in_bar)).collect();
    let t = crate::rekordbox::Loaded::new("77".into(), "Atlantis_320k".into(), Analysis { grid, phrases: None, wave: vec![20; 150 * 140], low });
    let levels: Vec<BeatLevels> = (0..400).map(|b| if held_back(b as f64 / 4.0) { BeatLevels { kick: 0.3, bass: 0.1, mid: 0.6, high: 0.7, level: 0.4 } } else { BeatLevels { kick: 0.9, bass: 0.9, mid: 0.6, high: 0.7, level: 0.9 } }).collect();
    let _ = t.parts.set(std::sync::Arc::new(TrackParts::new(&beats, &levels).expect("parts")));
    let engine = || {
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        e.sync.lookahead_ms = 0.0;
        e.comp.director.on = true;
        e.comp.director.genre = lumen_core::Genre::HardDance;
        e.comp.director.auto_style = false;
        let rb = std::sync::Arc::new(std::sync::Mutex::new(crate::rekordbox::Status::default()));
        rb.lock().unwrap().recent.push(crate::rekordbox::Played { content_id: "77".into(), title: "Atlantis_320k".into(), bpm: 165.0, ..Default::default() });
        e.rekordbox = Some(rb);
        e
    };
    // The track from one bar to another, heard as it is. Returns whether the
    // place was believed, and the part shown, three bars in and at the end.
    let play = |e: &mut Engine, from_bar: f64, to_bar: f64| {
        let dt = 1.0 / 44.0;
        let mut three_in = None;
        for k in 0..((to_bar - from_bar) * bar_s / dt) as usize {
            let pos = from_bar * bar_s + k as f64 * dt;
            let now = Instant::now();
            let fit = lumen_core::tracklock::Fit { end_s: pos as f32, score: 0.9, rival_beat: 0.1, rival_bar: 0.1, rival_place: 0.1 };
            let lock = crate::rekordbox::Lock { track: t.clone(), end_s: pos as f32, at: now, pitch: 1.0, fit, bar_known: true, place_known: true, confirmed: now, by_sound: false, from_deck: false, kicks: Default::default() };
            e.rekordbox.as_ref().unwrap().lock().unwrap().lock = Some(lock.clone());
            e.track.lock = Some(lock);
            let full = !held_back(pos / bar_s);
            let mut a = AudioBands::default();
            a.raw[B::Sub.index()] = if full { 0.1 } else { 0.012 };
            a.raw[B::Bass.index()] = if full { 0.1 } else { 0.012 };
            a.raw[B::Level.index()] = 0.15;
            a.values[B::Level.index()] = 0.8;
            a.values[B::Sub.index()] = 0.8;
            a.values[B::Bass.index()] = 0.6;
            a.values[B::High.index()] = 0.75;
            e.bands_for_test = Some(a);
            e.step(dt, false, now);
            if three_in.is_none() && pos >= (from_bar + 3.0) * bar_s {
                three_in = Some((e.track.place_ok, e.comp.sections.current()));
            }
        }
        (three_in.unwrap(), (e.track.place_ok, e.comp.sections.current()))
    };
    // Just opened, and the track is in its quiet build-up: nothing to judge the place by.
    let mut cold = engine();
    assert_eq!(cold.heard_full_level(), None);
    let (three_in, at_end) = play(&mut cold, 9.0, 15.9);
    assert!(!three_in.0 && !at_end.0, "not believed, all through the build-up");
    cold.start_demo_audio();
    cold.bands_for_test = None;
    for _ in 0..88 {
        cold.step(1.0 / 44.0, false, Instant::now());
    }
    assert_eq!(cold.heard_full_level(), None, "the demo song's level is not the DJ's");
    // Last night it heard the track's drop. Tonight it starts from that.
    let mut last_night = engine();
    play(&mut last_night, 1.0, 7.9);
    let kept = last_night.heard_full_level().expect("a level");
    assert!((kept - 0.8 * 0.2).abs() < 0.01, "{kept}");
    let mut tonight = engine();
    tonight.remember_heard_full(kept);
    let (three_in, at_end) = play(&mut tonight, 9.0, 15.9);
    assert_eq!((three_in, at_end), ((true, Section::BuildUp), (true, Section::BuildUp)), "the build-up is the track's own from three bars in");
    // The music stopped for five minutes between two tracks: the same.
    let mut e = engine();
    play(&mut e, 1.0, 7.9);
    e.track.lock = None;
    e.rekordbox.as_ref().unwrap().lock().unwrap().lock = None;
    for _ in 0..1500 {
        e.bands_for_test = Some(AudioBands::default());
        e.step(0.2, false, Instant::now());
    }
    assert!((e.heard_full_level().unwrap() - kept).abs() < 0.01, "silence doesn't run it down");
    let (three_in, _) = play(&mut e, 9.0, 15.9);
    assert_eq!(three_in, (true, Section::BuildUp));
}

/// The full level kept from last time also judges the first track by
/// ear, before rekordbox has said what it is: its opening at a fifth of
/// what full was is not a drop. Just opened with nothing kept, the first
/// music heard is all there is to go by, and reads as full.
#[test]
fn the_full_level_kept_from_last_time_judges_the_first_track_by_ear() {
    use lumen_core::{AudioBand as B, AudioBands, Section};
    let opening = |kept: Option<f64>| {
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        e.comp.director.on = true;
        e.comp.director.genre = lumen_core::Genre::HardDance;
        e.comp.director.auto_style = false;
        if let Some(level) = kept {
            e.remember_heard_full(level);
        }
        let mut a = AudioBands::default();
        a.raw[B::Sub.index()] = 0.02;
        a.raw[B::Bass.index()] = 0.02;
        a.raw[B::High.index()] = 0.05;
        a.raw[B::Level.index()] = 0.1;
        a.values[B::Level.index()] = 0.8;
        // Eight seconds: sixteen beats at the clock's 120 BPM.
        for _ in 0..(8 * 44) {
            e.bands_for_test = Some(a);
            e.step(1.0 / 44.0, false, Instant::now());
        }
        e.comp.sections.current()
    };
    assert_eq!(opening(None), Section::Drop);
    assert_ne!(opening(Some(0.8 * 0.2)), Section::Drop);
}

/// A place in the track rekordbox shows is believed after two seconds
/// of agreeing with the sound, and in any other track after ten: the
/// beat matcher used to claim places in the track before. A track
/// recognised by its sound is as good as the newest, logged or not.
#[test]
fn a_place_found_by_sound_is_believed_as_soon_as_the_newest_tracks() {
    use lumen_core::anlz::{Analysis, GridBeat};
    use lumen_core::AudioBand as B;
    let believed_after = |by_sound: bool, seconds: f64| {
        let grid: Vec<GridBeat> = (0..400).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 165.0, ms: (b as f64 * 363.64) as u32 }).collect();
        let track = crate::rekordbox::Loaded::new("77".into(), "Coming in".into(), Analysis { grid, phrases: None, wave: vec![20; 150 * 140], low: vec![20; 150 * 140] });
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        let rb = std::sync::Arc::new(std::sync::Mutex::new(crate::rekordbox::Status::default()));
        rb.lock().unwrap().recent.push(crate::rekordbox::Played { content_id: "1".into(), title: "The one rekordbox shows".into(), ..Default::default() });
        e.rekordbox = Some(rb.clone());
        let dt = 1.0 / 44.0;
        for k in 0..(seconds / dt) as usize {
            let pos = 20.0 + k as f64 * dt;
            let now = Instant::now();
            let fit = lumen_core::tracklock::Fit { end_s: pos as f32, score: 0.9, rival_beat: 0.1, rival_bar: 0.1, rival_place: 0.1 };
            let lock = crate::rekordbox::Lock { track: track.clone(), end_s: pos as f32, at: now, pitch: 1.0, fit, bar_known: true, place_known: true, confirmed: now, by_sound, from_deck: false, kicks: Default::default() };
            rb.lock().unwrap().lock = Some(lock.clone());
            e.track.lock = Some(lock);
            let mut a = lumen_core::AudioBands::default();
            a.raw[B::Sub.index()] = 0.1;
            a.raw[B::Bass.index()] = 0.1;
            a.raw[B::Level.index()] = 0.15;
            e.bands_for_test = Some(a);
            e.step(dt, false, now);
        }
        e.track.place_ok
    };
    assert!(!believed_after(false, 5.0), "the beat matcher's place in a track rekordbox doesn't show: not in five seconds");
    assert!(believed_after(true, 5.0), "the sound's place");
    assert!(believed_after(true, 0.1), "the sound's place needs no proving");
}

/// From a set on 25 December: between a track's end and the next one being
/// recognised, four parts in four seconds. Whatever is heard in between,
/// the lights stay with the part they were in, for as long as a mix takes.
#[test]
fn the_lights_keep_the_part_between_two_tracks() {
    use lumen_core::anlz::{Analysis, GridBeat};
    use lumen_core::{AudioBand as B, Section};
    let grid: Vec<GridBeat> = (0..400).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 165.0, ms: (b as f64 * 363.64) as u32 }).collect();
    let track = crate::rekordbox::Loaded::new("77".into(), "Going out".into(), Analysis { grid, phrases: None, wave: vec![20; 150 * 140], low: vec![20; 150 * 140] });
    track.parts.set(std::sync::Arc::new(lumen_core::trackparts::TrackParts { bars: (0..100).map(|b| (b as f64 * 1.4546, Section::Melodic)).collect(), end_s: 145.0, ..Default::default() })).unwrap();
    let p = crate::stage::example_show();
    let mut e = Engine::new(p.composition, p.output);
    let rb = std::sync::Arc::new(std::sync::Mutex::new(crate::rekordbox::Status::default()));
    e.rekordbox = Some(rb.clone());
    e.comp.director.genre = lumen_core::Genre::HardDance;
    let dt = 1.0 / 44.0;
    let step = |e: &mut Engine, pos: Option<f64>, loud: f32| {
        let now = Instant::now();
        rb.lock().unwrap().lock = pos.map(|pos| {
            let fit = lumen_core::tracklock::Fit { end_s: pos as f32, score: 0.9, rival_beat: 0.1, rival_bar: 0.1, rival_place: 0.1 };
            crate::rekordbox::Lock { track: track.clone(), end_s: pos as f32, at: now, pitch: 1.0, fit, bar_known: true, place_known: true, confirmed: now, by_sound: true, from_deck: false, kicks: Default::default() }
        });
        let mut a = lumen_core::AudioBands::default();
        a.raw[B::Sub.index()] = loud;
        a.raw[B::Bass.index()] = loud;
        a.raw[B::Level.index()] = loud * 1.5;
        e.bands_for_test = Some(a);
        e.step(dt, false, now);
        e.comp.sections.current()
    };
    for k in 0..(12.0 / dt) as usize {
        step(&mut e, Some(20.0 + k as f64 * dt), 0.1);
    }
    assert!(e.track.part.is_some() && e.comp.sections.current() == Section::Melodic, "followed first");
    // The track goes; a gap, then something full comes in.
    for k in 0..(6.0 / dt) as usize {
        let part = step(&mut e, None, if (k as f64 * dt) < 2.0 { 0.002 } else { 0.2 });
        assert_eq!(part, Section::Melodic, "{:.1} s into the mix", k as f64 * dt);
    }
    assert!(e.track.part.is_none(), "and nothing says a track is followed");
    for _ in 0..(3.0 / dt) as usize {
        step(&mut e, None, 0.2);
    }
    assert!(!e.comp.sections.following_map(), "then listening decides again");
}

/// A track that plays one part all through, at 150 BPM, and the lock on it at a place.
fn one_part_track(id: &str, part: lumen_core::Section) -> crate::rekordbox::Loaded {
    use lumen_core::anlz::{Analysis, GridBeat};
    let grid: Vec<GridBeat> = (0..400).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 150.0, ms: b * 400 }).collect();
    let track = crate::rekordbox::Loaded::new(id.into(), format!("Track {id}"), Analysis { grid, phrases: None, wave: vec![20; 150 * 160], low: vec![20; 150 * 160] });
    track.parts.set(std::sync::Arc::new(lumen_core::trackparts::TrackParts { bars: (0..100).map(|b| (b as f64 * 1.6, part)).collect(), end_s: 160.0, ..Default::default() })).unwrap();
    track
}

fn lock_at(track: &crate::rekordbox::Loaded, pos: f64, now: Instant) -> crate::rekordbox::Lock {
    let fit = lumen_core::tracklock::Fit { end_s: pos as f32, score: 0.9, rival_beat: 0.1, rival_bar: 0.1, rival_place: 0.1 };
    crate::rekordbox::Lock { track: track.clone(), end_s: pos as f32, at: now, pitch: 1.0, fit, bar_known: true, place_known: true, confirmed: now, by_sound: true, from_deck: false, kicks: Default::default() }
}

/// The next track takes over in the same part as the one before: it gets
/// a look of its own all the same, landing on a bar line of its own; and
/// while it is only heard coming in, the look stays.
#[test]
fn a_track_that_takes_over_brings_a_look_of_its_own() {
    let (a, b) = (one_part_track("1", lumen_core::Section::Groove), one_part_track("2", lumen_core::Section::Groove));
    let p = crate::stage::example_show();
    let mut e = Engine::new(p.composition, p.output);
    let rb = std::sync::Arc::new(std::sync::Mutex::new(crate::rekordbox::Status::default()));
    e.rekordbox = Some(rb.clone());
    e.comp.director.genre = lumen_core::Genre::HardDance;
    e.comp.director.on = true;
    let dt = 1.0 / 44.0;
    // `next_from`: how long before the takeover the next one is heard; `gap`: seconds with neither.
    let mut run = |track: &crate::rekordbox::Loaded, from: f64, seconds: f64, next: Option<(&crate::rekordbox::Loaded, f64)>| {
        let mut looks: Vec<(f64, String, String)> = Vec::new();
        for k in 0..(seconds / dt) as usize {
            let (now, t) = (Instant::now(), k as f64 * dt);
            {
                let mut s = rb.lock().unwrap();
                s.lock = Some(lock_at(track, from + t, now));
                s.next_lock = next.filter(|(_, at)| t >= *at).map(|(n, at)| lock_at(n, t - at, now));
            }
            let mut bands = lumen_core::AudioBands::default();
            (bands.raw[lumen_core::AudioBand::Sub.index()], bands.raw[lumen_core::AudioBand::Bass.index()], bands.raw[lumen_core::AudioBand::Level.index()]) = (0.12, 0.12, 0.2);
            // (A kick on every beat: this is music.)
            bands.hits[0] = ((from + t) / 0.4) as _;
            e.bands_for_test = Some(bands);
            e.step(dt, false, now);
            let (look, why) = (e.comp.director_rt.look_name.clone(), e.comp.director_rt.why());
            if looks.last().is_none_or(|l| l.1 != look) {
                looks.push((t, look, why.to_string()));
            }
        }
        looks
    };
    run(&a, 40.0, 30.0, None);
    // Heard under the first one for the 40 s its look would have been up in.
    let during = run(&a, 70.0, 40.0, Some((&b, 0.5)));
    assert!(during.len() <= 2 && during.iter().skip(1).all(|l| l.0 < 1.0), "the look waits for the mix: {during:?}");
    let after = run(&b, 39.5, 6.0, None);
    assert_eq!(after.len(), 2, "one new look, for the new track: {after:?}");
    assert!(after[1].0 < 1.0 && after[1].2.contains("the next track"), "{after:?}");
}

/// The face, with a known track of 150 BPM on it from the first bar: 8
/// bars of groove, 8 of breakdown, 8 of build-up, 24 of drop, 8 of
/// breakdown, 8 of build-up and 24 of the biggest drop. `each` gets the
/// engine and the place in the track, 44 times a second.
fn a_track_on_the_face(settings: impl Fn(&mut lumen_core::DirectorSettings), each: impl FnMut(&Engine, f64)) {
    a_track_on(crate::example_stages::face_show(), settings, each);
}

/// The same on another stage.
fn a_track_on(p: crate::project::Project, settings: impl Fn(&mut lumen_core::DirectorSettings), mut each: impl FnMut(&Engine, f64)) {
    use lumen_core::anlz::{Analysis, GridBeat};
    use lumen_core::trackparts::{DropSize, TrackParts};
    use lumen_core::{AudioBand as B, Section as S};
    let bars: Vec<S> = [(S::Groove, 8), (S::Melodic, 8), (S::BuildUp, 8), (S::Drop, 24), (S::Melodic, 8), (S::BuildUp, 8), (S::Drop, 24)].into_iter().flat_map(|(p, n)| vec![p; n]).collect();
    let grid: Vec<GridBeat> = (0..bars.len() as u32 * 4 + 8).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 150.0, ms: b * 400 }).collect();
    let track = crate::rekordbox::Loaded::new("9".into(), "A track".into(), Analysis { grid, phrases: None, wave: vec![20; 150 * 160], low: vec![20; 150 * 160] });
    let drops = [(24, 48, 0.8), (64, 88, 1.0)].map(|(a, b, size)| DropSize { from_s: a as f64 * 1.6, to_s: b as f64 * 1.6, size }).to_vec();
    track.parts.set(std::sync::Arc::new(TrackParts { bars: bars.iter().enumerate().map(|(i, p)| (i as f64 * 1.6, *p)).collect(), end_s: bars.len() as f64 * 1.6, drops, ..Default::default() })).unwrap();
    let mut e = Engine::new(p.composition, p.output);
    let rb = std::sync::Arc::new(std::sync::Mutex::new(crate::rekordbox::Status::default()));
    e.rekordbox = Some(rb.clone());
    e.sync.lookahead_ms = 0.0;
    e.comp.director_rt.seed(3);
    let d = &mut e.comp.director;
    (d.on, d.genre, d.auto_style) = (true, lumen_core::Genre::HardDance, false);
    settings(d);
    let dt = 1.0 / 44.0;
    let start = Instant::now();
    for k in 0..(bars.len() as f64 * 1.6 / dt) as usize {
        let (pos, now) = (k as f64 * dt, start + std::time::Duration::from_secs_f64(k as f64 * dt));
        rb.lock().unwrap().lock = Some(lock_at(&track, pos, now));
        let (beat, part) = (pos / 0.4, bars[(pos / 1.6) as usize]);
        let kick = matches!(part, S::Groove | S::Drop);
        let since = beat.fract() as f32 * 0.4;
        let mut a = AudioBands::default();
        let on = |x: f32, k: bool| if k { x } else { 0.0 };
        a.set(B::Kick, on((-since / 0.18).exp(), kick));
        a.set(B::Snare, on((-since / 0.15).exp(), beat as u64 % 2 == 1));
        a.set(B::HiHat, (-((beat * 2.0).fract() as f32 * 0.2) / 0.07).exp());
        a.set(B::Bass, on(0.25 + 0.7 * (-((beat + 0.5).fract() as f32 * 0.4) / 0.25).exp(), kick));
        a.set(B::Sub, on(0.3 + 0.6 * (-since / 0.2).exp(), kick));
        (a.values[B::LowMid.index()], a.values[B::HighMid.index()], a.values[B::High.index()]) = (0.5, 0.5, 0.4);
        a.set(B::Level, if kick { 0.9 } else { 0.5 });
        for b in [B::Sub, B::Bass] {
            a.raw[b.index()] = if kick { 0.15 } else { 0.02 };
        }
        a.raw[B::Level.index()] = 0.2;
        a.hits = [beat as u64, beat as u64 / 2, (beat * 2.0) as u64, beat as u64, beat as u64 / 4].map(|x| x as _);
        e.bands_for_test = Some(a);
        e.step(dt, false, now);
        each(&e, pos);
    }
}

/// Behind These Hazel Eyes, 27 December: the first half of a long drop is a
/// groove to its DJ. Said while the track plays, the lights go by it: a
/// groove, the dark moment, and the drop where he hears it.
#[test]
fn a_part_put_right_moves_the_drop() {
    use lumen_core::{trackparts::Mine, Section as S};
    let (mut seen, mut gap, mut after) = (Vec::new(), 0u32, 0u32);
    a_track_on_the_face(|d| d.before_drop = lumen_core::choreography::BeforeDrop::Dark, |e, pos| {
        let l = e.track.lock.as_ref();
        if (20.0..20.02).contains(&pos) {
            let parts = &l.expect("locked").track.parts;
            parts.of_file(std::path::Path::new("Put right while it plays.mp3"));
            parts.keep("A track", vec![Mine { from_s: 38.4, to_s: 57.6, part: S::Groove }]).unwrap();
        }
        let light = || e.lights.iter().flatten().map(|p| p.iter().map(|c| *c as u32).sum::<u32>()).sum::<u32>();
        match pos {
            40.0..56.0 | 58.0..76.0 => seen.push((pos < 57.0, e.comp.sections.current())),
            57.05..57.5 => gap += light(),
            57.7..58.2 => after += light(),
            _ => {}
        }
    });
    assert!(seen.iter().all(|(first, s)| *s == if *first { S::Groove } else { S::Drop }));
    assert!(gap == 0 && after > 0, "dark before the drop, then the drop: {gap} {after}");
}

/// All of it, through the engine to the lights: only the eyes in the two
/// beats before each drop, everything at once on it, the drop's look the
/// other way round after eight bars and in other colours after sixteen,
/// and the drop's colours back in the second one.
#[test]
fn a_known_track_is_lit_as_one_piece() {
    let light = |e: &Engine, eyes: bool| e.output.fixtures.iter().zip(&e.lights).filter(|(f, _)| f.name.starts_with("Eye") == eyes).flat_map(|(_, l)| l).map(|p| p.iter().map(|c| *c as f64).sum::<f64>()).sum::<f64>();
    let (mut before, mut gap, mut after, mut turns, mut colours) = (vec![], vec![], vec![], vec![], vec![]);
    a_track_on_the_face(|_| {}, |e, pos| {
        for drop in [24.0 * 1.6, 64.0 * 1.6] {
            match pos - drop {
                x if (-1.6..-0.9).contains(&x) => before.push(light(e, false)),
                x if (-0.6..-0.05).contains(&x) => gap.push((light(e, false), light(e, true))),
                x if (0.1..0.9).contains(&x) => after.push(light(e, false)),
                x if x > 1.0 && x < 38.0 => {
                    let now = (drop as i64, e.comp.director_rt.look_name.clone(), e.comp.director_rt.turn());
                    if turns.last() != Some(&now) {
                        turns.push(now);
                    }
                    if x < 2.0 && colours.len() < 2 && !colours.iter().any(|c: &(i64, String)| c.0 == drop as i64) {
                        colours.push((drop as i64, e.comp.director_rt.palette_name.clone()));
                    }
                }
                _ => {}
            }
        }
    });
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    assert!(gap.iter().all(|g| g.0 == 0.0 && g.1 > 0.0), "only the eyes: {gap:?}");
    assert!(mean(&before) > 0.0 && mean(&after) > mean(&before), "{} before, {} after", mean(&before), mean(&after));
    let [first, second] = [38, 102].map(|d| turns.iter().filter(|t| t.0 == d).map(|t| (t.1.as_str(), t.2)).collect::<Vec<_>>());
    for drop in [&first, &second] {
        let own = drop[0].0.starts_with("stage:");
        assert!(drop.len() >= if own { 2 } else { 3 } && drop[1] == (drop[0].0, 1), "{drop:?}");
    }
    assert_ne!(first[0].0, second[0].0);
    assert_eq!(colours[0].1, colours[1].1, "the drops share their colours");
}

/// Only this look in drops, and nothing else that changes it.
fn only(d: &mut lumen_core::DirectorSettings, look: &str, m: lumen_core::Modifiers) {
    d.off_looks = lumen_core::playbook::looks_for(lumen_core::Section::Drop).filter(|l| l.id != look).map(|l| l.id.to_string()).collect();
    d.look_modifiers.insert(look.into(), m);
    d.stage_looks.clear();
    (d.drops_develop, d.track_theme, d.palettes) = (false, false, false);
}

/// Each modifier through the engine to the lights: it is seen, and what is
/// dark for a drop or blacked out is dark at once, trails or not.
#[test]
fn modifiers_reach_the_lights() {
    use lumen_core::{Mirror, Modifiers};
    let none = Modifiers::default();
    // Every light over a second of the first drop, and the light in the gap before the second.
    let play = |m: Modifiers| {
        let (mut seen, mut gap) = (Vec::new(), 0u32);
        a_track_on_the_face(|d| {
            only(d, "drop-bounce", m);
            d.before_drop = lumen_core::choreography::BeforeDrop::Dark;
        }, |e, pos| {
            if (44.0..45.0).contains(&pos) {
                seen.extend(e.lights.iter().flatten().flat_map(|p| p.map(|c| c as f32)));
            } else if (102.4 - 0.6..102.4 - 0.05).contains(&pos) {
                gap += e.lights.iter().flatten().map(|p| p.iter().map(|c| *c as u32).sum::<u32>()).sum::<u32>();
            }
        });
        (seen, gap)
    };
    let plain = play(none).0;
    let light = |v: &[f32]| v.iter().sum::<f32>();
    for (what, m) in [
        ("mirrored", Modifiers { mirror: Mirror::Sides, ..none }),
        ("a quarter turn", Modifiers { rotate: 1, ..none }),
        ("the other way", Modifiers { reverse: true, ..none }),
        ("three times", Modifiers { repeat: 3, ..none }),
        ("larger", Modifiers { zoom: 2.0, ..none }),
        ("larger on the kick", Modifiers { pump: 1.0, ..none }),
        ("trails", Modifiers { trails: 0.6, ..none }),
        ("chopped", Modifiers { chop: 1, ..none }),
    ] {
        let (seen, gap) = play(m);
        let off = seen.iter().zip(&plain).map(|(a, b)| (a - b).abs()).sum::<f32>() / light(&plain);
        assert!(off > 0.03, "{what}: no different ({off})");
        assert_eq!(gap, 0, "{what}: dark before the drop");
        match what {
            "trails" => assert!(light(&seen) > 1.02 * light(&plain), "more is lit"),
            "chopped" => assert!((0.3..0.7).contains(&(light(&seen) / light(&plain))), "half the time: {}", light(&seen) / light(&plain)),
            _ => {}
        }
    }
}

/// Every modifier on a look that shows it, for a video. KICKLINE_FILM is the folder to write in.
#[test]
#[ignore]
fn film_the_modifiers() {
    use lumen_core::{Mirror, Modifiers};
    use std::io::Write;
    let Ok(dir) = std::env::var("KICKLINE_FILM") else { return };
    use lumen_core::stage_look::StageLook;
    let none = Modifiers::default();
    // (Looks made for the dragon: what each group does, and what is put on top.)
    let wings = |e: &'static str| [("Wing left", e, 0, 1.0), ("Wing right", e, 0, 1.0)];
    let list: Vec<(&str, Vec<(&str, &str, u8, f32)>, Modifiers)> = vec![
        ("mirror", [&wings("Chase")[..], &[("Head", "Chase", 1, 1.0), ("Belly", "Chase", 2, 1.0), ("Spine", "Meteor", 3, 1.0)]].concat(), Modifiers { mirror: Mirror::Sides, ..none }),
        ("rotate", [&wings("Chase")[..], &[("Head", "Chase", 1, 1.0), ("Belly", "Chase", 2, 1.0), ("Spine", "Meteor", 3, 1.0)]].concat(), Modifiers { rotate: 3, ..none }),
        ("reverse", [&wings("Wipe")[..], &[("Head", "Wipe", 1, 1.0), ("Belly", "Wipe", 2, 1.0), ("Spine", "Meteor", 3, 1.0)]].concat(), Modifiers { reverse: true, ..none }),
        ("repeat", [&wings("Left \u{2194} right")[..], &[("Head", "Bass bloom", 1, 1.0), ("Belly", "Left \u{2194} right", 2, 1.0), ("Spine", "Meteor", 3, 1.0)]].concat(), Modifiers { repeat: 3, ..none }),
        ("zoom", [&wings("Bass bloom")[..], &[("Head", "Bass bloom", 1, 1.0), ("Belly", "Bass bloom", 2, 1.0), ("Spine", "Meteor", 3, 0.6)]].concat(), Modifiers { zoom: 1.3, pump: 1.0, ..none }),
        ("trails", [&wings("Meteor bounce")[..], &[("Head", "Chase", 1, 1.0), ("Belly", "Chase", 2, 1.0), ("Spine", "Meteor bounce", 3, 1.0)]].concat(), Modifiers { trails: 0.6, ..none }),
        ("chop", [&wings("Plasma")[..], &[("Head", "Solid", 1, 1.0), ("Belly", "Plasma", 2, 1.0), ("Spine", "Solid", 3, 1.0)]].concat(), Modifiers { chop: 1, ..none }),
        ("two", [&wings("Chase")[..], &[("Head", "Chase", 1, 1.0), ("Belly", "Chase", 2, 1.0), ("Spine", "Meteor bounce", 3, 1.0)]].concat(), Modifiers { mirror: Mirror::Sides, trails: 0.6, ..none }),
    ];
    for (name, pieces, m) in &list {
        for (which, m) in [("plain", none), ("with", *m)] {
            let mut out = std::io::BufWriter::new(std::fs::File::create(format!("{dir}/dragon-{name}-{which}.rgb")).unwrap());
            let mut last = -1i64;
            let set = |d: &mut lumen_core::DirectorSettings| {
                only(d, "", none);
                let mut look = StageLook::new("x", "X", lumen_core::Section::Drop, pieces);
                look.pieces.iter_mut().for_each(|p| p.modifiers = m);
                d.stage_looks = vec![look];
            };
            a_track_on(crate::example_stages::dragon_show(), set, |e, pos| {
                if last < 0 {
                    let shape: Vec<_> = e.output.fixtures.iter().enumerate().map(|(i, f)| serde_json::json!({ "fixture": f, "pixels": e.lights.get(i).map_or(0, |l| l.len()), "places": e.output.types.get(f.type_id).map(|t| f.pixel_positions(e.output.aspect, t)) })).collect();
                    std::fs::write(format!("{dir}/dragon.json"), serde_json::json!({ "aspect": e.output.aspect, "fixtures": shape }).to_string()).unwrap();
                }
                let frame = (pos * 30.0) as i64;
                if (44.8..51.2).contains(&pos) && frame != last {
                    e.lights.iter().flatten().for_each(|p| out.write_all(p).unwrap());
                }
                last = frame;
            });
        }
    }
}

/// The same track as a film: a row a frame of every light, for a video of
/// how it is with and without. KICKLINE_FILM is the folder to write in.
#[test]
#[ignore]
fn film_a_track() {
    use std::io::Write;
    let Ok(dir) = std::env::var("KICKLINE_FILM") else { return };
    for (name, on, dark) in [("before", false, false), ("eyes", true, false), ("dark", true, true)] {
        let mut out = std::io::BufWriter::new(std::fs::File::create(format!("{dir}/{name}.rgb")).unwrap());
        let mut notes = std::io::BufWriter::new(std::fs::File::create(format!("{dir}/{name}.tsv")).unwrap());
        let mut last = -1i64;
        a_track_on_the_face(
            |d| {
                use lumen_core::choreography::BeforeDrop as Before;
                d.before_drop = if !on { Before::Nothing } else if dark { Before::Dark } else { Before::Eyes };
                (d.drops_develop, d.track_theme) = (on, on);
            },
            |e, pos| {
                if last < 0 {
                    let shape: Vec<_> = e.output.fixtures.iter().enumerate().map(|(i, f)| serde_json::json!({ "fixture": f, "pixels": e.lights.get(i).map_or(0, |l| l.len()), "places": e.output.types.get(f.type_id).map(|t| f.pixel_positions(e.output.aspect, t)) })).collect();
                    std::fs::write(format!("{dir}/stage.json"), serde_json::json!({ "aspect": e.output.aspect, "fixtures": shape }).to_string()).unwrap();
                }
                if (pos * 30.0) as i64 == last {
                    return;
                }
                last = (pos * 30.0) as i64;
                for p in e.lights.iter().flatten() {
                    out.write_all(p).unwrap();
                }
                let d = &e.comp.director_rt;
                writeln!(notes, "{pos:.3}\t{}\t{}\t{}\t{}\t{}\t{}", e.comp.sections.current().name(), d.look_name, d.turn(), d.palette_name, d.theme().map_or("", |t| t.name()), d.why()).unwrap();
            },
        );
    }
}

/// The first track of a night, and one found after minutes by ear, change nothing by themselves.
#[test]
fn only_a_track_that_follows_another_is_a_mix() {
    let track = one_part_track("1", lumen_core::Section::Groove);
    let now = Instant::now();
    assert!((beats_to_land(&lock_at(&track, 0.0, now), now) - 8.0).abs() < 0.01, "two bars from a bar line");
    let b = beats_to_land(&lock_at(&track, 1.0, now), now);
    assert!((b - 5.5).abs() < 0.05, "a beat and a half to the next one, and a bar more: {b}");
    let mut m = mix::TakesOver::default();
    assert!(!m.tick(0.1, Some("1")), "the first one");
    assert!(!m.tick(0.1, Some("1")));
    for _ in 0..50 {
        assert!(!m.tick(0.1, None), "nothing followed for five seconds");
    }
    assert!(m.tick(0.1, Some("2")), "the next one");
    for _ in 0..50 {
        m.tick(0.1, None);
    }
    assert!(!m.tick(0.1, Some("2")), "the same one again");
    for _ in 0..200 {
        m.tick(0.1, None);
    }
    assert!(!m.tick(0.1, Some("3")), "twenty seconds by ear: the lights have been with it for long");
}

/// The matcher is handed the sound as well as the beat: a sound-print
/// row 25 times a second, whatever the engine's own pace.
#[test]
fn the_sound_heard_is_kept_for_recognising_the_track() {
    let p = crate::stage::example_show();
    let mut e = Engine::new(p.composition, p.output);
    e.start_demo_audio();
    for _ in 0..(14 * 44) {
        e.step(1.0 / 44.0, false, Instant::now());
    }
    let h = e.heard().expect("heard enough to match");
    assert!((h.sound.total() as i64 - 14 * 25).abs() <= 1, "{} pictures in 14 s", h.sound.total());
    assert!(h.sound.window(h.sound.total()).is_some_and(|w| w.iter().any(|v| *v > 0.0)), "the demo beat leaves a picture");
    assert!((-0.02..0.04).contains(&h.sound_age_s), "{}", h.sound_age_s);
}

/// The Play screen names the track Kickline hears, and how far into it,
/// under the waveform: the DJ can see at a glance it has the right one.
#[test]
fn the_track_kickline_hears_is_named_with_the_place_in_it() {
    use lumen_core::anlz::{Analysis, GridBeat};
    let p = crate::stage::example_show();
    let mut e = Engine::new(p.composition, p.output);
    let now = Instant::now();
    assert_eq!(e.now_playing(now), None, "nothing recognised, nothing from rekordbox");
    // rekordbox shows a track Kickline hasn't found in the sound yet.
    e.track.name = "Bella Ciao (Hardstyle)".into();
    assert_eq!(e.now_playing(now).as_deref(), Some("rekordbox shows Bella Ciao (Hardstyle): not heard yet"));
    // The track it hears, with the place once that is known.
    let grid: Vec<GridBeat> = (0..400).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 165.0, ms: b * 364 }).collect();
    let t = crate::rekordbox::Loaded::new("77".into(), "Ran-D - Zombie".into(), Analysis { grid, phrases: None, wave: vec![20; 150 * 140], low: vec![20; 150 * 140] });
    let fit = lumen_core::tracklock::Fit { end_s: 83.0, score: 0.9, rival_beat: 0.1, rival_bar: 0.1, rival_place: 0.1 };
    e.track.lock = Some(crate::rekordbox::Lock { track: t, end_s: 83.0, at: now, pitch: 1.0, fit, bar_known: true, place_known: false, confirmed: now, by_sound: true, from_deck: false, kicks: Default::default() });
    assert_eq!(e.now_playing(now).as_deref(), Some("Now playing: Ran-D - Zombie"));
    e.track.lock.as_mut().unwrap().place_known = true;
    assert_eq!(e.now_playing(now).as_deref(), Some("Now playing: Ran-D - Zombie  ·  1:23"));
}

/// What the window says about where the song's parts come from, in a
/// few words, so it can be seen on the night which is deciding.
#[test]
fn the_status_says_where_the_parts_come_from() {
    use lumen_core::anlz::{Analysis, GridBeat};
    let p = crate::stage::example_show();
    let mut e = Engine::new(p.composition, p.output);
    assert_eq!(e.parts_note(), None, "no track lock: nothing to say");
    let grid: Vec<GridBeat> = (0..400).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 165.0, ms: b * 364 }).collect();
    let t = crate::rekordbox::Loaded::new("77".into(), "Atlantis_320k".into(), Analysis { grid, phrases: None, wave: vec![20; 150 * 140], low: vec![20; 150 * 140] });
    let now = Instant::now();
    let fit = lumen_core::tracklock::Fit { end_s: 30.0, score: 0.9, rival_beat: 0.1, rival_bar: 0.1, rival_place: 0.1 };
    e.track.lock = Some(crate::rekordbox::Lock { track: t.clone(), end_s: 30.0, at: now, pitch: 1.0, fit, bar_known: true, place_known: false, confirmed: now, by_sound: false, from_deck: false, kicks: Default::default() });
    assert_eq!(e.parts_note(), None, "only the beat or the bar known: the parts come from listening, as ever");
    assert!(matches!(e.sight(now), crate::ahead::Sight::ByEar));
    e.track.lock.as_mut().unwrap().place_known = true;
    assert_eq!(e.parts_note().as_deref(), Some("measuring the music file"));
    let _ = t.map.set(Err("/Music/a.mp3: No such file or directory".into()));
    assert_eq!(e.parts_note().as_deref(), Some("music file not read"));
    let t = crate::rekordbox::Loaded { map: Default::default(), ..t };
    let _ = t.map.set(Ok(std::sync::Arc::new(Default::default())));
    e.track.lock.as_mut().unwrap().track = t.clone();
    assert_eq!(e.parts_note().as_deref(), Some("no parts found in the music file"));
    let _ = t.parts.set(std::sync::Arc::new(Default::default()));
    assert_eq!(e.parts_note().as_deref(), Some("checking the place against the sound"));
    e.track.place_ok = true;
    assert_eq!(e.parts_note().as_deref(), Some("place confirmed"), "confirmed, but this style's parts come from listening");
    assert!(matches!(e.sight(now), crate::ahead::Sight::Checking), "nothing is drawn ahead until the lights follow it");
    e.track.part = Some(lumen_core::Section::BuildUp);
    assert_eq!(e.parts_note().as_deref(), Some("parts from the track: Build-up"));
    // From then on the track is seen from the very place it is at, waveform or not yet.
    let crate::ahead::Sight::Track(a) = e.sight(now + Duration::from_secs(2)) else { panic!("followed") };
    assert!((a.pos_s - 32.0).abs() < 0.2 && a.outline.is_none(), "{}", a.pos_s);
    // The track heard coming in under it is seen the same way, with its name.
    assert!(e.next_sight(now).is_none());
    let next = one_part_track("2", lumen_core::Section::Groove);
    e.mix.next_up = Some(lock_at(&next, 6.0, now));
    let (name, a) = e.next_sight(now + Duration::from_secs(2)).expect("the next one");
    assert_eq!((name.as_str(), a.parts.bars.len()), ("Track 2", 100));
    assert!((a.pos_s - 8.0).abs() < 0.2, "{}", a.pos_s);
    // And the live status file carries the same.
    let st = e.status_json();
    assert_eq!((st["lock"]["place_ok"].as_bool(), st["lock"]["part_by_track"].as_str()), (Some(true), Some("Build-up")));
}


/// From a live report: with rekordbox in front, macOS stopped drawing
/// Kickline's window, and rekordbox's news only reached the lights when it
/// did (a track change 200 s late, one never). The engine fetches it itself.
#[test]
fn rekordbox_news_reaches_the_lights_without_the_window() {
    let p = crate::stage::example_show();
    let mut e = Engine::new(p.composition, p.output);
    let rb = std::sync::Arc::new(std::sync::Mutex::new(crate::rekordbox::Status::default()));
    rb.lock().unwrap().recent.push(crate::rekordbox::Played { content_id: "9".into(), title: "Atlantis_320k".into(), bpm: 165.0, genre: "Hard Techno".into(), ..Default::default() });
    e.rekordbox = Some(rb.clone());
    e.start_demo_audio();
    let t0 = Instant::now();
    for _ in 0..(44 * 14) {
        e.step(1.0 / 44.0, false, t0);
    }
    assert_eq!(e.track.name, "Atlantis_320k");
    assert_eq!(e.track.bpm, Some(165.0));
    assert_eq!(e.track.genre, "Hard Techno");
    assert!(rb.lock().unwrap().heard.is_some(), "what was heard went to the matcher");
}

/// From a set played in Mixxx on 25 December: JUDAS, 177 BPM and not in
/// the library, was read as 132. The search was kept within 12% of Scrap
/// Attack's 150 BPM, the last track rekordbox had logged, hours before.
#[test]
fn a_track_logged_for_another_set_does_not_bound_the_tempo() {
    let p = crate::stage::example_show();
    let mut e = Engine::new(p.composition, p.output);
    e.track.bpm = Some(150.0);
    assert!(!e.logged_track_may_be_playing(), "nothing is recognised: it is another track");
    // With recognising switched off, what rekordbox logged is all there is to go by.
    e.sync.recognise_library = false;
    assert!(e.logged_track_may_be_playing());
}

/// By ear, a track at 190 BPM: over what single kicks were looked for at.
#[test]
fn a_track_at_190_bpm_is_followed_by_ear() {
    let p = crate::stage::example_show();
    let mut e = Engine::new(p.composition, p.output);
    e.comp.director.auto_style = true;
    (e.comp.bpm, e.manual_bpm) = (190.0, 190.0);
    e.start_demo_audio();
    let t0 = Instant::now();
    for _ in 0..(44 * 20) {
        e.step(1.0 / 44.0, false, t0);
    }
    assert_eq!(e.clock_out.source, lumen_core::ClockSource::Audio);
    assert!((e.comp.bpm / 190.0 - 1.0).abs() < 0.01 && e.tracker_seen.1, "{} BPM", e.comp.bpm);
}

/// Controllers and OSC too: they used to be read only while the window was drawn.
#[test]
fn controller_input_is_read_by_the_engine() {
    use lumen_core::controls::Message;
    let p = crate::stage::example_show();
    let mut e = Engine::new(p.composition, p.output);
    let io = std::sync::Arc::new(std::sync::Mutex::new(crate::control::Io::default()));
    e.controls_io = Some(io.clone());
    e.sync.link_enabled = true;
    io.lock().unwrap().inject(Message::Osc { address: "/kickline/link".into(), value: 0.0 });
    e.read_controls();
    assert!(!e.sync.link_enabled);
    // Tap tempo lives in the engine now.
    let t = Instant::now();
    for k in 0..4 {
        e.tap_at(false, t + std::time::Duration::from_millis(400 * k));
    }
    assert!((e.comp.bpm - 150.0).abs() < 0.2, "{}", e.comp.bpm);
}

/// From the set of 25 December: rekordbox logs a track about a minute
/// after it starts, and the style went by the logged one. TNT - 2005 was
/// playing, known by its sound, and its 160 BPM were held against the 136
/// of the track before and thrown out: it stayed on Trance to the end.
#[test]
fn the_style_goes_by_the_track_that_is_heard_not_the_one_rekordbox_logged() {
    use lumen_core::{Genre, Section};
    let p = crate::stage::example_show();
    let mut e = Engine::new(p.composition, p.output);
    e.comp.director.auto_style = true;
    e.comp.director.genre = Genre::Trance;
    e.comp.sections.force(Section::Melodic, 64);
    (e.track.name, e.track.bpm) = ("Chaah - The Funkiness of You".into(), Some(136.0));
    let mut beat = 0.0;
    let mut listen = |e: &mut Engine, tempo: f64, beats: f64| {
        let to = beat + beats;
        while beat < to {
            beat += 0.05;
            (e.clock_out.tempo, e.clock_out.steady, e.clock_out.analysis_beat) = (tempo, true, beat);
            e.watch_style();
        }
    };
    listen(&mut e, 136.0, 8.0);
    assert_eq!(e.comp.director.genre, Genre::Trance);
    // The next one is recognised; rekordbox still names the last.
    e.track.know(Some(style::Known { label: "TNT - 2005 (Official Hardstyle Video)".into(), bpm: Some(160.0), genre: String::new() }));
    listen(&mut e, 160.0, 4.0);
    assert_eq!(e.comp.director.genre, Genre::HardDance);
    // Its place lost for a moment (a jump, a blend): still that track.
    e.track.know(None);
    listen(&mut e, 160.0, 8.0);
    assert_eq!(e.comp.director.genre, Genre::HardDance);
    // A stretch where it slows down is no other style.
    listen(&mut e, 111.0, 100.0);
    assert_eq!(e.comp.director.genre, Genre::HardDance);
    // Nothing recognised any more, and rekordbox logs another: that one.
    (e.track.name, e.track.bpm) = ("Sunny Side".into(), Some(122.0));
    listen(&mut e, 122.0, 4.0);
    assert_eq!(e.comp.director.genre, Genre::House);
}

/// The live status file, for anything else on the computer to read.
#[test]
fn writes_a_live_status_file_with_any_alerts() {
    let dir = std::env::temp_dir().join(format!("kickline-status-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let p = crate::stage::example_show();
    let mut e = Engine::new(p.composition, p.output);
    e.status_path = Some(dir.join("status.json"));
    e.alerts_dir = Some(dir.join("alerts"));
    e.track.name = "Some track".into();
    e.start_demo_audio();
    let t0 = Instant::now();
    for _ in 0..(44 * 3) {
        e.step(1.0 / 44.0, false, t0);
    }
    let read = || -> serde_json::Value {
        crate::monitor::finish_writing();
        serde_json::from_slice(&std::fs::read(dir.join("status.json")).unwrap()).unwrap()
    };
    let st = read();
    assert_eq!(st["kickline"], env!("CARGO_PKG_VERSION"));
    // Two installers of one version are told apart by the build: here, the commit at least.
    let build = st["build"].as_str().unwrap();
    assert!(build != "unknown" && build.split(" · ").last().is_some_and(|c| c.len() == 7 && c.chars().all(|c| c.is_ascii_hexdigit())), "{build}");
    assert!(st["tempo"].as_f64().unwrap() > 0.0);
    for key in ["clock", "steady", "section", "look", "style", "auto", "link", "track", "lock", "output", "level", "alerts", "control"] {
        assert!(st.get(key).is_some(), "status lacks {key}: {st}");
    }
    assert_eq!(st["track"], "Some track");
    // Unplug the lights adapter (as the report's first minutes): an alert, its evidence saved.
    e.hand.send(true);
    e.force_port_down_for_test = true;
    for _ in 0..(44 * 3) {
        e.step(1.0 / 44.0, false, t0);
    }
    let st = read();
    let alerts = st["alerts"].as_array().unwrap();
    assert!(alerts.iter().any(|a| a["id"] == "output_port"), "{st}");
    let saved: Vec<_> = std::fs::read_dir(dir.join("alerts")).unwrap().collect();
    assert_eq!(saved.len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// From two recorded sets (25 December 2026): Kickline stood still for 1.3 s
/// during Timeless and 1.0 s during Her Voice while the music played on.
/// Only one picture of the sound was kept for all that time, so the place
/// in the track, which counts them, fell behind by as much, and the next
/// drop came a bar late on the lights. The sound itself had been heard:
/// it is caught up with.
#[test]
fn after_a_freeze_what_was_heard_is_as_long_as_the_music_that_played() {
    // Twelve seconds of notes that change every 100 ms, so any slip shows.
    let fs = 48_000.0f32;
    let sound: Vec<f32> = (0..(12.0 * fs) as usize)
        .map(|i| {
            let t = i as f32 / fs;
            let note = ((t * 10.0) as u32).wrapping_mul(2_654_435_761) >> 27;
            0.4 * (2.0 * std::f32::consts::PI * (120.0 * 1.2f32.powi(note as i32)) * t).sin()
        })
        .collect();
    let heard = |freeze: Option<(f64, f64)>| {
        let mut e = Engine::new(lumen_core::Composition::demo(), lumen_fixtures::AdvancedOutput::demo());
        let feed = lumen_audio::AudioFeed::manual("test", fs as u32, None);
        e.set_audio(AudioSource::Live(feed.clone()));
        let tick = 1.0 / 44.0;
        let (mut t, mut fed) = (0.0f64, 0usize);
        let now = Instant::now();
        while t < 11.9 {
            let real = match freeze {
                Some((at, long)) if t <= at && at < t + tick => long,
                _ => tick,
            };
            t += real;
            // (The sound card doesn't wait: its thread goes on hearing.)
            let to = ((t * fs as f64) as usize).min(sound.len());
            for part in sound[fed..to].chunks(480) {
                feed.push(part);
            }
            fed = to;
            let dt = real.min(LONGEST_TICK_S);
            e.missed_s = real - dt;
            e.step(dt, false, now);
        }
        (e.lately.sound.clone(), e.lately.total)
    };
    let (steady, steady_slots) = heard(None);
    for long in [0.3, 1.33] {
        let (frozen, slots) = heard(Some((6.0, long)));
        assert!(frozen.total().abs_diff(steady.total()) <= 1, "a {long} s freeze: {} pictures of the sound, not {}", frozen.total(), steady.total());
        assert!(slots.abs_diff(steady_slots) <= 2, "a {long} s freeze: {slots} levels kept, not {steady_slots}");
        // And they are of what played meanwhile, not of one moment.
        let newest = steady.total().min(frozen.total());
        let (a, b) = (steady.window(newest).unwrap(), frozen.window(newest).unwrap());
        let dot = |x: &[f32], y: &[f32]| x.iter().zip(y).map(|(p, q)| p * q).sum::<f32>();
        let alike = dot(&a, &b) / (dot(&a, &a) * dot(&b, &b)).sqrt();
        assert!(alike > 0.8, "a {long} s freeze: only {alike:.2} like the music that played");
    }
    // Asleep for an hour: no hour of pictures to make up.
    let mut e = Engine::new(lumen_core::Composition::demo(), lumen_fixtures::AdvancedOutput::demo());
    e.set_audio(AudioSource::Live(lumen_audio::AudioFeed::manual("test", fs as u32, None)));
    e.missed_s = 3600.0;
    let t0 = Instant::now();
    e.step(LONGEST_TICK_S, false, t0);
    assert!(t0.elapsed().as_secs_f32() < 2.0, "{:?}", t0.elapsed());
}

/// What froze it could not be told from the recordings: they show the gap
/// and nothing of who was holding things up.
#[test]
fn a_freeze_is_written_down_with_what_held_the_lights_up() {
    assert_eq!(what_froze(1.3, 1.25, 0.0, 0.01), "the window");
    assert_eq!(what_froze(1.3, 0.0, 1.28, 0.01), "the controllers");
    assert_eq!(what_froze(1.3, 0.0, 0.0, 1.2), "the lights' own work");
    assert_eq!(what_froze(1.3, 0.02, 0.0, 0.03), "the computer", "nothing of ours was running");
}

/// From a review of a live report: the engine ticks at 44 Hz but keeps
/// what it hears at 50 a second; the spare slots went in as silence,
/// which reads as six fake kicks a second and spoilt every match.
#[test]
fn what_is_heard_for_matching_has_no_silent_gaps() {
    let p = crate::stage::example_show();
    let mut e = Engine::new(p.composition, p.output);
    e.bands.raw[lumen_core::AudioBand::Level.index()] = 0.5;
    let now = Instant::now();
    for _ in 0..(44 * 5) {
        e.lately.loudness(&e.bands.raw, 1.0 / 44.0, now);
    }
    let kept = e.heard_env_for_test();
    assert!(kept.len() >= 245, "{}", kept.len());
    let gaps = kept.iter().filter(|v| **v == 0.0).count();
    assert_eq!(gaps, 0, "{gaps} silent slots in a steady sound");
}
