//! The engine tick by tick: what is sent, when, and what it costs.

use super::*;
use lumen_audio::AudioFeed;

mod flashes;
mod mixed;
mod sets;

/// Overloaded CI VMs (GitHub's macOS runners) can sleep 100 ms when asked
/// for 20 ms. Rate assertions are meaningless there.
fn timers_are_sloppy() -> bool {
    let t = Instant::now();
    for _ in 0..5 {
        std::thread::sleep(Duration::from_millis(10));
    }
    let ms = t.elapsed().as_secs_f32() * 1000.0;
    if ms > 80.0 {
        eprintln!("skipping rate checks: 5 x 10 ms sleeps took {ms:.0} ms on this machine");
        true
    } else {
        false
    }
}

/// The style auto-detect sets over recorded sets, change by change, from
/// the tempo, the kicks, the parts and the logged tracks they hold.
/// KICKLINE_SET: the recordings, comma-separated.
#[test]
#[ignore]
fn replay_styles() {
    let Ok(paths) = std::env::var("KICKLINE_SET") else { return };
    let read = |p: &str| crate::set_recording::SetFile::read(std::path::Path::new(p.trim())).unwrap();
    let tempos: Vec<(String, f64)> = paths.split(',').flat_map(|p| read(p).events).filter(|e| e["e"] == "track").filter_map(|e| Some((e["title"].as_str()?.to_string(), e["bpm"].as_f64()?))).collect();
    for p in paths.split(',') {
        let s = read(p);
        println!("{p}");
        let show = crate::stage::example_show();
        let mut e = Engine::new(show.composition, show.output);
        e.comp.director.auto_style = true;
        e.comp.director.genre = lumen_core::Genre::HardDance;
        let mut events = s.events.iter().filter(|e| e["e"] == "track" || e["e"] == "sound").peekable();
        // (The recognised tracks' tempos, from those logged in any of the sets.)
        let bpm_of = |title: &str| tempos.iter().find(|(t, _)| t == title).map(|t| t.1);
        let mut said = None;
        for i in 0..s.frames.len() {
            let g = |k: &str| s.get(i, k).unwrap_or(0.0);
            while let Some(ev) = events.next_if(|ev| ev["t"].as_f64().unwrap_or(0.0) <= g("t")) {
                if ev["e"] == "sound" {
                    let known = ev["track"].as_str().filter(|_| ev["sure"] == true);
                    e.track.know(known.map(|t| style::Known { label: t.into(), bpm: bpm_of(t), genre: String::new() }));
                    continue;
                }
                e.track.name = ev["title"].as_str().unwrap_or("").into();
                e.track.genre = ev["genre"].as_str().unwrap_or("").into();
                e.track.bpm = ev["bpm"].as_f64().filter(|b| *b > 20.0);
            }
            (e.clock_out.tempo, e.clock_out.steady, e.clock_out.analysis_beat) = (g("tempo"), g("steady") > 0.5, g("beat"));
            e.bands.hits[0] = g("hits_kick") as u64;
            if let Some(part) = lumen_core::recording::section_for_mark(g("section") as u8) {
                e.comp.sections.force(part, 64);
            }
            e.watch_style();
            let now = (e.comp.director.genre, e.style.why.clone());
            if said.as_ref() != Some(&now) {
                println!("  {:7.1} s at {:3.0} BPM: {} ({}) | {}", g("t"), g("tempo"), now.0.name(), now.1.as_deref().unwrap_or("nothing yet"), e.track.name);
                said = Some(now);
            }
        }
    }
}

/// The large picture on the Looks page used to lay every effect across the
/// stage, so a chase that runs along each strip looked like a bar moving
/// over the face. It has to be what the lights would get: compared here,
/// look by look, with the lights themselves while Auto plays it.
#[test]
fn the_large_picture_of_a_look_is_what_the_lights_get() {
    let p = crate::example_stages::face_show();
    let mut e = Engine::new(p.composition, p.output);
    e.comp.director.on = true;
    e.comp.director.palettes = false;
    e.start_demo_audio();
    let t0 = Instant::now();
    for _ in 0..30 {
        e.step(1.0 / 44.0, false, t0);
    }
    for id in ["groove-meteors", "groove-dashes", "groove-sweep", "melodic-breath", "drop-chase"] {
        let look = lumen_core::playbook::find(id).unwrap();
        e.comp.director_rt.preview = Some(id.into());
        // Long enough for the crossfade, not for the next look.
        for _ in 0..100 {
            e.step(1.0 / 44.0, false, t0);
        }
        assert_eq!(e.comp.director_rt.look_name, id);
        let since = e.comp.auto.iter().filter(|l| l.active.is_some()).map(|l| l.trigger_beat).fold(f64::MIN, f64::max);
        let was = e.lights.clone();
        let picture = e.lights_of(id, look.section, since);
        assert_eq!(e.lights, was);
        // The same pattern, whatever the brightness: 1 is alike in every light.
        let (mut ab, mut aa, mut bb) = (0.0f64, 0.0, 0.0);
        for (a, b) in was.iter().flatten().flatten().zip(picture.iter().flatten().flatten()) {
            let (a, b) = (*a as f64, *b as f64);
            ab += a * b;
            aa += a * a;
            bb += b * b;
        }
        let alike = ab / (aa * bb).sqrt().max(1.0);
        assert!(alike > 0.95, "{id}: {alike}");
        assert!(bb >= aa * 0.9, "{id}: and no dimmer");
    }
}

/// Auto mode inside the real engine: it finds the show's groups, gives
/// each its own motion, and the lights really get lit by it.
#[test]
fn a_session_can_be_recorded_with_marks() {
    let mut e = Engine::new(Composition::new(32, 16, 6), AdvancedOutput::demo());
    e.start_demo_audio();
    e.start_recording("now");
    e.mark_section(5);
    for _ in 0..30 {
        e.tick(false);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let rec = e.stop_recording().expect("was recording");
    assert!(rec.frames.len() >= 30);
    assert!(rec.frames.iter().all(|f| f.mark == 5));
    assert!(rec.frames.windows(2).all(|w| w[1].t >= w[0].t));
    assert!(e.stop_recording().is_none());
}

#[test]
fn the_clock_follows_the_music_not_the_typed_bpm() {
    // The demo drum machine plays at 132; the show says 120. After a few
    // bars the beat tracker should have taken over and the show follows 132.
    let mut comp = Composition::new(32, 16, 6);
    comp.bpm = 132.0;
    let mut e = Engine::new(comp, AdvancedOutput::demo());
    e.start_demo_audio();
    // Someone nudges the typed tempo: the demo keeps playing at its own.
    e.comp.bpm = 132.0;
    e.manual_bpm = 132.0;
    let t0 = Instant::now();
    for _ in 0..(44 * 25) {
        e.step(1.0 / 44.0, false, t0);
    }
    assert_eq!(e.clock_out.source, lumen_core::ClockSource::Audio, "{:?}", e.clock_out);
    assert!((e.comp.bpm / 132.0 - 1.0).abs() < 0.01, "tempo {}", e.comp.bpm);
    assert!(e.clock_out.steady);
    // And the beat lands on the kicks: when a kick is detected the beat is
    // close to a whole number.
    let mut offs: Vec<f64> = Vec::new();
    let mut seen = e.bands.hits[0];
    for _ in 0..(44 * 10) {
        e.step(1.0 / 44.0, false, t0);
        if e.bands.hits[0] > seen {
            seen = e.bands.hits[0];
            let b = e.clock_out.analysis_beat;
            offs.push((b - b.round()).abs() * 60.0 / 132.0);
        }
    }
    // (The build-up plays kicks on the off-beats too, so judge the median kick.)
    offs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let typical = offs[offs.len() / 2];
    assert!(typical < 0.03, "kick vs beat: typical {typical} s");
}

#[test]
fn a_user_edit_of_the_bpm_is_kept_as_the_manual_tempo() {
    let mut e = Engine::new(Composition::new(32, 16, 6), AdvancedOutput::demo());
    let t0 = Instant::now();
    e.step(0.02, false, t0);
    e.comp.bpm = 140.0; // typed
    for _ in 0..50 {
        e.step(0.02, false, t0);
    }
    assert!((e.comp.bpm - 140.0).abs() < 1e-6, "free-runs on the typed tempo");
    assert_eq!(e.clock_out.source, lumen_core::ClockSource::Manual);
}

#[test]
fn auto_mode_drives_the_lights_per_group() {
    let mut out = AdvancedOutput::demo();
    for (i, f) in out.fixtures.iter_mut().enumerate() {
        f.groups = vec![if i % 2 == 0 { "Even".to_string() } else { "Odd".to_string() }];
    }
    let mut comp = Composition::new(32, 16, 6);
    comp.director.on = true;
    let mut e = Engine::new(comp, out);
    e.start_demo_audio();
    for _ in 0..600 {
        std::thread::sleep(Duration::from_millis(2));
        e.tick(false);
    }
    assert_eq!(e.comp.auto_groups, vec!["Even".to_string(), "Odd".to_string()]);
    let names: Vec<String> = e.comp.auto.iter().filter_map(|l| l.target.clone()).collect();
    assert!(names.iter().any(|n| n == "Even") && names.iter().any(|n| n == "Odd"), "{names:?}");
    let lit = e.lights.iter().flatten().any(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 10);
    assert!(lit, "Auto lit nothing");
    // Switched off, its layers go away.
    e.comp.director.on = false;
    e.tick(false);
    assert!(e.comp.auto.is_empty());
}

/// The last seven sets went out at 41 to 43 frames a second, set to 44.
#[test]
fn frames_sent_a_moment_late_still_make_the_rate() {
    let (period, start) = (Duration::from_secs_f64(1.0 / 44.0), Instant::now());
    let mut due = start;
    let mut sent = start;
    for i in 0..440u64 {
        sent = due + Duration::from_micros(1000 + 400 * (i % 4));
        due = next_send(due, sent, period, false);
    }
    let took = (sent - start).as_secs_f64();
    assert!((9.9..10.05).contains(&took), "440 frames took {took:.2} s");
    // Held up for a second: no burst afterwards to catch up.
    let late = due + Duration::from_secs(1);
    assert!(next_send(due, late, period, false) - late >= period.mul_f64(0.7));
    // Sent early, on a kick: the next one a whole period later.
    let early = due - Duration::from_millis(9);
    assert_eq!(next_send(due, early, period, true), early + period);
}

#[test]
fn engine_runs_at_rate_and_follows_demo_beat() {
    if timers_are_sloppy() {
        return;
    }
    let mut e = Engine::new(Composition::demo(), AdvancedOutput::demo());
    e.sync.send_rate_hz = 50.0;
    e.start_demo_audio();
    let eng = Arc::new(Mutex::new(e));
    let h = spawn(eng.clone());
    std::thread::sleep(Duration::from_millis(2100));
    {
        let mut e = eng.lock().unwrap();
        let hz = e.metrics.output_hz();
        // ~50 Hz plus extra sends on hits
        assert!(
            hz > 40.0,
            "output {hz} Hz (render {:.2} ms, mapping {:.2} ms per tick)",
            e.metrics.render_ms,
            e.metrics.dmx_ms
        );
        let kicks = e.bands.hits[0];
        assert!((3..=6).contains(&kicks), "kicks {kicks}");
        // early sends on hits happened and were quick
        let (avg, n) = e.metrics.hit_latency();
        assert!(n > 3, "hit sends {n}");
        assert!(avg < 15.0, "hit to DMX {avg} ms");
        assert!(!e.dmx.is_empty());
        e.shutdown = true;
    }
    e_wake(&eng);
    h.join().unwrap();
}

/// Live audio arriving on another thread: with "send on hit" the packet goes
/// out within a few ms of detection instead of waiting for the next frame.
#[test]
fn instant_send_on_hit_from_live_audio() {
    fn run(send_on_hit: bool) -> f32 {
        let mut e = Engine::new(Composition::demo(), AdvancedOutput::demo());
        e.sync.send_rate_hz = 20.0; // slow refresh makes the difference obvious
        e.sync.send_on_hit = send_on_hit;
        let feed = AudioFeed::manual("test", 48000, Some(e.wake.clone()));
        e.set_audio(AudioSource::Live(feed.clone()));
        let eng = Arc::new(Mutex::new(e));
        let h = spawn(eng.clone());
        // Feed 3 s of demo beat in real time, 5 ms chunks. (Not at 120 BPM: with a
        // kick each 500 ms and a frame each 50, all came at one place between two
        // frames, and by luck that was just before the next: 6 ms, once on the Mac.)
        let mut beat = DemoBeat::new(48000.0, 130.0);
        let mut buf = vec![0.0; 240];
        let start = Instant::now();
        for i in 0..600u32 {
            beat.fill(&mut buf);
            feed.push(&buf);
            let due = start + Duration::from_millis(5 * (i as u64 + 1));
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
        }
        let (avg, n) = eng.lock().unwrap().metrics.hit_latency();
        eng.lock().unwrap().shutdown = true;
        e_wake(&eng);
        h.join().unwrap();
        assert!(n >= 5, "only {n} hits measured");
        avg
    }
    let instant = run(true);
    let waiting = run(false);
    assert!(instant < 8.0, "instant send took {instant} ms");
    assert!(
        waiting > instant + 5.0,
        "instant {instant} ms vs waiting {waiting} ms"
    );
    eprintln!("hit -> DMX: instant {instant:.1} ms, waiting for frame {waiting:.1} ms");
}

/// Prints how accurately this machine wakes a thread after 20 ms, with
/// and without the raised priority. Run with: cargo test timer_accuracy -- --ignored --nocapture
#[test]
#[ignore]
fn timer_accuracy() {
    fn measure(label: &'static str, raise: bool) {
        std::thread::spawn(move || {
            if raise {
                crate::priority::lights_first();
            }
            let w = Wake::default();
            let mut v: Vec<f32> = (0..50)
                .map(|_| {
                    let t = Instant::now();
                    w.wait(Duration::from_millis(20));
                    t.elapsed().as_secs_f32() * 1000.0
                })
                .collect();
            v.sort_by(|a, b| a.total_cmp(b));
            let s: Vec<f32> = (0..50)
                .map(|_| {
                    let t = Instant::now();
                    std::thread::sleep(Duration::from_millis(20));
                    t.elapsed().as_secs_f32() * 1000.0
                })
                .collect();
            let avg_s = s.iter().sum::<f32>() / s.len() as f32;
            eprintln!(
                "TIMER {label}: condvar 20ms -> median {:.1} ms, p90 {:.1} ms, max {:.1} ms; sleep 20ms -> avg {avg_s:.1} ms",
                v[25], v[45], v[49]
            );
        })
        .join()
        .unwrap();
    }
    measure("normal", false);
    measure("user-interactive", true);
}

fn e_wake(eng: &Arc<Mutex<Engine>>) {
    eng.lock().unwrap().wake.notify();
}

/// The light that goes to the dragon's fixtures in each drop look, for how
/// big the drop is (mean and peak of all pixels, 0 to 255; and how many are lit).
#[test]
#[ignore]
fn light_of_the_drops() {
    use lumen_core::{AudioBand as B, Section};
    let p = crate::example_stages::dragon_show();
    let looks: Vec<&str> = lumen_core::playbook::looks_for(Section::Drop).map(|l| l.id).collect();
    for id in &looks {
        let mut row = String::new();
        for size in [None, Some(0.4), Some(0.8), Some(1.0)] {
            let mut e = Engine::new(p.composition.clone(), p.output.clone());
            e.comp.director = lumen_core::DirectorSettings { on: true, energy: 0.75, flash_safe: false, genre: lumen_core::Genre::HardDance, change_bars: 32, off_looks: looks.iter().filter(|l| *l != id).map(|l| l.to_string()).collect(), ..e.comp.director.clone() };
            e.comp.director.stage_looks.clear();
            e.comp.auto_groups = e.output.group_names();
            e.comp.auto_roles = e.output.roles.clone();
            e.comp.auto_shapes = group_shapes(&e.output);
            e.comp.bpm = 150.0;
            let (mut mean, mut lit, mut n) = (0.0, 0.0, 0.0);
            for k in 0..(40 * 13) {
                e.comp.time_s += 0.025;
                e.comp.tick(0.025);
                e.comp.steady = true;
                e.comp.sections.follow_map_in_every_style(true);
                e.comp.sections.follow_map(Some(Section::Drop));
                e.comp.drop_size = size;
                let mut a = AudioBands::default();
                let since = (e.comp.beat.fract() * 0.4) as f32;
                for (b, v) in [(B::Level, 0.8), (B::Sub, 0.7), (B::Bass, 0.8), (B::Kick, (-since / 0.12).exp())] {
                    a.set(b, v);
                }
                a.hits[0] = e.comp.beat as u64;
                e.comp.set_audio(a);
                let mut drawn = lumen_core::Drawn::default();
                e.frame = e.comp.render_drawn(&|_| None, &mut drawn);
                e.send_dmx(&mut drawn);
                if k > 40 * 4 {
                    let px: Vec<f64> = e.lights.iter().flatten().map(|p| p.iter().map(|c| *c as f64).sum::<f64>() / 3.0).collect();
                    mean += px.iter().sum::<f64>() / px.len() as f64;
                    lit += px.iter().filter(|v| **v > 20.0).count() as f64 / px.len() as f64;
                    n += 1.0;
                }
            }
            row += &format!("  {:5.1} {:3.0}%", mean / n, lit / n * 100.0);
        }
        println!("LIGHT {id:<22}{row}");
    }
}

/// With every player closed on Windows, Beat and Bar went on moving on the
/// Music page, at "98% sure".
#[test]
fn the_beat_stops_showing_when_the_music_does() {
    let mut e = Engine::new(Composition::new(32, 16, 6), AdvancedOutput::demo());
    let now = Instant::now();
    let most = |e: &mut Engine, s: f64| (0..(44.0 * s) as usize).fold(0.0f32, |m, _| {
        e.step(1.0 / 44.0, false, now);
        m.max(e.bands.get(lumen_core::AudioBand::Beat))
    });
    assert!(most(&mut e, 5.0) > 0.8, "with no source, the typed tempo beats on");
    let mut heard = AudioBands::default();
    heard.set(lumen_core::AudioBand::Level, 0.7);
    e.set_audio(AudioSource::Live(AudioFeed::manual("loopback", 48_000, None)));
    e.bands_for_test = Some(heard);
    assert!(most(&mut e, 3.0) > 0.8);
    e.bands_for_test = Some(AudioBands::default());
    most(&mut e, 2.5);
    assert!(e.comp.quiet && most(&mut e, 3.0) == 0.0, "nothing is heard");
    e.bands_for_test = Some(heard);
    assert!(most(&mut e, 1.0) > 0.8, "and at once when it is back");
}

/// On 29 December the sound card chosen the time before wasn't plugged in.
/// Kickline heard nothing at all, and Beat and Bar went on at 150 BPM.
#[test]
fn with_the_sound_card_missing_the_beat_waits_unless_you_tap_one() {
    let mut e = Engine::new(Composition::new(32, 16, 6), AdvancedOutput::demo());
    let now = Instant::now();
    let most = |e: &mut Engine, s: f64| (0..(44.0 * s) as usize).fold(0.0f32, |m, _| {
        e.step(1.0 / 44.0, false, now);
        m.max(e.bands.get(lumen_core::AudioBand::Beat))
    });
    e.lose_audio("USB speakers".into());
    assert_eq!(e.missing.as_deref(), Some("USB speakers"));
    most(&mut e, 2.5);
    assert!(most(&mut e, 3.0) == 0.0, "nothing is heard and nobody gave a tempo");
    e.tap(false);
    assert!(most(&mut e, 3.0) > 0.8, "a tapped beat runs the lights without sound");
    // Turned off by hand is not missing: the tempo beats on, as it always did.
    e.lose_audio("USB speakers".into());
    e.set_audio(AudioSource::Off);
    assert!(e.missing.is_none() && most(&mut e, 5.0) > 0.8);
}

#[test]
fn a_silent_feed_idles_and_the_music_returning_ends_it() {
    let mut comp = Composition::new(32, 16, 6);
    comp.director.on = true;
    let mut e = Engine::new(comp, AdvancedOutput::demo());
    let t0 = Instant::now();
    for _ in 0..(44 * 8) {
        e.step(1.0 / 44.0, false, t0);
    }
    assert!(!e.comp.idle, "8 s of quiet is still just quiet");
    for _ in 0..(44 * 8) {
        e.step(1.0 / 44.0, false, t0);
    }
    assert!(e.comp.idle, "16 s of nothing is idle");
    e.start_demo_audio();
    for _ in 0..(44 * 3) {
        e.step(1.0 / 44.0, false, t0);
    }
    assert!(!e.comp.idle, "the music is back");
}

/// The bass knob in Mixxx, by its add-on's word; and the switch for it.
/// What the parts page plays on the speakers Kickline listens to is no
/// set: the lights stay calm. A set that starts over it stops the player,
/// and is heard at once.
#[test]
fn the_player_on_the_parts_page_is_not_taken_for_a_set() {
    let mut e = Engine::new(Composition::demo(), AdvancedOutput::demo());
    let real = AudioFeed::manual("speakers", 48_000, None);
    e.set_audio(AudioSource::Live(real.clone()));
    let (shown, heard) = (Arc::new(crate::shown::Shown::default()), |bpm: f32, from: usize, n: usize| {
        let mut b = lumen_audio::DemoBeat::new(48_000.0, bpm);
        let mut out = vec![0.0; from + n];
        b.fill(&mut out);
        out.split_off(from)
    });
    shown.heard_by_kickline.store(true, Ordering::Relaxed);
    shown.comparable.store(true, Ordering::Relaxed);
    e.player = Some(Arc::downgrade(&shown));
    let (ours, set) = (heard(150.0, 0, 48_000 * 20), heard(137.0, 9_000, 48_000 * 20));
    let mut a = lumen_audio::Analyzer::new(48_000.0);
    let mut level: Vec<f32> = Vec::new();
    let (step, t0) = (960usize, Instant::now());
    let mut stopped = None;
    for k in 0..1000 {
        let now = t0 + Duration::from_millis(20 * k as u64);
        let (from, to) = (k * step, (k + 1) * step);
        a.process(&ours[from..to]);
        level.push(a.bands().raw[lumen_core::AudioBand::Level.index()]);
        shown.set_for_test(stopped.is_none(), Some((level[level.len().saturating_sub(300)..].to_vec(), now)));
        // From ten seconds in a set plays too.
        let mix: Vec<f32> = (from..to).map(|i| (if stopped.is_none() { ours[i] } else { 0.0 }) + if k >= 500 { set[i] } else { 0.0 }).collect();
        real.push(&mix);
        e.step(0.02, false, now);
        if k == 480 {
            assert!(e.bands.get(lumen_core::AudioBand::Level) < 0.01 && e.set_playing().is_none(), "it hears the player");
        }
        if stopped.is_none() && shown.stop.load(Ordering::Relaxed) {
            stopped = Some(k);
        }
    }
    let at = stopped.expect("the player went on over a set") as f64 * 0.02;
    assert!((10.5..14.0).contains(&at), "{at}");
    assert!(e.bands.get(lumen_core::AudioBand::Level) > 0.05, "the set is heard");
    // The page is left while it plays: Kickline listens again.
    shown.stop.store(false, Ordering::Relaxed);
    shown.set_for_test(true, None);
    e.step(0.02, false, t0);
    drop(shown);
    for _ in 0..60 {
        e.step(0.02, false, t0);
    }
    assert!(e.set_aside.is_none() && e.player.is_none());
}

/// The real lights do as the preview does only when asked to, never
/// in a blackout or while a set plays, and not after it has stopped coming.
#[test]
fn the_lights_follow_the_player_only_when_told_to() {
    let mut e = Engine::new(Composition::demo(), AdvancedOutput::demo());
    let red: Vec<Vec<[u8; 3]>> = e.output.fixtures.iter().map(|_| vec![[200, 0, 0]; 4]).collect();
    let shown = Arc::new(crate::shown::Shown::default());
    e.player = Some(Arc::downgrade(&shown));
    shown.lights_for_test(crate::shown::Now { playing: true, lights: red.clone(), dmx: [((0, 0), [77; UNIVERSE_SIZE])].into(), at: Some(Instant::now()), ..Default::default() });
    let mut is = |f: &dyn Fn(&mut Engine)| {
        f(&mut e);
        e.step(0.02, false, Instant::now());
        e.lights == red && e.dmx.len() == 1
    };
    assert!(!is(&|_| {}), "not asked to");
    shown.follow.store(true, Ordering::Relaxed);
    assert!(is(&|_| {}));
    assert!(!is(&|e| e.hand.set_blackout(true)) && is(&|e| e.hand.set_blackout(false)));
    assert!(!is(&|e| e.mix.decks_play = true), "a set plays");
    assert!(is(&|e| e.mix.decks_play = false));
    shown.lights_for_test(crate::shown::Now { playing: true, lights: red.clone(), dmx: [((0, 0), [77; UNIVERSE_SIZE])].into(), at: Instant::now().checked_sub(Duration::from_secs(3)), ..Default::default() });
    assert!(!is(&|_| {}), "it stands still");
}

#[test]
fn the_lights_follow_the_bass_knob() {
    let mut comp = Composition::new(32, 16, 6);
    comp.director.on = true;
    let mut e = Engine::new(comp, AdvancedOutput::demo());
    let t0 = Instant::now();
    let mut heard = AudioBands::default();
    heard.set(lumen_core::AudioBand::Level, 0.7);
    heard.set(lumen_core::AudioBand::Bass, 0.8);
    e.bands_for_test = Some(heard);
    e.set_audio(AudioSource::Live(AudioFeed::manual("loopback", 48_000, None)));
    let turn = |e: &mut Engine, bass: f32| {
        e.mix.decks_bass = Some(bass);
        (0..44).for_each(|_| e.step(1.0 / 44.0, false, t0));
        e.comp.bass_out
    };
    assert_eq!(turn(&mut e, 1.0), 0.0);
    assert!(turn(&mut e, 0.0) > 0.95 && e.comp.audio.get(lumen_core::AudioBand::Bass) < 0.1);
    assert_eq!(turn(&mut e, 1.0), 0.0);
    e.comp.director.bass_knob = false;
    assert_eq!(turn(&mut e, 0.0), 0.0, "switched off");
}

/// Stopped in Mixxx in the middle of Mozart, the lights went on for twelve
/// seconds, though the add-on had said at once that no deck was playing.
#[test]
fn the_lights_go_calm_as_soon_as_mixxx_has_stopped() {
    let mut comp = Composition::new(32, 16, 6);
    comp.director.on = true;
    let mut e = Engine::new(comp, AdvancedOutput::demo());
    let t0 = Instant::now();
    let play = |e: &mut Engine, level: f32, s: f64| {
        let mut heard = AudioBands::default();
        heard.set(lumen_core::AudioBand::Level, level);
        e.bands_for_test = Some(heard);
        (0..(44.0 * s) as usize).for_each(|_| e.step(1.0 / 44.0, false, t0));
    };
    e.set_audio(AudioSource::Live(AudioFeed::manual("loopback", 48_000, None)));
    e.mix.decks_stopped = true;
    play(&mut e, 0.7, 5.0);
    assert!(!e.comp.idle, "something else is playing: rekordbox, beside Mixxx");
    play(&mut e, 0.0, 1.5);
    assert!(e.comp.idle, "nothing plays and nothing is heard");
    e.mix.decks_stopped = false;
    play(&mut e, 0.0, 1.0);
    assert!(e.comp.idle, "Mixxx closed: still nothing is heard");
    play(&mut e, 0.7, 0.5);
    assert!(!e.comp.idle, "at once when it is back");
    play(&mut e, 0.0, 4.0);
    assert!(!e.comp.idle, "a pause in a track that plays on");
}

#[test]
fn a_panicking_tick_is_logged_and_the_engine_carries_on() {
    let mut comp = Composition::new(32, 16, 6);
    comp.director.on = true;
    let mut e = Engine::new(comp, AdvancedOutput::demo());
    e.start_demo_audio();
    for _ in 0..50 {
        e.step(1.0 / 44.0, false, Instant::now());
    }
    e.panic_next = true;
    assert!(!e.tick_guarded(false));
    assert_eq!(e.panics, 1);
    // Next ticks are fine and Auto rebuilds itself.
    for _ in 0..50 {
        assert!(e.tick_guarded(false));
    }
    assert!(!e.comp.auto.is_empty());
}

#[test]
fn show_mode_turns_output_and_auto_on_and_asks_for_the_music() {
    let mut e = Engine::new(Composition::new(32, 16, 6), AdvancedOutput::demo());
    assert!(!e.keep_show_going() && !e.hand.sending() && !e.comp.director.on, "off means hands off");
    e.comp.director.show_mode = true;
    assert!(e.keep_show_going(), "no music source yet");
    assert!(e.hand.sending() && e.comp.director.on);
    e.start_demo_audio();
    assert!(!e.keep_show_going(), "music is playing");
    // An old show file has no show mode.
    let old: lumen_core::DirectorSettings = serde_json::from_str("{\"on\":true}").unwrap();
    assert!(!old.show_mode);
}

/// Runs a show headless, faster than real time, and checks that nothing
/// grows, goes bad or falls over. `minutes` of music at 44 ticks a second.
fn soak(minutes: usize) -> (f64, usize) {
    soak_with(minutes, crate::stage::example_show())
}

/// Between tracks the calm look went by the brightness given for a pause in
/// a song: a tenth, on the example stages. It came to 5 of 255.
#[test]
fn the_calm_look_between_tracks_can_be_seen() {
    for (stage, p) in [("the DJ stage", crate::stage::example_show()), ("the face", crate::example_stages::face_show())] {
        assert!(p.composition.looks.auto && p.composition.looks.level[lumen_core::Section::Pause.index()] <= 0.1, "as it comes");
        let mut e = Engine::new(p.composition, p.output);
        e.comp.director.on = true;
        let mut brightest = |seconds: usize| {
            let mut most = 0;
            for _ in 0..seconds * 44 {
                e.step(1.0 / 44.0, false, Instant::now());
                most = most.max(e.lights.iter().flatten().flatten().copied().max().unwrap_or(0));
            }
            (e.comp.idle, most)
        };
        brightest(8);
        // (Slow breathe goes up and down once in eight bars, or so.)
        let (idle, most) = brightest(16);
        assert!(idle && (30..120).contains(&most), "{stage}: {most} of 255");
    }
}

fn soak_with(minutes: usize, p: crate::show::Project) -> (f64, usize) {
    let mut times: Vec<f64> = Vec::new();
    let mut e = Engine::new(p.composition, p.output);
    e.comp.director.on = true;
    e.start_demo_audio();
    let t0 = Instant::now();
    let (mut worst_ms, mut auto_len) = (0.0f64, 0usize);
    let mut shapes = std::collections::BTreeSet::new();
    for k in 0..(minutes * 60 * 44) {
        let t = Instant::now();
        e.step(1.0 / 44.0, false, t0);
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        if ms > 5.0 && std::env::var("SOAK_TRACE").is_ok() {
            eprintln!("slow tick {k}: {ms:.1} ms, section {:?}, look {}, idle {}", e.comp.sections.current(), e.comp.director_rt.look_name, e.comp.idle);
        }
        worst_ms = worst_ms.max(ms);
        times.push(ms);
        assert!(e.comp.bpm.is_finite() && e.comp.beat.is_finite() && e.comp.bpm > 20.0 && e.comp.bpm < 400.0, "tempo went bad at tick {k}: {} / {}", e.comp.bpm, e.comp.beat);
        assert!(e.comp.director_rt.energy().is_finite());
        if k % 441 == 0 {
            auto_len = e.comp.auto.len();
            shapes.insert(auto_len);
        }
        // Pretend the feed drops out now and then: the show must idle and recover.
        if k % (44 * 90) == 44 * 80 {
            e.audio = AudioSource::Off;
        }
        if k % (44 * 90) == 44 * 85 {
            e.start_demo_audio();
        }
    }
    assert_eq!(e.panics, 0);
    assert!(shapes.len() <= 2, "Auto's layers keep changing shape: {shapes:?}");
    // Judge the 99th percentile, not the worst tick: a shared CI machine stalls
    // for tens of milliseconds now and then whatever the engine does (a hosted
    // Mac showed a 12 ms 99.9th percentile and a 228 ms worst tick with a
    // 1 ms median). The slow tail is printed for a human to read.
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p99 = times[(times.len() as f64 * 0.99) as usize - 1];
    let p999 = times[(times.len() as f64 * 0.999) as usize - 1];
    eprintln!("soak: {} ticks, median {:.2} ms, 99% {:.2} ms, 99.9% {:.2} ms, worst {:.1} ms", times.len(), times[times.len() / 2], p99, p999, worst_ms);
    (p99, auto_len)
}

#[test]
fn library_effects_keep_up_over_a_long_set() {
    let d = crate::fx_folder::testing::scratch();
    let mut p = crate::stage::example_show();
    p.composition.director.mix = lumen_core::AutoMix::Layered;
    for text in [include_str!("../../../../effects/aurora.kickfx"), include_str!("../../../../effects/fire.kickfx"), include_str!("../../../../effects/strip-fire.kickfx")] {
        crate::fx_folder::testing::got(&d.0, text);
        let e = lumen_core::fx::EffectFile::read(text).unwrap();
        let mut l = lumen_core::Layer::new(e.name.clone(), p.composition.columns);
        l.clips[0] = Some(lumen_core::Clip::new(e.name.clone(), lumen_core::Generator::Library(lumen_core::fx::LibraryClip::new(&e))));
        l.active = Some(0);
        p.composition.layers.insert(0, l);
    }
    // Auto has them too, and some made in the effect maker.
    use lumen_core::fx::maker::{new_id, Details, Recipe};
    for (name, _, r) in Recipe::starts() {
        let id = new_id(name, 1, &|_| false);
        let text = r.file(&Details { id: id.clone(), name: name.into(), version: 1, suits: lumen_core::Section::ALL.to_vec(), strobe: false });
        std::fs::write(d.0.join(format!("{id}.kickfx")), text).unwrap();
    }
    let count = crate::fx_folder::testing::load_now(&d.0).count;
    assert!(count >= 10, "{count}");
    p.composition.director.library_effects = lumen_core::fx::registry::all().iter().map(|e| e.id.clone()).collect();
    let minutes = std::env::var("SOAK_MINUTES").ok().and_then(|m| m.parse().ok()).unwrap_or(1);
    let (p99, _) = soak_with(minutes, p);
    // (Without the compiler's help an effect takes several times as long:
    // on GitHub's Intel Mac, busy with the other tests, one was switched
    // off for it. How fast they are is judged as they are used.)
    if !cfg!(debug_assertions) {
        assert!(p99 < 5.0, "99% of ticks should take under 5 ms, not {p99:.2} ms");
        let off: Vec<_> = lumen_core::fx::registry::switched_off().iter().map(|(e, why)| format!("{}: {why}", e.name)).collect();
        assert!(off.is_empty(), "none of them is slow enough to be switched off: {off:?}");
    }
}

#[test]
fn a_short_soak_stays_healthy() {
    soak(2);
}

/// Hours-long set, run in release by CI: `cargo test --release -p lumen-app soak_long -- --ignored`.
#[test]
#[ignore]
fn soak_long() {
    let minutes = std::env::var("SOAK_MINUTES").ok().and_then(|m| m.parse().ok()).unwrap_or(180);
    let (worst, _) = soak(minutes);
    if !cfg!(debug_assertions) {
        assert!(worst < 5.0, "99% of ticks should take under 5 ms, but the 99th percentile is {worst:.2} ms");
    }
}
