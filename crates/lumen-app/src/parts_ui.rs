//! Putting a track's parts right: the whole track with the parts Kickline
//! worked out under it. Drag across the music to mark a stretch, then say
//! what it is (`my_parts` keeps it). Opened from the strip at the top of Live
//! for the track that is playing, or from Setup › Music for any other. The
//! track can be listened to there (`listen`), with the lights it gets beside it.

use std::sync::Mutex;
use crate::engine::Engine;
use crate::engine::Hears;
use crate::listen::Listening;
use crate::shown::Now;
use crate::widgets::choice;
use crate::rekordbox::{Loaded, Played};
use crate::places::{Go, Nav, Page};
use crate::{stage, theme, util, Mode};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use lumen_audio::player::Output;
use lumen_core::choreography::BeforeDrop;
use lumen_core::trackparts::{self, Mine, TrackParts};
use lumen_core::{playbook, Section, StageRole};
use std::ops::Range;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// What a stretch can be. (A pause is heard, not said.)
const PARTS: [Section; 4] = [Section::Groove, Section::Melodic, Section::BuildUp, Section::Drop];

pub struct State {
    show: Showing,
    /// Where Done goes back to.
    back: (Mode, Page),
    search: String,
    list: List,
}

enum Showing {
    /// Which track?
    Pick,
    /// Being made ready: its name, and it (none: it can't be).
    Wait(String, Arc<OnceLock<Option<Loaded>>>),
    Track(Box<Open>),
}

/// The track open.
struct Open {
    track: Loaded,
    /// The bars marked.
    marked: Option<Range<usize>>,
    /// While dragging: the bar line that stays where it is.
    fixed: Option<usize>,
    /// The waveform, a value for every point across.
    drawn: Vec<[f32; 3]>,
    /// Shown on the lights so far (each time another look).
    tried: usize,
    problem: Option<String>,
    listening: Option<Listening>,
    /// Play the stretch marked round and round.
    round: bool,
    /// What the player was last told to play round (seconds).
    told: Option<(f64, f64)>,
    how: Playback,
}

impl Open {
    fn new(track: Loaded) -> Box<Open> {
        Box::new(Open { track, marked: None, fixed: None, drawn: Vec::new(), tried: 0, problem: None, listening: None, round: true, told: None, how: Playback::begin() })
    }
}

/// Where the player plays and how loud, kept between starts of the app.
struct Playback {
    /// The output picked, by name (none: what the computer uses).
    picked: Option<String>,
    volume: f32,
    /// The outputs there are, once they have been looked for.
    outputs: Arc<OnceLock<Vec<Output>>>,
    /// Saved like this.
    saved: String,
}

impl Playback {
    fn file() -> std::path::PathBuf {
        crate::paths::data_dir().join("player.txt")
    }

    fn begin() -> Playback {
        let mut p = Playback { picked: None, volume: 0.7, outputs: Default::default(), saved: std::fs::read_to_string(Self::file()).unwrap_or_default() };
        (p.picked, p.volume) = Self::read(&p.saved);
        p.look();
        p
    }

    /// The first line is how loud, the second where.
    fn read(text: &str) -> (Option<String>, f32) {
        let mut l = text.lines();
        let volume = l.next().and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(0.7).clamp(0.0, 1.0);
        (l.next().map(str::to_string).filter(|n| !n.is_empty()), volume)
    }

    fn text(&self) -> String {
        format!("{:.2}\n{}\n", self.volume, self.picked.as_deref().unwrap_or(""))
    }

    fn save(&mut self) {
        let text = self.text();
        if text != self.saved {
            crate::settings::keep(&Self::file(), &text);
            self.saved = text;
        }
    }

    /// Look for the outputs, beside the window: it can take a moment.
    fn look(&mut self) {
        let cell = Arc::new(OnceLock::new());
        self.outputs = cell.clone();
        let _ = std::thread::Builder::new().name("outputs".into()).spawn(move || cell.set(lumen_audio::player::outputs()));
    }

    /// The one to play on: the one picked while it is there, else the computer's own.
    fn output(&self) -> Option<&Output> {
        let all = self.outputs.get()?;
        self.picked.as_ref().and_then(|n| all.iter().find(|o| o.name == *n)).or_else(|| all.iter().find(|o| o.usual)).or(all.first())
    }
}

/// Why the player can't play on this output now: a set would have it on its speakers.
fn refused(engine: &Engine, o: &Output) -> Option<String> {
    let who = engine.set_playing()?;
    (o.usual || engine.listens_to(o) != Hears::Nothing).then(|| format!("{who} is playing. Pick your headphones to listen here."))
}

/// The track the lights follow, if its parts can be put right.
fn playing(engine: &Engine) -> Option<Loaded> {
    engine.track.lock.as_ref().filter(|l| l.place_known).map(|l| l.track.clone()).filter(|t| t.parts.own().is_some())
}

impl State {
    /// The track that is playing.
    pub fn of_playing(engine: &Engine, back: (Mode, Page)) -> Option<State> {
        playing(engine).map(|t| State::new(Showing::Track(Open::new(t)), back))
    }

    /// To choose a track of the library. `back`: where to go when done.
    pub fn of_library(back: (Mode, Page)) -> State {
        State::new(Showing::Pick, back)
    }

    fn new(show: Showing, back: (Mode, Page)) -> State {
        State { show, back, search: String::new(), list: List::default() }
    }
}

/// The line in the menu of the strip on Live.
pub fn menu(engine: &mut Engine, nav: &mut Nav, ui: &mut egui::Ui) {
    let can = playing(engine).is_some();
    let b = ui.add_enabled(can, egui::Button::new("Correct this track's parts…"));
    if b.on_disabled_hover_text("Once Kickline knows the track and has measured its music file").clicked() {
        nav.go(Go::PartsNow);
        ui.close();
    }
}

pub fn ui(engine: &mut Engine, backdrop: &crate::backdrop::State, rekordbox: &Arc<Mutex<crate::rekordbox::Status>>, open: &mut Option<State>, nav: &mut Nav, ui: &mut egui::Ui) {
    let Some(mut s) = open.take() else { return };
    let mut next = None;
    // (While searching, Escape clears the search first.)
    let escape = s.search.is_empty() && ui.input(|i| i.key_pressed(egui::Key::Escape));
    let stay = !escape & match &mut s.show {
        Showing::Pick => pick(rekordbox, ui, &mut s.search, &mut s.list, &mut next),
        Showing::Wait(name, ready) => wait(ui, name, ready, &mut next),
        Showing::Track(o) => track(engine, backdrop, ui, o),
    };
    if let Some(n) = next {
        s.show = n;
    }
    if stay {
        *open = Some(s);
    } else {
        (nav.mode, nav.page) = s.back;
    }
}

/// The page's title, what to do on it, and its buttons on the right. False when it is done with.
fn title(ui: &mut egui::Ui, text: &str, note: &str, done: &str, more: impl FnOnce(&mut egui::Ui)) -> bool {
    let t = theme::current();
    let mut stay = true;
    ui.horizontal(|ui| {
        ui.label(RichText::new(text).font(theme::bold(t.text_size + 6.0)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let b = egui::Button::new(RichText::new(done).font(theme::bold(t.text_size)).color(t.on_accent)).fill(t.accent).min_size(Vec2::new(84.0, 30.0));
            stay = !ui.add(b).clicked();
            ui.add_space(4.0);
            more(ui);
        });
    });
    ui.label(RichText::new(note).color(t.weak));
    ui.add_space(8.0);
    stay
}

/// The library's tracks as listed. Copying, searching and sorting a thousand
/// of them with every picture would hold the lights up, so it is done when the
/// search changes, and every couple of seconds for what is new.
#[derive(Default)]
struct List {
    made: Option<(Instant, String)>,
    /// The tracks found, each with whether its parts were put right.
    found: Vec<(bool, Played)>,
    /// The library has none at all.
    none: bool,
}

const LIST_LASTS: Duration = Duration::from_secs(2);

impl List {
    fn fresh(&self, search: &str, now: Instant) -> bool {
        self.made.as_ref().is_some_and(|(at, s)| s == search && now.saturating_duration_since(*at) < LIST_LASTS)
    }

    /// Those with parts put right first (`mine`: their files), then by name.
    fn make<'a>(&mut self, tracks: impl Iterator<Item = &'a Played>, mine: &[String], search: &str, now: Instant) {
        let words = search.to_lowercase();
        let file_of = |p: &Played| crate::rekordbox::music_file(&p.path, None).ok().and_then(|f| f.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default();
        self.none = true;
        let mut found: Vec<(bool, String, Played)> = Vec::new();
        for p in tracks {
            self.none = false;
            let name = p.label().to_lowercase();
            if words.split_whitespace().all(|w| name.contains(w)) {
                found.push((mine.contains(&file_of(p)), name, p.clone()));
            }
        }
        found.sort_by(|a, b| (!a.0, &a.1).cmp(&(!b.0, &b.1)));
        self.found = found.into_iter().map(|(m, _, p)| (m, p)).collect();
        self.made = Some((now, search.to_string()));
    }
}

/// The library's tracks, those with parts put right first.
fn pick(rekordbox: &Arc<Mutex<crate::rekordbox::Status>>, ui: &mut egui::Ui, search: &mut String, list: &mut List, next: &mut Option<Showing>) -> bool {
    let t = theme::current();
    let stay = title(ui, "Correct a track's parts", "Pick a track. Kickline keeps what you change for when it plays.", "Done", |_| {});
    util::search_box(ui, search, "Search your tracks");
    ui.add_space(8.0);
    let now = Instant::now();
    if !list.fresh(search, now) {
        let library = rekordbox.lock().ok().map(|rb| rb.library.clone());
        if let Some(library) = library {
            if let Ok(l) = library.lock() {
                list.make(l.tracks.values(), &crate::my_parts::files(), search, now);
            };
        }
    }
    let (all, none) = (&list.found, list.none);
    if all.is_empty() {
        ui.label(RichText::new(if none { "No tracks yet. Kickline reads them from your rekordbox and Mixxx libraries: see Setup › Music." } else { "No track has all of those words in its name." }).color(t.weak));
        return stay;
    }
    egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, 34.0, all.len(), |ui, rows| {
        for (changed, p) in &all[rows] {
            let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width() - 12.0, 34.0), Sense::click());
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, p.label()));
            if r.hovered() {
                ui.painter().rect_filled(rect, t.radius, t.hover);
            }
            let y = rect.center().y;
            let words = |x: f32, a: Align2, s: String, c: Color32| ui.painter().text(Pos2::new(x, y), a, s, FontId::proportional(t.text_size), c);
            let end = words(rect.right() - 10.0, Align2::RIGHT_CENTER, format!("{:.0} BPM    {}", p.bpm, clock(p.length_s as f64)), t.weak).left();
            if *changed {
                words(end - 24.0, Align2::RIGHT_CENTER, "changed by you".into(), t.accent);
            }
            let name = ui.painter().with_clip_rect(Rect::from_min_max(rect.min, Pos2::new(end - 150.0, rect.bottom())));
            name.text(Pos2::new(rect.left() + 10.0, y), Align2::LEFT_CENTER, p.label(), FontId::proportional(t.text_size), t.text);
            if r.clicked() {
                *next = Some(ready(rekordbox, p));
            }
        }
    });
    stay
}

/// A track of the library, made ready behind the page.
fn ready(rekordbox: &Arc<Mutex<crate::rekordbox::Status>>, p: &Played) -> Showing {
    let (cell, p, status) = (Arc::new(OnceLock::new()), p.clone(), rekordbox.clone());
    let (name, out) = (p.label(), cell.clone());
    let work = move || {
        let library = status.lock().ok().map(|rb| rb.library.clone());
        let _ = out.set(library.and_then(|l| crate::rekordbox::made_ready(&status, &p, &l)));
    };
    if std::thread::Builder::new().name("track-parts".into()).spawn(work).is_err() {
        let _ = cell.set(None);
    }
    Showing::Wait(name, cell)
}

fn wait(ui: &mut egui::Ui, name: &str, cell: &OnceLock<Option<Loaded>>, next: &mut Option<Showing>) -> bool {
    let t = theme::current();
    let mut back = false;
    let stay = title(ui, "Parts of this track", name, "Done", |ui| back = ui.button("Another track").clicked());
    let failed = match cell.get() {
        None => None,
        Some(None) => Some("The track isn't analysed in rekordbox or Mixxx, or Kickline hasn't read it yet.".to_string()),
        Some(Some(l)) => match (l.parts.own(), l.map.get()) {
            (Some(_), _) => {
                *next = Some(Showing::Track(Open::new(l.clone())));
                None
            }
            (None, Some(Err(e))) => Some(format!("Its music file can't be read. {e}")),
            (None, Some(Ok(_))) => Some("No parts could be made out in it.".into()),
            (None, None) => None,
        },
    };
    match failed {
        Some(why) => ui.colored_label(t.warn, why),
        None => {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            ui.label(RichText::new("Measuring the music file. This takes a few seconds.").color(t.weak))
        }
    };
    if back {
        *next = Some(Showing::Pick);
    }
    stay
}

/// "1:31".
fn clock(s: f64) -> String {
    let s = s.max(0.0).round() as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

/// The page as drawn, and how much the waveform and the boxes under it give way in a lower window.
const PAGE_H: f32 = 712.0;
const WAVE_H: f32 = 152.0;
const WAVE_GIVES: f32 = 54.0;
const LOW_GIVES: f32 = 70.0;

/// How high the waveform and the boxes under it are with this much room.
fn heights(room: f32) -> (f32, f32) {
    let short = (PAGE_H - room).clamp(0.0, WAVE_GIVES + LOW_GIVES) / (WAVE_GIVES + LOW_GIVES);
    (WAVE_H - WAVE_GIVES * short, LOW_H - LOW_GIVES * short)
}
const BAND_H: f32 = 30.0;

fn track(engine: &mut Engine, backdrop: &crate::backdrop::State, ui: &mut egui::Ui, o: &mut Open) -> bool {
    let t = theme::current();
    let (Some(own), Some(parts)) = (o.track.parts.own().cloned(), o.track.parts.get()) else { return false };
    let mine = o.track.parts.mine();
    // (Before any button that has the keyboard takes it for a press of its own. There is nothing to type into here.)
    let space = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Space));
    let now_s = keep_listening(engine, o, &parts);
    let (wave_h, low_h) = heights(ui.available_height());
    let mut reset = false;
    let stay = title(ui, "Parts of this track", "Drag across the music to mark a stretch, then say what it is. It goes by whole bars. A click marks the whole part.", "Done", |ui| {
        if !mine.is_empty() {
            reset = ui.add(egui::Button::new("Back to how Kickline had it").min_size(Vec2::new(0.0, 30.0))).on_hover_text("Take back everything you changed in this track").clicked();
        }
    });
    let card = |ui: &mut egui::Ui, h: Option<f32>, add: &mut dyn FnMut(&mut egui::Ui)| {
        egui::Frame::new().fill(t.panel).stroke(theme::edge()).corner_radius(t.radius + 2).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some(h) = h {
                ui.set_min_height(h);
            }
            add(ui);
        });
    };
    card(ui, None, &mut |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(&o.track.label).font(theme::bold(t.text_size + 2.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new(format!("{:.0} BPM    {}", o.track.bpm(), clock(o.track.sound_ends_s() as f64))).color(t.weak)));
        });
        ui.add_space(4.0);
        music(engine, ui, o, &parts, &mine, &now_s, wave_h);
        player(engine, ui, o, &parts, &now_s, space);
        let (note, colour) = match &o.problem {
            Some(p) => (p.as_str(), t.err),
            None if mine.is_empty() => ("This is how Kickline has it, from the kick, the bass and how loud it is.", t.weak),
            None => ("Changed by you. Kept for this track, whichever program plays it.", t.weak),
        };
        ui.horizontal(|ui| {
            if o.problem.is_none() && !mine.is_empty() {
                let (at, _) = ui.allocate_exact_size(Vec2::new(12.0, 16.0), Sense::hover());
                pencil(ui.painter(), at.center(), t.weak);
            }
            ui.label(RichText::new(note).color(colour).size(t.text_size - 2.0));
        });
    });
    ui.add_space(12.0);
    let mut now = None;
    // (With nothing marked: what the lights do in the part the player is at.)
    let here = parts.stretches().into_iter().map(|s| s.0).find(|b| b.contains(&parts.bars.partition_point(|x| x.0 <= now_s.place_s).saturating_sub(1)));
    if let Some(bars) = o.marked.clone().or(here) {
        let marked = o.marked.is_some();
        let room = ui.available_width();
        let left = (room * 0.38).clamp(400.0, 520.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let half = |ui: &mut egui::Ui, w: f32, add: &mut dyn FnMut(&mut egui::Ui)| {
                ui.allocate_ui_with_layout(Vec2::new(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(w);
                    ui.spacing_mut().item_spacing.x = 8.0;
                    card(ui, Some(low_h), add);
                });
            };
            half(ui, left, &mut |ui| if marked {
                now = now.take().or(stretch(engine, ui, o, &own, &parts, &mine, bars.clone()));
            } else {
                ui.label(RichText::new("Nothing marked yet. Click a part, or drag across the music.").color(t.weak));
            });
            half(ui, room - left - 12.0, &mut |ui| lights(engine, backdrop, ui, o, &parts, bars.clone(), &now_s, low_h));
        });
    } else {
        ui.label(RichText::new("Nothing marked yet.").color(t.weak));
    }
    if reset {
        now = Some(Vec::new());
    }
    if let Some(m) = now {
        o.problem = o.track.parts.keep(&o.track.label, m).err();
    }
    stay
}

/// The waveform with the parts under it, and the marking of a stretch.
fn music(engine: &mut Engine, ui: &mut egui::Ui, o: &mut Open, parts: &TrackParts, mine: &[Mine], heard: &Now, wave_h: f32) {
    let t = theme::current();
    let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), wave_h + BAND_H + 28.0), Sense::click_and_drag());
    let wave = Rect::from_min_size(rect.min, Vec2::new(rect.width(), wave_h));
    let band = Rect::from_min_size(Pos2::new(rect.left(), wave.bottom() + 8.0), Vec2::new(rect.width(), BAND_H));
    let long = parts.end_s.max(o.track.sound_ends_s() as f64).max(1.0);
    let x = |s: f64| rect.left() + (s / long) as f32 * rect.width();
    let p = ui.painter_at(rect.expand(3.0));

    // Marking: a drag from one bar line to another, or an end of the stretch marked taken hold of.
    // (Near where a part starts or ends it goes there: a bar short of it would leave a sliver of the old part.)
    let edges: Vec<usize> = parts.stretches().iter().flat_map(|s| [s.0.start, s.0.end]).collect();
    let line_at = |at: Pos2| {
        let off = |b: &usize| (x(parts.bar_s(*b)) - at.x).abs();
        let edge = edges.iter().copied().filter(|b| off(b) < 7.0).min_by(|a, b| off(a).total_cmp(&off(b)));
        edge.unwrap_or_else(|| parts.nearest_line(((at.x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64 * long))
    };
    let end_near = |at: Pos2, m: &Option<Range<usize>>| m.as_ref().and_then(|m| [(m.start, m.end), (m.end, m.start)].into_iter().find(|(a, _)| (x(parts.bar_s(*a)) - at.x).abs() < 9.0).map(|e| e.1));
    if r.drag_started() {
        // (Where the button went down, not where the drag was noticed.)
        if let Some(at) = ui.input(|i| i.pointer.press_origin()) {
            o.fixed = Some(end_near(at, &o.marked).unwrap_or_else(|| line_at(at)));
        }
    }
    if let (Some(from), Some(at)) = (o.fixed.filter(|_| r.dragged()), r.interact_pointer_pos()) {
        let to = line_at(at);
        if to != from {
            o.marked = Some(from.min(to)..from.max(to));
        }
    }
    if r.drag_stopped() {
        o.fixed = None;
        // Played round: from its start, unless it is somewhere in it already.
        if let Some(ends) = round(o, parts).filter(|(a, b)| !(*a..*b).contains(&heard.place_s)) {
            go_to(o, ends.0);
        }
    }
    if let Some(at) = r.interact_pointer_pos().filter(|_| r.clicked()) {
        let s = ((at.x - rect.left()) / rect.width()) as f64 * long;
        o.marked = parts.stretches().into_iter().map(|s| s.0).find(|b| parts.bar_s(b.start) <= s && s < parts.bar_s(b.end)).or(o.marked.take());
        go_to(o, s);
    }
    if let Some(at) = r.hover_pos() {
        let icon = if end_near(at, &o.marked).is_some() { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::Text };
        ui.ctx().set_cursor_icon(icon);
    }

    p.rect_filled(wave, 3.0, t.bg);
    let across = rect.width() as usize;
    if o.drawn.len() != across {
        match o.track.outline.get() {
            Some(l) => o.drawn = l.all(long, across),
            None => ui.ctx().request_repaint_after(std::time::Duration::from_millis(200)),
        }
    }
    let within = o.marked.as_ref().map(|m| x(parts.bar_s(m.start))..x(parts.bar_s(m.end)));
    for (i, h) in o.drawn.iter().enumerate() {
        let at = rect.left() + i as f32;
        let bright = within.as_ref().is_none_or(|w| w.contains(&at));
        crate::widgets::column(&p, wave, at, 1.0, *h, if bright { 1.0 } else { 0.5 }, t.bg);
    }
    if o.drawn.is_empty() {
        p.text(wave.center(), Align2::CENTER_CENTER, "Getting the waveform…", FontId::proportional(t.text_size), t.weak);
    }

    let ink = Color32::from_rgb(16, 18, 22);
    let mut last_time = f32::MIN;
    for (bars, part) in parts.stretches() {
        let (a, b) = (parts.bar_s(bars.start), parts.bar_s(bars.end));
        let b_rect = Rect::from_min_max(Pos2::new(x(a) + 1.0, band.top()), Pos2::new((x(b) - 1.0).max(x(a) + 2.0), band.bottom()));
        p.rect_filled(b_rect, 4.0, crate::theme::section_color(part));
        let g = p.layout_no_wrap(part.name().into(), theme::bold(t.text_size - 1.0), ink);
        let changed = mine.iter().any(|m| parts.bars_in(m.from_s, m.to_s).any(|i| bars.contains(&i)));
        let room = if changed { 22.0 } else { 0.0 };
        if g.size().x + 8.0 + room < b_rect.width() {
            let at = b_rect.center() - (g.size() + Vec2::new(room, 0.0)) / 2.0;
            p.galley(at, g.clone(), Color32::BLACK);
            if changed {
                pencil(&p, Pos2::new(at.x + g.size().x + 15.0, band.center().y), ink);
            }
        } else if changed && b_rect.width() > 16.0 {
            pencil(&p, b_rect.center(), ink);
        }
        if x(a) > last_time {
            let r = p.text(Pos2::new(x(a) + 1.0, band.bottom() + 4.0), Align2::LEFT_TOP, clock(a), FontId::proportional(t.text_size - 3.0), t.weak);
            last_time = r.right() + 6.0;
        }
    }
    if let Some(w) = &within {
        p.rect_stroke(Rect::from_min_max(Pos2::new(w.start, wave.top()), Pos2::new(w.end, band.bottom() + 2.0)), 5.0, Stroke::new(2.0, t.accent), StrokeKind::Outside);
        for end in [w.start, w.end] {
            let grip = Rect::from_center_size(Pos2::new(end, wave.center().y), Vec2::new(10.0, 34.0));
            p.rect(grip, 5.0, t.raised, Stroke::new(2.0, Color32::WHITE), StrokeKind::Inside);
        }
    }
    let pos = engine.track.lock.as_ref().filter(|l| l.place_known && l.track.content_id == o.track.content_id).map(|l| l.pos_s(std::time::Instant::now(), 0.0) as f64);
    if let Some(s) = pos.filter(|s| *s < long) {
        p.rect_filled(Rect::from_min_max(Pos2::new(x(s) - 1.0, wave.top()), Pos2::new(x(s) + 1.0, band.bottom())), 0.0, t.weak);
        let by = if engine.track.lock.as_ref().is_some_and(|l| l.from_deck) { "Mixxx" } else { "your set" };
        let g = p.layout_no_wrap(format!("{by} {}", clock(s)), theme::bold(t.text_size - 3.0), t.text);
        let left = if x(s) + g.size().x + 16.0 > rect.right() { x(s) - g.size().x - 14.0 } else { x(s) + 5.0 };
        let tag = Rect::from_min_size(Pos2::new(left, wave.top() + 2.0), g.size() + Vec2::new(10.0, 2.0));
        p.rect_filled(tag, 3.0, t.panel.gamma_multiply(0.86));
        p.galley(tag.min + Vec2::new(5.0, 1.0), g, t.text);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    }
    // Where the player is.
    if o.listening.is_some() {
        let at = x(heard.place_s.min(long));
        p.rect_filled(Rect::from_min_max(Pos2::new(at - 1.25, wave.top()), Pos2::new(at + 1.25, band.bottom())), 0.0, Color32::WHITE);
        p.add(egui::Shape::convex_polygon(vec![Pos2::new(at - 7.0, wave.top()), Pos2::new(at + 7.0, wave.top()), Pos2::new(at, wave.top() + 9.0)], Color32::WHITE, Stroke::NONE));
    }
}

fn go_to(o: &Open, s: f64) {
    if let Some(l) = &o.listening {
        l.go_to(s);
    }
}

/// What is played round: the stretch marked with a bar before it and a bar after.
fn round(o: &Open, parts: &TrackParts) -> Option<(f64, f64)> {
    let m = o.marked.as_ref().filter(|_| o.round)?;
    Some((parts.bar_s(m.start.saturating_sub(1)), parts.bar_s((m.end + 1).min(parts.bars.len()))))
}

/// The player, made when the page is first shown, told of what changed since, and what it does now.
fn keep_listening(engine: &mut Engine, o: &mut Open, parts: &TrackParts) -> Now {
    if o.listening.is_none() && o.problem.is_none() {
        if let Some(out) = o.how.output().cloned() {
            let show = crate::show::Project { composition: engine.comp.clone(), output: engine.output.clone() };
            // (The playing track where it is, another where its parts begin.)
            let at = engine.track.lock.as_ref().filter(|l| l.place_known && l.track.content_id == o.track.content_id).map(|l| l.pos_s(Instant::now(), 0.0) as f64);
            o.listening = Listening::new(&o.track, show, engine, out.id, o.how.volume, at.unwrap_or(parts.bar_s(0)));
            o.told = None;
        }
    }
    let around = round(o, parts);
    let Some(l) = &o.listening else { return Now::default() };
    if o.told != around {
        o.told = around;
        l.around(around);
    }
    l.master(engine.comp.master);
    if engine.player.as_ref().and_then(|p| p.upgrade()).is_none_or(|p| !Arc::ptr_eq(&p, &l.shown)) {
        engine.player = Some(Arc::downgrade(&l.shown));
    }
    let now = l.shown.now();
    if let Some(out) = o.how.output() {
        let hears = engine.listens_to(out);
        l.shown.heard_by_kickline.store(hears != Hears::Nothing, Ordering::Relaxed);
        l.shown.comparable.store(hears == Hears::All, Ordering::Relaxed);
        if now.playing && refused(engine, out).is_some() {
            l.shown.stop.store(true, Ordering::Relaxed);
        }
    }
    now
}

/// The row under the waveform: play, round and round, where it plays and how loud.
fn player(engine: &mut Engine, ui: &mut egui::Ui, o: &mut Open, parts: &TrackParts, now: &Now, space: bool) {
    let t = theme::current();
    if now.playing {
        ui.ctx().request_repaint();
    }
    let out = o.how.output().cloned();
    let no = out.as_ref().and_then(|out| refused(engine, out));
    ui.horizontal(|ui| {
        ui.set_min_height(34.0);
        let can = o.listening.is_some() && no.is_none();
        let (rect, r) = ui.allocate_exact_size(Vec2::new(46.0, 34.0), if can { Sense::click() } else { Sense::hover() });
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, can, if now.playing { "Pause" } else { "Play" }));
        let (fill, ink) = if can { (t.accent, t.on_accent) } else { (t.raised, theme::mix(t.raised, t.weak, 0.5)) };
        ui.painter().rect(rect, t.radius, if r.hovered() && can { theme::mix(fill, Color32::WHITE, 0.15) } else { fill }, theme::edge(), StrokeKind::Inside);
        let c = rect.center();
        if now.playing {
            for dx in [-4.0, 4.0] {
                ui.painter().rect_filled(Rect::from_center_size(c + Vec2::new(dx, 0.0), Vec2::new(4.5, 14.0)), 1.0, ink);
            }
        } else {
            ui.painter().add(egui::Shape::convex_polygon(vec![c + Vec2::new(-5.0, -7.5), c + Vec2::new(7.5, 0.0), c + Vec2::new(-5.0, 7.5)], ink, Stroke::NONE));
        }
        let pressed = r.on_hover_text(if now.playing { "Pause (space bar)" } else { "Play from the white line (space bar)" }).clicked() || space && can;
        if let Some(l) = o.listening.as_ref().filter(|_| pressed) {
            if !now.playing {
                // (From outside what goes round: from its start.)
                if let Some((a, _)) = round(o, parts).filter(|(a, b)| !(*a..*b).contains(&now.place_s)) {
                    l.go_to(a);
                }
            }
            l.play(!now.playing);
        }
        let (at, _) = ui.allocate_exact_size(Vec2::new(48.0, 34.0), Sense::hover());
        ui.painter().text(at.left_center() + Vec2::new(4.0, 0.0), Align2::LEFT_CENTER, clock(now.place_s.floor()), theme::bold(t.text_size + 2.0), t.text);
        let on = o.round;
        let b = egui::Button::new(RichText::new("Loop this stretch").font(theme::bold(t.text_size)).color(if on { t.on_accent } else { t.text })).fill(if on { t.accent } else { t.raised }).min_size(Vec2::new(0.0, 34.0));
        if ui.add(b).on_hover_text("Round and round, from a bar before the stretch marked to a bar after it").clicked() {
            o.round = !on;
        }
        let (words, colour) = match (&no, &now.problem) {
            (Some(n), _) => (n.as_str(), t.warn),
            (None, Some(p)) => (p.as_str(), t.err),
            _ if o.track.file.is_none() => ("Its music file isn't where the library says.", t.warn),
            _ if o.round && o.marked.is_some() => ("From a bar before it to a bar after", t.weak),
            _ => ("", t.weak),
        };
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().slider_width = 96.0;
            if ui.add(egui::Slider::new(&mut o.how.volume, 0.0..=1.0).show_value(false)).changed() {
                if let Some(l) = &o.listening {
                    l.volume(o.how.volume);
                }
            }
            ui.label(RichText::new("Volume").color(t.weak).size(t.text_size - 1.5));
            let name = out.as_ref().map_or("Looking…", |o| o.name.as_str());
            let short: String = if name.chars().count() > 26 { name.chars().take(25).chain(['…']).collect() } else { name.into() };
            let (all, mut pick) = (o.how.outputs.clone(), None);
            util::drop_menu(ui, &short, t.text_size, Vec2::new(150.0, 34.0), |ui| {
                ui.set_width(300.0);
                for one in all.get().into_iter().flatten() {
                    let why = refused(engine, one);
                    let on = out.as_ref() == Some(one);
                    let b = egui::Button::new(RichText::new(&one.name).color(if on { t.on_accent } else { t.text })).fill(if on { t.accent } else { Color32::TRANSPARENT }).min_size(Vec2::new(300.0, 32.0)).truncate();
                    if ui.add(b).on_hover_text(why.map_or(one.name.clone(), |_| "Your set is on these speakers".into())).clicked() {
                        pick = Some(one.clone());
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button("Look again").on_hover_text("For headphones plugged in just now").clicked() {
                    o.how.look();
                }
            })
            .on_hover_text(name);
            if let Some(one) = pick {
                if let Some(l) = &o.listening {
                    if refused(engine, &one).is_some() {
                        l.play(false);
                    }
                    l.on(one.id.clone());
                }
                o.how.picked = Some(one.name);
            }
            ui.label(RichText::new("Plays in").color(t.weak).size(t.text_size - 1.5));
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(RichText::new(words).color(colour).size(t.text_size - 1.5)).truncate()));
        });
    });
    if !ui.input(|i| i.pointer.any_down()) {
        o.how.save();
    }
}

/// How high the two boxes under the music are, and how wide the stage is in the second.
const LOW_H: f32 = 252.0;
const STAGE_W: f32 = 470.0;

/// A small pencil: changed by hand.
fn pencil(p: &egui::Painter, c: Pos2, colour: Color32) {
    let at = |along: f32, off: f32| c + Vec2::new(0.707 * (along - off), -0.707 * (along + off));
    p.add(egui::Shape::convex_polygon(vec![at(-3.0, -2.0), at(6.0, -2.0), at(6.0, 2.0), at(-3.0, 2.0)], colour, Stroke::NONE));
    p.add(egui::Shape::convex_polygon(vec![at(-3.8, -2.0), at(-3.8, 2.0), at(-7.5, 0.0)], colour, Stroke::NONE));
}

/// The stretch marked: what it is, and where it starts and ends. Some: what is said of the track now.
fn stretch(engine: &mut Engine, ui: &mut egui::Ui, o: &mut Open, own: &TrackParts, parts: &TrackParts, mine: &[Mine], bars: Range<usize>) -> Option<Vec<Mine>> {
    let t = theme::current();
    let mut now = None;
    let (from_s, to_s) = (parts.bar_s(bars.start), parts.bar_s(bars.end));
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{} to {}", clock(from_s), clock(to_s))).font(theme::bold(t.text_size + 2.0)));
        ui.label(RichText::new(if bars.len() == 1 { "1 bar".into() } else { format!("{} bars", bars.len()) }).color(t.weak));
    });
    ui.add_space(6.0);
    let name = |ui: &mut egui::Ui, s: &str| {
        ui.allocate_ui_with_layout(Vec2::new(70.0, 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(70.0);
            ui.label(RichText::new(s).color(t.weak));
        });
    };
    // One part all through, or none of the four is lit.
    let all: Vec<Section> = parts.bars[bars.clone()].iter().map(|b| b.1).collect();
    let is = all.first().copied().filter(|p| all.iter().all(|x| x == p));
    ui.horizontal(|ui| {
        name(ui, "This is");
        if let Some(p) = choice(ui, is, &PARTS.map(|p| (Some(p), p.name(), p.note())), t.text_size).flatten() {
            let mut m = mine.to_vec();
            trackparts::say(&mut m, Mine { from_s, to_s, part: p });
            now = Some(m);
        }
    });
    let mut ends = [bars.start, bars.end];
    for (i, words) in [(0, "Starts"), (1, "Ends")] {
        ui.horizontal(|ui| {
            name(ui, words);
            let (least, most) = if i == 0 { (0, bars.end - 1) } else { (bars.start + 1, parts.bars.len()) };
            if ui.add_enabled(ends[i] > least, egui::Button::new("‹").min_size(Vec2::new(30.0, 28.0))).on_hover_text("A bar earlier").clicked() {
                ends[i] -= 1;
            }
            let (box_, _) = ui.allocate_exact_size(Vec2::new(62.0, 28.0), Sense::hover());
            ui.painter().rect(box_, t.radius, t.bg, theme::edge(), StrokeKind::Inside);
            ui.painter().text(box_.center(), Align2::CENTER_CENTER, clock(parts.bar_s(ends[i])), FontId::proportional(t.text_size), t.text);
            if ui.add_enabled(ends[i] < most, egui::Button::new("›").min_size(Vec2::new(30.0, 28.0))).on_hover_text("A bar later").clicked() {
                ends[i] += 1;
            }
            ui.label(RichText::new("a bar at a time").color(t.weak).size(t.text_size - 2.0));
        });
    }
    if ends != [bars.start, bars.end] {
        o.marked = Some(ends[0]..ends[1]);
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let show = ui.add_enabled(is.is_some(), egui::Button::new("Show it on the lights").min_size(Vec2::new(0.0, 30.0)));
        if show.on_hover_text("Plays one of this part's looks now, until Auto's next change. Again for another").on_disabled_hover_text("There is more than one part in this stretch").clicked() {
            if let Some(id) = is.and_then(|p| look_for(engine, p, o.tried)) {
                o.tried += 1;
                crate::auto::try_on_the_lights(engine, &id);
            }
        }
        let was: Vec<Section> = own.bars[bars.clone()].iter().map(|b| b.1).collect();
        if was != all {
            let one = was.first().filter(|p| was.iter().all(|x| x == *p));
            let words = one.map_or("Back to how it was".to_string(), |p| format!("Back to {}", p.name()));
            if ui.add(egui::Button::new(words).min_size(Vec2::new(0.0, 30.0))).on_hover_text("As Kickline had this stretch").clicked() {
                let mut m = mine.to_vec();
                trackparts::unsay(&mut m, from_s, to_s);
                now = Some(m);
            }
        }
    });
    now
}

/// One of the looks that Auto may play in this part: the stage's own first.
fn look_for(engine: &Engine, part: Section, n: usize) -> Option<String> {
    let d = &engine.comp.director;
    let own = d.stage_looks.iter().filter(|l| l.on && l.section == part && !(d.flash_safe && l.strobe())).map(|l| l.engine_id());
    let theirs = playbook::looks_for(part).filter(|l| !d.off_looks.iter().any(|o| o == l.id) && !(d.flash_safe && l.strobe())).map(|l| l.id.to_string());
    let all: Vec<String> = own.chain(theirs).collect();
    (!all.is_empty()).then(|| all[n % all.len()].clone())
}

/// What the lights do around the stretch marked, in words.
fn lights(engine: &Engine, backdrop: &crate::backdrop::State, ui: &mut egui::Ui, o: &Open, parts: &TrackParts, bars: Range<usize>, now: &Now, high: f32) {
    let room = ui.available_width();
    let stage_w = STAGE_W.min(room * 0.62);
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(room - stage_w - 12.0, high), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(room - stage_w - 12.0);
            in_words(engine, ui, parts, bars);
        });
        ui.allocate_ui_with_layout(Vec2::new(stage_w, high), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(stage_w);
            on_the_stage(engine, backdrop, ui, o, now, Vec2::new(stage_w, high - 32.0));
        });
    });
}

/// The stage with the lights as they would be at the place heard.
fn on_the_stage(engine: &Engine, backdrop: &crate::backdrop::State, ui: &mut egui::Ui, o: &Open, now: &Now, size: Vec2) {
    let t = theme::current();
    let r = stage::paint_close_up(ui, engine, backdrop, &now.lights, size);
    if let Some(p) = now.section {
        // (On its own ground: there may be lights behind it.)
        let g = ui.painter().layout_no_wrap(p.name().into(), theme::bold(t.text_size), crate::theme::section_color(p));
        let tag = Rect::from_min_size(r.rect.left_top() + Vec2::splat(4.0), g.size() + Vec2::new(12.0, 6.0));
        ui.painter().rect_filled(tag, t.radius, t.panel.gamma_multiply(0.86));
        ui.painter().galley(tag.min + Vec2::new(6.0, 3.0), g, t.text);
    }
    let Some(l) = &o.listening else { return };
    if engine.set_playing().is_some() {
        ui.label(RichText::new("Only here. The real lights stay with your set.").color(t.weak).size(t.text_size - 1.0));
    } else {
        let mut follow = l.shown.follow.load(Ordering::Relaxed);
        if util::tick_box(ui, &mut follow, "Real lights follow it too").on_hover_text("Your lights show this while DMX is on, until you leave this page or a set begins").changed() {
            l.shown.follow.store(follow, Ordering::Relaxed);
        }
    }
}

fn in_words(engine: &Engine, ui: &mut egui::Ui, parts: &TrackParts, bars: Range<usize>) {
    let t = theme::current();
    ui.label(RichText::new("What the lights do").font(theme::bold(t.text_size + 2.0))).on_hover_text("With Auto on. A change to the part that is playing shows at once.");
    ui.add_space(6.0);
    let d = &engine.comp.director;
    let eyes = !engine.output.roles.direct(StageRole::Eyes, &engine.output.group_names()).is_empty();
    let before = match d.before_drop {
        BeforeDrop::Nothing => None,
        BeforeDrop::Eyes if eyes => Some("Only the eyes"),
        _ => Some("Dark"),
    }
    .map(|w| format!("{w} for {} before it, then the drop hits", match d.before_drop_beats { 1 => "a beat", 4 => "a bar", _ => "two beats" }));
    for (at, part, words) in around(parts, bars, before.as_deref()) {
        ui.horizontal(|ui| {
            ui.set_min_height(28.0);
            util::dot(ui, crate::theme::section_color(part));
            ui.allocate_ui_with_layout(Vec2::new(44.0, 28.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_width(44.0);
                ui.label(RichText::new(clock(at)).font(theme::bold(t.text_size)));
            });
            ui.add(egui::Label::new(words).wrap());
        });
    }
}

/// What happens where the stretch starts, where it ends, and at the next part after that.
fn around(parts: &TrackParts, bars: Range<usize>, before: Option<&str>) -> Vec<(f64, Section, String)> {
    let all = parts.stretches();
    let begins = |bar: usize| all.iter().any(|s| s.0.start == bar);
    let mut at = vec![bars.start, bars.end];
    at.extend(all.iter().map(|s| s.0.start).find(|b| *b > bars.end));
    at.into_iter()
        .filter_map(|bar| {
            let part = parts.bars.get(bar)?.1;
            let words = match part {
                _ if !begins(bar) => format!("Still the same {}, nothing changes", part.name().to_lowercase()),
                Section::Drop => before.filter(|_| bar > 0).unwrap_or("The drop hits").to_string(),
                Section::Groove => "A groove look".into(),
                Section::Melodic => "A calm look for the breakdown".into(),
                Section::BuildUp => "A look that climbs to the drop".into(),
                Section::Pause => "Nearly dark".into(),
            };
            Some((parts.bar_s(bar), part, words))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The whole library was copied and sorted with every picture drawn.
    #[test]
    fn the_track_list_is_made_again_only_when_there_is_reason_to() {
        let p = |title: &str| Played { title: title.into(), path: format!("/music/{title}.mp3"), ..Default::default() };
        let tracks = [p("Made up B"), p("Made up A"), p("Another")];
        let (mut l, t) = (List::default(), Instant::now());
        assert!(!l.fresh("", t));
        // (A path without a drive is no whole path on Windows.)
        let mine = if cfg!(windows) { vec![] } else { vec!["Made up B.mp3".to_string()] };
        l.make(tracks.iter(), &mine, "made", t);
        let names: Vec<_> = l.found.iter().map(|(_, p)| p.title.as_str()).collect();
        assert_eq!(names, if cfg!(windows) { ["Made up A", "Made up B"] } else { ["Made up B", "Made up A"] });
        assert!(l.fresh("made", t + Duration::from_secs(1)));
        assert!(!l.fresh("made up", t + Duration::from_secs(1)) && !l.fresh("made", t + Duration::from_secs(3)));
        l.make([].iter(), &mine, "", t);
        assert!(l.none && l.found.is_empty());
    }

    /// 1:57 in Behind These Hazel Eyes: inside a drop nothing happens there; after a groove the drop hits.
    #[test]
    fn it_says_where_the_lights_hit() {
        let of = |part: fn(usize) -> Section| TrackParts { bars: (0..12).map(|i| (i as f64 * 2.0, part(i))).collect(), end_s: 24.0, ..Default::default() };
        let words = |p: &TrackParts| around(p, 2..6, Some("Dark, then the drop hits")).into_iter().map(|a| (a.0, a.2)).collect::<Vec<_>>();
        let was = of(|i| if (2..10).contains(&i) { Section::Drop } else { Section::Groove });
        assert_eq!(words(&was), [(4.0, "Dark, then the drop hits".into()), (12.0, "Still the same drop, nothing changes".into()), (20.0, "A groove look".into())]);
        let now = was.corrected(&[Mine { from_s: 4.0, to_s: 12.0, part: Section::Melodic }]);
        assert_eq!(words(&now)[1], (12.0, "Dark, then the drop hits".into()));
        // At the end of the track there is nothing more to say.
        assert_eq!(around(&was, 10..12, None).len(), 1);
    }
}
