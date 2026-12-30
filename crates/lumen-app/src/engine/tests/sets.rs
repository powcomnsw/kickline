//! Recorded sets played through the engine again, for work on its inside that
//! nobody should see: a line a minute of what it decided and everything it
//! sent, as numbers to lay beside those from before the work.
//!
//! `KICKLINE_SET=a.json.gz,b.json.gz YARDSTICK=/tmp/before.txt cargo test
//! --release -p lumen-app sets_in_numbers -- --ignored`, change something,
//! the same to another file, and `diff` the two.
//!
//! The music is what the recording heard, tick by tick; the tracks and the
//! place in them are those it had. In every other set the style is found by
//! itself, and in every other two Mixxx's decks play it: the next track comes
//! in over sixteen seconds, and the bass goes out for some of them.
//! `MINUTES=6`: only so much of each.

use super::*;
use crate::decks::Other;
use crate::rekordbox::{Loaded, Lock, Played, Status};
use crate::set_recording::{tests::parts_of, SetFile};
use lumen_core::anlz::{Analysis, GridBeat};
use lumen_core::tracklock::Fit;
use std::fmt::Write;

/// Seconds two tracks are heard at once.
const MIX_S: f64 = 16.0;

fn loaded(s: &SetFile, t: &serde_json::Value) -> Option<Loaded> {
    let grid = t["grid"].as_array()?.iter().filter_map(|b| Some(GridBeat { ms: b[0].as_u64()? as u32, in_bar: b[1].as_u64()? as u16, bpm: b[2].as_f64()? as f32 })).collect();
    let bytes = |k: &str| serde_json::from_value(t[k].clone()).unwrap_or_default();
    let l = Loaded::new(t["content_id"].as_str()?.into(), t["title"].as_str()?.into(), Analysis { grid, phrases: None, wave: bytes("wave"), low: bytes("low") });
    if let Some(p) = parts_of(s, t) {
        let _ = l.parts.set(Arc::new(p));
    }
    Some(l)
}

fn lock(track: &Loaded, pos: f64, pitch: f64, level: f64, now: Instant, from_deck: bool) -> Lock {
    let fit = Fit { end_s: pos as f32, score: 0.9, rival_beat: 0.1, rival_bar: 0.1, rival_place: 0.1 };
    Lock { track: track.clone(), end_s: pos as f32, at: now, pitch: pitch as f32, fit, bar_known: level >= 2.0, place_known: level >= 3.0, confirmed: now, by_sound: true, from_deck, kicks: Default::default() }
}

fn sum(to: &mut u64, b: &[u8]) {
    b.iter().for_each(|x| *to = (*to ^ *x as u64).wrapping_mul(0x0000_0100_0000_01b3));
}

/// Everything the engine made up its mind about.
fn decided(e: &Engine) -> String {
    let (c, k, d) = (&e.comp, &e.clock_out, &e.comp.director_rt);
    let mut o = format!("{:?} {:?} {:?} {:?} {} {:?}", c.sections.current(), e.track.part, c.part_ahead, c.drop_ahead, e.track.place_ok, c.director.genre);
    write!(o, " {:?} {:?} {:?} {:?} {:?} {:?} {}", e.style.why, c.track_id, c.other_track, c.bass_out, c.idle, c.sure_drop, e.impacts).unwrap();
    write!(o, " {} {} {:?} {} {} {}", d.look_name, d.palette_name, d.why(), d.picked, d.turn(), d.energy()).unwrap();
    write!(o, " {} {} {:?} {:?} {} {:?} {}", k.tempo, k.analysis_beat, k.bar_pos, k.source, k.steady, k.note, c.beat).unwrap();
    write!(o, " {:?} {:?} {} {:?} {:?} {}", e.mix.next_waits, e.parts_note(), e.track.name, e.track.bpm, e.link_status.is_some(), e.set_log.len()).unwrap();
    if let Some(b) = &c.beside {
        write!(o, " {} {}", b.director.look_name, b.share).unwrap();
    }
    if let Some(h) = e.heard() {
        write!(o, " {:?} {:?} {} {} {}", h.curve.last(), h.bass_env.last(), h.tempo, h.tracker_tempo, h.beat_clear).unwrap();
    }
    o
}

#[test]
#[ignore = "for work on the inside of the engine: see the top of this file"]
fn sets_in_numbers() {
    let (Ok(sets), Ok(to)) = (std::env::var("KICKLINE_SET"), std::env::var("YARDSTICK")) else { return };
    let sets: Vec<&str> = sets.split(',').collect();
    let lines: Vec<String> = std::thread::scope(|all| {
        let each: Vec<_> = sets.iter().enumerate().map(|(n, path)| all.spawn(move || play_again(n, path))).collect();
        each.into_iter().map(|t| t.join().unwrap()).collect()
    });
    std::fs::write(&to, lines.concat()).unwrap();
}

/// The `n`th set.
fn play_again(n: usize, path: &str) -> String {
    let mut out = String::new();
    let s = SetFile::read(std::path::Path::new(path.trim())).unwrap();
    let show: crate::project::Project = serde_json::from_value(s.header["project"].clone()).unwrap();
    let mut e = Engine::new(show.composition, show.output);
    e.output.lumiverses.iter_mut().for_each(|l| l.enabled = false); // (nothing goes on the network)
    e.comp.director.on = true;
    e.comp.director.auto_style = n % 2 == 0;
    e.heads.picker.seed(n as u64 + 1);
    e.set_audio(AudioSource::Live(AudioFeed::manual("loopback", 48_000, None)));
    let decks = n / 2 % 2 == 1;
    let rb = Arc::new(Mutex::new(Status::default()));
    e.rekordbox = Some(rb.clone());
    let tracks: Vec<Option<Loaded>> = s.tracks.iter().map(|t| loaded(&s, t)).collect();
    rb.lock().unwrap().loaded = tracks.iter().flatten().cloned().collect();
    // When each track was logged, and when another took over by the lock.
    let logged: Vec<(f64, Played)> = (s.events.iter().filter(|v| v["e"] == "track"))
        .filter_map(|v| {
            let title = v["title"].as_str().filter(|t| !t.is_empty())?;
            let id = s.tracks.iter().find(|t| t["title"] == title).and_then(|t| t["content_id"].as_str()).unwrap_or("0");
            Some((v["t"].as_f64()?, Played { content_id: id.into(), title: title.into(), bpm: v["bpm"].as_f64().unwrap_or(0.0) as f32, genre: v["genre"].as_str().unwrap_or("").into(), ..Default::default() }))
        })
        .collect();
    let at = |i: usize, f: &str| s.get(i, f).unwrap_or(-1.0);
    let mut taken: Vec<(f64, usize, Option<usize>)> = Vec::new();
    for (i, id) in s.active_track.iter().enumerate() {
        if let Some(id) = id.filter(|id| taken.last().is_none_or(|x| x.1 != *id)) {
            taken.push((at(i, "t"), id, taken.last().map(|x| x.1)));
        }
    }
    let start = Instant::now();
    let r = s.to_recording();
    let end = std::env::var("MINUTES").ok().and_then(|v| v.parse::<f64>().ok()).map_or(f64::MAX, |m| m * 60.0);
    let (mut last, mut minute) = (0.0, 0);
    let mut sums = [0xcbf2_9ce4_8422_2325u64; 3];
    for (i, f) in r.frames.iter().enumerate().take_while(|(_, f)| f.t <= end + 0.5) {
        let now = start + Duration::from_secs_f64(f.t);
        {
            let mut rb = rb.lock().unwrap();
            rb.recent = logged.iter().filter(|x| x.0 <= f.t).rev().map(|x| x.1.clone()).collect();
            let (pos, pitch, level) = (at(i, "lock_pos_s"), at(i, "lock_pitch"), at(i, "lock_level"));
            let on = |id: usize| tracks[id].as_ref();
            rb.lock = s.active_track[i].filter(|_| level > 0.0).and_then(on).map(|t| lock(t, pos, pitch, level, now, decks));
            if decks {
                // The one coming in before it takes over, and the one going out after.
                let coming = taken.iter().find(|x| x.0 > f.t && x.0 - f.t < MIX_S && x.2.is_some());
                let going = taken.iter().rev().find(|x| x.0 <= f.t && f.t - x.0 < MIX_S);
                let share = |s: f64| (0.5 * (1.0 - s / MIX_S)) as f32;
                let next = coming.and_then(|x| Some((lock(on(x.1)?, MIX_S - (x.0 - f.t), 1.0, 3.0, now, true), share(x.0 - f.t))));
                rb.next_lock = next.as_ref().map(|x| x.0.clone());
                let gone = going.and_then(|x| Some((lock(on(x.2?)?, 200.0 + f.t - x.0, 1.0, 3.0, now, true), share(f.t - x.0))));
                rb.deck_other = next.map(|(lock, share)| Other { lock, leaving: false, share }).or(gone.map(|(lock, share)| Other { lock, leaving: true, share }));
                let bass = if f.t % 97.0 < 9.0 { 0.1 } else { 1.0 };
                rb.decks = crate::decks::Say { there: true, led: true, decks: vec![(None, level > 0.0, 1.0), (None, rb.deck_other.is_some(), 0.5)], bass, waiting: (f.t % 60.0 > 50.0).then(|| "Another".into()), ..Default::default() };
            }
        }
        e.bands_for_test = Some(f.bands);
        // (A gap in the recording is a freeze: what it missed is made up for.)
        let dt = (f.t - last).max(0.001);
        e.missed_s = (dt - 0.1).max(0.0);
        last = f.t;
        e.step(dt.min(0.1), false, now);
        for ((l, u), data) in &e.dmx {
            sum(&mut sums[0], &[*l as u8, *u as u8]);
            sum(&mut sums[0], data);
        }
        if i % 4 == 0 {
            sum(&mut sums[1], decided(&e).as_bytes());
        }
        if f.t >= 60.0 * (minute + 1) as f64 || i + 1 == r.frames.len() {
            minute += 1;
            writeln!(out, "set {n} minute {minute} sent {:016x} decided {:016x} | {}", sums[0], sums[1], decided(&e)).unwrap();
        }
    }
    out
}
