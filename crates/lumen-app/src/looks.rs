//! Looks: the one page where everything Auto may play is chosen. A card for
//! each built-in look and each effect file (from the library, or your own),
//! with the thing itself moving in it; filters by part of the song with a
//! count for each; a warning when a part has nothing on; what is live now,
//! with Skip and Never use; and the selected one large, on your own stage.
//!
//! The grid, the filters, the counts, the warning and the live bar follow a
//! test user's page ("Auto's effects"); selecting before switching, the
//! large preview and the stars follow the mock-up made for the redesign.

use crate::ahead::{self, Coming, Sight};
use crate::{auto, clips, stage, stage_look_ui, theme, View};
use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use lumen_core::fx::registry;
use lumen_core::stage_look::{self, StageLook};
use lumen_core::{playbook, Director, DirectorSettings, Paint, Section};
use std::collections::BTreeMap;

const CARD: Vec2 = Vec2::new(168.0, 132.0);
/// The least the large one gets: it takes whatever the cards leave.
const DETAIL_W: f32 = 320.0;
const GAP: f32 = 8.0;
pub const SLOW_BREATHE: &str = "Slow breathe";
/// Bars one calm look stays between tracks.
const CALM_BARS: u32 = (lumen_core::director::CALM_BEATS / 4.0) as u32;

/// One card: a built-in look, or an effect file.
#[derive(Clone, Debug)]
pub struct Item {
    /// "look:<id>" or "fx:<id>".
    pub id: String,
    pub title: String,
    /// An effect file (from the library, or your own), not a built-in look.
    pub yours: bool,
    /// One of the stage's own.
    pub own: bool,
    /// The parts of a song it suits, as `Section::ALL`.
    pub suits: [bool; 5],
    pub strobes: bool,
    /// Auto may play it.
    pub on: bool,
    /// Starred: Auto plays it twice as often.
    pub fav: bool,
    /// A card of the Between tracks tab.
    pub calm: bool,
    /// The only one on between tracks: it can't be switched off.
    pub stays_on: bool,
    /// What it is made of, in a few words.
    pub inside: String,
}

impl Item {
    /// "Groove, Drop".
    fn parts(&self) -> String {
        let parts: Vec<_> = Section::ALL.iter().zip(self.suits).filter(|(_, s)| *s).map(|(n, _)| n.name()).collect();
        if parts.is_empty() { "Calm".into() } else { parts.join(", ") }
    }

    /// Built-in looks for a part of a song can be starred.
    fn can_star(&self) -> bool {
        !self.yours && !self.calm
    }
}

/// The large picture as last worked out: when, of what, and every light's colour.
#[derive(Clone, Debug, Default)]
pub struct Rig {
    at: f64,
    of: String,
    lights: Vec<Vec<[u8; 3]>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Show {
    #[default]
    All,
    On,
    Starred,
    Yours,
    /// Those that belong to this stage.
    Stage,
}

/// What the page remembers while the app is open.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The part of the song shown (as `Section::ALL`), or every part.
    pub part: Option<usize>,
    /// The "Between tracks" tab is open instead.
    pub between: bool,
    pub show: Show,
    pub search: String,
    pub selected: Option<String>,
    /// The one selected on the Between tracks tab.
    pub calm_selected: Option<String>,
    pub rig: Rig,
    /// The small pictures of the stage's own looks.
    pub small: BTreeMap<String, Rig>,
    /// One of the stage's own being made or changed: it has the page to itself.
    pub editing: Option<stage_look_ui::Editing>,
    /// The one last switched off with "Never use" (id, title), for Undo.
    pub removed: Option<(String, String)>,
}

/// Can Auto really play it: on, and not kept out by Flash-safe.
fn usable(item: &Item, flash_safe: bool) -> bool {
    item.on && !(flash_safe && item.strobes)
}

/// The parts of a song Auto has nothing it may play in.
pub fn empty_parts(items: &[Item], flash_safe: bool) -> Vec<usize> {
    (0..Section::ALL.len()).filter(|&p| !items.iter().any(|i| i.suits[p] && usable(i, flash_safe))).collect()
}

fn matches(state: &State, item: &Item) -> bool {
    let search = state.search.trim().to_lowercase();
    state.part.is_none_or(|p| item.suits[p])
        && match state.show {
            Show::All => true,
            Show::On => item.on,
            Show::Starred => item.fav,
            Show::Yours => item.yours,
            Show::Stage => item.own,
        }
        && (search.is_empty() || item.title.to_lowercase().contains(&search))
}

/// Is this look allowed: neither it nor an effect in it is switched off.
fn look_on(d: &DirectorSettings, l: &playbook::Look) -> bool {
    !d.off_looks.iter().any(|o| o == l.id) && !l.moves().any(|m| d.off_effects.iter().any(|o| o == m.effect))
}

/// Switch one built-in look on or off. Shows saved before this page could
/// have a whole effect switched off (the old tick list), which kept every
/// look using it out: switching one of those looks on switches the others
/// off by name first, so that only the one clicked comes on.
pub fn allow_look(d: &mut DirectorSettings, id: &str, on: bool) {
    let Some(look) = playbook::find(id) else { return };
    if !on {
        if !d.off_looks.iter().any(|o| o == id) {
            d.off_looks.push(id.to_string());
        }
        return;
    }
    let blocked: Vec<&'static str> = look.moves().map(|m| m.effect).filter(|e| d.off_effects.iter().any(|o| o == e)).collect();
    for effect in blocked {
        for l in playbook::LOOKS.iter().filter(|l| l.uses(effect)) {
            if !d.off_looks.iter().any(|o| o == l.id) {
                d.off_looks.push(l.id.to_string());
            }
        }
        d.off_effects.retain(|o| o != effect);
    }
    d.off_looks.retain(|o| o != id);
}

/// Switch a card on or off, whichever kind it is.
pub fn allow(d: &mut DirectorSettings, id: &str, on: bool) {
    if let Some(look) = id.strip_prefix("look:") {
        allow_look(d, look, on);
    } else if let Some(file) = id.strip_prefix("fx:") {
        d.library_effects.retain(|x| x != file);
        if on {
            d.library_effects.push(file.to_string());
        }
    } else if let Some(l) = own_mut(d, id) {
        l.on = on;
    }
}

/// One of the stage's own, by its card.
fn own_mut<'a>(d: &'a mut DirectorSettings, id: &str) -> Option<&'a mut StageLook> {
    let own = id.strip_prefix(stage_look::PREFIX)?;
    d.stage_looks.iter_mut().find(|l| l.id == own)
}

fn star(d: &mut DirectorSettings, id: &str, on: bool) {
    if let Some(look) = id.strip_prefix("look:") {
        d.fav_looks.retain(|x| x != look);
        if on {
            d.fav_looks.push(look.to_string());
        }
    } else if let Some(l) = own_mut(d, id) {
        l.fav = on;
    }
}

/// "Groove · Sweep": several parts have a Radar, a Bloom and a Bounce.
pub fn look_name(l: &playbook::Look) -> String {
    format!("{} · {}", l.section.name(), auto::look_title(l.id))
}

fn made_of(l: &playbook::Look) -> String {
    l.moves().map(|m| lumen_core::scenes::shown(m.effect)).collect::<Vec<_>>().join(" + ")
}

fn file_inside(e: &lumen_core::fx::EffectFile) -> String {
    format!("{} ({})", e.about, e.tags.role.name().to_lowercase())
}

fn items(v: &View) -> Vec<Item> {
    let d = &v.e.comp.director;
    // (The stage's own come first: there are few, and they are this stage's.)
    let groups = v.e.output.group_names();
    let own = d.stage_looks.iter().filter(|l| l.fits(&groups)).map(|l| Item {
        id: l.engine_id(),
        title: l.name.clone(),
        yours: false,
        own: true,
        suits: Section::ALL.map(|s| s == l.section),
        strobes: l.strobe(),
        on: l.on,
        fav: l.fav,
        calm: false,
        stays_on: false,
        inside: stage_look_ui::made_of(l),
    });
    let looks = playbook::LOOKS.iter().map(|l| Item {
        id: format!("look:{}", l.id),
        title: auto::look_title(l.id),
        yours: false,
        own: false,
        suits: Section::ALL.map(|s| s == l.section),
        strobes: l.strobe(),
        on: look_on(d, l),
        fav: d.fav_looks.iter().any(|f| f == l.id),
        calm: false,
        stays_on: false,
        inside: made_of(l),
    });
    let files = registry::all();
    let files = files.iter().map(|e| Item {
        id: format!("fx:{}", e.id),
        title: e.name.clone(),
        yours: true,
        own: false,
        suits: Section::ALL.map(|s| e.tags.suits(s)),
        strobes: e.tags.strobe,
        on: d.library_effects.contains(&e.id),
        fav: false,
        calm: false,
        stays_on: false,
        inside: file_inside(e),
    });
    own.chain(looks).chain(files).collect()
}

/// What Auto is playing: its card's id and its name in full.
pub fn live(v: &View) -> Option<(String, String)> {
    let name = &v.e.comp.director_rt.look_name;
    // (Slow breathe has a card on the Between tracks tab only. In a part of a song it means nothing is on.)
    if !v.e.comp.director.on || name.is_empty() || (name == playbook::IDLE.id && !v.e.comp.idle && !v.e.comp.director_rt.trying()) {
        return None;
    }
    let own_or_file = name.starts_with(stage_look::PREFIX) || name.starts_with("fx:");
    Some((if own_or_file { name.clone() } else { format!("look:{name}") }, named(v, name)?))
}

/// A look's name in full, from what the engine calls it.
pub fn named(v: &View, name: &str) -> Option<String> {
    if name == playbook::IDLE.id {
        return Some(SLOW_BREATHE.to_string());
    }
    if let Some(l) = playbook::find(name) {
        return Some(look_name(l));
    }
    if let Some(own) = name.strip_prefix(stage_look::PREFIX) {
        return Some(v.e.comp.director.stage_looks.iter().find(|l| l.id == own).map_or("New look".to_string(), |l| format!("{} · {}", l.section.name(), l.name)));
    }
    let file = name.strip_prefix("fx:")?;
    Some(registry::all().iter().find(|e| e.id == file).map_or(file.to_string(), |e| e.name.clone()))
}

/// "Never use this": switched off for good, and Auto moves on at once. Undo brings it back.
pub fn never_use_live(v: &mut View) {
    if let Some((id, title)) = live(v) {
        v.e.pressed("never use", &id);
        allow(&mut v.e.comp.director, &id, false);
        v.e.comp.director_rt.let_go();
        v.s.looks.removed = Some((id, title));
    }
}

pub fn undo_never(v: &mut View) {
    if let Some((id, _)) = v.s.looks.removed.take() {
        v.e.pressed("undo never use", &id);
        allow(&mut v.e.comp.director, &id, true);
    }
}

/// The moving picture of a card, small.
fn frame_of(id: &str, beat: f64, audio: &lumen_core::AudioBands, pal: &[[f32; 3]; 4]) -> Option<lumen_core::Frame> {
    if let Some(l) = id.strip_prefix("look:").and_then(playbook::find_any) {
        return Some(auto::look_frame(l, beat, audio, pal));
    }
    let file = id.strip_prefix("fx:")?;
    let e = registry::ready(file)?;
    Some(clips::thumb_effect(&e, &BTreeMap::new(), Paint::Slot(1), beat, audio, pal))
}

/// A five-pointed star, outlined or filled.
pub(crate) fn paint_star(p: &egui::Painter, c: egui::Pos2, r: f32, filled: bool, colour: Color32) {
    let pt = |k: usize| {
        let a = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 5.0;
        c + Vec2::new(a.cos(), a.sin()) * if k % 2 == 0 { r } else { r * 0.42 }
    };
    let pts: Vec<egui::Pos2> = (0..10).map(pt).collect();
    if filled {
        // The middle, and a triangle for each point.
        p.add(egui::Shape::convex_polygon((0..5).map(|k| pts[k * 2 + 1]).collect(), colour, Stroke::NONE));
        for k in 0..5 {
            p.add(egui::Shape::convex_polygon(vec![pts[(k * 2 + 9) % 10], pts[k * 2], pts[k * 2 + 1]], colour, Stroke::NONE));
        }
    }
    p.add(egui::Shape::closed_line(pts, Stroke::new(1.2, colour)));
}

/// A small on/off switch. True when clicked.
fn switch(ui: &mut egui::Ui, rect: Rect, id: egui::Id, item: &Item, blocked: bool) -> bool {
    let on = item.on;
    let t = theme::current();
    let r = ui.interact(rect, id, Sense::click());
    let p = ui.painter();
    let fill = if on && blocked { t.warn } else if on { t.ok } else { t.raised };
    p.rect_filled(rect, rect.height() / 2.0, fill);
    let knob = if on { rect.right() - rect.height() / 2.0 } else { rect.left() + rect.height() / 2.0 };
    p.circle_filled(egui::pos2(knob, rect.center().y), rect.height() / 2.0 - 2.5, if on { Color32::BLACK } else { t.weak });
    let says = match (item.stays_on, on) {
        (true, _) => STAYS_ON,
        (_, true) => "On: Auto may play it. Click to switch it off.",
        (_, false) => "Off: Auto never picks it. Click to switch it on.",
    };
    r.on_hover_text(says).clicked() && !item.stays_on
}

/// The song's next part, once it is near, or when no other look comes before
/// it: only while the lights follow the track, whose own parts say so.
pub fn part_soon(v: &View) -> Option<Coming> {
    match v.e.sight(std::time::Instant::now()) {
        Sight::Track(a) if !v.e.comp.idle => ahead::coming(&a.parts, a.pos_s, a.end_s()).first().copied().filter(|c| c.bars <= ahead::SOON_BARS || v.e.comp.director_rt.next_in_bars.is_none()),
        _ => None,
    }
}

/// What comes next, in a line: when the look changes, or why it stays.
pub fn next_words(v: &View) -> String {
    let (idle, listening, held) = (v.e.comp.idle, v.e.comp.sections.listening(), v.e.comp.director_rt.hold);
    let next = v.e.comp.director_rt.next_in_bars.filter(|_| !idle && listening);
    match (held, next) {
        (true, _) => "Held: this look stays until you release it".to_string(),
        _ if idle && Director::calm_now(&v.e.comp.director).len() > 1 => format!("Another calm look about every {CALM_BARS} bars, until the music is back"),
        _ if idle => "Until the music is back".to_string(),
        _ if live(v).is_none() && listening => "Switch something on for this part under Setup › Looks".to_string(),
        (_, Some(n)) if v.e.comp.director_rt.trying() => format!("Trying it: Auto goes on in {n} bar{}, or with the next part", if n == 1 { "" } else { "s" }),
        (_, Some(1)) => "Next look in 1 bar".to_string(),
        (_, Some(n)) => format!("Next look in {n} bars"),
        _ => "The next look comes with the next part of the song".to_string(),
    }
}

/// What is playing now, with Hold, Skip and Never use. The same on Play and
/// here; its height never changes, so nothing under it moves about.
pub fn live_bar(v: &mut View, ui: &mut egui::Ui) {
    let t = theme::current();
    let on = v.e.comp.director.on;
    let now = live(v);
    let sec = v.e.comp.sections.current();
    let listening = v.e.comp.sections.listening();
    let held = v.e.comp.director_rt.hold;
    let idle = v.e.comp.idle;
    egui::Frame::new().fill(t.panel).stroke(crate::theme::edge()).corner_radius(t.radius).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(50.0);
        // In a narrow panel (the Play screen) the buttons get a line of their own.
        let narrow = ui.available_width() < 520.0;
        let buttons = |v: &mut View, ui: &mut egui::Ui| {
            let can = on && now.is_some() && !idle;
            if ui.add_enabled(on, egui::Button::new(if held { "Release hold" } else { "Hold" })).on_hover_text("Keep this look until you release it (H)").clicked() {
                v.e.set_hold(!held);
            }
            if ui.add_enabled(can && !held, egui::Button::new("Skip")).on_hover_text("Move on to another look for this part now").clicked() {
                v.e.skip_look();
            }
            if ui.add_enabled(can, egui::Button::new("Never use")).on_hover_text("Switch this off for good: Auto moves on now and never picks it again. Undo brings it back.").clicked() {
                never_use_live(v);
            }
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new("LIVE NOW").font(theme::bold(t.text_size - 1.0)).color(t.accent));
            if !on {
                ui.label(RichText::new("Auto is off. Press A to turn it on.").color(t.weak));
            } else if idle || !listening {
                ui.label(RichText::new("Between tracks").color(BETWEEN));
                ui.label(RichText::new(now.as_ref().map_or(SLOW_BREATHE, |n| &n.1)).color(t.text));
            } else if let Some((id, title)) = &now {
                crate::util::dot(ui, stage::section_color(sec));
                ui.label(RichText::new(title).font(theme::bold(t.text_size)));
                if id.starts_with("fx:") {
                    ui.label(RichText::new("effect file, by itself").color(t.weak).size(t.text_size - 2.0));
                }
            } else {
                ui.label(RichText::new("Nothing is on for this part: the lights idle.").color(t.warn));
            }
            if !narrow {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // (Laid out from the right, so in the same order as when on their own line.)
                    ui.allocate_ui_with_layout(Vec2::new(250.0, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| buttons(v, ui));
                });
            }
        });
        if narrow {
            ui.horizontal(|ui| buttons(v, ui));
        }
        ui.horizontal(|ui| {
            if let Some((_, title)) = v.s.looks.removed.clone() {
                ui.label(RichText::new(format!("Switched off: {title}")).color(t.warn).size(t.text_size - 2.0));
                if ui.small_button("Undo").clicked() {
                    undo_never(v);
                }
            } else if on {
                let words = next_words(v);
                ui.label(RichText::new(words).color(t.weak).size(t.text_size - 2.0));
            } else {
                ui.label(RichText::new(" ").size(t.text_size - 2.0));
            }
        });
    });
}

pub const BETWEEN: Color32 = Color32::from_rgb(70, 200, 190);

/// One card's clicks, or the detail panel's.
#[derive(Default)]
struct Clicked {
    select: Option<String>,
    /// Switch it on or off.
    flip: Option<(String, bool)>,
    star: Option<(String, bool)>,
    /// Play it on the lights now.
    try_it: Option<String>,
    /// Change one of the stage's own.
    edit: Option<String>,
}

/// The moment the pictures are drawn for.
struct Moment {
    beat: f64,
    audio: lumen_core::AudioBands,
    pal: [[f32; 3]; 4],
    flash_safe: bool,
    live: Option<String>,
    selected: Option<String>,
}

/// Why something can't be tried on the lights just now, if it can't.
fn not_to_try(item: &Item, flash_safe: bool) -> Option<&'static str> {
    (flash_safe && item.strobes).then_some("It strobes, and Flash-safe is on. Switch Flash-safe off to try it.")
}

/// What the engine calls a card's look or effect.
fn engine_id(id: &str) -> &str {
    id.strip_prefix("look:").unwrap_or(id)
}

/// Setup › Looks.
pub fn page(v: &mut View, ui: &mut egui::Ui) {
    if v.s.looks.editing.is_some() {
        stage_look_ui::page(v, ui);
        return;
    }
    let t = theme::current();
    let items = items(v);
    let flash_safe = v.e.comp.director.flash_safe;
    ui.label(RichText::new("Looks").font(theme::bold(t.text_size + 6.0)));
    ui.label(RichText::new("Auto only plays what is on. Click one to see it large; use its switch to turn it on or off.").color(t.weak));
    ui.add_space(6.0);
    live_bar(v, ui);
    ui.add_space(4.0);

    // Always one line high, so the page doesn't jump when the warning comes and goes.
    let missing = empty_parts(&items, flash_safe);
    let warning = if missing.is_empty() {
        String::new()
    } else {
        let names: Vec<_> = missing.iter().map(|&p| Section::ALL[p].name()).collect();
        format!("Nothing is on for: {}. Auto will idle there until you switch something on.", names.join(", "))
    };
    ui.label(RichText::new(if warning.is_empty() { " " } else { &warning }).color(t.warn));

    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Part of the song").color(t.weak));
        if ui.selectable_label(!v.s.looks.between && v.s.looks.part.is_none(), "Any").clicked() {
            (v.s.looks.part, v.s.looks.between) = (None, false);
        }
        for (p, sec) in Section::ALL.iter().enumerate() {
            let n = items.iter().filter(|i| i.suits[p] && usable(i, flash_safe)).count();
            let chosen = !v.s.looks.between && v.s.looks.part == Some(p);
            let text = RichText::new(format!("{} ({n})", sec.name()));
            let text = if n == 0 && !chosen { text.color(t.warn) } else { text };
            if ui.selectable_label(chosen, text).on_hover_text(sec.note()).clicked() {
                (v.s.looks.part, v.s.looks.between) = (Some(p), false);
            }
        }
        // (Its own colour only while it isn't chosen: it can't be read on the chosen one's fill.)
        let text = RichText::new("Between tracks");
        let text = if v.s.looks.between { text } else { text.color(BETWEEN) };
        if ui.selectable_label(v.s.looks.between, text).on_hover_text("What plays when the music has stopped").clicked() {
            v.s.looks.between = true;
        }
    });
    if v.s.looks.between {
        between_tracks(v, ui);
        return;
    }
    let mut bulk = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Show").color(t.weak));
        for (show, name) in [(Show::All, "All"), (Show::On, "Only on"), (Show::Starred, "Starred"), (Show::Yours, "Library and yours")] {
            ui.selectable_value(&mut v.s.looks.show, show, name);
        }
        let own = items.iter().filter(|i| i.own).count();
        ui.selectable_value(&mut v.s.looks.show, Show::Stage, format!("This stage ({own})")).on_hover_text("Looks made for this stage. They are saved in its stage profile.");
        ui.add(egui::TextEdit::singleline(&mut v.s.looks.search).hint_text("Search").desired_width(130.0));
        if v.s.looks.show == Show::Stage {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let some = !v.e.output.group_names().is_empty();
                let b = ui.add_enabled(some, egui::Button::new("+ New look for this stage"));
                if b.on_disabled_hover_text("This stage has no groups yet. Make them under Design \u{203A} Stage first.").clicked() {
                    stage_look_ui::start_new(v, v.s.looks.part);
                }
            });
            return;
        }
        ui.separator();
        if ui.button("Turn shown on").on_hover_text("Switch on every one the filters show, also those further down").clicked() {
            bulk = Some(true);
        }
        if ui.button("Turn shown off").on_hover_text("Switch off every one the filters show, also those further down").clicked() {
            bulk = Some(false);
        }
    });
    ui.add_space(6.0);

    let shown: Vec<&Item> = items.iter().filter(|i| matches(&v.s.looks, i)).collect();
    if let Some(on) = bulk {
        for i in shown.iter().filter(|i| i.on != on) {
            allow(&mut v.e.comp.director, &i.id, on);
        }
    }
    let picked = v.s.looks.selected.clone();
    let clicked = cards_and_detail(v, ui, &items, &shown, picked);
    if let Some(id) = clicked.select {
        v.s.looks.selected = Some(id);
    }
    if let Some((id, on)) = clicked.flip {
        if v.s.looks.removed.as_ref().is_some_and(|r| r.0 == id) {
            v.s.looks.removed = None;
        }
        v.e.pressed(if on { "allow" } else { "never use" }, &id);
        allow(&mut v.e.comp.director, &id, on);
    }
    if let Some((id, on)) = clicked.star {
        star(&mut v.e.comp.director, &id, on);
    }
    if let Some(id) = clicked.try_it {
        try_on_the_lights(v, &id);
    }
    if let Some(own) = clicked.edit.as_deref().and_then(|id| id.strip_prefix(stage_look::PREFIX)) {
        stage_look_ui::start_editing(v, own);
    }
}

pub fn try_on_the_lights(v: &mut View, id: &str) {
    if !v.e.comp.director.on {
        auto::toggle_auto(v);
    }
    v.e.play_scene(engine_id(id));
}

/// The cards of `shown` in a grid, and the one picked (or live, or the first) large beside them.
fn cards_and_detail(v: &mut View, ui: &mut egui::Ui, all: &[Item], shown: &[&Item], picked: Option<String>) -> Clicked {
    let t = theme::current();
    let mut clicked = Clicked::default();
    let live = live(v).map(|l| l.0);
    let there = |id: &String| all.iter().any(|i| &i.id == id);
    let selected = picked.filter(there).or_else(|| live.clone().filter(there)).or_else(|| shown.first().map(|i| i.id.clone()));
    let beat = v.e.comp.beat;
    let now = Moment { beat, audio: v.e.bands, pal: v.e.comp.palettes.current(beat), flash_safe: v.e.comp.director.flash_safe, live, selected };
    let height = ui.available_height();
    let places = (stage::mini_places(&v.e.output), stage::lights_shape(v));
    // As many cards across as fit beside it (with room for the scroll bar), so no strip is left empty.
    let across = ((ui.available_width() - DETAIL_W - 20.0) / (CARD.x + GAP)).floor().max(1.0);
    let grid_w = across * (CARD.x + GAP) + 8.0;
    let detail_w = (ui.available_width() - grid_w - 12.0).max(DETAIL_W);
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(grid_w, height), egui::Layout::top_down(egui::Align::Min), |ui| {
            if shown.is_empty() {
                let none = v.s.looks.show == Show::Stage && !all.iter().any(|i| i.own);
                ui.label(RichText::new(if none { "This stage has no looks of its own yet. Press \"New look for this stage\" to make one." } else { "Nothing matches. Clear the search or the filters." }).color(t.weak));
            }
            egui::ScrollArea::vertical().id_salt("looks_grid").auto_shrink([false, false]).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(GAP);
                    for item in shown {
                        card(v, ui, item, &now, &places, &mut clicked);
                    }
                });
                if v.s.looks.show == Show::Stage && !shown.is_empty() {
                    ui.label(RichText::new("Auto plays these only on this stage, about every third look in their part. They are saved in the stage profile: load another stage and they go with this one.").color(t.weak).size(t.text_size - 2.0));
                }
            });
        });
        ui.add_space(4.0);
        ui.allocate_ui_with_layout(Vec2::new(detail_w, height), egui::Layout::top_down(egui::Align::Min), |ui| {
            if let Some(item) = now.selected.as_ref().and_then(|s| all.iter().find(|i| &i.id == s)) {
                detail(v, ui, item, &now, height, &mut clicked);
            }
        });
    });
    clicked
}

/// The stage, small, with one of its own looks on it: worked out ten times a second.
fn small_picture<'a>(v: &'a mut View, id: &str, section: Section, time: f64) -> &'a Rig {
    let lights = v.s.looks.small.get(id).is_none_or(|r| time - r.at > 0.1 || r.lights.len() != v.e.output.fixtures.len()).then(|| v.e.lights_of(id, section, 0.0));
    let rig = v.s.looks.small.entry(id.to_string()).or_default();
    if let Some(lights) = lights {
        *rig = Rig { at: time, of: id.to_string(), lights };
    }
    rig
}

fn card(v: &mut View, ui: &mut egui::Ui, item: &Item, now: &Moment, places: &(Vec<Vec<(f32, f32)>>, f32), clicked: &mut Clicked) {
    let t = theme::current();
    let (rect, r) = ui.allocate_exact_size(CARD, Sense::click());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let is = |x: &Option<String>| x.as_deref() == Some(item.id.as_str());
    let (is_live, is_sel) = (is(&now.live), is(&now.selected));
    let blocked = now.flash_safe && item.strobes;
    let p = ui.painter_at(rect);
    p.rect_filled(rect, t.radius, t.panel);
    let pic = Rect::from_min_size(rect.min + Vec2::splat(6.0), Vec2::new(CARD.x - 12.0, 66.0));
    p.rect_filled(pic, 3.0, Color32::BLACK);
    if item.own {
        let section = shown_in(item, None, Section::Drop);
        let time = ui.input(|i| i.time);
        stage::paint_mini(&p, pic, places.1, &places.0, &small_picture(v, &item.id, section, time).lights);
    } else if let Some(f) = frame_of(&item.id, now.beat, &now.audio, &now.pal) {
        clips::paint_thumb(&p, pic, &f);
    }
    if !item.on || blocked {
        p.rect_filled(pic, 3.0, Color32::from_black_alpha(120));
    }
    if is_live {
        let tag = Rect::from_min_size(pic.right_top() + Vec2::new(-40.0, 4.0), Vec2::new(36.0, 17.0));
        p.rect_filled(tag, 3.0, t.accent);
        p.text(tag.center(), Align2::CENTER_CENTER, "LIVE", theme::bold(t.text_size - 4.0), t.on_accent);
    }
    if item.strobes {
        let b = Rect::from_min_size(pic.left_top() + Vec2::new(4.0, 4.0), Vec2::new(50.0, 17.0));
        p.rect_filled(b, 3.0, Color32::from_black_alpha(200));
        p.text(b.center(), Align2::CENTER_CENTER, "strobe", FontId::proportional(t.text_size - 4.0), t.warn);
    }
    let left = rect.left() + 8.0;
    let title = p.layout_no_wrap(item.title.clone(), theme::bold(t.text_size - 1.0), if item.on { t.text } else { t.weak });
    p.with_clip_rect(rect.shrink(6.0)).galley(egui::pos2(left, pic.bottom() + 4.0), title, t.text);
    let under = match (item.yours, item.calm) {
        (true, _) => format!("Library · {}", item.parts()),
        (false, true) => item.inside.clone(),
        (false, false) => item.parts(),
    };
    let under = p.layout_no_wrap(under, FontId::proportional(t.text_size - 4.0), t.weak);
    p.with_clip_rect(Rect::from_min_max(rect.min, egui::pos2(rect.right() - 6.0, rect.bottom()))).galley(egui::pos2(left, pic.bottom() + 22.0), under, t.weak);
    // The switch and the star have their own clicks; the rest of the card selects.
    let sw = Rect::from_min_size(egui::pos2(left, rect.bottom() - 24.0), Vec2::new(34.0, 18.0));
    if switch(ui, sw, ui.scope_id().with(("switch", &item.id)), item, blocked) {
        clicked.flip = Some((item.id.clone(), !item.on));
    }
    let p = ui.painter_at(rect);
    let (word, colour) = match (item.on, blocked) {
        (true, true) => ("Flash-safe", t.warn),
        (true, false) => ("On", t.ok),
        (false, _) => ("Off", t.weak),
    };
    let word = p.layout_no_wrap(word.to_string(), FontId::proportional(t.text_size - 3.5), colour);
    p.with_clip_rect(Rect::from_min_max(rect.min, egui::pos2(rect.right() - 26.0, rect.bottom()))).galley(egui::pos2(sw.right() + 6.0, sw.center().y - 7.0), word, colour);
    if item.can_star() {
        let st = Rect::from_center_size(egui::pos2(rect.right() - 16.0, sw.center().y), Vec2::splat(20.0));
        let sr = ui.interact(st, ui.scope_id().with(("star", &item.id)), Sense::click());
        paint_star(ui.painter(), st.center(), 8.0, item.fav, if item.fav { t.accent } else { t.weak });
        if sr.on_hover_text(if item.fav { "Starred: Auto plays it twice as often. Click to unstar." } else { "Star it and Auto plays it twice as often" }).clicked() {
            clicked.star = Some((item.id.clone(), !item.fav));
        }
    }
    let edge = if is_sel { Stroke::new(2.0, t.accent) } else if is_live { Stroke::new(2.0, t.accent.gamma_multiply(0.6)) } else if r.hovered() { Stroke::new(1.0, t.line) } else { Stroke::NONE };
    ui.painter().rect_stroke(rect, t.radius, edge, StrokeKind::Inside);
    if r.clicked() {
        clicked.select = Some(item.id.clone());
    }
}

/// The part of a song the large picture shows it in: the part picked above,
/// else the part playing, where it suits it.
fn shown_in(item: &Item, picked: Option<usize>, playing: Section) -> Section {
    let suits = |s: &Section| Section::ALL.iter().position(|x| x == s).is_some_and(|p| item.suits[p]);
    let picked = picked.map(|p| Section::ALL[p]);
    picked.filter(suits).or(Some(playing).filter(suits)).or_else(|| Section::ALL.into_iter().find(suits)).unwrap_or(Section::Pause)
}

fn detail(v: &mut View, ui: &mut egui::Ui, item: &Item, now: &Moment, height: f32, clicked: &mut Clicked) {
    let t = theme::current();
    egui::Frame::new().fill(t.panel).stroke(crate::theme::edge()).corner_radius(t.radius + 2).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        // Large, on the stage itself. Thirty times a second is plenty, and leaves the engine alone.
        let section = shown_in(item, v.s.looks.part, v.e.comp.sections.current());
        let time = ui.input(|i| i.time);
        let rig = &v.s.looks.rig;
        if time - rig.at > 0.032 || rig.of != item.id || rig.lights.len() != v.e.output.fixtures.len() {
            let lights = v.e.lights_of(engine_id(&item.id), section, 0.0);
            v.s.looks.rig = Rig { at: time, of: item.id.clone(), lights };
        }
        let w = ui.available_width();
        // As tall as leaves the words and buttons under it on the page.
        let size = Vec2::new(w, (height - 246.0).clamp(140.0, w));
        stage::paint_close_up(ui, v, &v.s.looks.rig.lights, size);
        ui.add_space(4.0);
        ui.label(RichText::new(&item.title).font(theme::bold(t.text_size + 3.0)));
        let what = match (item.yours, item.parts()) {
            (true, parts) => format!("Effect file · suits {parts}"),
            (false, parts) if item.own => format!("{parts} look, only on this stage"),
            (false, parts) => format!("{parts} look"),
        };
        ui.label(RichText::new(what).color(t.weak).size(t.text_size - 2.0));
        ui.label(RichText::new(&item.inside).color(t.weak).size(t.text_size - 2.0));
        ui.add_space(6.0);
        let blocked = now.flash_safe && item.strobes;
        ui.horizontal(|ui| {
            let text = RichText::new(if item.on { "On" } else { "Off" }).font(theme::bold(t.text_size)).color(if item.on { Color32::BLACK } else { t.weak });
            let b = egui::Button::new(text).fill(if item.on { t.ok } else { t.raised }).min_size(Vec2::new(64.0, 28.0));
            if ui.add_enabled(!item.stays_on, b).on_hover_text("Whether Auto may play it").on_disabled_hover_text(STAYS_ON).clicked() {
                clicked.flip = Some((item.id.clone(), !item.on));
            }
            if item.can_star() {
                // (The star is drawn: the app's font has no star in it on Windows.)
                let text = RichText::new(if item.fav { "      Starred" } else { "      Star" }).color(if item.fav { t.accent } else { t.text });
                let r = ui.add(egui::Button::new(text).min_size(Vec2::new(0.0, 28.0)));
                paint_star(ui.painter(), egui::pos2(r.rect.left() + 16.0, r.rect.center().y), 7.5, item.fav, if item.fav { t.accent } else { t.weak });
                if r.on_hover_text("A starred look plays twice as often").clicked() {
                    clicked.star = Some((item.id.clone(), !item.fav));
                }
            }
            if item.own && ui.add(egui::Button::new("Edit").min_size(Vec2::new(0.0, 28.0))).clicked() {
                clicked.edit = Some(item.id.clone());
            }
        });
        ui.add_space(6.0);
        let not = not_to_try(item, now.flash_safe);
        let why = not.unwrap_or("Plays it by itself on your lights now, on or off, until Auto's next change");
        if ui.add_enabled(not.is_none(), egui::Button::new("Try it on the lights now").min_size(Vec2::new(ui.available_width(), 30.0))).on_hover_text(why).on_disabled_hover_text(why).clicked() {
            clicked.try_it = Some(item.id.clone());
        }
        let (note, colour) = if blocked { ("It strobes, and Flash-safe is on: it won't play.", t.warn) } else { ("What each of your lights gets when it plays, at full brightness. Auto plays it dimmer in quiet parts.", t.weak) };
        ui.label(RichText::new(note).color(colour).size(t.text_size - 4.0));
    });
}

const STAYS_ON: &str = "At least one calm look stays on, so the room never goes dark. Switch another on first.";

/// Switch something on or off for between tracks. The last one on stays on.
fn allow_calm(d: &mut DirectorSettings, id: &str, on: bool) {
    let id = engine_id(id);
    let playing: Vec<String> = Director::calm_now(d).into_iter().map(str::to_string).collect();
    if on == playing.iter().any(|x| x == id) {
        return;
    }
    if on {
        // (Slow breathe plays when nothing in the list can: it says it is on, so it stays on.)
        if !playing.iter().any(|x| d.calm_looks.contains(x)) {
            d.calm_looks.extend(playing);
        }
        d.calm_looks.push(id.to_string());
    } else if playing.len() > 1 {
        d.calm_looks.retain(|x| x != id);
    }
}

/// What can be chosen for between tracks.
fn calm_items(v: &View) -> Vec<Item> {
    let on = Director::calm_now(&v.e.comp.director);
    let item = |id: String, title: String, suits: [bool; 5], yours: bool, inside: String| {
        let is_on = on.contains(&engine_id(&id));
        Item { title, yours, own: false, suits, strobes: false, on: is_on, fav: false, calm: true, stays_on: is_on && on.len() == 1, inside, id }
    };
    let looks = playbook::calm_looks().map(|l| {
        let slow = l.id == playbook::IDLE.id;
        let (title, inside) = if slow { (SLOW_BREATHE.to_string(), "A slow, dim wash".to_string()) } else { (look_name(l), made_of(l)) };
        item(format!("look:{}", l.id), title, Section::ALL.map(|s| !slow && s == l.section), false, inside)
    });
    let files = registry::all();
    let files = files.iter().filter(|e| playbook::calm_file(e)).map(|e| item(format!("fx:{}", e.id), e.name.clone(), Section::ALL.map(|s| e.tags.suits(s)), true, file_inside(e)));
    looks.chain(files).collect()
}

/// What plays when the music stops.
fn between_tracks(v: &mut View, ui: &mut egui::Ui) {
    let t = theme::current();
    let items = calm_items(v);
    let n = items.iter().filter(|i| i.on).count();
    let turns = if n > 1 { format!("The {n} that are on take turns, a new one about every {} bars.", CALM_BARS) } else { "Switch on more and they take turns.".to_string() };
    ui.label(RichText::new(format!("When the music has stopped for 12 seconds, the lights go to a calm look until it is back. {turns}")).color(t.weak));
    ui.label(RichText::new("Only calm ones that need no beat and no sound are here. These switches are separate from the other tabs'.").color(t.weak).size(t.text_size - 2.0));
    ui.add_space(6.0);
    let shown: Vec<&Item> = items.iter().collect();
    let picked = v.s.looks.calm_selected.clone();
    let clicked = cards_and_detail(v, ui, &items, &shown, picked);
    if let Some(id) = clicked.select {
        v.s.looks.calm_selected = Some(id);
    }
    if let Some((id, on)) = clicked.flip {
        allow_calm(&mut v.e.comp.director, &id, on);
    }
    if let Some(id) = clicked.try_it {
        try_on_the_lights(v, &id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, part: usize, on: bool, strobes: bool) -> Item {
        let mut suits = [false; 5];
        suits[part] = true;
        Item { id: id.into(), title: id.into(), yours: false, own: false, suits, strobes, on, fav: false, calm: false, stays_on: false, inside: String::new() }
    }

    #[test]
    fn off_and_flash_safe_items_leave_a_part_empty() {
        let items = [item("a", 0, true, false), item("b", 1, false, false), item("c", 4, true, true)];
        assert_eq!(empty_parts(&items, false), vec![1, 2, 3]);
        assert_eq!(empty_parts(&items, true), vec![1, 2, 3, 4]);
    }

    #[test]
    fn filters_combine() {
        let state = State { part: Some(0), show: Show::On, search: " A ".into(), ..Default::default() };
        assert!(matches(&state, &item("a", 0, true, false)));
        assert!(!matches(&state, &item("a", 0, false, false)));
        assert!(!matches(&state, &item("a", 1, true, false)));
        assert!(!matches(&state, &item("b", 0, true, false)));
        let starred = State { show: Show::Starred, ..Default::default() };
        assert!(!matches(&starred, &item("a", 0, true, false)));
        assert!(matches(&starred, &Item { fav: true, ..item("a", 0, true, false) }));
    }

    /// A show from before this page can have a whole effect unticked, which
    /// kept every look using it out while each still said it was on.
    /// Switching one of them on must bring back that one only.
    #[test]
    fn switching_on_a_look_whose_effect_was_unticked_brings_back_only_that_look() {
        let mut d = DirectorSettings::default();
        let effect = playbook::find("groove-sweep").unwrap().moves().last().unwrap().effect;
        let sharing: Vec<&str> = playbook::LOOKS.iter().filter(|l| l.uses(effect)).map(|l| l.id).collect();
        assert!(sharing.len() > 1, "{effect} is in one look only: pick another for this test");
        d.off_effects = vec![effect.to_string()];
        assert!(sharing.iter().all(|id| !look_on(&d, playbook::find(id).unwrap())));
        allow_look(&mut d, "groove-sweep", true);
        for id in &sharing {
            assert_eq!(look_on(&d, playbook::find(id).unwrap()), *id == "groove-sweep", "{id}");
        }
        assert!(d.off_effects.is_empty());
        // Off again, and on again, by name.
        allow_look(&mut d, "groove-sweep", false);
        assert!(!look_on(&d, playbook::find("groove-sweep").unwrap()));
        allow(&mut d, "look:groove-sweep", true);
        assert!(look_on(&d, playbook::find("groove-sweep").unwrap()));
    }

    #[test]
    fn effect_files_and_stars_are_switched_by_their_card() {
        let mut d = DirectorSettings::default();
        allow(&mut d, "fx:ripples", true);
        allow(&mut d, "fx:ripples", true);
        assert_eq!(d.library_effects, ["ripples"]);
        allow(&mut d, "fx:ripples", false);
        assert!(d.library_effects.is_empty());
        star(&mut d, "look:drop-chase", true);
        assert_eq!(d.fav_looks, ["drop-chase"]);
        star(&mut d, "look:drop-chase", false);
        assert!(d.fav_looks.is_empty());
    }

    /// The lights must never have nothing to play between tracks.
    #[test]
    fn the_last_calm_look_on_stays_on() {
        let mut d = DirectorSettings::default();
        allow_calm(&mut d, "look:idle", false);
        assert_eq!(d.calm_looks, ["idle"]);
        allow_calm(&mut d, "look:melodic-plasma", true);
        allow_calm(&mut d, "look:melodic-plasma", true);
        assert_eq!(d.calm_looks, ["idle", "melodic-plasma"]);
        allow_calm(&mut d, "look:idle", false);
        allow_calm(&mut d, "look:melodic-plasma", false);
        assert_eq!(d.calm_looks, ["melodic-plasma"]);
        // An effect file that isn't there (another computer): Slow breathe
        // plays and says it is on. Switching another on keeps both, and the
        // missing one is remembered for when it is back.
        d.calm_looks = vec!["fx:not-here".into()];
        allow_calm(&mut d, "look:pause-breathe", true);
        assert_eq!(d.calm_looks, ["fx:not-here", "idle", "pause-breathe"]);
        assert_eq!(Director::calm_now(&d), ["idle", "pause-breathe"]);
    }

    /// Anything can be tried on the lights, on or off, library or built in,
    /// but never a strobe while Flash-safe is on.
    #[test]
    fn only_flash_safe_keeps_a_look_from_being_tried() {
        for on in [true, false] {
            for yours in [true, false] {
                assert!(not_to_try(&Item { yours, ..item("a", 0, on, false) }, true).is_none());
                assert!(not_to_try(&Item { yours, ..item("a", 0, on, true) }, false).is_none());
                assert!(not_to_try(&Item { yours, ..item("a", 0, on, true) }, true).is_some());
            }
        }
        assert_eq!((engine_id("look:groove-sweep"), engine_id("fx:aurora")), ("groove-sweep", "fx:aurora"));
    }
}
