//! Setup › Music: where the music comes from, what is heard of it, the tracks
//! it knows, and the beat. What is only for tuning is under Advanced.

use crate::widgets::section_box;
use crate::engine::{AudioSource, Engine, SyncSettings};
use crate::places::{Go, Nav};
use crate::theme;
use crate::util::band_color;
use eframe::egui::{self, Rect, RichText, Sense, Vec2};
use lumen_audio::mac_tap::AppInfo;
use lumen_audio::{list_devices, AudioInput, DeviceInfo, KickResponse, Settings};
use lumen_core::{AudioBand, ClockSource, Effect, Generator};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// The Music page: what there is to listen to, and what is listened to.
pub struct State {
    /// Keeps the live audio stream running; dropping it stops capture.
    pub input: Option<AudioInput>,
    pub devices: Vec<DeviceInfo>,
    pub apps: Vec<AppInfo>,
    /// What the page says about the source.
    pub status: String,
    /// How Mixxx's add-on is in its folder, as last looked, and why it couldn't be put there.
    addon: Option<crate::decks::Installed>,
    addon_problem: Option<String>,
    /// The music source being looked for, when it isn't there. (From last time,
    /// at first: reopened once it is available.)
    pub wanted: Option<Wanted>,
    watch: Watch,
    /// What is set on this page, as last saved.
    pub saved: String,
}

impl Default for State {
    fn default() -> State {
        State { input: None, devices: Vec::new(), apps: Vec::new(), status: "No audio source".into(), addon: None, addon_problem: None, wanted: None, watch: Watch::default(), saved: String::new() }
    }
}

impl State {
    /// At the start: the source from last time is looked for. `saved`: what is set on the page.
    pub fn beginning(saved: String) -> State {
        State { wanted: Wanted::from_last_time(), saved, ..State::default() }
    }

    pub fn stop(&mut self, engine: &mut Engine) {
        engine.set_audio(AudioSource::Off);
        self.input = None;
        self.status = "No audio source".into();
    }

    pub fn start_demo(&mut self, engine: &mut Engine) {
        self.input = None;
        engine.start_demo_audio();
        self.status = "A short track with a groove, a build-up and a drop, to try things without music".into();
    }

    /// For trying Kickline without a DJ (`--audio=file:<music file>`, or
    /// `…@90` to start 90 s in): the file is played into Kickline's ears, in
    /// time and without a sound, as if rekordbox were playing it. With its
    /// tempo in the file's name before the ending (`Song 158bpm.wav`, its first
    /// beat at the very start), Kickline also knows the track and the place in
    /// it from the first moment, as when it has recognised it.
    pub fn start_file(&mut self, engine: &mut Engine, rekordbox: &Arc<Mutex<crate::rekordbox::Status>>, what: &str) {
        let (path, from_s) = match what.rsplit_once('@') {
            Some((p, s)) if s.parse::<f32>().is_ok() => (p.to_string(), s.parse::<f32>().unwrap_or(0.0)),
            _ => (what.to_string(), 0.0),
        };
        let rate = 48_000u32;
        let sound = match lumen_audio::trackfile::decode_mono(std::path::Path::new(&path), rate) {
            Ok(s) => s,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        let feed = lumen_audio::AudioFeed::manual("music file", rate, Some(engine.wake.clone()));
        self.input = None;
        engine.set_audio(AudioSource::Live(feed.clone()));
        self.status = format!("Playing {path} to Kickline only");
        let song = std::path::PathBuf::from(&path);
        let name = song.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let known = name.strip_suffix("bpm").and_then(|n| n.rsplit_once(' ')).and_then(|(title, bpm)| Some((title.to_string(), bpm.parse::<f32>().ok().filter(|b| *b > 20.0)?))).map(|(title, bpm)| {
            let beats = (sound.len() as f32 / rate as f32 * bpm / 60.0) as u32;
            let grid = (0..beats).map(|b| lumen_core::anlz::GridBeat { in_bar: (b % 4 + 1) as u16, bpm, ms: (b as f32 * 60_000.0 / bpm) as u32 }).collect();
            let analysis = lumen_core::anlz::Analysis { grid, phrases: None, wave: Vec::new(), low: Vec::new() };
            (crate::rekordbox::Loaded::new("file".into(), title, analysis).measuring(Ok(song), None), rekordbox.clone())
        });
        let mut decks = std::env::args().find_map(|a| a.strip_prefix("--decks=").map(crate::decks::FromFile::open));
        let play = move || {
            let started = std::time::Instant::now();
            // (For putting the sound to a film of it.)
            println!("music from {}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()));
            let (chunk, mut at) = (rate as usize / 100, (from_s.max(0.0) * rate as f32) as usize);
            for k in 0u64.. {
                if at + chunk > sound.len() {
                    at = 0;
                }
                feed.push(&sound[at..at + chunk]);
                at += chunk;
                if let Some(d) = &mut decks {
                    d.play(at as f64 / rate as f64);
                }
                if let Some((track, rekordbox)) = known.as_ref().filter(|_| k % 100 == 0) {
                    let (now, end_s) = (std::time::Instant::now(), at as f32 / rate as f32);
                    let fit = lumen_core::tracklock::Fit { end_s, score: 1.0, rival_beat: 0.0, rival_bar: 0.0, rival_place: 0.0 };
                    if let Ok(mut rb) = rekordbox.lock() {
                        rb.lock = Some(crate::rekordbox::Lock { track: track.clone(), end_s, at: now, pitch: 1.0, fit, bar_known: true, place_known: true, confirmed: now, by_sound: true, from_deck: false, kicks: Default::default() });
                    }
                }
                std::thread::sleep((started + Duration::from_millis(10 * (k + 1))).saturating_duration_since(std::time::Instant::now()));
            }
        };
        let _ = std::thread::Builder::new().name("music-file".into()).spawn(play);
    }

    /// Hand a running capture to the engine and keep its stream alive here.
    fn use_input(&mut self, engine: &mut Engine, input: AudioInput) {
        let f = &input.feed;
        self.status = format!("{} — {} Hz, {} ch", f.label(), f.sample_rate, f.channels);
        engine.set_audio(AudioSource::Live(input.feed.clone()));
        self.input = Some(input);
    }
}

fn meter(ui: &mut egui::Ui, band: AudioBand, wide: f32, v: f32, hits: Option<u64>) {
    ui.horizontal(|ui| {
        let (name, p) = ui.allocate_painter(Vec2::new(66.0, 18.0), Sense::hover());
        let t = theme::current();
        p.text(name.rect.left_center(), egui::Align2::LEFT_CENTER, band.name(), egui::FontId::proportional(t.text_size), t.text);
        let (resp, p) = ui.allocate_painter(Vec2::new(wide, 16.0), Sense::hover());
        let r = resp.rect;
        p.rect_filled(r, 3.0, theme::current().raised);
        let fill = Rect::from_min_size(r.min, Vec2::new(r.width() * v.clamp(0.0, 1.0), r.height()));
        p.rect_filled(fill, 3.0, band_color(band, 0.35 + 0.65 * v));
        match hits {
            Some(h) => ui.monospace(format!("{h} hits")),
            None => ui.monospace(format!("{:.0}%", v * 100.0)),
        };
    });
}

/// Which layers use which band — the "routing" at a glance.
fn routing(engine: &Engine) -> Vec<(String, AudioBand)> {
    let mut out = Vec::new();
    for l in &engine.comp.layers {
        if let Some(link) = l.audio_opacity {
            out.push((format!("{}: opacity", l.name), link.band));
        }
        if let Some(b) = l.advance_on {
            out.push((format!("{}: next clip", l.name), b));
        }
        for e in &l.effects {
            if let Effect::AudioBrightness { band, .. } | Effect::AudioHue { band, .. } = e {
                out.push((format!("{}: {}", l.name, e.name()), *band));
            }
        }
        for c in l.clips.iter().flatten() {
            if let Generator::AudioFlash { band, .. } = c.generator {
                out.push((format!("{}: clip \"{}\"", l.name, c.name), band));
            }
        }
    }
    out
}

#[derive(Debug, PartialEq)]
enum Pick {
    Off,
    Demo,
    App(usize),
    Device(usize),
}

fn refresh_sources(sound: &mut State) {
    sound.devices = list_devices();
    sound.apps = lumen_audio::mac_tap::list_audio_apps();
}

fn source_file() -> std::path::PathBuf {
    crate::paths::data_dir().join("audio_source.txt")
}

/// Remember the source for next launch: "off", "demo", "app:<bundle id>" or "device:<id>".
/// Its name goes in a file of its own, to say which one is missing.
fn remember(what: &str, name: &str) {
    crate::settings::keep(&source_file(), what);
    crate::settings::keep(&source_name_file(), name);
}

fn source_name_file() -> std::path::PathBuf {
    crate::paths::data_dir().join("audio_source_name.txt")
}

fn saved_name() -> Option<String> {
    let s = std::fs::read_to_string(source_name_file()).ok()?;
    (!s.trim().is_empty()).then(|| s.trim().to_string())
}

/// The source used last time, if any.
pub fn saved() -> Option<String> {
    let s = std::fs::read_to_string(source_file()).ok()?;
    let s = s.trim().to_string();
    (!s.is_empty() && s != "off").then_some(s)
}

fn timing_file() -> std::path::PathBuf {
    crate::paths::data_dir().join("timing.txt")
}

/// Everything set on the Music page (but the source, which has its own file)
/// as `key=value` lines.
fn settings_text(sync: &SyncSettings, a: &Settings) -> String {
    let kick = match a.kick_response {
        KickResponse::Stable => "stable",
        KickResponse::Balanced => "balanced",
        KickResponse::Fast => "fast",
    };
    let list = |v: &[f32]| v.iter().map(f32::to_string).collect::<Vec<_>>().join(",");
    format!(
        "lookahead_ms={}\nsend_rate_hz={}\nsend_on_hit={}\nkick_response={kick}\nrecognise_library={}\n\
         beat_from_music={}\nfollow_link={}\ngain={}\nsensitivity={}\nflash_fade={}\nband_gain={}\n",
        sync.lookahead_ms,
        sync.send_rate_hz,
        sync.send_on_hit,
        sync.recognise_library,
        sync.audio_clock,
        sync.link_enabled,
        a.gain,
        list(&a.sensitivity),
        list(&a.pulse_decay),
        list(&a.band_gain)
    )
}

/// Read back what `settings_text` wrote. Anything missing or unreadable keeps
/// its current value, so an old or hand-edited file can't break anything.
fn apply_settings(text: &str, sync: &mut SyncSettings, a: &mut Settings) {
    fn number(v: &str, into: &mut f32, lo: f32, hi: f32) {
        if let Some(x) = v.trim().parse::<f32>().ok().filter(|x| x.is_finite()) {
            *into = x.clamp(lo, hi);
        }
    }
    fn switch(v: &str, into: &mut bool) {
        *into = v.parse().unwrap_or(*into);
    }
    fn list(v: &str, into: &mut [f32], lo: f32, hi: f32) {
        v.split(',').zip(into).for_each(|(v, into)| number(v, into, lo, hi));
    }
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim();
        match k.trim() {
            "lookahead_ms" => number(v, &mut sync.lookahead_ms, 0.0, 150.0),
            "send_rate_hz" => number(v, &mut sync.send_rate_hz, 20.0, 120.0),
            "send_on_hit" => switch(v, &mut sync.send_on_hit),
            "recognise_library" => switch(v, &mut sync.recognise_library),
            "beat_from_music" => switch(v, &mut sync.audio_clock),
            "follow_link" => switch(v, &mut sync.link_enabled),
            "gain" => number(v, &mut a.gain, 0.1, 8.0),
            "sensitivity" => list(v, &mut a.sensitivity, 0.3, 3.0),
            "flash_fade" => list(v, &mut a.pulse_decay, 0.02, 0.6),
            "band_gain" => list(v, &mut a.band_gain, 0.0, 3.0),
            "kick_response" => match v {
                "stable" => a.kick_response = KickResponse::Stable,
                "balanced" => a.kick_response = KickResponse::Balanced,
                "fast" => a.kick_response = KickResponse::Fast,
                _ => {}
            },
            _ => {}
        }
    }
}

/// Put back what was set on the Music page last time. Gain, sensitivity, the
/// tuning, the beat from the music and Link used to reset at every launch.
/// Returns what to give `keep_settings` first.
pub fn restore_settings(e: &mut Engine) -> String {
    if let Ok(text) = std::fs::read_to_string(timing_file()) {
        apply_settings(&text, &mut e.sync, &mut e.audio_settings);
    }
    settings_text(&e.sync, &e.audio_settings)
}

/// Save what is set on the Music page when it isn't as last `saved`, wherever
/// it was changed (Link is on the Live page too). Not in the middle of a drag.
pub fn keep_settings(e: &Engine, saved: &mut String, dragging: bool) {
    if dragging {
        return;
    }
    let now = settings_text(&e.sync, &e.audio_settings);
    if now != *saved {
        crate::settings::keep(&timing_file(), &now);
        *saved = now;
    }
}

/// What is there to listen to: the devices, and the apps that can be captured directly.
type Sources = (Vec<DeviceInfo>, Vec<AppInfo>);

/// How often to look what is there, while the music source isn't or may not be.
const LOOK_EVERY: Duration = Duration::from_secs(3);

/// Looking what there is to listen to, off the screen's thread: asking every device takes a moment.
#[derive(Default)]
pub struct Look {
    at: Option<Instant>,
    told: Option<mpsc::Receiver<Sources>>,
}

impl Look {
    /// What is there, each time a look is done; and the next one is begun when it is time.
    fn poll(&mut self) -> Option<Sources> {
        if let Some(told) = &self.told {
            let there = told.try_recv();
            if there != Err(mpsc::TryRecvError::Empty) {
                self.told = None;
            }
            return there.ok();
        }
        if self.at.is_none_or(|t| t.elapsed() >= LOOK_EVERY) {
            let (tell, told) = mpsc::channel();
            let look = move || {
                let _ = tell.send((list_devices(), lumen_audio::mac_tap::list_audio_apps()));
            };
            self.at = Some(Instant::now());
            self.told = std::thread::Builder::new().name("find-source".into()).spawn(look).is_ok().then_some(told);
        }
        None
    }
}

/// The music source that should be playing and isn't there: from last time and
/// not found yet, or gone in the middle of a set. It is looked for until it is
/// back or another is chosen. (A device used to be looked for once, at the
/// start, and one pulled out later never came back by itself.)
pub struct Wanted {
    /// As in `source_file`: "app:<bundle id>" or "device:<id>".
    what: String,
    name: Option<String>,
    look: Look,
    /// Why it couldn't be opened though it is there, said once in the log.
    problem: Option<String>,
}

impl Wanted {
    /// The source from last time, if there was one.
    pub fn from_last_time() -> Option<Wanted> {
        saved().map(|what| Wanted { what, name: saved_name(), look: Look::default(), problem: None })
    }

    /// What to call it on the screen.
    fn called(&self) -> String {
        self.name.clone().unwrap_or_else(|| "your last music source".into())
    }
}

/// Watches that the device being listened to is still there. Not every system
/// says so when one is pulled out, and one that plays nothing sends nothing
/// either: so when nothing arrives, look.
#[derive(Default)]
pub struct Watch {
    arrived: u64,
    since: Option<Instant>,
    look: Look,
}

impl Watch {
    fn gone(&mut self, arrived: u64, id: &str) -> bool {
        if arrived != self.arrived || self.since.is_none() {
            (self.arrived, self.since) = (arrived, Some(Instant::now()));
            self.look = Look::default();
        }
        self.since.is_some_and(|t| t.elapsed() >= LOOK_EVERY) && self.look.poll().is_some_and(|(devices, _)| !devices.iter().any(|d| d.id == id))
    }
}

/// Which of what is there is the one from last time. A USB sound card in
/// another socket has another id: then the only one of its name is it.
fn find(what: &str, name: Option<&str>, devices: &[DeviceInfo], apps: &[AppInfo]) -> Option<Pick> {
    if what == "demo" {
        return Some(Pick::Demo);
    }
    if let Some(bundle) = what.strip_prefix("app:") {
        let b = bundle.to_ascii_lowercase();
        let same = apps.iter().position(|a| a.bundle_id.to_ascii_lowercase() == b);
        let rekordbox = || lumen_audio::mac_tap::find_rekordbox(apps).and_then(|r| apps.iter().position(|a| a.pid == r.pid));
        return same.or_else(|| b.contains("rekordbox").then(rekordbox).flatten()).map(Pick::App);
    }
    let id = what.strip_prefix("device:")?;
    let by_name = || {
        let mut same = devices.iter().enumerate().filter(|(_, d)| Some(d.label().as_str()) == name);
        same.next().filter(|_| same.next().is_none()).map(|(i, _)| i)
    };
    devices.iter().position(|d| d.id == id).or_else(by_name).map(Pick::Device)
}

/// Every frame: notice a source that has gone, and look for one that is missing.
pub fn mind_the_source(engine: &mut Engine, sound: &mut State) {
    if let (AudioSource::Live(f), Some(input)) = (&engine.audio, &sound.input) {
        let arrived = f.health.callbacks.load(std::sync::atomic::Ordering::Relaxed);
        let name = f.label();
        if f.gone() || input.device.as_ref().is_some_and(|id| sound.watch.gone(arrived, id)) {
            sound.input = None;
            sound.wanted = Wanted::from_last_time().map(|w| Wanted { name: Some(name.clone()), ..w });
            engine.lose_audio(name);
        }
    }
    let Some(mut w) = sound.wanted.take() else { return };
    // (Another was chosen in between.)
    if !matches!(engine.audio, AudioSource::Off) {
        return;
    }
    if let Some(there) = w.look.poll() {
        (sound.devices, sound.apps) = there;
        if let Some(pick) = find(&w.what, w.name.as_deref(), &sound.devices, &sound.apps) {
            match open(engine, sound, pick) {
                Ok(()) => return,
                Err(e) if w.problem.as_ref() != Some(&e) => {
                    crate::log::error("audio", e.clone());
                    w.problem = Some(e);
                }
                Err(_) => {}
            }
        }
        let name = w.called();
        if engine.missing.as_ref() != Some(&name) {
            engine.lose_audio(name);
        }
        sound.status = w.problem.clone().unwrap_or_else(|| "It isn't connected. Kickline uses it as soon as it is back.".into());
    }
    sound.wanted = Some(w);
}

/// Choose a source by hand: whatever was being looked for no longer is.
fn start(engine: &mut Engine, sound: &mut State, pick: Pick) {
    sound.wanted = None;
    if let Err(e) = open(engine, sound, pick) {
        crate::log::error("audio", e.clone());
        sound.status = e;
    }
}

fn open(engine: &mut Engine, sound: &mut State, pick: Pick) -> Result<(), String> {
    match pick {
        Pick::Off => {
            sound.stop(engine);
            remember("off", "");
        }
        Pick::Demo => {
            sound.start_demo(engine);
            remember("demo", "");
        }
        Pick::App(i) => {
            let info = sound.apps[i].clone();
            sound.input = None; // stop the old stream first
            let input = lumen_audio::mac_tap::start_app_capture(&info, Some(engine.wake.clone())).map_err(|e| format!("Couldn't capture {}: {e}", info.name))?;
            sound.use_input(engine, input);
            remember(&format!("app:{}", info.bundle_id), &info.name);
        }
        Pick::Device(i) => {
            let d = sound.devices[i].clone();
            sound.input = None;
            let input = AudioInput::start(Some(&d.id), Some(engine.wake.clone())).map_err(|e| format!("Couldn't open {}: {e}", d.label()))?;
            sound.use_input(engine, input);
            remember(&format!("device:{}", d.id), &d.label());
        }
    }
    Ok(())
}

/// A line of explanation, as on the other Setup pages.
fn note(ui: &mut egui::Ui, text: impl Into<String>) {
    let t = theme::current();
    ui.label(RichText::new(text).color(t.weak).size(t.text_size - 2.0));
}

/// What to do to get the music in, on this computer.
fn how_to(ui: &mut egui::Ui) {
    if cfg!(target_os = "macos") {
        ui.label("• macOS 14.2 or newer: Use rekordbox (direct) or Use Mixxx (direct), or pick any other app under Source. The first time, allow Kickline under Privacy & Security › Screen & System Audio Recording.");
        ui.label("• Older macOS: BlackHole. Pick it under Source.");
    } else {
        ui.label("• Under Source, pick the device rekordbox or Mixxx plays through, marked (loopback). Kickline hears everything that device plays, so close other apps that make sound.");
    }
    ui.label("• Any computer: a cable from the controller's booth out into an audio interface, and pick that interface.");
}

fn source_box(engine: &mut Engine, sound: &mut State, ui: &mut egui::Ui) {
    let mut pick: Option<Pick> = None;
    let chosen = match &engine.missing {
        Some(name) => format!("{name}: not connected"),
        None => engine.audio.label(),
    };
    ui.horizontal(|ui| {
        ui.label("Source");
        egui::ComboBox::from_id_salt("audiosrc").width(360.0).selected_text(chosen).show_ui(ui, |ui| {
            if ui.selectable_label(matches!(engine.audio, AudioSource::Off), "Off").clicked() {
                pick = Some(Pick::Off);
            }
            if ui.selectable_label(matches!(engine.audio, AudioSource::Demo { .. }), "Demo beat (built-in)").clicked() {
                pick = Some(Pick::Demo);
            }
            if !sound.apps.is_empty() {
                ui.separator();
                ui.weak("Apps, captured directly");
                for (i, a) in sound.apps.iter().enumerate() {
                    if ui.selectable_label(false, a.label()).clicked() {
                        pick = Some(Pick::App(i));
                    }
                }
            }
            if !sound.devices.is_empty() {
                ui.separator();
                ui.weak("Devices");
                for (i, d) in sound.devices.iter().enumerate() {
                    if ui.selectable_label(false, d.label()).clicked() {
                        pick = Some(Pick::Device(i));
                    }
                }
            }
        });
        if ui.button("Refresh").on_hover_text("Look again for apps and devices").clicked() {
            refresh_sources(sound);
        }
        // One-click rekordbox, where an app can be captured directly.
        if lumen_audio::mac_tap::supported().is_ok() {
            let already = matches!(&engine.audio, AudioSource::Live(f) if f.kind == lumen_audio::FeedKind::App);
            for (name, found) in [("rekordbox", lumen_audio::mac_tap::find_rekordbox(&sound.apps)), ("Mixxx", lumen_audio::mac_tap::find_mixxx(&sound.apps))] {
                let Some(i) = found.and_then(|r| sound.apps.iter().position(|a| a.pid == r.pid)) else { continue };
                if !already && ui.button(format!("Use {name} (direct)")).clicked() {
                    pick = Some(Pick::App(i));
                }
            }
        }
    });
    if let Some(p) = pick {
        start(engine, sound, p);
    }
    note(ui, sound.status.clone());
    // (Only a Mac too old for it needs to hear about the macOS it takes.)
    if cfg!(target_os = "macos") {
        if let Err(why) = lumen_audio::mac_tap::supported() {
            note(ui, why);
        }
    }
    ui.collapsing("How to get the music in", how_to);
}

/// The meters: bands on the left, drums on the right.
fn hearing_box(engine: &mut Engine, ui: &mut egui::Ui) {
    note(ui, "These move with the music. If they don't, pick another source.");
    ui.add_space(4.0);
    let wide = (ui.available_width() * 0.5 - 150.0).clamp(80.0, 300.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            for (i, b) in AudioBand::ALL[..6].iter().enumerate() {
                meter(ui, *b, wide, engine.bands.values[i], None);
            }
        });
        ui.add_space(16.0);
        ui.vertical(|ui| {
            for (i, b) in AudioBand::DRUMS.iter().enumerate() {
                meter(ui, *b, wide, engine.bands.get(*b), Some(engine.bands.hits[i]));
            }
            for b in [AudioBand::Beat, AudioBand::Bar] {
                meter(ui, b, wide, engine.bands.get(b), None);
            }
        });
    });
}

/// The switch for recognising tracks from the DJ's whole library, and
/// how far reading the library has got.
fn library_box(engine: &mut Engine, rekordbox: &Mutex<crate::rekordbox::Status>, nav: &mut Nav, ui: &mut egui::Ui) {
    ui.checkbox(&mut engine.sync.recognise_library, "Recognise tracks from my rekordbox and Mixxx libraries")
        .on_hover_text("Kickline reads each music file in your rekordbox library and Mixxx's once, in the background, and keeps a print of its sound. It never changes either library. Off: a track is recognised once the DJ app has logged it: about half a minute in from rekordbox.");
    note(ui, "Kickline knows a track by its sound about 7 seconds in, follows its own beat and parts, and shows what comes next. It has to be in your rekordbox or Mixxx library on this computer, and analysed there; what you play it from doesn't matter.");
    if engine.sync.recognise_library {
        let status = rekordbox.lock().ok().and_then(|rb| rb.library.lock().ok().map(|l| l.status()));
        ui.label(format!("Library: {}", status.as_deref().unwrap_or("busy")));
    }
    let b = ui.button("Correct a track's parts…").on_hover_text("Where a drop, a build-up or a groove is in any track of your library, if Kickline has it wrong. For the one playing you can also right-click the waveform on Live.");
    if b.clicked() {
        nav.go(Go::Parts);
    }
}

/// The add-on for Mixxx: put in its folder with a button, then switched on in Mixxx.
fn mixxx_box(sound: &mut State, rekordbox: &Mutex<crate::rekordbox::Status>, ui: &mut egui::Ui, folder: &std::path::Path) {
    use crate::decks::Installed;
    let t = theme::current();
    note(ui, "Mixxx can tell Kickline which track each deck plays, where it is in it, and where the faders are. Kickline then knows the next track as soon as it is loaded. It only sends: nothing in Mixxx is changed. Without it, Kickline listens.");
    let say = rekordbox.lock().map(|rb| rb.decks.clone()).unwrap_or_default();
    // (Looked at again now and then: reading two small files.)
    let every = ui.ctx().cumulative_frame_nr().is_multiple_of(120);
    let how = match sound.addon.filter(|_| !every) {
        Some(h) => h,
        None => *sound.addon.insert(crate::decks::installed(folder)),
    };
    ui.horizontal(|ui| {
        let words = match how {
            Installed::No => Some("Put the add-on in Mixxx"),
            Installed::Older => Some("Update the add-on in Mixxx"),
            Installed::Yes => None,
        };
        if let Some(words) = words {
            if ui.button(words).on_hover_text(format!("Copies two small files to {}", folder.display())).clicked() {
                sound.addon_problem = crate::decks::install(folder).err();
                sound.addon = None;
            }
        }
        match (say.there, say.led, say.another) {
            (true, true, _) => ui.colored_label(t.ok, "Connected. The lights follow Mixxx's decks."),
            (true, _, true) => ui.colored_label(t.warn, "Connected, but the music isn't what Mixxx plays. Kickline is listening."),
            (true, ..) => ui.colored_label(t.ok, "Connected. Nothing it knows is playing yet."),
            _ if how == Installed::Yes => ui.label("In Mixxx's folder, not connected yet"),
            _ => ui.label(""),
        };
    });
    if let Some(e) = sound.addon_problem.as_ref().or(say.problem.as_ref()) {
        ui.colored_label(t.err, e);
    }
    if how == Installed::Older && say.there {
        note(ui, "After updating, close Mixxx and open it again.");
    }
    if !say.there {
        let port = if cfg!(target_os = "macos") { "the IAC Driver (Audio MIDI Setup › Window › Show MIDI Studio › IAC Driver › Device is online)" } else { "loopMIDI, with one port in it" };
        ui.collapsing("How to connect Mixxx", |ui| {
            ui.label(match &say.port {
                Some(p) => format!("• A MIDI port for it is there: {p}."),
                None => format!("• It needs a MIDI port between the two programs: {port}."),
            });
            ui.label("• Close Mixxx and open it again once the add-on is in its folder.");
            ui.label("• In Mixxx, under Preferences › Controllers, pick that port, tick Enabled, choose Kickline under Load Mapping, and press OK. Mixxx remembers it.");
        });
    }
}

fn timing_box(engine: &mut Engine, ui: &mut egui::Ui) {
    let t = theme::current();
    {
        let r = engine.tracker.peek(engine.comp.time_s);
        let o = &engine.clock_out;
        let from = match o.source {
            ClockSource::Audio => "from listening",
            ClockSource::Link => "from Ableton Link",
            ClockSource::Track => "from the track",
            ClockSource::Manual if engine.tempo_by_hand => "typed or tapped",
            ClockSource::Manual => "is the last tempo. Tap or type one on Live to change it",
        };
        let sure = if o.source == ClockSource::Audio { format!(", {:.0}% sure", r.tempo_conf * 100.0) } else { String::new() };
        // (The last tempo is kept for when the music is back.)
        if engine.comp.quiet {
            ui.label(format!("No music. The last tempo was {:.1} BPM", o.tempo));
        } else {
            ui.label(format!("{:.1} BPM {from}{sure}{}", o.tempo, if o.steady { "" } else { ". Not steady, so only looks without a beat" }));
        }
    }
    ui.checkbox(&mut engine.sync.audio_clock, "Find the beat from the music")
        .on_hover_text("Tempo, the beat and the 1 of the bar come from the track when Kickline knows it, else from the kicks. Off: from Link or the typed BPM only.");
    ui.horizontal(|ui| {
        ui.add_enabled_ui(crate::link::LinkSync::AVAILABLE, |ui| {
            ui.checkbox(&mut engine.sync.link_enabled, "Follow Ableton Link")
                .on_hover_text("From rekordbox in Performance mode (press LINK in the global section and on the decks), or any other app with Link. Mixxx has none. Not needed for a track Kickline knows.");
        });
        if !crate::link::LinkSync::AVAILABLE {
            ui.weak("This build was made without Ableton Link.");
        }
        match &engine.link_status {
            Some(st) if st.peers > 0 => {
                ui.colored_label(t.ok, format!("Synced with {} app{}, {:.1} BPM", st.peers, if st.peers == 1 { "" } else { "s" }, st.tempo));
            }
            Some(_) => {
                ui.weak("No app with Link on yet");
            }
            None => {}
        }
    });
    ui.checkbox(&mut engine.sync.send_on_hit, "Send to the lights at once on a kick, snare or hi-hat");
    egui::Grid::new("timing").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        ui.label("Fire early");
        ui.add(egui::Slider::new(&mut engine.sync.lookahead_ms, 0.0..=150.0).suffix(" ms"))
            .on_hover_text("Everything on the beat fires this much before it, to cancel the delay in the capture, the controller and the LEDs. Raise it if the lights land late.");
        ui.end_row();
        ui.label("DMX refresh");
        ui.add(egui::Slider::new(&mut engine.sync.send_rate_hz, 20.0..=120.0).suffix(" Hz"))
            .on_hover_text("44 Hz matches a full DMX universe. Higher helps pixel controllers.");
        ui.end_row();
        ui.label("Kick response");
        egui::ComboBox::from_id_salt("kickresp").width(160.0).selected_text(engine.audio_settings.kick_response.name()).show_ui(ui, |ui| {
            for k in KickResponse::ALL {
                ui.selectable_value(&mut engine.audio_settings.kick_response, k, k.name());
            }
        });
        ui.end_row();
    });
    let m = &engine.metrics;
    let (hit, n) = m.hit_latency();
    let ms = |on: bool, x: f32| if on { format!("{x:.1} ms") } else { "not measured yet".into() };
    note(ui, format!("Audio input {}  ·  Hit to DMX sent {}  ·  DMX rate {:.0} Hz", ms(m.input_latency_ms > 0.0, m.input_latency_ms), ms(n > 0, hit), m.output_hz()));
}

/// What nobody needs unless the drums are heard wrong: closed to begin with.
fn advanced(engine: &mut Engine, ui: &mut egui::Ui) {
    let usual = Settings { kick_response: engine.audio_settings.kick_response, ..Settings::default() };
    ui.horizontal(|ui| {
        ui.label("Input gain");
        ui.add(egui::Slider::new(&mut engine.audio_settings.gain, 0.1..=8.0).logarithmic(true));
        if ui.add_enabled(engine.audio_settings != usual, egui::Button::new("Back to normal")).on_hover_text("Puts everything in Advanced back as it came").clicked() {
            engine.audio_settings = usual;
        }
    });
    ui.add_space(6.0);
    ui.strong("Drum sensitivity");
    drum_tuning(engine, ui);
    ui.add_space(6.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.strong("How long a drum flash lasts");
            egui::Grid::new("fade").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                for (i, b) in AudioBand::DRUMS.iter().enumerate() {
                    ui.label(b.name());
                    ui.add(egui::Slider::new(&mut engine.audio_settings.pulse_decay[i], 0.02..=0.6).suffix(" s"));
                    ui.end_row();
                }
            });
        });
        ui.add_space(24.0);
        ui.vertical(|ui| {
            ui.strong("Strength of each band");
            egui::Grid::new("bandgain").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                for (i, b) in AudioBand::ALL[..6].iter().enumerate() {
                    ui.label(b.name());
                    ui.add(egui::Slider::new(&mut engine.audio_settings.band_gain[i], 0.0..=3.0));
                    ui.end_row();
                }
            });
        });
    });
    ui.add_space(6.0);
    ui.strong("What your own layers react to");
    let r = routing(engine);
    if r.is_empty() {
        note(ui, "Nothing yet. Auto's looks react by themselves and aren't listed here.");
    }
    egui::Grid::new("routing").num_columns(2).striped(true).spacing([12.0, 3.0]).show(ui, |ui| {
        for (what, band) in r {
            ui.colored_label(band_color(band, 1.0), format!("• {}", band.name()));
            ui.label(what);
            ui.end_row();
        }
    });
}

/// Setup › Music.
pub fn ui(engine: &mut Engine, sound: &mut State, rekordbox: &Mutex<crate::rekordbox::Status>, nav: &mut Nav, ui: &mut egui::Ui) {
    if sound.devices.is_empty() && sound.apps.is_empty() && ui.ctx().cumulative_frame_nr().is_multiple_of(300) {
        refresh_sources(sound);
    }
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        section_box(ui, "Where the music comes from", |ui| source_box(engine, sound, ui));
        section_box(ui, "What Kickline hears", |ui| hearing_box(engine, ui));
        section_box(ui, "Your tracks", |ui| library_box(engine, rekordbox, nav, ui));
        if let Some(folder) = crate::decks::folder() {
            section_box(ui, "Mixxx add-on", |ui| mixxx_box(sound, rekordbox, ui, &folder));
        }
        section_box(ui, "Beat and timing", |ui| timing_box(engine, ui));
        let t = theme::current();
        egui::Frame::new().fill(t.panel).stroke(crate::theme::edge()).corner_radius(t.radius + 2).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::CollapsingHeader::new(RichText::new("Advanced").font(theme::bold(t.text_size + 1.0))).show(ui, |ui| advanced(engine, ui));
        });
    });
}

/// Sensitivity per drum, with a live "how close to a hit" bar: the bar is the
/// latest rise in that band; reaching the line counts as a hit.
fn drum_tuning(engine: &mut Engine, ui: &mut egui::Ui) {
    let t = crate::theme::current();
    note(ui, "Move right if hits are missed, left if it fires on the wrong things. Watch the bar: crossing the line is a hit. Works the same at any volume.");
    egui::Grid::new("drum_sens").num_columns(3).spacing([8.0, 4.0]).show(ui, |ui| {
        for (i, b) in AudioBand::DRUMS.iter().enumerate() {
            ui.label(b.name());
            ui.add(egui::Slider::new(&mut engine.audio_settings.sensitivity[i], 0.3..=3.0).show_value(false));
            let (rise, need) = engine.onset[i];
            let (r, resp) = ui.allocate_exact_size(egui::vec2(120.0, 14.0), egui::Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 3.0, t.raised);
            let frac = if need > 0.0 { (rise.max(0.0) / need / 1.5).clamp(0.0, 1.0) } else { 0.0 };
            let lit = engine.bands.get(*b) > 0.5;
            let fill = if lit { t.accent } else { band_color(*b, 1.0) };
            p.rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(r.width() * frac, r.height())), 3.0, fill);
            let x = r.min.x + r.width() / 1.5;
            p.line_segment([egui::pos2(x, r.min.y - 2.0), egui::pos2(x, r.max.y + 2.0)], egui::Stroke::new(1.5, t.text));
            resp.on_hover_text(format!("Rise {rise:.1} dB, needs {need:.1} dB"));
            ui.end_row();
        }
    });
}

#[cfg(test)]
mod settings_tests {
    use super::*;

    /// "Last audio device isn't connected", and that was it: Kickline looked
    /// for it once. Now it looks on, and knows it again in another USB socket.
    #[test]
    fn the_source_from_last_time_is_known_when_it_is_back() {
        let d = |id: &str, name: &str, loopback| DeviceInfo { id: id.into(), name: name.into(), loopback };
        let usb = Some("Speakers (loopback)");
        let there = [d("1", "Monitor", true), d("2", "Speakers", true), d("3", "Speakers", false)];
        assert_eq!(find("device:2", None, &there, &[]), Some(Pick::Device(1)));
        assert_eq!(find("device:9", usb, &there, &[]), Some(Pick::Device(1)), "another socket, another id, the same name");
        assert_eq!(find("device:9", None, &there, &[]), None, "no name to go by");
        assert_eq!(find("device:9", usb, &there[..1], &[]), None, "never another device in its place");
        let two = [d("4", "Speakers", true), d("5", "Speakers", true)];
        assert_eq!(find("device:9", usb, &two, &[]), None, "two of that name: it can't tell which");
        let app = AppInfo { pid: 7, name: "Mixxx".into(), bundle_id: "org.mixxx.mixxx".into(), playing: false };
        assert_eq!(find("app:org.mixxx.Mixxx", None, &there, &[app]), Some(Pick::App(0)));
        assert_eq!(find("app:org.mixxx.Mixxx", None, &there, &[]), None);
    }

    fn read(text: &str) -> (SyncSettings, Settings) {
        let (mut sync, mut a) = (SyncSettings::default(), Settings::default());
        apply_settings(text, &mut sync, &mut a);
        (sync, a)
    }

    /// Gain, sensitivity, the tuning, the beat from the music and Link were
    /// back to normal at every start: only the timing settings were kept.
    #[test]
    fn everything_on_the_music_page_comes_back_as_it_was_left() {
        let sync = SyncSettings { lookahead_ms: 45.0, send_rate_hz: 60.0, send_on_hit: false, recognise_library: false, audio_clock: false, link_enabled: true };
        let a = Settings { gain: 2.5, band_gain: [0.5, 1.0, 1.5, 2.0, 2.5, 3.0], sensitivity: [0.7, 1.2, 2.0], pulse_decay: [0.1, 0.2, 0.3], kick_response: KickResponse::Fast };
        let text = settings_text(&sync, &a);
        let (s, b) = read(&text);
        assert_eq!(b, a);
        assert_eq!(settings_text(&s, &b), text);
        assert!(s.link_enabled && !s.audio_clock && !s.recognise_library && !s.send_on_hit);
    }

    /// A file from before a setting was kept leaves that setting as it is.
    #[test]
    fn an_older_file_leaves_the_rest_alone() {
        let (sync, a) = read("lookahead_ms=20\nsend_rate_hz=44\nsend_on_hit=true\nkick_response=stable\n");
        assert!(sync.recognise_library && sync.audio_clock, "on to begin with");
        assert_eq!(a, Settings { kick_response: KickResponse::Stable, ..Settings::default() });
    }

    #[test]
    fn a_bad_file_keeps_what_was_there() {
        let (sync, a) = read("lookahead_ms=lots\nkick_response=warp\nsend_rate_hz=9999\ngain=NaN\nsensitivity=x,2\nfollow_link=maybe\nnonsense");
        assert_eq!((sync.lookahead_ms, sync.send_rate_hz, a.gain, a.kick_response), (20.0, 120.0, 1.0, KickResponse::Balanced));
        assert_eq!((a.sensitivity, sync.link_enabled), ([1.0, 2.0, 1.0], SyncSettings::default().link_enabled));
    }
}
