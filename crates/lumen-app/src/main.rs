// On Windows, no black console window behind the app (kept in debug builds, for their messages).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod advanced_output;
mod ahead;
mod auto;
mod backdrop;
mod audio_panel;
mod clip_grid;
mod clips;
mod chrome;
mod control;
mod cues_ui;
mod decks;
mod diagnostics;
mod drive_ui;
mod dmx_monitor;
mod engine;
mod example_stages;
mod fixture_editor;
mod fx_folder;
mod fx_library;
mod fx_library_ui;
mod maker_ui;
mod guide;
mod heads;
mod heads_ui;
mod link;
mod layout;
mod library;
mod listen;
mod log;
mod looks;
mod lumiverse_ui;
mod my_parts;
mod only_one;
mod paths;
/// Which build this is: "742 · parts2 · df1e037" (see build.rs).
pub const BUILD: &str = env!("KICKLINE_BUILD");

/// The version and the build, as shown: "0.14.3 (build 742 · parts2 · df1e037)".
pub fn version_and_build() -> String {
    format!("{} (build {BUILD})", env!("CARGO_PKG_VERSION"))
}

mod perform;
mod priority;
mod parts_ui;
mod play;
mod project;
mod mishap;
mod mixxx;
mod rekordbox;
mod rules_ui;
mod stage;
mod stage_look_ui;
#[cfg(test)]
mod table;
mod theme;
mod modifiers_ui;
mod monitor;
mod set_recording;
mod settings;
#[cfg(test)]
mod detect_study;
mod topbar;
mod trace;
mod under;
mod updates;
mod updates_ui;
mod util;
mod wave;

use eframe::egui::{self, Color32, Sense, Vec2};
use engine::{AudioSource, Engine};
use lumen_audio::{AppInfo, AudioInput, DeviceInfo};
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, Mutex};
use std::time::Duration;


/// Play: performing. Set up: outputs, fixtures, groups, music, diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Mode {
    /// Just the lights, full size.
    Watch,
    /// The show read from two metres: the part, the look, three big buttons.
    Perform,
    Play,
    Setup,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Page {
    Output,
    Stage,
    Library,
    Heads,
    Effects,
    Auto,
    Looks,
    Music,
    Dmx,
    Controllers,
    Diagnostics,
    Updates,
}

impl Page {
    /// What Setup lists, by what it is about. The pages with a button of their
    /// own in the top bar (Design, Looks and Effects) aren't in it: they have the whole window.
    const LISTED: [(&'static str, &'static [Page]); 3] = [
        ("Your lights", &[Page::Output, Page::Library, Page::Heads, Page::Dmx]),
        ("The music", &[Page::Music, Page::Auto]),
        ("Controls and help", &[Page::Controllers, Page::Diagnostics, Page::Updates]),
    ];

    fn listed(self) -> bool {
        Page::LISTED.iter().any(|(_, pages)| pages.contains(&self))
    }

    fn name(self) -> &'static str {
        match self {
            Page::Output => "Output",
            Page::Stage => "Stage",
            Page::Library => "Fixture library",
            Page::Heads => "Moving heads",
            Page::Effects => "Effects library",
            Page::Auto => "Auto mode",
            Page::Looks => "Looks",
            Page::Music => "Music",
            Page::Dmx => "DMX values",
            Page::Controllers => "Controllers",
            Page::Diagnostics => "Diagnostics",
            Page::Updates => "Updates",
        }
    }

    fn note(self) -> &'static str {
        match self {
            Page::Output => "Controllers, universes and where each fixture sits",
            Page::Stage => "Groups, looks for each part of a song, stage profiles",
            Page::Library => "Fixture types: search thousands, or make your own",
            Page::Heads => "Where they point, their limits, and which way they hang",
            Page::Effects => "New effects: get them, no app update needed",
            Page::Looks => "Everything Auto may play, each with its picture",
            Page::Auto => "Style of music, mood, groups and colours for Auto",
            Page::Music => "Where the music comes from, your tracks and the beat",
            Page::Dmx => "Every channel being sent, live",
            Page::Controllers => "MIDI controllers and OSC: faders, pads, learn",
            Page::Diagnostics => "Network checks, log and reports",
            Page::Updates => "New versions of Kickline, and what each one brought",
        }
    }
}

/// Buttons all over the app open a "window" by setting one of these; the
/// shell turns that into the matching Set up page.
pub struct Windows {
    pub advanced_output: bool,
    pub fixture_editor: bool,
    pub dmx_monitor: bool,
    pub audio: bool,
    pub diagnostics: bool,
}

/// The empty edge round the Live page, and at the ends of the top bar.
const PAGE_MARGIN: i8 = 16;

/// UI-side state. The engine (composition, output, audio analysis, DMX)
/// lives in `engine` and runs on its own thread.
pub struct LumenApp {
    pub engine: Arc<Mutex<Engine>>,
    /// The window has drawn itself since `keep_drawing` last looked.
    drawn: Arc<std::sync::atomic::AtomicBool>,
    engine_thread: Option<std::thread::JoinHandle<()>>,
    /// Keeps the live audio stream running; dropping it stops capture.
    pub audio_input: Option<AudioInput>,
    pub audio_devices: Vec<DeviceInfo>,
    pub audio_apps: Vec<AppInfo>,
    pub audio_status: String,
    /// How Mixxx's add-on is in its folder, as last looked, and why it couldn't be put there.
    pub mixxx_addon: Option<decks::Installed>,
    pub mixxx_problem: Option<String>,
    pub diag: diagnostics::State,
    export_after: Option<f64>,
    /// Audio source from last time, reopened once it is available.
    /// The music source being looked for, when it isn't there.
    wanted: Option<audio_panel::Wanted>,
    source_watch: audio_panel::Watch,
    /// When show mode last saw to the output, Auto and the music source.
    show_kept: std::time::Instant,
    /// The window's size and place as last saved while it could be used.
    window_kept: Option<String>,
    /// What is set on the Music page, as last saved.
    music_saved: String,
    export_probe_started: bool,
    pub windows: Windows,
    pub ao: advanced_output::State,
    pub fe: fixture_editor::State,
    pub dmx_view: dmx_monitor::State,
    /// Art-Net nodes heard on the network (polled in the background).
    pub nodes: lumen_output::NodeWatcher,
    /// The open show: file, undo history, autosave.
    pub session: project::Session,
    pub guide: guide::Guide,
    pub mode: Mode,
    pub page: Page,
    /// Panel widths the user dragged.
    pub layout: layout::Layout,
    /// Puts the picture right after the window is resized, on Windows.
    pub nudge: layout::Nudge,
    /// What rekordbox is playing, read from its library.
    pub rekordbox: Arc<Mutex<rekordbox::Status>>,
    pub play: clips::State,
    /// Effects that come as files: the folder and the library.
    pub fx: fx_library::Handle,
    pub fx_page: fx_library_ui::State,
    /// The effect maker, when it's open, and ones put aside half done.
    pub maker: Option<maker_ui::Maker>,
    pub maker_kept: Vec<maker_ui::Maker>,
    /// A track's parts being put right.
    pub parts: Option<parts_ui::State>,
    pub stage: stage::State,
    pub looks: looks::State,
    /// The Moving heads page, and the moves on Looks.
    pub heads: heads_ui::State,
    pub backdrop: backdrop::State,
    pub control: Arc<Mutex<control::Io>>,
    /// Where the last set recording was saved (or why it wasn't).
    pub last_set: Option<Result<std::path::PathBuf, String>>,
    /// The last minute of music, for the strip on Play.
    pub wave: wave::History,
    /// Faults in the pages, and what is shown after one.
    pub mishaps: mishap::Mishaps,
    /// That settings can't be saved.
    pub settings_note: settings::Note,
    /// The part last marked while recording, and when that was.
    marked: Option<(u8, std::time::Instant)>,
    /// New versions of Kickline.
    pub updates: updates::Handle,
    pub updates_page: updates_ui::State,
}

/// What every UI function gets: the locked engine (`app.e`) plus UI state
/// (reachable directly, e.g. `app.windows`).
pub struct View<'a> {
    pub e: &'a mut Engine,
    pub s: &'a mut LumenApp,
}

impl Deref for View<'_> {
    type Target = LumenApp;
    fn deref(&self) -> &LumenApp {
        self.s
    }
}

impl DerefMut for View<'_> {
    fn deref_mut(&mut self) -> &mut LumenApp {
        self.s
    }
}

impl LumenApp {
    fn new(gpu: String) -> Self {
        let (path, show, first_run) = project::startup();
        // The show's effect files first, so its clips are lit from the first tick.
        let fx = fx_library::start(show.composition.director.show_mode);
        let updates = updates::start(first_run, show.composition.director.show_mode);
        let engine = Arc::new(Mutex::new(Engine::new(show.composition, show.output)));
        let engine_thread = Some(engine::spawn(engine.clone()));
        let rekordbox_status = rekordbox::start();
        let control_io: Arc<Mutex<control::Io>> = Default::default();
        // Follow rekordbox's tempo and beat by default; with nobody to follow
        // the clock simply runs on the BPM.
        if link::LinkSync::AVAILABLE {
            if let Ok(mut e) = engine.lock() {
                e.sync.link_enabled = true;
            }
        }
        let mut music_saved = String::new();
        if let Ok(mut e) = engine.lock() {
            // Watch itself: alerts with their evidence saved, and a live status
            // file anything on this computer can read.
            e.status_path = Some(monitor::status_path());
            e.rekordbox = Some(rekordbox_status.clone());
            e.controls_io = Some(control_io.clone());
            e.alerts_dir = Some(monitor::alerts_dir());
            music_saved = audio_panel::restore_settings(&mut e);
        }
        LumenApp {
            engine_thread,
            diag: diagnostics::State::new(gpu),
            wanted: audio_panel::Wanted::from_last_time(),
            music_saved,
            ..LumenApp::over(engine, project::Session::new(path, first_run), guide::Guide::starting(first_run), Behind { nodes: lumen_output::NodeWatcher::start(), rekordbox: rekordbox_status, control: control_io, fx, updates })
        }
    }

    /// The window over an engine, with nothing going on behind it.
    fn over(engine: Arc<Mutex<Engine>>, session: project::Session, guide: guide::Guide, behind: Behind) -> Self {
        LumenApp {
            engine,
            drawn: Default::default(),
            engine_thread: None,
            audio_input: None,
            audio_devices: Vec::new(),
            audio_apps: Vec::new(),
            audio_status: "No audio source".into(),
            mixxx_addon: None,
            mixxx_problem: None,
            diag: diagnostics::State::new(String::new()),
            export_after: None,
            wanted: None,
            source_watch: Default::default(),
            show_kept: std::time::Instant::now(),
            window_kept: None,
            music_saved: String::new(),
            export_probe_started: false,
            windows: Windows {
                advanced_output: false,
                fixture_editor: false,
                dmx_monitor: false,
                audio: false,
                diagnostics: false,
            },
            ao: Default::default(),
            fe: Default::default(),
            dmx_view: Default::default(),
            nodes: behind.nodes,
            session,
            guide,
            mode: Mode::Play,
            layout: layout::Layout::load(),
            nudge: Default::default(),
            rekordbox: behind.rekordbox,
            page: Page::Output,
            play: Default::default(),
            fx: behind.fx,
            fx_page: Default::default(),
            maker: None,
            maker_kept: Vec::new(),
            mishaps: Default::default(),
            settings_note: Default::default(),
            marked: None,
            parts: None,
            stage: Default::default(),
            looks: Default::default(),
            heads: Default::default(),
            backdrop: Default::default(),
            control: behind.control,
            last_set: None,
            wave: Default::default(),
            updates: behind.updates,
            updates_page: Default::default(),
        }
    }
}

/// What goes on behind the window, each in a thread of its own.
struct Behind {
    nodes: lumen_output::NodeWatcher,
    rekordbox: Arc<Mutex<rekordbox::Status>>,
    control: Arc<Mutex<control::Io>>,
    fx: fx_library::Handle,
    updates: updates::Handle,
}

impl View<'_> {
    pub fn stop_audio(&mut self) {
        self.e.set_audio(AudioSource::Off);
        self.s.audio_input = None;
        self.s.audio_status = "No audio source".into();
    }

    pub fn start_demo_audio(&mut self) {
        self.s.audio_input = None;
        self.e.start_demo_audio();
        self.s.audio_status = "A short track with a groove, a build-up and a drop, to try things without music".into();
    }

    /// For trying Kickline without a DJ (`--audio=file:<music file>`, or
    /// `…@90` to start 90 s in): the file is played into Kickline's ears, in
    /// time and without a sound, as if rekordbox were playing it. With its
    /// tempo in the file's name before the ending (`Song 158bpm.wav`, its first
    /// beat at the very start), Kickline also knows the track and the place in
    /// it from the first moment, as when it has recognised it.
    pub fn start_file_audio(&mut self, what: &str) {
        let (path, from_s) = match what.rsplit_once('@') {
            Some((p, s)) if s.parse::<f32>().is_ok() => (p.to_string(), s.parse::<f32>().unwrap_or(0.0)),
            _ => (what.to_string(), 0.0),
        };
        let rate = 48_000u32;
        let sound = match lumen_audio::trackfile::decode_mono(std::path::Path::new(&path), rate) {
            Ok(s) => s,
            Err(e) => {
                self.s.audio_status = e;
                return;
            }
        };
        let feed = lumen_audio::AudioFeed::manual("music file", rate, Some(self.e.wake.clone()));
        self.s.audio_input = None;
        self.e.set_audio(AudioSource::Live(feed.clone()));
        self.s.audio_status = format!("Playing {path} to Kickline only");
        let song = std::path::PathBuf::from(&path);
        let name = song.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let known = name.strip_suffix("bpm").and_then(|n| n.rsplit_once(' ')).and_then(|(title, bpm)| Some((title.to_string(), bpm.parse::<f32>().ok().filter(|b| *b > 20.0)?))).map(|(title, bpm)| {
            let beats = (sound.len() as f32 / rate as f32 * bpm / 60.0) as u32;
            let grid = (0..beats).map(|b| lumen_core::anlz::GridBeat { in_bar: (b % 4 + 1) as u16, bpm, ms: (b as f32 * 60_000.0 / bpm) as u32 }).collect();
            let analysis = lumen_core::anlz::Analysis { grid, phrases: None, wave: Vec::new(), low: Vec::new() };
            (rekordbox::Loaded::new("file".into(), title, analysis).measuring(Ok(song), None), self.s.rekordbox.clone())
        });
        let mut decks = std::env::args().find_map(|a| a.strip_prefix("--decks=").map(decks::FromFile::open));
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
                        rb.lock = Some(rekordbox::Lock { track: track.clone(), end_s, at: now, pitch: 1.0, fit, bar_known: true, place_known: true, confirmed: now, by_sound: true, from_deck: false, kicks: Default::default() });
                    }
                }
                std::thread::sleep((started + Duration::from_millis(10 * (k + 1))).saturating_duration_since(std::time::Instant::now()));
            }
        };
        let _ = std::thread::Builder::new().name("music-file".into()).spawn(play);
    }

    /// Hand a running capture to the engine and keep its stream alive here.
    pub fn use_input(&mut self, input: AudioInput) {
        let f = &input.feed;
        self.s.audio_status = format!("{} — {} Hz, {} ch", f.label(), f.sample_rate, f.channels);
        self.e.set_audio(AudioSource::Live(input.feed.clone()));
        self.s.audio_input = Some(input);
    }

    pub fn wake(&self) -> Arc<lumen_audio::Wake> {
        self.e.wake.clone()
    }

    /// Buttons anywhere can still "open a window": go to that Set up page.
    fn route_windows(&mut self) {
        let w = &mut self.s.windows;
        let page = if w.advanced_output {
            Some(Page::Output)
        } else if w.fixture_editor {
            Some(Page::Library)
        } else if w.audio {
            Some(Page::Music)
        } else if w.dmx_monitor {
            Some(Page::Dmx)
        } else if w.diagnostics {
            Some(Page::Diagnostics)
        } else {
            None
        };
        *w = Windows { advanced_output: false, fixture_editor: false, dmx_monitor: false, audio: false, diagnostics: false };
        if let Some(p) = page {
            self.s.page = p;
            self.s.mode = Mode::Setup;
        }
    }

    /// Tap tempo: the tempo from the last few taps, and the beat lined up with this one.
    /// Record set: a button on the Play page, and while recording the time
    /// and the part you've marked (keys 1-5).
    /// Start or stop recording the set (to the Desktop).
    pub(crate) fn toggle_set_recording(&mut self) {
        if self.e.set_rec.is_some() {
            self.s.last_set = self.e.stop_set_recording();
        } else {
            let (_, stamp) = paths::timestamp();
            let path = paths::reports_dir().join(format!("kickline-set-{stamp}.json.gz"));
            self.s.last_set = self.e.start_set_recording(path).err().map(Err);
        }
    }

    pub(crate) fn set_recording_ui(&mut self, ui: &mut egui::Ui) {
        let t = theme::current();
        ui.horizontal(|ui| {
            if let Some(r) = &self.e.set_rec {
                let (secs, mark) = (r.seconds(), r.mark);
                let name = lumen_core::recording::section_for_mark(mark).map_or("none", |s| s.name());
                if ui.button("Stop recording").clicked() {
                    self.toggle_set_recording();
                }
                ui.colored_label(t.err, format!("REC {:.0}:{:02.0}", (secs / 60.0).floor(), secs % 60.0));
                ui.label(egui::RichText::new(format!("part you marked: {name} (keys 1 Groove · 2 Melodic · 3 Build-up · 4 Pause · 5 Drop · 0 none)")).color(t.weak).size(t.text_size - 2.0));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
            } else {
                let start = ui.button("Record set").on_hover_text("Records what Kickline hears and decides (not the music itself) and rekordbox's tracks, about 7 MB an hour, so the set can be replayed and the lights tuned. Saved on the Desktop when you stop.");
                if start.clicked() {
                    self.toggle_set_recording();
                }
                match &self.s.last_set {
                    Some(Ok(p)) => {
                        ui.colored_label(t.ok, format!("Saved {}", p.display()));
                    }
                    Some(Err(e)) => {
                        ui.colored_label(t.err, e);
                    }
                    None => {}
                }
            }
        });
    }

    pub(crate) fn tap(&mut self, shift: bool) {
        self.e.tap(shift);
    }


    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let t = theme::current();
        chrome::bar(ui);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.set_min_height(36.0);
            // The mark: five bars, like a level meter.
            let (r, p) = ui.allocate_painter(Vec2::new(24.0, 30.0), Sense::hover());
            for (i, (top, h)) in [(10.0, 10.0), (4.0, 22.0), (0.0, 30.0), (7.0, 16.0), (11.0, 8.0)].into_iter().enumerate() {
                p.rect_filled(egui::Rect::from_min_size(r.rect.min + Vec2::new(i as f32 * 5.0, top), Vec2::new(3.0, h)), 0.0, t.accent);
            }
            // What there is room for, by what everything on the bar measures.
            let new_effects = self.s.fx.shown().new_ones();
            let fit = self.top_bar_fit(ui);
            if fit.name {
                ui.label(egui::RichText::new("Kickline").font(theme::bold(t.text_size + 3.0)));
            }
            ui.add_space(8.0);
            // Where you are: playing live, or one of the places things are made and set up.
            let here = match (self.s.mode, self.s.page) {
                (Mode::Setup, Page::Stage) => 1,
                (Mode::Setup, Page::Looks) => 2,
                (Mode::Setup, Page::Effects) => 3,
                (Mode::Setup, _) => 4,
                _ => 0,
            };
            for (i, (name, tip)) in [
                ("Live", "Play the show"),
                ("Design", "The stage: groups, what each one does, stage profiles"),
                ("Looks", "Everything Auto may play, each with its picture"),
                ("Effects", "New effects: get them, no app update needed"),
                ("Setup", "Output, fixtures, music, controllers, checks"),
            ]
            .into_iter()
            .enumerate()
            {
                let sel = here == i;
                let b = egui::Button::new(egui::RichText::new(name).font(theme::bold(t.text_size - 0.5)).color(if sel { t.on_accent } else { t.weak }))
                    .fill(if sel { t.accent } else { Color32::TRANSPARENT })
                    .stroke(egui::Stroke::NONE)
                    .min_size(Vec2::new(if i == 0 { 77.0 } else { 58.0 }, 36.0));
                // (New effects, or a new version: a dot by the word, and how many when it is pointed at.)
                let new = match i {
                    3 if new_effects > 0 => Some(format!("{new_effects} new in the library: get them, no app update needed")),
                    4 if updates_ui::waits(self.s) => Some("There is a new version of Kickline, under Updates".into()),
                    _ => None,
                };
                let r = ui.add(b);
                if new.is_some() {
                    ui.painter().circle_filled(r.rect.right_top() + Vec2::new(-5.0, 10.0), 3.0, if sel { t.on_accent } else { t.accent });
                }
                if r.on_hover_text(new.as_deref().unwrap_or(tip)).clicked() {
                    match i {
                        0 => self.s.mode = Mode::Play,
                        1 => (self.s.mode, self.s.page) = (Mode::Setup, Page::Stage),
                        2 => (self.s.mode, self.s.page) = (Mode::Setup, Page::Looks),
                        3 => (self.s.mode, self.s.page) = (Mode::Setup, Page::Effects),
                        _ => {
                            // (Back to the page Setup was last on, if it was one of its own.)
                            if !self.s.page.listed() {
                                self.s.page = Page::Output;
                            }
                            self.s.mode = Mode::Setup;
                        }
                    }
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if chrome::own() {
                    ui.add_space(chrome::BUTTONS_W);
                }
                let bo = self.e.hand.blackout();
                if top_icon(ui, if bo { Some("Blackout") } else { None }, if bo { t.err } else { theme::dim(t.err, 0.25) }, |p, c| paint_dark_bulb(p, c, if bo { Color32::WHITE } else { theme::mix(t.err, Color32::WHITE, 0.25) })).on_hover_text("Blackout: all lights dark, instantly (B)").clicked() {
                    self.e.hand.set_blackout(!bo);
                }
                // Record set, always in reach.
                let rec = self.e.set_rec.as_ref().map(|r| r.seconds());
                let time = rec.map(|secs| format!("{:.0}:{:02.0}", (secs / 60.0).floor(), secs % 60.0));
                let tip = if rec.is_some() { "Stop recording (saved on the Desktop). While recording, keys 1-5 mark the part: 1 Groove, 2 Melodic, 3 Build-up, 4 Pause, 5 Drop, 0 none." } else { "Record the set: what Kickline heard and what the lights did, saved on the Desktop when you stop." };
                if top_icon(ui, time.as_deref(), if rec.is_some() { t.err } else { t.raised }, |p, c| {
                    p.circle_filled(c, 6.5, if rec.is_some() { Color32::WHITE } else { t.err });
                }).on_hover_text(tip).clicked() {
                    self.toggle_set_recording();
                }
                if rec.is_some() {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
                }
                self.dmx_button(ui);
                if let Some(sw) = self.e.hand.sweep() {
                    if ui.small_button("Stop sweep").clicked() {
                        self.e.hand.stop_sweep();
                    }
                    let base = self.e.output.lumiverses.get(sw.lumiverse).map_or(0, |l| l.first());
                    ui.colored_label(t.warn, format!("Sweep U{}", base + sw.current()));
                }
                ui.add_space(4.0);
                ui.label(egui::RichText::new(format!("{:.0}%", self.e.comp.master * 100.0)).font(theme::bold(t.text_size - 2.0)));
                ui.spacing_mut().slider_width = if fit.slider { SLIDER_W.0 } else { SLIDER_W.1 };
                ui.add(egui::Slider::new(&mut self.e.comp.master, 0.0..=1.0).show_value(false)).on_hover_text("Master: how bright everything is");
                if fit.master {
                    ui.label(egui::RichText::new("Master").font(theme::bold(t.text_size - 2.0)).color(t.weak));
                }
                self.show_menu(ui, fit.show);
            });
        });
        ui.add_space(8.0);
    }

    /// What the top bar has room for right now.
    fn top_bar_fit(&self, ui: &egui::Ui) -> topbar::Fit {
        let t = theme::current();
        let gap = ui.spacing().item_spacing.x;
        let text = |s: &str, size: f32| ui.painter().layout_no_wrap(s.to_string(), theme::bold(size), t.text).size().x;
        let pad = ui.spacing().button_padding.x * 2.0;
        let button = |s: &str, size: f32| text(s, size) + pad + gap;
        // Always there: the pages' buttons, the slider's knob and number, and the three buttons at the right.
        let mut needed = 8.0;
        for (i, page) in ["Live", "Design", "Looks", "Effects", "Setup"].into_iter().enumerate() {
            needed += (button(page, t.text_size - 0.5)).max(if i == 0 { 77.0 } else { 58.0 } + gap);
        }
        needed += 2.0 * (44.0 + gap);
        for word in [self.e.hand.blackout().then_some("Blackout"), self.e.set_rec.is_some().then_some("000:00")].into_iter().flatten() {
            needed += text(word, t.text_size - 1.0) + 4.0;
        }
        needed += button(dmx_words(self.e.health.state(self.e.hand.sending())), t.text_size - 1.0);
        needed += 4.0 + text("100%", t.text_size - 2.0) + gap + SLIDER_W.1 + gap;
        if self.e.hand.sweep().is_some() {
            needed += text("Sweep U00000", t.text_size) + gap + button("Stop sweep", t.text_size);
        }
        topbar::fit(
            ui.available_width() - gap - if chrome::own() { chrome::BUTTONS_W + gap } else { 0.0 },
            &topbar::Widths {
                needed,
                name: text("Kickline", t.text_size + 3.0) + gap,
                master: text("Master", t.text_size - 2.0) + gap,
                slider: SLIDER_W.0 - SLIDER_W.1,
                show: topbar::SHOW_LETTERS.map(|n| button(&show_label(&self.session.name(), n, self.session.save_error.is_some()), t.text_size - 1.0)),
            },
        )
    }

    /// Tempo: Link, Tap and the beat, and the tempo itself while nothing sets it.
    pub(crate) fn tempo_controls(&mut self, ui: &mut egui::Ui) {
        let t = theme::current();
        let synced = self.e.clock_out.source != lumen_core::ClockSource::Manual;
        let link = self.e.sync.link_enabled;
        let b = egui::Button::new(egui::RichText::new("Link").font(theme::bold(t.text_size)).color(if link { t.on_accent } else { t.weak })).fill(if link { t.accent } else { t.raised }).min_size(Vec2::new(60.0, 30.0));
        if ui.add(b).on_hover_text(if link::LinkSync::AVAILABLE { "Follow tempo and beat from rekordbox via Ableton Link" } else { "This build was made without Ableton Link" }).clicked() {
            self.e.sync.link_enabled = !link;
        }
        let tap = egui::Button::new(egui::RichText::new("Tap").color(t.weak)).frame(false).min_size(Vec2::new(36.0, 30.0));
        if ui.add_enabled(!synced, tap).on_hover_text("Tap the beat to set the tempo and line the beat up. Shift-tap on the 1 to start the bar there.").on_disabled_hover_text("Tempo comes from the music (or Ableton Link)").clicked() {
            let shift = ui.input(|i| i.modifiers.shift);
            self.tap(shift);
        }
        if !synced {
            if ui.add(egui::DragValue::new(&mut self.e.comp.bpm).range(20.0..=300.0).speed(0.25).max_decimals(1).suffix(" BPM")).changed() {
                self.e.tempo_by_hand = true;
            }
        }
        util::beat_dots(ui, &self.e.comp);
    }

    /// Play screen, right side: the inspector when something is selected,
    /// otherwise Auto.
    fn play_side(&mut self, ui: &mut egui::Ui) {
        let groups = self.e.output.group_names();
        if self.s.play.inspect.is_some() {
            if !clips::inspector(self, ui, &groups) {
                self.s.play.inspect = None;
                self.s.play.browsing = false;
            }
            return;
        }
        play::auto_column(self, ui);
    }

    pub(crate) fn music_card(&mut self, ui: &mut egui::Ui) {
        let t = theme::current();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(self.e.audio.label()).color(t.weak));
            util::hit_dots(ui, &self.e.bands);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Audio…").clicked() {
                    self.s.windows.audio = true;
                }
            });
        });
        if let Some(st) = &self.e.link_status {
            if st.peers > 0 {
                ui.colored_label(t.ok, format!("Link: {} peer(s), {:.1} BPM", st.peers, st.tempo));
            } else {
                ui.colored_label(t.warn, "Link: waiting for rekordbox");
            }
        }
        if let Some(note) = self.e.clock_out.note.clone() {
            ui.colored_label(t.warn, note);
        }
        for a in self.e.monitor.active.clone() {
            let colour = if a.level == "error" { t.err } else { t.warn };
            ui.colored_label(colour, a.message.to_string()).on_hover_text(a.hint);
        }
        self.set_recording_ui(ui);
        if let Ok(rb) = self.s.rekordbox.lock() {
            if let Some(p) = rb.now() {
                let phrases = rb.analysis.as_ref().and_then(|(_, a)| a.phrases.as_ref()).map_or(0, |p| p.list.len());
                let lock = rb.lock.as_ref().map_or(String::new(), |l| format!("  ·  {}", l.on_which(&rb.recent)));
                // Where the song's parts come from, while the place in the track is known.
                let parts = self.e.parts_note().map_or(String::new(), |n| format!("  ·  {n}"));
                let about_parts = "\nA track whose music file Kickline has read is recognised by its sound: about 7 seconds in when it is in your rekordbox or Mixxx library. With the place in the track known, Kickline checks it against the sound; once confirmed, hard dance follows the parts worked out from the track's music file (build-up, drop, groove, breakdown), bar by bar. Otherwise the parts come from listening.";
                // The file of the track the lock is on: measured, or why not.
                let file = rb.lock.as_ref().map_or(String::new(), |l| format!("\nIts music file: {}.", l.track.map_status()));
                ui.label(egui::RichText::new(format!("{}: {}{lock}{parts}", p.played_in(), p.label())).size(t.text_size - 1.0))
                    .on_hover_text(format!("{}{about_parts}{file}", if phrases > 0 { format!("{phrases} phrases from rekordbox's analysis") } else { "No phrases from rekordbox for this track".to_string() }));
            }
            // How far reading the library has got, while it isn't all ready.
            if let Some(note) = rb.library.lock().ok().and_then(|l| crate::library::reading_note(&l)) {
                ui.label(egui::RichText::new(note).size(t.text_size - 1.0).weak())
                    .on_hover_text("Kickline reads each music file in your rekordbox and Mixxx libraries once, in the background, so it can recognise a track by its sound about 7 seconds in. Switch it off in Setup › Music.");
            }
        }
        ui.add_space(4.0);
        stage::section_card(self, ui);
        stage::timeline(self, ui);
    }

    pub(crate) fn lights_card(&mut self, ui: &mut egui::Ui) {
        let t = theme::current();
        if let Some(tst) = self.e.hand.test() {
            let name = self.e.output.fixtures.get(tst.fixture).map(|f| f.name.clone()).unwrap_or_default();
            ui.horizontal(|ui| {
                ui.colored_label(t.warn, format!("Testing {name}"));
                if ui.small_button("Stop test").clicked() {
                    self.e.hand.stop_test();
                }
            });
        }
        let seen = self.nodes.nodes();
        for i in 0..self.e.output.lumiverses.len() {
            let l = &self.e.output.lumiverses[i];
            let used = self.e.output.universes_used(i);
            use lumen_output::usb::State as Usb;
            let (dot, note) = match advanced_output::node_status(&self.e.output, i, &seen) {
                advanced_output::NodeStatus::Online(n) => (t.ok, format!("{} answering", n)),
                advanced_output::NodeStatus::Lost { name, .. } => (t.err, format!("{name} not answering")),
                _ if matches!(self.e.routes.get(i), Some(lumen_output::RouteState::Usb(Usb::NotThere | Usb::Refused(_)))) && l.enabled => (t.err, "adapter not connected".to_string()),
                _ if self.e.hand.sending() && l.enabled => (t.accent, "sending".to_string()),
                _ => (t.line, if l.enabled { "output off".to_string() } else { "disabled".to_string() }),
            };
            ui.horizontal(|ui| {
                crate::util::dot(ui, dot);
                ui.label(&l.name);
                let unis = if !l.protocol.has_universes() { l.protocol.name().into() } else if used.is_empty() { "no fixtures".to_string() } else { format!("U{}", engine::universe_ranges(used)) };
                ui.label(egui::RichText::new(format!("{unis} · {note}")).color(t.weak).size(t.text_size - 2.0));
            });
        }
        if self.e.output.lumiverses.is_empty() {
            ui.weak("No outputs yet.");
        }
        if ui.small_button("Set up outputs…").clicked() {
            self.s.mode = Mode::Setup;
            self.s.page = Page::Output;
        }
    }

    /// Setup: the list of its pages on the left, all of it in sight.
    fn setup_nav(&mut self, ui: &mut egui::Ui) {
        let t = theme::current();
        ui.add_space(10.0);
        let (_, errs) = log::counts();
        for (k, (title, pages)) in Page::LISTED.into_iter().enumerate() {
            if k > 0 {
                ui.add_space(14.0);
            }
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                ui.label(egui::RichText::new(title).color(t.weak).size(t.text_size - 2.5));
            });
            ui.add_space(2.0);
            for &p in pages {
                let sel = self.s.page == p;
                let name = if p == Page::Diagnostics && errs > 0 { format!("{} ({errs})", p.name()) } else { p.name().to_string() };
                let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
                if sel || r.hovered() {
                    ui.painter().rect_filled(rect, t.radius, if sel { t.raised } else { t.panel });
                }
                if sel {
                    ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())), 1.0, t.accent);
                }
                ui.painter().text(rect.left_center() + Vec2::new(12.0, 0.0), egui::Align2::LEFT_CENTER, name, theme::bold(t.text_size), if sel { t.text } else { theme::mix(t.weak, t.text, 0.45) });
                if p == Page::Updates && updates_ui::waits(self.s) {
                    let wide = ui.painter().layout_no_wrap(p.name().into(), theme::bold(t.text_size), t.text).size().x;
                    ui.painter().circle_filled(rect.left_center() + Vec2::new(12.0 + wide + 7.0, -6.0), 3.0, t.accent);
                }
                if r.on_hover_text(p.note()).clicked() {
                    self.s.page = p;
                }
            }
        }
    }

    fn setup_page(&mut self, ui: &mut egui::Ui) {
        match self.s.page {
            Page::Output => advanced_output::ui(self, ui),
            Page::Stage => stage::ui(self, ui),
            Page::Auto => auto::page(self, ui),
            Page::Looks => looks::page(self, ui),
            Page::Library => fixture_editor::ui(self, ui),
            Page::Heads => heads_ui::page(self, ui),
            Page::Effects => fx_library_ui::ui(self, ui),
            Page::Music => audio_panel::ui(self, ui),
            Page::Dmx => dmx_monitor::ui(self, ui),
            Page::Controllers => control::page(self, ui),
            Page::Diagnostics => diagnostics::ui(self, ui),
            Page::Updates => updates_ui::page(self, ui),
        }
    }

    /// Sends to the lights, or stops, and says whether they are being reached.
    /// (These were two: "OUTPUT LIVE" beside "DMX on" left no room for the rest.)
    fn dmx_button(&mut self, ui: &mut egui::Ui) {
        use engine::OutputState::*;
        let t = theme::current();
        let on = self.e.hand.sending();
        let state = self.e.health.state(on);
        let blink = (ui.input(|i| i.time) * 2.0).fract() < 0.6;
        let (fill, fg) = match state {
            Off => (theme::dim(t.accent, 0.2), t.accent),
            Idle => (theme::dim(t.warn, 0.35), t.warn),
            Live => (t.ok, t.on_accent),
            Partial => (t.warn, t.on_accent),
            Dead => (if blink { t.err } else { theme::dim(t.err, 0.5) }, Color32::WHITE),
        };
        let mut detail = String::new();
        if matches!(state, Live | Partial) {
            detail = format!("\n\n{} · {:.0} Hz", engine::what_is_sent(&self.e.health.universes), self.e.metrics.output_hz());
        }
        let b = egui::Button::new(egui::RichText::new(dmx_words(state)).font(theme::bold(t.text_size - 1.0)).color(fg)).fill(fill).min_size(Vec2::new(0.0, 34.0));
        let tip = match state {
            Off => "Nothing is sent to your lights. Click to send.".to_string(),
            Idle => "On, but no fixtures or universes are set up to send yet. See Setup \u{203A} Output. Click to stop.".to_string(),
            Live if self.e.health.universes.iter().all(|(p, _)| *p != lumen_fixtures::Protocol::ArtNet) => "The light data is leaving this computer for every output. Click to stop sending.".to_string(),
            Live => "Packets are leaving this computer for every universe. Art-Net doesn't confirm delivery: \"answering\" in the Lights card is the proof the controller is there (some cheap controllers never answer). Click to stop sending.".to_string(),
            Partial | Dead => {
                let e = self.e.health.last_error.as_ref().map(|(_, e)| e.clone()).unwrap_or_default();
                format!("{e}\nRight-click for Diagnostics. Click to stop sending.")
            }
        };
        let r = ui.add(b).on_hover_text(format!("{tip}{detail}"));
        if r.clicked() {
            self.e.hand.send(!on);
        }
        if r.secondary_clicked() {
            self.s.windows.diagnostics = true;
        }
    }

    /// The show's name, save state and file actions.
    fn show_menu(&mut self, ui: &mut egui::Ui, letters: usize) {
        let t = theme::current();
        let name = self.session.name();
        let state = if self.session.save_error.is_some() {
            "Not saved! Open this menu for details."
        } else if self.session.dirty() {
            "Saving…"
        } else {
            "All changes saved"
        };
        let bad = self.session.save_error.is_some();
        let label = egui::RichText::new(show_label(&name, letters, bad)).font(theme::bold(t.text_size - 1.0));
        let label = if bad { label.color(t.err) } else { label };
        let button = egui::Button::new(label).fill(Color32::TRANSPARENT).stroke(egui::Stroke::NONE).min_size(Vec2::new(0.0, 34.0));
        let mut action = None;
        let mut open_recent: Option<std::path::PathBuf> = None;
        let r = egui::containers::menu::MenuButton::from_button(button).ui(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.add_enabled(self.session.can_undo(), egui::Button::new("Undo")).on_hover_text(format!("{}+Z", util::CMD)).clicked() {
                    action = Some(6);
                }
                if ui.add_enabled(self.session.can_redo(), egui::Button::new("Redo")).on_hover_text(format!("{}+Shift+Z", util::CMD)).clicked() {
                    action = Some(7);
                }
            });
            ui.separator();
            ui.weak("Changes save automatically.");
            if let Some(e) = &self.session.save_error {
                ui.colored_label(t.err, format!("Last save failed: {e}"));
            }
            ui.separator();
            if ui.button("New show").clicked() {
                action = Some(0);
            }
            if ui.button("Open…").clicked() {
                action = Some(1);
            }
            let recent: Vec<_> = paths::recent_projects().into_iter().filter(|p| *p != self.session.path).collect();
            ui.add_enabled_ui(!recent.is_empty(), |ui| {
                ui.menu_button("Open recent", |ui| {
                    for p in recent {
                        let name = p.file_stem().map(|s| s.to_string_lossy().replace("kickline_project", "My show")).unwrap_or_default();
                        if ui.button(name).on_hover_text(p.display().to_string()).clicked() {
                            open_recent = Some(p);
                        }
                    }
                });
            });
            if ui.button("Save as…").on_hover_text("Save a copy under a new name and keep working in the copy").clicked() {
                action = Some(2);
            }
            if ui.button(format!("Save now  {}+S", util::CMD)).clicked() {
                action = Some(3);
            }
            ui.separator();
            if ui.button("Setup guide…").clicked() {
                action = Some(4);
            }
            if ui.button("Show backups").on_hover_text("Kickline keeps the last 10 versions of each show, saved every few minutes").clicked() {
                action = Some(5);
            }
            ui.weak(self.session.path.display().to_string());
        })
        .0
        .on_hover_text(format!("{name}: {state}. Changes save automatically."));
        let mid = |back: f32| egui::pos2(r.rect.right() - back, r.rect.center().y);
        util::triangle(ui.painter(), mid(13.0), 9.0, util::Point::Down, t.weak);
        if !bad && self.session.dirty() {
            ui.painter().circle_filled(mid(29.0), 3.0, t.weak);
        } else if !bad {
            util::tick(ui.painter(), mid(29.0), 12.0, t.weak);
        }
        match action {
            Some(0) => {
                project::new_show(self);
                self.s.guide.open();
            }
            Some(1) => project::open_dialog(self),
            Some(2) => project::save_as_dialog(self),
            Some(3) => project::save_now(self),
            Some(4) => self.s.guide.open(),
            Some(6) => project::undo_step(self),
            Some(7) => project::redo_step(self),
            Some(5) => {
                let dir = paths::backups_dir(&self.session.path);
                let _ = std::fs::create_dir_all(&dir);
                paths::reveal(&dir);
            }
            _ => {}
        }
        if let Some(p) = open_recent {
            project::open_path(self, p);
        }
    }

}

/// The Master slider's length on the top bar, with room and without.
const SLIDER_W: (f32, f32) = (90.0, 40.0);

/// The state of the output, on the DMX button.
fn dmx_words(state: engine::OutputState) -> &'static str {
    use engine::OutputState::*;
    match state {
        Off => "DMX off",
        Idle => "DMX no lights",
        Live => "DMX live",
        Partial => "DMX failing",
        Dead => "DMX dead",
    }
}

/// A button on the top bar that is a picture, with words beside it when there is something to say.
fn top_icon(ui: &mut egui::Ui, words: Option<&str>, fill: Color32, paint: impl Fn(&egui::Painter, egui::Pos2)) -> egui::Response {
    let t = theme::current();
    let g = words.map(|w| ui.painter().layout_no_wrap(w.into(), theme::bold(t.text_size - 1.0), Color32::WHITE));
    let w = 44.0 + g.as_ref().map_or(0.0, |g| g.size().x + 4.0);
    let (rect, r) = ui.allocate_exact_size(Vec2::new(w, 34.0), Sense::click());
    ui.painter().rect_filled(rect, t.radius, if r.hovered() { theme::mix(fill, Color32::WHITE, 0.1) } else { fill });
    ui.painter().rect_stroke(rect, t.radius, theme::edge(), egui::StrokeKind::Inside);
    paint(ui.painter(), egui::pos2(rect.left() + 22.0, rect.center().y));
    if let Some(g) = g {
        ui.painter().galley(egui::pos2(rect.left() + 37.0, rect.center().y - g.size().y / 2.0), g, Color32::WHITE);
    }
    r
}

/// A light bulb, crossed out.
fn paint_dark_bulb(p: &egui::Painter, c: egui::Pos2, ink: Color32) {
    let line = egui::Stroke::new(1.8, ink);
    let at = |x: f32, y: f32| c + Vec2::new(x, y);
    let mut glass: Vec<egui::Pos2> = (0..=20).map(|k| {
        let a = (130.0 + 280.0 * k as f32 / 20.0).to_radians();
        at(a.cos() * 6.6, a.sin() * 6.6 - 3.0)
    }).collect();
    glass.insert(0, at(-3.0, 5.0));
    glass.push(at(3.0, 5.0));
    p.add(egui::Shape::closed_line(glass, line));
    p.line_segment([at(-2.5, 8.6), at(2.5, 8.6)], line);
    p.line_segment([at(-9.5, -9.5), at(9.5, 9.5)], egui::Stroke::new(2.0, ink));
}

/// The show's name on its button, cut to so many letters, with room after it
/// for the tick and the triangle, which are drawn.
fn show_label(name: &str, letters: usize, bad: bool) -> String {
    let short: String = if name.chars().count() > letters { name.chars().take(letters.saturating_sub(1)).chain(['…']).collect() } else { name.to_string() };
    if bad { format!("{short}: not saved      ") } else { format!("{short}         ") }
}

/// On Windows, ask for a picture whenever none has been drawn for a moment.
/// While a window is held by its title bar Windows runs a loop of its own, and
/// the timer the next picture waits for never comes: the preview stood still
/// until the mouse was let go. A request from another thread still arrives.
fn keep_drawing(ctx: egui::Context, drawn: Arc<std::sync::atomic::AtomicBool>) {
    if !cfg!(windows) {
        return;
    }
    let _ = std::thread::Builder::new().name("keep-drawing".into()).spawn(move || loop {
        std::thread::sleep(Duration::from_millis(50));
        if !drawn.swap(false, std::sync::atomic::Ordering::Relaxed) {
            ctx.request_repaint();
        }
    });
}

impl LumenApp {
    /// The window's pages, and what goes with them each time they are drawn.
    /// Gives back what there is to save once the engine is free.
    fn pages(&mut self, e: &mut Engine, ui: &mut egui::Ui, ctx: &egui::Context) -> project::Deferred {
        let mut v = View {
            e,
            s: self,
        };
        diagnostics::poll(&mut v);
        let mut saved = std::mem::take(&mut v.music_saved);
        audio_panel::keep_settings(v.e, &mut saved, ctx.input(|i| i.pointer.any_down()));
        v.music_saved = saved;
        audio_panel::mind_the_source(&mut v);
        // Show mode: all night, keep output and Auto on and keep looking for the music.
        if v.show_kept.elapsed() >= Duration::from_secs(2) {
            v.show_kept = std::time::Instant::now();
            if v.e.keep_show_going() && v.wanted.is_none() {
                v.wanted = audio_panel::Wanted::from_last_time();
            }
        }
        let deferred = project::tick(&mut v, ctx);
        if let Some(at) = v.export_after {
            let up = log::uptime();
            if up > at - 3.0 && !v.export_probe_started && !v.diag.running() {
                diagnostics::run_probe(&mut v);
                v.export_probe_started = true;
            } else if up > at && v.export_probe_started && !v.diag.running() {
                match diagnostics::export(&mut v) {
                    Ok(p) => println!("report: {}", p.display()),
                    Err(e) => eprintln!("export failed: {e}"),
                }
                v.export_after = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }

        // rekordbox and the controllers are read by the engine itself (they keep
        // working when this window isn't being drawn).
        backdrop::sync(&mut v, ctx);
        v.route_windows();
        // (Asked for again by the panel that waits for it, if that is still open.)
        v.e.comp.controls.catch = false;
        fx_library_ui::watch_page(&mut v);
        heads_ui::watch_page(&mut v);
        files_dropped(&mut v, ctx);
        maker_ui::keep_up(&mut v);
        // Poll for nodes while output is on or the patch is open.
        let patching = v.mode == Mode::Setup && matches!(v.page, Page::Output | Page::Diagnostics);
        v.s.nodes.set_active(v.e.hand.sending() || patching || v.s.guide.wants_nodes());
        if !ctx.egui_wants_keyboard_input() {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                v.s.play.inspect = None;
                if matches!(v.s.mode, Mode::Watch | Mode::Perform) {
                    v.s.mode = Mode::Play;
                }
            }
            if ctx.input(|i| i.key_pressed(egui::Key::P) && !i.modifiers.command) {
                v.s.mode = if v.s.mode == Mode::Perform { Mode::Play } else { Mode::Perform };
            }
            if ctx.input(|i| i.key_pressed(egui::Key::W) && !i.modifiers.command) {
                v.s.mode = if v.s.mode == Mode::Watch { Mode::Play } else { Mode::Watch };
            }
            if ctx.input(|i| i.key_pressed(egui::Key::B) && !i.modifiers.command) {
                v.e.hand.set_blackout(!v.e.hand.blackout());
            }
            if ctx.input(|i| i.key_pressed(egui::Key::A) && !i.modifiers.command) {
                auto::toggle_auto(&mut v);
            }
            if ctx.input(|i| i.key_pressed(egui::Key::G) && !i.modifiers.command) {
                v.e.next_cue();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::H) && !i.modifiers.command) {
                v.e.set_hold(!v.e.comp.director_rt.hold);
            }
            // While recording, 1 to 5 mark which part of the song is playing.
            if v.e.recorder.is_some() || v.e.set_rec.is_some() {
                use egui::Key::*;
                for (i, k) in [Num0, Num1, Num2, Num3, Num4, Num5].into_iter().enumerate() {
                    // (A fresh press only: a held key repeating must not fight another key.)
                    if ctx.input(|inp| fresh_press(&inp.events, k)) {
                        v.e.mark_section(i as u8);
                        v.s.marked = Some((i as u8, std::time::Instant::now()));
                    }
                }
            }
        }
        let bar = egui::Frame::new().fill(theme::current().panel).inner_margin(egui::Margin::symmetric(PAGE_MARGIN, 0));
        // (Minimised, or opened at a size nothing fits in: the pages wait until there is room for them.)
        let room = layout::has_room(ui.available_size());
        if room {
            egui::Panel::top("top").frame(bar).show(ui, |ui| v.top_bar(ui));
        }
        ui.scope(|_| mishap::asked_for(&v));
        match v.mode {
            _ if !room => {}
            Mode::Watch => {
                egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::current().bg).inner_margin(egui::Margin::same(12))).show(ui, |ui| watch_page(&mut v, ui));
            }
            Mode::Play if v.s.parts.is_some() => {
                let m = egui::Margin { left: PAGE_MARGIN, right: PAGE_MARGIN, top: 10, bottom: 10 };
                egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::current().bg).inner_margin(m)).show(ui, |ui| parts_ui::ui(&mut v, ui));
            }
            Mode::Play if v.s.maker.is_some() => {
                egui::CentralPanel::default().show(ui, |ui| maker_ui::ui(&mut v, ui));
            }
            Mode::Perform => {
                egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::current().bg).inner_margin(egui::Margin { left: PAGE_MARGIN, right: PAGE_MARGIN, top: 10, bottom: 16 })).show(ui, |ui| play::perform_page(&mut v, ui));
            }
            Mode::Play => {
                // (The same margin all round, as the page was drawn.)
                let edge = |top: i8, right: i8, bottom: i8| egui::Frame::new().fill(theme::current().bg).inner_margin(egui::Margin { left: PAGE_MARGIN, right, top, bottom });
                egui::Panel::top("play_head").frame(edge(0, PAGE_MARGIN, 0)).show_separator_line(false).show(ui, |ui| {
                    play::track_row(&mut v, ui);
                    wave::strip(&mut v, ui);
                });
                // Drag the edge to make Auto's column wider or the stage wider.
                // (With Auto off there is no column, only the settings of what you click.
                // A new name for the column's width: the old one was pushed wide by what was in it.)
                let column = v.s.play.inspect.is_some() || play::has_column(v.e.comp.director.on);
                if column {
                    let w = v.s.layout.width("auto_column", 332.0);
                    let frame = egui::Frame::new().fill(theme::current().bg).inner_margin(egui::Margin { left: 0, right: PAGE_MARGIN, top: 2, bottom: PAGE_MARGIN });
                    let r = egui::Panel::right("auto_column").frame(frame).default_size(w).min_size(326.0).max_size(900.0).resizable(true).show_separator_line(false).show(ui, |ui| v.play_side(ui));
                    v.s.layout.seen("auto_column", r.response.rect.width());
                }
                egui::CentralPanel::default().frame(edge(2, if column { 12 } else { PAGE_MARGIN }, PAGE_MARGIN)).show(ui, |ui| play::page(&mut v, ui));
            }
            Mode::Setup => {
                if !v.s.page.listed() {
                    let m = egui::Margin { left: PAGE_MARGIN, right: PAGE_MARGIN, top: 10, bottom: 10 };
                    egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::current().bg).inner_margin(m)).show(ui, |ui| v.setup_page(ui));
                } else {
                let w = v.s.layout.width("nav", 200.0);
                let r = egui::Panel::left("nav").default_size(w).min_size(150.0).max_size(360.0).resizable(true).show(ui, |ui| {
                    let room = (ui.available_height() - if chrome::own() { 88.0 } else { 62.0 }).max(100.0);
                    egui::ScrollArea::vertical().max_height(room).show(ui, |ui| v.setup_nav(ui));
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                        ui.add_space(8.0);
                        let mut i = theme::index();
                        egui::ComboBox::from_id_salt("theme").selected_text(theme::PRESETS[i].name).show_ui(ui, |ui| {
                            for (k, th) in theme::PRESETS.iter().enumerate() {
                                ui.selectable_value(&mut i, k, th.name).on_hover_text(th.note);
                            }
                        });
                        if i != theme::index() {
                            theme::choose(ui.ctx(), i);
                        }
                        ui.weak("Theme");
                        if chrome::own() {
                            // (It was in the window's title.)
                            ui.add_space(4.0);
                            let t = theme::current();
                            let build = BUILD.split(' ').next().unwrap_or(BUILD);
                            ui.label(egui::RichText::new(format!("{} · build {build}", env!("CARGO_PKG_VERSION"))).color(t.weak).size(t.text_size - 2.0)).on_hover_text(version_and_build());
                        }
                    });
                });
                v.s.layout.seen("nav", r.response.rect.width());
                egui::CentralPanel::default().show(ui, |ui| v.setup_page(ui));
                }
            }
        }
        v.s.layout.save_when_idle(ctx);
        v.s.nudge.watch(ctx);
        chrome::edges(ui);
        if room {
            guide::ui(&mut v, ctx);
            // (The short notes have one place, and a mark is there for two seconds only.)
            if !mark_note(&v, ctx) {
                opened_note(&mut v, ctx);
                settings::note(&mut v, ctx);
                mishap::note(&mut v, ctx);
            }
            updates_ui::whats_new(&mut v, ctx);
        }
        updates_ui::watch(&mut v, ctx);
        v.route_windows();
        deferred
    }
}

impl eframe::App for LumenApp {
    /// Called by eframe every 30 seconds and on quitting, along with its own
    /// saving of the window and what egui remembers.
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        layout::remember(storage, self.mode, self.page);
        self.window_kept = layout::keep_window(storage, self.window_kept.take());
        if let Ok(e) = self.engine.lock() {
            layout::remember_full(storage, e.heard_full_level());
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let dt = ctx.input(|i| i.unstable_dt).clamp(0.001, 0.25);
        let engine = self.engine.clone();
        let Ok(mut guard) = engine.lock() else {
            log::error("app", "engine lock poisoned");
            return;
        };
        guard.metrics.frame(dt * 1000.0);
        self.drawn.store(true, std::sync::atomic::Ordering::Relaxed);
        // (The lights wait while the window has the engine: if it is ever long, say on what.)
        let since = std::time::Instant::now();
        let showing = format!("{:?} / {:?}", self.mode, self.page);
        log::showing(&showing);
        let now = std::time::Instant::now();
        // (A fault in a page must not end the night: the lights are drawn by the
        // engine's own thread, and go on as long as the program does.)
        let deferred = if self.mishaps.plain(now) {
            mishap::plain_page(&mut View { e: &mut guard, s: self }, ui);
            None
        } else {
            let drawn = log::carry_on(|| self.pages(&mut guard, ui, &ctx));
            if drawn.is_none() {
                mishap::back_to_live(&mut View { e: &mut guard, s: self }, now);
            }
            drawn
        };
        let held = since.elapsed().as_secs_f64();
        if held > guard.window_held.0 {
            guard.window_held = (held, showing);
        }
        drop(guard);
        // Comparing and saving the show happens with the engine free.
        if let Some(d) = deferred {
            let _ = log::carry_on(|| project::finish(&mut self.session, d));
        }
        // The preview only needs ~30 fps; DMX timing is the engine thread's job.
        ctx.request_repaint_after(Duration::from_millis(30));
    }

    fn on_exit(&mut self) {
        let engine = self.engine.clone();
        // A set being recorded is saved properly on the way out.
        if let Ok(mut e) = engine.lock() {
            let _ = e.stop_set_recording();
        }
        if let Ok(mut e) = engine.lock() {
            let mut v = View { e: &mut e, s: self };
            project::save_now(&mut v);
        }
        if let Ok(mut e) = self.engine.lock() {
            e.shutdown = true;
            e.wake.notify();
        }
        self.audio_input = None;
        if let Some(h) = self.engine_thread.take() {
            let _ = h.join();
        }
        updates_ui::leave(self);
        log::on_disk::close();
    }
}

/// For a few seconds after launch: which show was reopened. (The other recent
/// ones are under the show's name. They were in a card here once, over the
/// top right of every page.)
fn opened_note(v: &mut View, ctx: &egui::Context) {
    let Some(until) = v.s.session.opened_note_until else { return };
    if std::time::Instant::now() > until || v.s.guide.is_open {
        v.s.session.opened_note_until = None;
        return;
    }
    let t = theme::current();
    util::bottom_note(ctx, "opened_note", |ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
        util::tick(ui.painter(), r.center(), 12.0, t.ok);
        ui.label(egui::RichText::new(format!("Opened {}", v.s.session.name())).font(theme::bold(t.text_size)));
    });
}

/// While recording, for a moment: which part a key has marked. (The part that
/// Kickline hears stays as it was, on the page and for the lights.)
fn mark_note(v: &View, ctx: &egui::Context) -> bool {
    let Some((mark, _)) = v.s.marked.filter(|(_, at)| at.elapsed() < Duration::from_secs(2)) else { return false };
    let t = theme::current();
    let part = lumen_core::recording::section_for_mark(mark);
    util::bottom_note(ctx, "mark_note", |ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 4.0, part.map_or(t.weak, stage::section_color));
        ui.label(egui::RichText::new(part.map_or("Mark cleared".into(), |p| format!("Marked {}", p.name()))).font(theme::bold(t.text_size)));
    });
    true
}

fn main() -> eframe::Result {
    log::install_panic_hook();
    // (Before the window: GitHub's Windows machine, which checks that a crash
    // report names its lines, may have nothing to draw one with.)
    if std::env::args().any(|a| a == "--test-crash-now") {
        panic!("test crash requested with --test-crash-now");
    }
    // (Before anything is read or written: the other one has the same files.)
    let Some(_open) = only_one::or_show_the_other() else { return Ok(()) };
    log::info("app", format!("Kickline {} starting on {}/{}", version_and_build(), std::env::consts::OS, std::env::consts::ARCH));
    // (From here on: that is its first line anyway.)
    log::on_disk::start(paths::logs_dir(), format!("Kickline {}, {} {}", version_and_build(), std::env::consts::OS, std::env::consts::ARCH));
    priority::before_other_programs();
    let crashes = log::previous_crashes();
    if !crashes.is_empty() {
        log::warn(
            "app",
            format!(
                "{} crash report(s) from earlier sessions — see Diagnostics",
                crashes.len()
            ),
        );
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    layout::mend_saved_file(&layout::saved_file());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            // (Smaller than this the pages have no room for their buttons.)
            .with_min_inner_size([if chrome::own() { 1060.0 + chrome::BUTTONS_W } else { 1060.0 }, 660.0])
            .with_decorations(!chrome::own())
            // (The build in the title: two installers of one version look the same otherwise.)
            .with_title(format!("Kickline {}", version_and_build())),
        // The window's size and place, panel widths, open sections: all back next launch.
        persistence_path: Some(layout::saved_file()),
        ..Default::default()
    };
    let ended = eframe::run_native(
        "Kickline",
        options,
        Box::new(move |cc| {
            let gpu = cc
                .wgpu_render_state
                .as_ref()
                .map(|rs| {
                    let i = rs.adapter.get_info();
                    format!(
                        "{} — {:?} ({:?}), driver {} {}",
                        i.name, i.backend, i.device_type, i.driver, i.driver_info
                    )
                })
                .unwrap_or_default();
            log::info("app", format!("graphics: {gpu}"));
            theme::install_fonts(&cc.egui_ctx);
            if let Some(i) = args.iter().find_map(|a| a.strip_prefix("--theme=")).and_then(|s| s.parse().ok()) {
                theme::set(&cc.egui_ctx, i);
            } else {
                theme::set(&cc.egui_ctx, theme::saved().unwrap_or(0));
            }
            let mut app = LumenApp::new(gpu);
            keep_drawing(cc.egui_ctx.clone(), app.drawn.clone());
            if let Some(s) = cc.storage {
                (app.mode, app.page) = layout::recall(s);
                app.window_kept = s.get_string(layout::WINDOW_KEY);
                if let (Some(level), Ok(mut e)) = (layout::recall_full(s), app.engine.lock()) {
                    e.remember_heard_full(level);
                }
            }
            apply_args(&mut app, &args);
            Ok(Box::new(app))
        }),
    );
    if let Err(e) = &ended {
        log::error("app", format!("the window couldn't be opened: {e}"));
    }
    // (Closed in `on_exit` already, if there was a window.)
    log::on_disk::close();
    ended
}

/// Handy for testing: --open=advanced,fixtures,dmx,audio,diagnostics  --audio=demo  --audio=file:song.mp3@60  --decks=<what Mixxx's add-on said beside that>  --dmx-out
/// --target=IP  --select=N  --link  --export-report-after=SECS  --test-crash  --test-mishap=TIMES  --example-heads
fn apply_args(app: &mut LumenApp, args: &[String]) {
    let engine = app.engine.clone();
    let mut guard = engine.lock().expect("engine");
    let mut v = View {
        e: &mut guard,
        s: app,
    };
    for arg in args {
        if let Some(list) = arg.strip_prefix("--open=") {
            for w in list.split(',') {
                match w {
                    "advanced" => v.windows.advanced_output = true,
                    "fixtures" => v.windows.fixture_editor = true,
                    "dmx" => v.windows.dmx_monitor = true,
                    "audio" => v.windows.audio = true,
                    "diagnostics" => v.windows.diagnostics = true,
                    _ => {}
                }
            }
        } else if arg == "--dmx-out" {
            v.e.hand.send(true);
        } else if arg == "--link" {
            v.e.sync.link_enabled = true;
        } else if let Some(ip) = arg.strip_prefix("--target=") {
            for l in &mut v.e.output.lumiverses {
                l.target = ip.to_string();
            }
        } else if let Some(q) = arg.strip_prefix("--library=") {
            v.s.windows.fixture_editor = true;
            v.s.fe.browsing = true;
            v.s.fe.query = q.to_string();
            if let Some(&i) = v.s.fe.library().search(q, 1).first() {
                v.s.fe.select_entry(i);
            }
        } else if arg == "--audio=demo" {
            v.start_demo_audio();
        } else if let Some(file) = arg.strip_prefix("--audio=file:") {
            v.start_file_audio(file);
        } else if let Some(i) = arg.strip_prefix("--select=") {
            v.s.ao.selected = i.parse().ok();
            if let Some(f) = v.s.ao.selected.and_then(|i| v.e.output.fixtures.get(i)) {
                v.s.ao.lumiverse = f.lumiverse;
            }
        } else if let Some(s) = arg.strip_prefix("--export-report-after=") {
            v.s.export_after = s.parse().ok();
        } else if arg == "--example-face" {
            project::new_show_from(&mut v, "Face stage", example_stages::face_show());
        } else if arg == "--example-dragon" {
            project::new_show_from(&mut v, "Dragon stage", example_stages::dragon_show());
        } else if arg == "--example-stage" {
            project::new_show_from(&mut v, "DJ stage", stage::example_show());
        } else if arg == "--watch" {
            v.s.mode = Mode::Watch;
        } else if arg == "--no-auto" {
            v.e.comp.director.on = false;
        } else if arg == "--perform" {
            v.s.mode = Mode::Perform;
        } else if arg == "--hold" {
            // (These four are for pictures of the Live page's states.)
            v.e.comp.director_rt.hold = true;
        } else if let Some(id) = arg.strip_prefix("--try=") {
            v.e.comp.director_rt.preview = Some(id.to_string());
        } else if let Some(id) = arg.strip_prefix("--scene=") {
            if let Some(l) = lumen_core::playbook::find(id) {
                perform::look_into_layers(&mut v.e.comp, l);
            }
        } else if let Some(name) = arg.strip_prefix("--removed=") {
            v.e.switched_off = Some((String::new(), name.to_string(), 0.0));
        } else if arg == "--scenes" {
            v.s.play.tray = true;
        } else if arg == "--with-my-layers" {
            v.e.comp.director.mix = lumen_core::director::AutoMix::Layered;
        } else if let Some(p) = arg.strip_prefix("--page=") {
            v.s.mode = Mode::Setup;
            v.s.page = match p {
"stage" => Page::Stage,
"controllers" => Page::Controllers,
                "auto" => Page::Auto,
                "looks" => Page::Looks,
                "library" => Page::Library,
                "effects" => Page::Effects,
                "music" => Page::Music,
                "dmx" => Page::Dmx,
                "diagnostics" => Page::Diagnostics,
                "updates" => Page::Updates,
                _ => Page::Output,
            };
        } else if let Some(x) = arg.strip_prefix("--inspect=") {
            let nums: Vec<usize> = x.split([':', ',']).filter_map(|n| n.parse().ok()).collect();
            v.s.play.inspect = match (x.split(':').next(), nums.as_slice()) {
                (Some("layer"), [l]) => Some(clips::Inspect::Layer(*l)),
                (Some("clip"), [l, c]) => Some(clips::Inspect::Clip(*l, *c)),
                (Some("browse"), [l, c]) => {
                    v.s.play.browsing = true;
                    Some(clips::Inspect::Clip(*l, *c))
                }
                (Some("palette"), _) => Some(clips::Inspect::Palette),
                _ => None,
            };
        } else if arg == "--parts" {
            parts_ui::open_library(&mut v);
        } else if arg == "--maker" {
            maker_ui::open(&mut v, None);
        } else if let Some(id) = arg.strip_prefix("--effect=") {
            fx_library_ui::open(&mut v, Some(id.to_string()));
        } else if let Some(n) = arg.strip_prefix("--category=") {
            v.s.play.category = n.parse().unwrap_or(0);
        } else if arg == "--controller" {
            let mut cs = lumen_fixtures::ControllerSetup::new(0, 0);
            cs.leds = vec![512, 512, 512, 180, 120, 0, 0, 0];
            v.s.ao.controller = Some(cs);
        } else if let Some(ids) = arg.strip_prefix("--fx-on=") {
            v.e.comp.director.library_effects = ids.split(',').map(str::to_string).collect();
        } else if let Some(part) = arg.strip_prefix("--looks-off=") {
            let looks = lumen_core::playbook::LOOKS.iter().filter(|l| l.section.name() == part);
            v.e.comp.director.off_looks = looks.map(|l| l.id.to_string()).collect();
        } else if let Some(part) = arg.strip_prefix("--looks-part=") {
            // (For pictures of the Looks page: open on this part, or on Between tracks.)
            v.s.looks.between = part == "between";
            v.s.looks.part = lumen_core::Section::ALL.iter().position(|s| s.name() == part);
        } else if let Some(id) = arg.strip_prefix("--look=") {
            v.s.looks.selected = Some(id.to_string());
            v.s.looks.calm_selected = Some(id.to_string());
        } else if arg == "--looks-show=stage" {
            v.s.looks.show = looks::Show::Stage;
        } else if let Some(id) = arg.strip_prefix("--edit-look=") {
            stage_look_ui::start_editing(&mut v, id);
            if let Some(ed) = &mut v.s.looks.editing {
                ed.group = ed.look.pieces.first().map(|p| p.group.clone());
            }
        } else if arg == "--looks-show=on" {
            v.s.looks.show = looks::Show::On;
        } else if let Some(ids) = arg.strip_prefix("--calm=") {
            v.e.comp.director.calm_looks = ids.split(',').map(str::to_string).collect();
        } else if let Some(ids) = arg.strip_prefix("--stars=") {
            v.e.comp.director.fav_looks = ids.split(',').map(str::to_string).collect();
        } else if arg == "--auto" {
            v.e.comp.director.on = true;
        } else if let Some(p) = arg.strip_prefix("--backdrop=") {
            v.e.output.backdrop = Some(lumen_fixtures::Backdrop::new(p));
        } else if arg == "--straighten" {
            v.s.backdrop.editing = true;
        } else if arg == "--whats-new" {
            v.s.updates_page.show_news();
        } else if arg == "--blackout" {
            v.e.hand.set_blackout(true);
        } else if arg == "--example-heads" {
            heads::put_examples(&mut v.e.output);
        } else if arg == "--test-crash" {
            panic!("test crash requested with --test-crash");
        } else if let Some(n) = arg.strip_prefix("--test-mishap=") {
            v.s.mishaps.test = n.parse().unwrap_or(1);
        }
    }
}

/// Files dropped on the window: effects and fixtures go in their folders.
fn files_dropped(v: &mut View, ctx: &egui::Context) {
    for f in ctx.input(|i| i.raw.dropped_files.clone()).iter().map(|f| f.path().to_path_buf()) {
        let ending = f.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        if ending == "kickfx" {
            v.s.fx.ask(fx_library::Ask::Import(f));
            fx_library_ui::open(v, None);
        } else if ending == "qxf" {
            v.s.fe.import_dropped(&f);
            v.s.mode = Mode::Setup;
            v.s.page = Page::Library;
        }
    }
}

/// Watch: the lights as big as the window allows, with one quiet line of what's going on.
fn watch_page(v: &mut View, ui: &mut egui::Ui) {
    let t = theme::current();
    let line_h = t.text_size + 10.0;
    let avail = ui.available_size() - Vec2::new(0.0, line_h);
    ui.vertical_centered(|ui| {
        stage::paint_lights(ui, v, avail, &|_| None);
    });
    ui.horizontal(|ui| {
        let sec = v.e.comp.sections.current();
        crate::util::dot(ui, stage::section_color(sec));
        ui.label(egui::RichText::new(sec.name()).color(t.weak));
        ui.label(egui::RichText::new(format!("{:.1} BPM", v.e.comp.bpm)).color(t.weak));
        util::beat_dots(ui, &v.e.comp);
        if v.e.comp.director.on {
            let look = looks::live(&v.e.comp).map_or("waiting".to_string(), |l| l.1);
            ui.label(egui::RichText::new(format!("Auto · {look}")).color(t.weak));
        }
        if v.e.hand.blackout() {
            ui.colored_label(t.err, "BLACKOUT");
        } else if !v.e.hand.sending() {
            ui.colored_label(t.warn, "DMX off: only this screen shows the lights");
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new("W or Esc to go back").color(t.weak).size(t.text_size - 2.0));
        });
    });
}

/// Whether `key` was put down just now (not the keyboard repeating a held key).
fn fresh_press(events: &[egui::Event], key: egui::Key) -> bool {
    events.iter().any(|e| matches!(e, egui::Event::Key { key: k, pressed: true, repeat: false, .. } if *k == key))
}

#[cfg(test)]
mod key_tests {
    use super::egui::{Event, Key, Modifiers};
    use super::table::{Kickline, Table};
    use super::{fresh_press, Duration, Mode};

    /// From the audit: "I pressed 3. The recorder stored mark 3, meaning
    /// Build-up", and nothing said so. "Press 3 then 0 during a Drop. The two
    /// confirmations appear without moving the top bar or changing playback."
    #[test]
    fn a_mark_put_while_recording_is_confirmed_for_a_moment() {
        for mode in [Mode::Play, Mode::Watch, Mode::Perform] {
            let mut k = Kickline::with_the_face();
            k.app.mode = mode;
            k.press(Key::Num3);
            assert!(!k.sees("Marked"), "{mode:?}: nothing is being recorded");
            k.engine().start_set_recording(super::paths::projects_dir().join(format!("marks {mode:?}.json.gz"))).unwrap();
            // (All but the time recorded, and the place at the foot where short notes come and go.)
            let still = |k: &mut Kickline| k.words().into_iter().filter(|w| !w.0.contains(':') && w.1.bottom() < 580.0).collect::<Vec<_>>();
            let before = still(&mut k);
            for (key, says, not) in [(Key::Num3, "Marked Build-up", "Mark cleared"), (Key::Num5, "Marked Drop", "Build-up marked"), (Key::Num0, "Mark cleared", "Marked")] {
                k.press(key);
                assert!(k.sees(says) && !k.sees(not), "{mode:?}: {says}");
                let after = still(&mut k);
                let moved: Vec<_> = before.iter().filter(|w| !after.contains(w)).chain(after.iter().filter(|w| !before.contains(w))).collect();
                assert!(moved.is_empty(), "{mode:?}: nothing else moves, but {moved:?}");
            }
            k.app.marked.as_mut().unwrap().1 -= Duration::from_secs(3);
            assert!(!k.sees("Mark cleared"), "and then it goes");
            let _ = k.engine().stop_set_recording();
        }
    }

    fn key(key: Key, pressed: bool, repeat: bool) -> Event {
        Event::Key { key, physical_key: None, pressed, repeat, modifiers: Modifiers::NONE }
    }

    /// From a recorded set: with two marking keys down the mark flipped ten
    /// times a second. Only putting a key down marks; holding it doesn't.
    #[test]
    fn a_held_key_repeating_is_not_a_fresh_press() {
        assert!(fresh_press(&[key(Key::Num3, true, false)], Key::Num3));
        assert!(!fresh_press(&[key(Key::Num3, true, true)], Key::Num3), "the keyboard repeating a held key");
        assert!(!fresh_press(&[key(Key::Num3, false, false)], Key::Num3), "letting go");
        assert!(!fresh_press(&[key(Key::Num2, true, false)], Key::Num3), "another key");
    }
}
