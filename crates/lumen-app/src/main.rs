// On Windows, no black console window behind the app (kept in debug builds, for their messages).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod advanced_output;
mod ahead;
mod ask;
mod auto;
mod backdrop;
mod audio_panel;
#[cfg(test)]
mod clicks;
mod clip_grid;
mod clips;
mod cards;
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
mod fx_bits;
mod fx_library;
mod fx_library_ui;
mod maker_ui;
mod guide;
mod heads;
mod heads_ui;
mod link;
mod keys;
mod layout;
mod library;
mod listen;
mod log;
mod metrics;
mod midi_ports;
mod looks;
mod lumiverse_ui;
mod my_parts;
mod names;
mod node_status;
mod only_one;
mod paths;
mod places;
mod perform;
mod priority;
mod parts_ui;
mod play;
mod project;
mod mishap;
mod mixxx;
mod rekordbox;
#[cfg(test)]
mod old_shows_tests;
#[cfg(test)]
mod rings;
mod rules_ui;
mod stage;
mod stage_look_ui;
#[cfg(test)]
mod table;
mod theme;
mod tiles;
mod modifiers_ui;
mod monitor;
mod record_ui;
mod saved_by;
mod set_recording;
mod settings;
mod settings_note;
mod show;
mod shown;
mod shows;
#[cfg(test)]
mod detect_study;
mod topbar;
mod tips;
mod trace;
mod under;
mod updates;
mod updates_ui;
mod util;
mod version;
mod wave;
mod widgets;

use eframe::egui::{self, Color32, Sense, Vec2};
use engine::Engine;
use std::ops::{Deref, DerefMut};
use places::{Example, Go, Mode, Nav, Page, PAGE_MARGIN};
use std::sync::{Arc, Mutex};
use version::{version_and_build, BUILD};
use std::time::Duration;


/// UI-side state. The engine (composition, output, audio analysis, DMX)
/// lives in `engine` and runs on its own thread.
pub struct LumenApp {
    pub engine: Arc<Mutex<Engine>>,
    /// The window has drawn itself since `keep_drawing` last looked.
    drawn: Arc<std::sync::atomic::AtomicBool>,
    engine_thread: Option<std::thread::JoinHandle<()>>,
    /// Where the music comes from, as the Music page has it.
    pub sound: audio_panel::State,
    pub diag: diagnostics::State,
    export_after: Option<f64>,
    /// When show mode last saw to the output, Auto and the music source.
    show_kept: std::time::Instant,
    /// The window's size and place as last saved while it could be used.
    window_kept: Option<String>,
    export_probe_started: bool,
    pub ao: advanced_output::State,
    pub fe: fixture_editor::State,
    pub dmx_view: dmx_monitor::State,
    /// Art-Net nodes heard on the network (polled in the background).
    pub nodes: lumen_output::NodeWatcher,
    /// The open show: file, undo history, autosave.
    pub session: project::Session,
    pub guide: guide::Guide,
    /// Where in Kickline one is, and where a page wants to go.
    pub nav: Nav,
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
    pub maker: maker_ui::State,
    /// A track's parts being put right.
    pub parts: Option<parts_ui::State>,
    pub stage: stage::State,
    pub looks: looks::State,
    /// The Moving heads page, and the moves on Looks.
    pub heads: heads_ui::State,
    pub backdrop: backdrop::State,
    pub control: Arc<Mutex<control::Io>>,
    /// Where the last set recording was saved (or why it wasn't).
    pub last_set: record_ui::Last,
    /// The last minute of music, for the strip on Play.
    pub wave: wave::History,
    /// Faults in the pages, and what is shown after one.
    pub mishaps: mishap::Mishaps,
    /// That settings can't be saved.
    pub settings_note: settings_note::Note,
    /// The part last marked while recording, and when that was.
    marked: Option<(u8, std::time::Instant)>,
    /// What a key has just done, where nothing on the page may show it.
    said: keys::Said,
    /// What waits for a yes, because it takes the lights down.
    asking: Option<ask::Ask>,
    /// New versions of Kickline.
    pub updates: updates_ui::State,
}

/// The whole window: the locked engine (`app.e`) plus UI state
/// (reachable directly, e.g. `v.nav`). Only the window itself has it; a page is
/// given what it needs (`rings` sees to that).
pub struct View<'a> {
    pub e: &'a mut Engine,
    pub s: &'a mut LumenApp,
}

impl View<'_> {
    /// Do what a page asked for.
    fn open(&mut self, to: Go) {
        let nav = &mut self.s.nav;
        let here = (nav.mode, nav.page);
        match to {
            Go::To(page) => nav.setup(page),
            Go::Effects(effect) => {
                nav.setup(Page::Effects);
                self.s.fx_page.look_at(effect);
            }
            Go::Maker(slot) => {
                self.s.maker.start(slot);
                nav.mode = Mode::Play;
            }
            Go::Change { effect, copy } => {
                self.s.maker.change(&effect, copy, &self.e.comp.director.library_effects);
                nav.mode = Mode::Play;
            }
            Go::Parts => {
                self.s.parts = Some(parts_ui::State::of_library(here));
                nav.mode = Mode::Play;
            }
            Go::PartsNow => {
                if let Some(p) = parts_ui::State::of_playing(self.e, here) {
                    self.s.parts = Some(p);
                    nav.mode = Mode::Play;
                }
            }
            Go::Example(which) => shows::example(self, which),
        }
    }

    fn diagnosed(&mut self) -> (&mut diagnostics::State, diagnostics::Around<'_>) {
        let s = &mut *self.s;
        (&mut s.diag, diagnostics::Around { engine: self.e, sound: &mut s.sound, nodes: &s.nodes, fx: &s.fx, session: &s.session, rekordbox: &s.rekordbox, last_set: &mut s.last_set })
    }

    fn go_where_asked(&mut self) {
        if let Some(to) = self.s.nav.taken() {
            self.open(to);
        }
    }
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
        let project::Startup { path, show, first_run, caution } = project::startup();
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
        let mut session = project::Session::new(path, first_run);
        if let Some(c) = caution {
            session.caution(c);
        }
        LumenApp {
            engine_thread,
            diag: diagnostics::State::new(gpu),
            sound: audio_panel::State::beginning(music_saved),
            ..LumenApp::over(engine, session, guide::Guide::starting(first_run), Behind { nodes: lumen_output::NodeWatcher::start(), rekordbox: rekordbox_status, control: control_io, fx, updates })
        }
    }

    /// The window over an engine, with nothing going on behind it.
    fn over(engine: Arc<Mutex<Engine>>, session: project::Session, guide: guide::Guide, behind: Behind) -> Self {
        LumenApp {
            engine,
            drawn: Default::default(),
            engine_thread: None,
            sound: Default::default(),
            diag: diagnostics::State::new(String::new()),
            export_after: None,
            show_kept: std::time::Instant::now(),
            window_kept: None,
            export_probe_started: false,
            ao: Default::default(),
            fe: Default::default(),
            dmx_view: Default::default(),
            nodes: behind.nodes,
            session,
            guide,
            nav: Default::default(),
            layout: layout::Layout::load(),
            nudge: Default::default(),
            rekordbox: behind.rekordbox,
            play: Default::default(),
            fx: behind.fx,
            fx_page: Default::default(),
            maker: Default::default(),
            mishaps: Default::default(),
            settings_note: Default::default(),
            marked: None,
            said: None,
            asking: None,
            parts: None,
            stage: Default::default(),
            looks: Default::default(),
            heads: Default::default(),
            backdrop: Default::default(),
            control: behind.control,
            last_set: None,
            wave: Default::default(),
            updates: updates_ui::State::new(behind.updates),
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
            let here = match (self.s.nav.mode, self.s.nav.page) {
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
                let b = egui::Button::new(egui::RichText::new(name).font(theme::bold(t.text_size - 0.5)).color(if sel { theme::on().1 } else { t.weak }))
                    .fill(if sel { theme::on().0 } else { Color32::TRANSPARENT })
                    .stroke(egui::Stroke::NONE)
                    .min_size(Vec2::new(if i == 0 { 77.0 } else { 58.0 }, 36.0));
                // (New effects, or a new version: a dot by the word, and how many when it is pointed at.)
                let new = match i {
                    3 if new_effects > 0 => Some(format!("{new_effects} new in the library: get them, no app update needed")),
                    4 if updates_ui::waits(&self.s.updates) => Some("There is a new version of Kickline, under Updates".into()),
                    _ => None,
                };
                let r = ui.add(b);
                if new.is_some() {
                    ui.painter().circle_filled(r.rect.right_top() + Vec2::new(-5.0, 10.0), 3.0, t.accent);
                }
                if r.on_hover_text(new.as_deref().unwrap_or(tip)).clicked() {
                    match i {
                        0 => self.s.nav.mode = Mode::Play,
                        1 => (self.s.nav.mode, self.s.nav.page) = (Mode::Setup, Page::Stage),
                        2 => (self.s.nav.mode, self.s.nav.page) = (Mode::Setup, Page::Looks),
                        3 => (self.s.nav.mode, self.s.nav.page) = (Mode::Setup, Page::Effects),
                        _ => {
                            // (Back to the page Setup was last on, if it was one of its own.)
                            if !self.s.nav.page.listed() {
                                self.s.nav.page = Page::Output;
                            }
                            self.s.nav.mode = Mode::Setup;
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
                ui.add_space(10.0);
                // Record set, always in reach.
                let rec = self.e.set_rec.as_ref().map(|r| r.seconds());
                let time = rec.map(|secs| format!("{:.0}:{:02.0}", (secs / 60.0).floor(), secs % 60.0));
                let tip = if rec.is_some() { "Stop recording (saved on the Desktop). While recording, keys 1-5 mark the part: 1 Groove, 2 Melodic, 3 Build-up, 4 Pause, 5 Drop, 0 none." } else { "Record the set: what Kickline heard and what the lights did, saved on the Desktop when you stop." };
                if top_icon(ui, time.as_deref(), if rec.is_some() { t.err } else { t.raised }, |p, c| {
                    p.circle_filled(c, 6.5, if rec.is_some() { Color32::WHITE } else { t.err });
                }).on_hover_text(tip).clicked() {
                    record_ui::toggle(self.e, &mut self.s.last_set);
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

    /// Play screen, right side: the inspector when something is selected,
    /// otherwise Auto.
    fn play_side(&mut self, ui: &mut egui::Ui) {
        let groups = self.e.output.group_names();
        if self.s.play.inspect.is_some() {
            if !clips::inspector(self.e, &mut self.s.play, &self.s.fx, &mut self.s.nav, ui, &groups) {
                self.s.play.inspect = None;
                self.s.play.browsing = false;
            }
            return;
        }
        play::auto_column(self.e, &mut self.s.play, &mut self.s.nav, ui);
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
                let sel = self.s.nav.page == p;
                let name = if p == Page::Diagnostics && errs > 0 { format!("{} ({errs})", p.name()) } else { p.name().to_string() };
                let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
                if sel || r.hovered() {
                    ui.painter().rect_filled(rect, t.radius, if sel { t.raised } else { t.panel });
                }
                if sel {
                    ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())), 1.0, t.accent);
                }
                ui.painter().text(rect.left_center() + Vec2::new(12.0, 0.0), egui::Align2::LEFT_CENTER, name, theme::bold(t.text_size), if sel { t.text } else { theme::mix(t.weak, t.text, 0.45) });
                if p == Page::Updates && updates_ui::waits(&self.s.updates) {
                    let wide = ui.painter().layout_no_wrap(p.name().into(), theme::bold(t.text_size), t.text).size().x;
                    ui.painter().circle_filled(rect.left_center() + Vec2::new(12.0 + wide + 7.0, -6.0), 3.0, t.accent);
                }
                if r.on_hover_text(p.note()).clicked() {
                    self.s.nav.page = p;
                }
            }
        }
    }

    fn setup_page(&mut self, ui: &mut egui::Ui) {
        match self.s.nav.page {
            Page::Output => advanced_output::ui(self.e, &mut self.s.ao, &mut self.s.fe, &self.s.nodes, &mut self.s.layout, &mut self.s.nav, ui),
            Page::Stage => stage::ui(self.e, &mut self.s.session, &mut self.s.layout, &mut self.s.stage, &mut self.s.backdrop, &mut self.s.nav, ui),
            Page::Auto => auto::page(self.e, &mut self.s.nav, ui),
            Page::Looks => looks::page(self.e, &mut self.s.looks, &mut self.s.heads, &self.s.backdrop, ui),
            Page::Library => {
                if let Some(new) = fixture_editor::ui(&mut self.e.output, &mut self.s.fe, self.s.ao.lumiverse, ui) {
                    self.s.nav.go(Go::To(Page::Output));
                    self.s.ao.selected = Some(new);
                }
            }
            Page::Heads => heads_ui::page(self.e, &mut self.s.fe, &mut self.s.heads, &self.s.backdrop, &mut self.s.nav, ui),
            Page::Effects => fx_library_ui::ui(self.e, &self.s.fx, &mut self.s.fx_page, &mut self.s.nav, ui),
            Page::Music => audio_panel::ui(self.e, &mut self.s.sound, &self.s.rekordbox, &mut self.s.nav, ui),
            Page::Dmx => dmx_monitor::ui(self.e, &mut self.s.dmx_view, ui),
            Page::Controllers => control::page(self.e, &self.s.control, ui),
            Page::Diagnostics => {
                let (diag, around) = self.diagnosed();
                diagnostics::ui(diag, around, ui)
            },
            Page::Updates => updates_ui::page(self.e, &mut self.s.updates, ui),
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
            // (With music playing it is the thing that is wrong.)
            Off if self.e.sound_is_on() && self.e.comp.sections.listening() && !self.e.comp.idle => (theme::dim(t.err, 0.3), theme::mix(t.err, Color32::WHITE, 0.35)),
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
        let b = if state == Off && fill == theme::dim(t.err, 0.3) { b.stroke(egui::Stroke::new(1.5, t.err)) } else { b };
        let r = ui.add(b).on_hover_text(format!("{tip}{detail}"));
        if r.clicked() {
            ask::first(self, ask::Ask::DmxOff { on });
        }
        if r.secondary_clicked() {
            self.s.nav.go(Go::To(Page::Diagnostics));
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
            Some(0) => ask::first(self, ask::Ask::NewShow),
            Some(1) => ask::first(self, ask::Ask::Open(None)),
            Some(2) => project::save_as_dialog(self.e, &mut self.s.session),
            Some(3) => project::save_now(self.e, &mut self.s.session),
            Some(4) => self.s.guide.open(),
            Some(6) => project::undo_step(self.e, &mut self.s.session),
            Some(7) => project::redo_step(self.e, &mut self.s.session),
            Some(5) => {
                let dir = paths::backups_dir(&self.session.path);
                let _ = std::fs::create_dir_all(&dir);
                paths::reveal(&dir);
            }
            _ => {}
        }
        if let Some(p) = open_recent {
            ask::first(self, ask::Ask::Open(Some(p)));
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
        Live => "DMX sending",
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
        diagnostics::poll(&mut v.s.diag);
        let mut saved = std::mem::take(&mut v.sound.saved);
        audio_panel::keep_settings(v.e, &mut saved, ctx.input(|i| i.pointer.any_down()));
        v.sound.saved = saved;
        audio_panel::mind_the_source(v.e, &mut v.s.sound);
        // Show mode: all night, keep output and Auto on and keep looking for the music.
        if v.show_kept.elapsed() >= Duration::from_secs(2) {
            v.show_kept = std::time::Instant::now();
            if v.e.keep_show_going() && v.sound.wanted.is_none() {
                v.sound.wanted = audio_panel::Wanted::from_last_time();
            }
        }
        shows::keys(&mut v, ctx);
        let deferred = project::tick(v.e, &mut v.s.session, ctx);
        if let Some(at) = v.export_after {
            let up = log::uptime();
            if up > at - 3.0 && !v.export_probe_started && !v.diag.running() {
                let (diag, mut around) = v.diagnosed();
                diagnostics::run_probe(diag, &mut around);
                v.export_probe_started = true;
            } else if up > at && v.export_probe_started && !v.diag.running() {
                match diagnostics::export(v.e, &mut v.s.diag, &v.s.rekordbox) {
                    Ok(p) => println!("report: {}", p.display()),
                    Err(e) => eprintln!("export failed: {e}"),
                }
                v.export_after = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }

        // rekordbox and the controllers are read by the engine itself (they keep
        // working when this window isn't being drawn).
        backdrop::sync(v.e, &mut v.s.backdrop, ctx);
        // (Asked for again by the panel that waits for it, if that is still open.)
        v.e.comp.controls.catch = false;
        fx_library_ui::watch_page(v.e, &v.s.fx, &mut v.s.fx_page, &mut v.s.nav);
        heads_ui::watch_page(v.e, &mut v.s.heads, &mut v.s.nav);
        files_dropped(&mut v, ctx);
        maker_ui::keep_up(v.e, &mut v.s.play, &mut v.s.maker, &mut v.s.nav);
        // (For what came before this frame, as with `--page=`, and the maker's own.)
        v.go_where_asked();
        // Poll for nodes while output is on or the patch is open.
        let patching = v.nav.mode == Mode::Setup && matches!(v.nav.page, Page::Output | Page::Diagnostics);
        v.s.nodes.set_active(v.e.hand.sending() || patching || v.s.guide.wants_nodes());
        // (While something is asked, the keys are for the answer.)
        if !ctx.egui_wants_keyboard_input() && v.asking.is_none() {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                v.s.play.inspect = None;
                if matches!(v.s.nav.mode, Mode::Watch | Mode::Perform) {
                    v.s.nav.mode = Mode::Play;
                }
            }
            if ctx.input(|i| i.key_pressed(egui::Key::P) && !i.modifiers.command) {
                v.s.nav.mode = if v.s.nav.mode == Mode::Perform { Mode::Play } else { Mode::Perform };
            }
            if ctx.input(|i| i.key_pressed(egui::Key::W) && !i.modifiers.command) {
                v.s.nav.mode = if v.s.nav.mode == Mode::Watch { Mode::Play } else { Mode::Watch };
            }
            if ctx.input(|i| i.key_pressed(egui::Key::B) && !i.modifiers.command) {
                v.e.hand.set_blackout(!v.e.hand.blackout());
            }
            if ctx.input(|i| i.key_pressed(egui::Key::A) && !i.modifiers.command) {
                auto::toggle_auto(v.e);
            }
            if ctx.input(|i| i.key_pressed(egui::Key::G) && !i.modifiers.command) {
                v.e.next_cue();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::H) && !i.modifiers.command) {
                v.e.set_hold(!v.e.comp.director_rt.held());
            }
            keys::rest(v.e, &mut v.s.said, &mut v.s.nav, ctx);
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
        ui.scope(|_| mishap::asked_for(&v.s.mishaps));
        match v.nav.mode {
            _ if !room => {}
            Mode::Watch => {
                egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::current().bg).inner_margin(egui::Margin::same(12))).show(ui, |ui| watch_page(&mut v, ui));
            }
            Mode::Play if v.s.parts.is_some() => {
                let m = egui::Margin { left: PAGE_MARGIN, right: PAGE_MARGIN, top: 10, bottom: 10 };
                egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::current().bg).inner_margin(m)).show(ui, |ui| parts_ui::ui(v.e, &v.s.backdrop, &v.s.rekordbox, &mut v.s.parts, &mut v.s.nav, ui));
            }
            Mode::Play if v.s.maker.open.is_some() => {
                egui::CentralPanel::default().show(ui, |ui| maker_ui::ui(v.e, &v.s.fx, &mut v.s.maker, &v.s.backdrop, ui));
            }
            Mode::Perform => {
                egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::current().bg).inner_margin(egui::Margin { left: PAGE_MARGIN, right: PAGE_MARGIN, top: 10, bottom: 16 })).show(ui, |ui| play::perform_page(v.e, &mut v.s.play, &v.s.backdrop, &mut v.s.wave, &mut v.s.updates, &mut v.s.nav, ui));
            }
            Mode::Play => {
                // (The same margin all round, as the page was drawn.)
                let edge = |top: i8, right: i8, bottom: i8| egui::Frame::new().fill(theme::current().bg).inner_margin(egui::Margin { left: PAGE_MARGIN, right, top, bottom });
                egui::Panel::top("play_head").frame(edge(0, PAGE_MARGIN, 0)).show_separator_line(false).show(ui, |ui| {
                    play::track_row(v.e, &mut v.s.play, &v.s.nodes, &v.s.rekordbox, &mut v.s.last_set, &mut v.s.nav, ui);
                    wave::strip(v.e, &mut v.s.wave, &mut v.s.updates, &mut v.s.nav, ui);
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
                egui::CentralPanel::default().frame(edge(2, if column { 12 } else { PAGE_MARGIN }, PAGE_MARGIN)).show(ui, |ui| play::page(v.e, &mut v.s.play, &mut v.s.layout, &v.s.backdrop, ui));
            }
            Mode::Setup => {
                if !v.s.nav.page.listed() {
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
            shows::guide(&mut v, ctx);
            ask::ui(&mut v, ctx);
            // (The short notes have one place, and a mark is there for two seconds only.)
            if !mark_note(&v, ctx) && !keys::note(&v.s.said, ctx) {
                opened_note(&mut v, ctx);
                settings_note::note(&mut v.s.session, &mut v.s.settings_note, ctx);
                mishap::note(&mut v.s.mishaps, ctx);
            }
            if let Some((to, cues)) = updates_ui::whats_new(&mut v.s.updates, ctx) {
                match to {
                    updates_ui::To::Live => v.s.nav.mode = Mode::Play,
                    updates_ui::To::Setup(page) => v.s.nav.setup(page),
                    updates_ui::To::Guide => v.s.guide.open(),
                }
                v.s.play.cues |= cues;
            }
        }
        let guide_open = v.s.guide.is_open;
        updates_ui::watch(v.e, &mut v.s.updates, ctx, guide_open);
        v.go_where_asked();
        deferred
    }
}

impl eframe::App for LumenApp {
    /// Called by eframe every 30 seconds and on quitting, along with its own
    /// saving of the window and what egui remembers.
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        layout::remember(storage, self.nav.mode, self.nav.page);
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
        let showing = format!("{:?} / {:?}", self.nav.mode, self.nav.page);
        log::showing(&showing);
        let now = std::time::Instant::now();
        // (A fault in a page must not end the night: the lights are drawn by the
        // engine's own thread, and go on as long as the program does.)
        let deferred = if self.mishaps.plain(now) {
            mishap::plain_page(&mut guard, &mut self.mishaps, ui);
            None
        } else {
            let drawn = log::carry_on(|| self.pages(&mut guard, ui, &ctx));
            if drawn.is_none() {
                shows::back_to_live(&mut View { e: &mut guard, s: self }, now);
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
            project::save_now(&mut e, &mut self.session);
        }
        if let Ok(mut e) = self.engine.lock() {
            e.shutdown = true;
            e.wake.notify();
        }
        self.sound.input = None;
        if let Some(h) = self.engine_thread.take() {
            let _ = h.join();
        }
        updates_ui::leave(&self.updates);
        log::on_disk::close();
    }
}

/// For a few seconds after launch: which show was reopened. (The other recent
/// ones are under the show's name. They were in a card here once, over the
/// top right of every page.)
fn opened_note(v: &mut View, ctx: &egui::Context) {
    let Some(until) = v.s.session.opened_note_until else { return };
    if std::time::Instant::now() > until || v.s.guide.is_open {
        (v.s.session.opened_note_until, v.s.session.caution) = (None, None);
        return;
    }
    let t = theme::current();
    if let Some(c) = &v.s.session.caution {
        util::bottom_note(ctx, "opened_note", |ui| {
            util::dot(ui, t.warn);
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(&c.what).font(theme::bold(t.text_size)));
                ui.label(egui::RichText::new(&c.why).color(t.weak).size(t.text_size - 1.0));
            });
        });
        return;
    }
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
        ui.painter().circle_filled(r.center(), 4.0, part.map_or(t.weak, crate::theme::section_color));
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
                (app.nav.mode, app.nav.page) = layout::recall(s);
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
                    "advanced" => v.s.nav.setup(Page::Output),
                    "fixtures" => v.s.nav.setup(Page::Library),
                    "dmx" => v.s.nav.setup(Page::Dmx),
                    "audio" => v.s.nav.setup(Page::Music),
                    "diagnostics" => v.s.nav.setup(Page::Diagnostics),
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
            v.s.nav.setup(Page::Library);
            v.s.fe.browsing = true;
            v.s.fe.query = q.to_string();
            if let Some(&i) = v.s.fe.library().search(q, 1).first() {
                v.s.fe.select_entry(i);
            }
        } else if arg == "--audio=demo" {
            v.s.sound.start_demo(v.e);
        } else if let Some(file) = arg.strip_prefix("--audio=file:") {
            v.s.sound.start_file(v.e, &v.s.rekordbox, file);
        } else if let Some(i) = arg.strip_prefix("--select=") {
            v.s.ao.selected = i.parse().ok();
            if let Some(f) = v.s.ao.selected.and_then(|i| v.e.output.fixtures.get(i)) {
                v.s.ao.lumiverse = f.lumiverse;
            }
        } else if let Some(s) = arg.strip_prefix("--export-report-after=") {
            v.s.export_after = s.parse().ok();
        } else if arg == "--example-face" {
            shows::example(&mut v, Example::Face);
        } else if arg == "--example-dragon" {
            shows::example(&mut v, Example::Dragon);
        } else if arg == "--example-stage" {
            shows::example(&mut v, Example::Booth);
        } else if arg == "--watch" {
            v.s.nav.mode = Mode::Watch;
        } else if arg == "--no-auto" {
            v.e.comp.director.on = false;
        } else if arg == "--perform" {
            v.s.nav.mode = Mode::Perform;
        } else if arg == "--hold" {
            // (These four are for pictures of the Live page's states.)
            v.e.comp.director_rt.hold(true);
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
            v.s.nav.mode = Mode::Setup;
            v.s.nav.page = match p {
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
            v.open(Go::Parts);
        } else if arg == "--maker" {
            v.open(Go::Maker(None));
        } else if let Some(id) = arg.strip_prefix("--effect=") {
            v.open(Go::Effects(Some(id.to_string())));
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
            stage_look_ui::start_editing(v.e, &mut v.s.looks.editing, id);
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
            v.s.updates.show_news();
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
            v.open(Go::Effects(None));
        } else if ending == "qxf" {
            v.s.fe.import_dropped(&f);
            v.s.nav.mode = Mode::Setup;
            v.s.nav.page = Page::Library;
        }
    }
}

/// Watch: the lights as big as the window allows, with one quiet line of what's going on.
fn watch_page(v: &mut View, ui: &mut egui::Ui) {
    let t = theme::current();
    let line_h = t.text_size + 10.0;
    let avail = ui.available_size() - Vec2::new(0.0, line_h);
    ui.vertical_centered(|ui| {
        stage::paint_lights(ui, v.e, &v.s.backdrop, avail, &|_| None);
    });
    ui.horizontal(|ui| {
        let sec = v.e.comp.sections.current();
        crate::util::dot(ui, crate::theme::section_color(sec));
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
            k.app.nav.mode = mode;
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
