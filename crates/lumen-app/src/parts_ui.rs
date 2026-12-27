//! Putting a track's parts right: the whole track with the parts Kickline
//! worked out under it. Drag across the music to mark a stretch, then say
//! what it is (`my_parts` keeps it). Opened from the strip at the top of Live
//! for the track that is playing, or from Setup › Music for any other.

use crate::looks::choice;
use crate::rekordbox::{Loaded, Played};
use crate::{stage, theme, util, Mode, Page, View};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use lumen_core::choreography::BeforeDrop;
use lumen_core::trackparts::{self, Mine, TrackParts};
use lumen_core::{playbook, Section, StageRole};
use std::ops::Range;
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
}

impl Open {
    fn new(track: Loaded) -> Box<Open> {
        Box::new(Open { track, marked: None, fixed: None, drawn: Vec::new(), tried: 0, problem: None })
    }
}

/// The track the lights follow, if its parts can be put right.
fn playing(v: &View) -> Option<Loaded> {
    v.e.track_lock.as_ref().filter(|l| l.place_known).map(|l| l.track.clone()).filter(|t| t.parts.own().is_some())
}

/// Open the track that is playing.
pub fn open_playing(v: &mut View) {
    if let Some(t) = playing(v) {
        open(v, Showing::Track(Open::new(t)));
    }
}

/// Choose a track of the library.
pub fn open_library(v: &mut View) {
    open(v, Showing::Pick);
}

fn open(v: &mut View, show: Showing) {
    let back = (v.s.mode, v.s.page);
    v.s.parts = Some(State { show, back, search: String::new(), list: List::default() });
    v.s.mode = Mode::Play;
}

/// The line in the menu of the strip on Live.
pub fn menu(v: &mut View, ui: &mut egui::Ui) {
    let can = playing(v).is_some();
    let b = ui.add_enabled(can, egui::Button::new("Correct this track's parts…"));
    if b.on_disabled_hover_text("Once Kickline knows the track and has measured its music file").clicked() {
        open_playing(v);
        ui.close();
    }
}

pub fn ui(v: &mut View, ui: &mut egui::Ui) {
    let Some(mut s) = v.s.parts.take() else { return };
    let mut next = None;
    // (While searching, Escape clears the search first.)
    let escape = s.search.is_empty() && ui.input(|i| i.key_pressed(egui::Key::Escape));
    let stay = !escape & match &mut s.show {
        Showing::Pick => pick(v, ui, &mut s.search, &mut s.list, &mut next),
        Showing::Wait(name, ready) => wait(ui, name, ready, &mut next),
        Showing::Track(o) => track(v, ui, o),
    };
    if let Some(n) = next {
        s.show = n;
    }
    if stay {
        v.s.parts = Some(s);
    } else {
        (v.s.mode, v.s.page) = s.back;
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
fn pick(v: &mut View, ui: &mut egui::Ui, search: &mut String, list: &mut List, next: &mut Option<Showing>) -> bool {
    let t = theme::current();
    let stay = title(ui, "Correct a track's parts", "Pick a track. Kickline keeps what you change for when it plays.", "Done", |_| {});
    util::search_box(ui, search, "Search your tracks");
    ui.add_space(8.0);
    let now = Instant::now();
    if !list.fresh(search, now) {
        let library = v.s.rekordbox.lock().ok().map(|rb| rb.library.clone());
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
                *next = Some(ready(v, p));
            }
        }
    });
    stay
}

/// A track of the library, made ready behind the page.
fn ready(v: &View, p: &Played) -> Showing {
    let (cell, p, status) = (Arc::new(OnceLock::new()), p.clone(), v.s.rekordbox.clone());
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

const WAVE_H: f32 = 190.0;
const BAND_H: f32 = 30.0;

fn track(v: &mut View, ui: &mut egui::Ui, o: &mut Open) -> bool {
    let t = theme::current();
    let (Some(own), Some(parts)) = (o.track.parts.own().cloned(), o.track.parts.get()) else { return false };
    let mine = o.track.parts.mine();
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
        music(v, ui, o, &parts, &mine);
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
    if let Some(bars) = o.marked.clone() {
        ui.columns(2, |c| {
            card(&mut c[0], Some(186.0), &mut |ui| now = now.take().or(stretch(v, ui, o, &own, &parts, &mine, bars.clone())));
            card(&mut c[1], Some(186.0), &mut |ui| lights(v, ui, &parts, bars.clone()));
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
fn music(v: &mut View, ui: &mut egui::Ui, o: &mut Open, parts: &TrackParts, mine: &[Mine]) {
    let t = theme::current();
    let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), WAVE_H + BAND_H + 28.0), Sense::click_and_drag());
    let wave = Rect::from_min_size(rect.min, Vec2::new(rect.width(), WAVE_H));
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
    }
    if let Some(at) = r.interact_pointer_pos().filter(|_| r.clicked()) {
        let s = ((at.x - rect.left()) / rect.width()) as f64 * long;
        o.marked = parts.stretches().into_iter().map(|s| s.0).find(|b| parts.bar_s(b.start) <= s && s < parts.bar_s(b.end)).or(o.marked.take());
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
        crate::wave::column(&p, wave, at, 1.0, *h, if bright { 1.0 } else { 0.5 }, t.bg);
    }
    if o.drawn.is_empty() {
        p.text(wave.center(), Align2::CENTER_CENTER, "Getting the waveform…", FontId::proportional(t.text_size), t.weak);
    }

    let ink = Color32::from_rgb(16, 18, 22);
    let mut last_time = f32::MIN;
    for (bars, part) in parts.stretches() {
        let (a, b) = (parts.bar_s(bars.start), parts.bar_s(bars.end));
        let b_rect = Rect::from_min_max(Pos2::new(x(a) + 1.0, band.top()), Pos2::new((x(b) - 1.0).max(x(a) + 2.0), band.bottom()));
        p.rect_filled(b_rect, 4.0, stage::section_color(part));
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
    let pos = v.e.track_lock.as_ref().filter(|l| l.place_known && l.track.content_id == o.track.content_id).map(|l| l.pos_s(std::time::Instant::now(), 0.0) as f64);
    if let Some(s) = pos.filter(|s| *s < long) {
        p.rect_filled(Rect::from_min_max(Pos2::new(x(s) - 1.0, wave.top()), Pos2::new(x(s) + 1.0, band.bottom())), 0.0, Color32::WHITE);
        let g = p.layout_no_wrap(format!("playing {}", clock(s)), theme::bold(t.text_size - 3.0), t.text);
        let left = if x(s) + g.size().x + 16.0 > rect.right() { x(s) - g.size().x - 14.0 } else { x(s) + 5.0 };
        let tag = Rect::from_min_size(Pos2::new(left, wave.top() + 2.0), g.size() + Vec2::new(10.0, 2.0));
        p.rect_filled(tag, 3.0, t.panel.gamma_multiply(0.86));
        p.galley(tag.min + Vec2::new(5.0, 1.0), g, t.text);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    }
}

/// A small pencil: changed by hand.
fn pencil(p: &egui::Painter, c: Pos2, colour: Color32) {
    let at = |along: f32, off: f32| c + Vec2::new(0.707 * (along - off), -0.707 * (along + off));
    p.add(egui::Shape::convex_polygon(vec![at(-3.0, -2.0), at(6.0, -2.0), at(6.0, 2.0), at(-3.0, 2.0)], colour, Stroke::NONE));
    p.add(egui::Shape::convex_polygon(vec![at(-3.8, -2.0), at(-3.8, 2.0), at(-7.5, 0.0)], colour, Stroke::NONE));
}

/// The stretch marked: what it is, and where it starts and ends. Some: what is said of the track now.
fn stretch(v: &mut View, ui: &mut egui::Ui, o: &mut Open, own: &TrackParts, parts: &TrackParts, mine: &[Mine], bars: Range<usize>) -> Option<Vec<Mine>> {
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
            if let Some(id) = is.and_then(|p| look_for(v, p, o.tried)) {
                o.tried += 1;
                crate::looks::try_on_the_lights(v, &id);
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
fn look_for(v: &View, part: Section, n: usize) -> Option<String> {
    let d = &v.e.comp.director;
    let own = d.stage_looks.iter().filter(|l| l.on && l.section == part && !(d.flash_safe && l.strobe())).map(|l| l.engine_id());
    let theirs = playbook::looks_for(part).filter(|l| !d.off_looks.iter().any(|o| o == l.id) && !(d.flash_safe && l.strobe())).map(|l| l.id.to_string());
    let all: Vec<String> = own.chain(theirs).collect();
    (!all.is_empty()).then(|| all[n % all.len()].clone())
}

/// What the lights do around the stretch marked, in words.
fn lights(v: &View, ui: &mut egui::Ui, parts: &TrackParts, bars: Range<usize>) {
    let t = theme::current();
    ui.label(RichText::new("What the lights do").font(theme::bold(t.text_size + 2.0)));
    ui.add_space(6.0);
    let d = &v.e.comp.director;
    let eyes = !v.e.output.roles.direct(StageRole::Eyes, &v.e.output.group_names()).is_empty();
    let before = match d.before_drop {
        BeforeDrop::Nothing => None,
        BeforeDrop::Eyes if eyes => Some("Only the eyes"),
        _ => Some("Dark"),
    }
    .map(|w| format!("{w} for {} before it, then the drop hits", match d.before_drop_beats { 1 => "a beat", 4 => "a bar", _ => "two beats" }));
    for (at, part, words) in around(parts, bars, before.as_deref()) {
        ui.horizontal(|ui| {
            ui.set_min_height(28.0);
            util::dot(ui, stage::section_color(part));
            ui.allocate_ui_with_layout(Vec2::new(44.0, 28.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_width(44.0);
                ui.label(RichText::new(clock(at)).font(theme::bold(t.text_size)));
            });
            ui.add(egui::Label::new(words).truncate());
        });
    }
    ui.add_space(4.0);
    ui.label(RichText::new("With Auto on. The lights carry on while you do this, and a change to the part that is playing shows at once.").color(t.weak).size(t.text_size - 2.0));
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
