//! Looks: the one page where everything Auto may play is chosen. A card for
//! each built-in look and each effect file (from the library, or your own),
//! with the thing itself moving in it; filters by part of the song with a
//! count for each; a warning when a part has nothing on; what is live now,
//! with Skip and Never use; and the selected one large, on your own stage.
//!
//! The grid, the filters, the counts, the warning and the live bar follow a
//! test user's page ("Auto's effects"); selecting before switching, the
//! large preview and how often each plays follow the mock-up made for the redesign.

use crate::ahead::{self, Coming, Sight};
use crate::modifiers_ui::{self, Opens};
use crate::engine::Engine;
use crate::{auto, clips, stage, stage_look_ui, theme, View};
use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use lumen_core::fx::registry;
use lumen_core::stage_look::{self, StageLook};
use lumen_core::playbook::{Drops, Often};
use lumen_core::{playbook, Composition, Director, DirectorSettings, Modifiers, Paint, Section};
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
    /// How often Auto plays it, and in which drops (when it is for drops).
    pub often: Often,
    pub drops: Drops,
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

    /// Looks for a part of a song can be played less or more, and in some drops only.
    fn has_say(&self) -> bool {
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
    /// Those played more.
    More,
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
    state.part.is_none_or(|p| item.suits[p])
        && match state.show {
            Show::All => true,
            Show::On => item.on,
            Show::More => item.often == Often::More,
            Show::Yours => item.yours,
            Show::Stage => item.own,
        }
        && words(&state.search).iter().all(|w| on_its_card(item).contains(w) || has(item, w).is_some())
}

fn words(search: &str) -> Vec<String> {
    search.to_lowercase().split_whitespace().map(String::from).collect()
}

/// What its card says of it, to search in.
fn on_its_card(item: &Item) -> String {
    format!("{} {} {}{}", item.title, item.parts(), if item.strobes { "strobe " } else { "" }, if item.yours { "library" } else { "" }).to_lowercase()
}

/// The effect in it with this word in its name ("Meteor" of "Spine: Meteor"),
/// or for one of the stage's own what a group with that name gets.
fn has(item: &Item, word: &str) -> Option<String> {
    item.inside.split(['+', '·']).map(str::trim).filter(|x| x.to_lowercase().contains(word)).map(|x| match x.split_once(": ") {
        Some((_, effect)) if effect.to_lowercase().contains(word) => effect.to_string(),
        _ => x.to_string(),
    }).next()
}

/// Why a search found it, when its card doesn't say: "has Meteor".
fn found_by(item: &Item, search: &str) -> Option<String> {
    // (Of an effect from the library it is a sentence, not a list.)
    words(search).iter().filter(|_| !item.yours).filter(|w| !on_its_card(item).contains(*w)).find_map(|w| has(item, w)).map(|x| format!("has {x}"))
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

fn set_often(d: &mut DirectorSettings, id: &str, often: Often) {
    if let Some(look) = id.strip_prefix("look:") {
        d.set_often(look, often);
    } else if let Some(l) = own_mut(d, id) {
        l.set_often(often);
    }
}

fn set_drops(d: &mut DirectorSettings, id: &str, drops: Drops) {
    if let Some(look) = id.strip_prefix("look:").and_then(playbook::find) {
        d.set_drops(look, drops);
    } else if let Some(l) = own_mut(d, id) {
        l.drops = drops;
    }
}

fn set_modifiers(d: &mut DirectorSettings, id: &str, m: Modifiers) {
    if m.is_none() {
        d.look_modifiers.remove(engine_id(id));
    } else {
        d.look_modifiers.insert(engine_id(id).to_string(), m);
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
        often: l.often(),
        drops: l.drops,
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
        often: d.often(l.id),
        drops: d.drops(l),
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
        often: Often::Normal,
        drops: Drops::Any,
        calm: false,
        stays_on: false,
        inside: file_inside(e),
    });
    own.chain(looks).chain(files).collect()
}

/// What Auto is playing: its card's id and its name in full.
pub fn live(c: &Composition) -> Option<(String, String)> {
    let name = &c.director_rt.look_name;
    // (Slow breathe has a card on the Between tracks tab only. In a part of a song it means nothing is on.)
    if !c.director.on || name.is_empty() || (name == playbook::IDLE.id && !c.idle && !c.director_rt.trying()) {
        return None;
    }
    let own_or_file = name.starts_with(stage_look::PREFIX) || name.starts_with("fx:");
    Some((if own_or_file { name.clone() } else { format!("look:{name}") }, named(c, name)?))
}

/// A look's name in full, from what the engine calls it.
pub fn named(c: &Composition, name: &str) -> Option<String> {
    if name == playbook::IDLE.id {
        return Some(SLOW_BREATHE.to_string());
    }
    if let Some(l) = playbook::find(name) {
        return Some(look_name(l));
    }
    if let Some(own) = name.strip_prefix(stage_look::PREFIX) {
        return Some(c.director.stage_looks.iter().find(|l| l.id == own).map_or("New look".to_string(), |l| format!("{} · {}", l.section.name(), l.name)));
    }
    let file = name.strip_prefix("fx:")?;
    Some(registry::all().iter().find(|e| e.id == file).map_or(file.to_string(), |e| e.name.clone()))
}

/// "Never use this": switched off for good, and Auto moves on at once. Undo brings it back.
pub fn never_use_live(e: &mut Engine) {
    // (A second press straight after the first is a slip: it would take the look that has just come.)
    let again = e.switched_off.as_ref().is_some_and(|s| e.time_s - s.2 < 1.0);
    if let Some((id, title)) = live(&e.comp).filter(|_| !again && !e.comp.idle) {
        e.pressed("never use", &id);
        allow(&mut e.comp.director, &id, false);
        e.comp.director_rt.let_go();
        e.switched_off = Some((id, title, e.time_s));
    }
}

pub fn undo_never(e: &mut Engine) {
    if let Some((id, ..)) = e.switched_off.take() {
        e.pressed("undo never use", &id);
        allow(&mut e.comp.director, &id, true);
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

/// How often it plays, as three bars: one for less, two as a rule, all three for more.
pub(crate) fn paint_often(p: &egui::Painter, c: egui::Pos2, often: Often) {
    let t = theme::current();
    let lit = match often {
        Often::Less => 1,
        Often::Normal => 2,
        Often::More => 3,
    };
    for k in 0..3 {
        let x = c.x - 8.0 + k as f32 * 6.0;
        let bar = Rect::from_min_max(egui::pos2(x, c.y + 2.0 - k as f32 * 4.0), egui::pos2(x + 4.0, c.y + 7.0));
        p.rect_filled(bar, 1.0, if k >= lit { t.hover } else if often == Often::More { t.accent } else { t.weak });
    }
}

/// Several halves of one switch, in one box as wide as the room. Those with
/// long words are as wide as their words. Returns the one clicked.
pub fn choice<T: Copy + PartialEq>(ui: &mut egui::Ui, now: T, all: &[(T, &str, &str)], size: f32) -> Option<T> {
    let t = theme::current();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::hover());
    ui.painter().rect_filled(rect, t.radius, t.raised);
    ui.painter().rect_stroke(rect, t.radius, theme::edge(), StrokeKind::Inside);
    let words: Vec<f32> = all.iter().map(|&(_, word, _)| ui.painter().layout_no_wrap(word.into(), theme::bold(size), t.text).size().x).collect();
    let n = all.len() as f32;
    let (total, longest) = (words.iter().sum::<f32>(), words.iter().copied().fold(0.0, f32::max));
    let even = longest + 12.0 < rect.width() / n;
    let mut x = rect.left();
    let mut clicked = None;
    for (&(what, word, why), w) in all.iter().zip(words) {
        let wide = if even { rect.width() / n } else { w + (rect.width() - total) / n };
        let part = Rect::from_min_size(egui::pos2(x, rect.top()), Vec2::new(wide, rect.height())).shrink(2.0);
        let on = what == now;
        let r = ui.interact(part, ui.scope_id().with(("choice", word)), Sense::click());
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, word));
        if on || r.hovered() {
            ui.painter().rect_filled(part, t.radius, if on { t.accent } else { t.hover });
        }
        ui.painter().text(part.center(), Align2::CENTER_CENTER, word, theme::bold(size), if on { t.on_accent } else { t.text });
        if r.on_hover_text(why).clicked() && !on {
            clicked = Some(what);
        }
        x += wide;
    }
    clicked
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
        _ if v.e.comp.bass_out > 0.5 && listening => "Bass out: a hit when it comes back".to_string(),
        _ if live(&v.e.comp).is_none() && listening => "Switch something on for this part on the Looks page".to_string(),
        (_, Some(n)) if v.e.comp.director_rt.trying() => format!("Trying it: Auto goes on in {n} bar{}, or with the next part", if n == 1 { "" } else { "s" }),
        (_, Some(n)) if v.e.comp.director_rt.next_change(&v.e.comp.director).is_some() => {
            let what = v.e.comp.director_rt.next_change(&v.e.comp.director).unwrap_or_default();
            format!("{what} in {n} bar{}", if n == 1 { "" } else { "s" })
        }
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
    let now = live(&v.e.comp);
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
                never_use_live(&mut v.e);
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
            if let Some((_, title, _)) = v.e.switched_off.clone() {
                ui.label(RichText::new(format!("Switched off: {title}")).color(t.warn).size(t.text_size - 2.0));
                if ui.small_button("Undo").clicked() {
                    undo_never(&mut v.e);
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
    often: Option<(String, Often)>,
    drops: Option<(String, Drops)>,
    modifiers: Option<(String, Modifiers)>,
    /// Play it on the lights now.
    try_it: Option<String>,
    /// Change one of the stage's own.
    edit: Option<String>,
    /// Move a card to just before another one in the part's order, or to the end.
    moved: Option<(String, Option<String>)>,
}

/// A card that is being dragged, by its id.
#[derive(Clone)]
struct Held(String);

/// The moment the pictures are drawn for.
struct Moment {
    beat: f64,
    audio: lumen_core::AudioBands,
    pal: [[f32; 3]; 4],
    flash_safe: bool,
    live: Option<String>,
    selected: Option<String>,
    /// The part shown goes by an order of the DJ's own: all its cards in that
    /// order, and its number for those that will play.
    order: Option<Vec<(String, Option<usize>)>>,
}

/// The part of the song a look is for, when Auto goes by an order of the DJ's own there.
fn ordered(d: &DirectorSettings, item: &Item) -> bool {
    !item.calm && !item.yours && Section::ALL.iter().any(|s| item.suits[s.index()] && d.own_order[s.index()].on)
}

/// "In drops".
fn in_the(part: Section) -> &'static str {
    match part {
        Section::Groove => "In the groove",
        Section::Melodic => "In melodic parts",
        Section::BuildUp => "In build-ups",
        Section::Pause => "In pauses",
        Section::Drop => "In drops",
    }
}

/// A part's cards in the DJ's order, with a number for each that will play.
fn numbered(items: &[Item], order: &[String], part: Section, flash_safe: bool) -> Vec<(String, Option<usize>)> {
    let mut n = 0;
    order
        .iter()
        .filter_map(|id| items.iter().find(|i| engine_id(&i.id) == id && i.suits[part.index()]))
        .map(|i| {
            let plays = usable(i, flash_safe);
            n += plays as usize;
            (i.id.clone(), plays.then_some(n))
        })
        .collect()
}

/// Why something can't be tried on the lights just now, if it can't.
fn not_to_try(item: &Item, flash_safe: bool) -> Option<&'static str> {
    (flash_safe && item.strobes).then_some("It strobes, and Flash-safe is on. Switch Flash-safe off to try it.")
}

/// What the engine calls a card's look or effect.
fn engine_id(id: &str) -> &str {
    id.strip_prefix("look:").unwrap_or(id)
}

/// The Looks page.
pub fn page(v: &mut View, ui: &mut egui::Ui) {
    if v.s.looks.editing.is_some() {
        stage_look_ui::page(v, ui);
        return;
    }
    let t = theme::current();
    // (With moving heads on the stage the page has a second half: their moves.)
    let heads = v.e.heads.any();
    if heads && v.s.heads.moves_open {
        crate::heads_ui::moves_page(v, ui);
        return;
    }
    let items = items(v);
    let flash_safe = v.e.comp.director.flash_safe;
    ui.horizontal(|ui| {
        ui.label(RichText::new("Looks").font(theme::bold(t.text_size + 6.0)));
        if heads {
            crate::heads_ui::halves(v, ui);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| crate::util::search_box(ui, &mut v.s.looks.search, "Search looks: name, effect or part"));
    });
    // One part is picked, and Auto goes by the DJ's own order in it.
    let part = v.s.looks.part.filter(|_| !v.s.looks.between).map(|p| Section::ALL[p]);
    let order = part.filter(|p| v.e.comp.director.own_order[p.index()].on).map(|p| (p, numbered(&items, &v.e.comp.director.in_order(p), p, flash_safe)));
    let last = order.as_ref().and_then(|(_, o)| o.iter().rev().find_map(|x| x.1)).filter(|n| *n > 1);
    let words = match (&order, last) {
        (Some((p, _)), Some(n)) => format!("{} Auto plays these from 1 to {n}, then round again. Drag a card to move it.", in_the(*p)),
        _ => "Auto only plays what is on. Click one to see it large; use its switch to turn it on or off.".to_string(),
    };
    ui.label(RichText::new(words).color(t.weak));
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
        for (show, name) in [(Show::All, "All"), (Show::On, "Only on"), (Show::More, "More"), (Show::Yours, "Library and yours")] {
            ui.selectable_value(&mut v.s.looks.show, show, name);
        }
        let own = items.iter().filter(|i| i.own).count();
        ui.selectable_value(&mut v.s.looks.show, Show::Stage, format!("This stage ({own})")).on_hover_text("Looks made for this stage. They are saved in its stage profile.");
        if v.s.looks.show == Show::Stage {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let some = !v.e.output.group_names().is_empty();
                let b = ui.add_enabled(some, egui::Button::new("+ New look for this stage"));
                if b.on_disabled_hover_text("This stage has no groups yet. Make them under Design first.").clicked() {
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
        if let Some(p) = part {
            ui.separator();
            ui.label(RichText::new("Order").color(t.weak));
            let mine = &mut v.e.comp.director.own_order[p.index()].on;
            let was = *mine;
            ui.selectable_value(mine, false, "Mixed up").on_hover_text("Auto deals them like cards: each has its turn, in another order each time");
            ui.selectable_value(mine, true, "In my order").on_hover_text("Auto plays them one after another, in the order of the cards. Skip goes to the next one.");
            if *mine != was {
                let what = if *mine { "own order" } else { "mixed up" };
                v.e.pressed(what, p.name());
            }
        }
    });
    ui.add_space(6.0);

    let mut shown: Vec<&Item> = items.iter().filter(|i| matches(&v.s.looks, i)).collect();
    if let Some((_, order)) = &order {
        shown.sort_by_key(|i| order.iter().position(|x| x.0 == i.id));
    }
    if let Some(on) = bulk {
        for i in shown.iter().filter(|i| i.on != on) {
            allow(&mut v.e.comp.director, &i.id, on);
        }
    }
    let picked = v.s.looks.selected.clone();
    let part = order.as_ref().map(|o| o.0);
    let clicked = cards_and_detail(v, ui, &items, &shown, picked, order.map(|o| o.1));
    if let Some(id) = clicked.select {
        v.s.looks.selected = Some(id);
    }
    if let Some((part, (what, before))) = part.zip(clicked.moved) {
        v.e.comp.director.move_before(part, engine_id(&what), before.as_deref().map(engine_id));
    }
    if let Some((id, on)) = clicked.flip {
        if v.e.switched_off.as_ref().is_some_and(|r| r.0 == id) {
            v.e.switched_off = None;
        }
        v.e.pressed(if on { "allow" } else { "never use" }, &id);
        allow(&mut v.e.comp.director, &id, on);
    }
    if let Some((id, often)) = clicked.often {
        set_often(&mut v.e.comp.director, &id, often);
    }
    if let Some((id, drops)) = clicked.drops {
        set_drops(&mut v.e.comp.director, &id, drops);
    }
    if let Some((id, m)) = clicked.modifiers {
        set_modifiers(&mut v.e.comp.director, &id, m);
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
fn cards_and_detail(v: &mut View, ui: &mut egui::Ui, all: &[Item], shown: &[&Item], picked: Option<String>, order: Option<Vec<(String, Option<usize>)>>) -> Clicked {
    let t = theme::current();
    let mut clicked = Clicked::default();
    let live = live(&v.e.comp).map(|l| l.0);
    let there = |id: &String| all.iter().any(|i| &i.id == id);
    let selected = picked.filter(there).or_else(|| live.clone().filter(there)).or_else(|| shown.first().map(|i| i.id.clone()));
    let beat = v.e.comp.beat;
    let now = Moment { beat, audio: v.e.bands, pal: v.e.comp.palettes.current(beat), flash_safe: v.e.comp.director.flash_safe, live, selected, order };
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
                let held = now.order.as_ref().and_then(|_| egui::DragAndDrop::payload::<Held>(ui.ctx()));
                let mut cards = Vec::new();
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(GAP);
                    for item in shown {
                        cards.push(card(v, ui, item, &now, &places, held.as_ref().is_some_and(|h| h.0 == item.id), &mut clicked));
                    }
                });
                if let (Some(held), Some(order)) = (held, &now.order) {
                    clicked.moved = carry(v, ui, shown, &cards, order, &held.0, &now, &places);
                }
                if v.s.looks.show == Show::Stage && !shown.is_empty() {
                    ui.label(RichText::new("Auto plays these only on this stage, about every third look in their part. They are saved in the stage profile: load another stage and they go with this one.").color(t.weak).size(t.text_size - 2.0));
                }
            });
        });
        ui.add_space(4.0);
        ui.allocate_ui_with_layout(Vec2::new(detail_w, height), egui::Layout::top_down(egui::Align::Min), |ui| {
            if let Some(item) = now.selected.as_ref().and_then(|s| all.iter().find(|i| &i.id == s)) {
                // (In the smallest window it is taller than its room.)
                egui::ScrollArea::vertical().id_salt("look_detail").show(ui, |ui| detail(v, ui, item, &now, height, &mut clicked));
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

/// A card: its picture, its name and what it is for. `held`: it is being dragged, and this is where it was.
fn card(v: &mut View, ui: &mut egui::Ui, item: &Item, now: &Moment, places: &(Vec<Vec<(f32, f32)>>, f32), held: bool, clicked: &mut Clicked) -> Rect {
    let t = theme::current();
    let (rect, r) = ui.allocate_exact_size(CARD, if now.order.is_some() { Sense::click_and_drag() } else { Sense::click() });
    if !ui.is_rect_visible(rect) {
        return rect;
    }
    if now.order.is_some() {
        r.dnd_set_drag_payload(Held(item.id.clone()));
    }
    let blocked = now.flash_safe && item.strobes;
    let time = ui.input(|i| i.time);
    face(v, &ui.painter_at(rect), rect, item, now, places, time);
    let left = rect.left() + 8.0;
    // The switch and the bars have their own clicks; the rest of the card selects.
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
    if item.has_say() && !ordered(&v.e.comp.director, item) {
        let st = Rect::from_center_size(egui::pos2(rect.right() - 16.0, sw.center().y), Vec2::splat(20.0));
        let sr = ui.interact(st, ui.scope_id().with(("often", &item.id)), Sense::click());
        paint_often(ui.painter(), st.center(), item.often);
        let (says, next) = match item.often {
            Often::Less => ("Plays half as often as the others. Click for normal.", Often::Normal),
            Often::Normal => ("Plays as often as the others. Click for more.", Often::More),
            Often::More => ("Plays twice as often as the others. Click for less.", Often::Less),
        };
        if sr.on_hover_text(says).clicked() {
            clicked.often = Some((item.id.clone(), next));
        }
    }
    if held {
        ui.painter().rect_filled(rect, t.radius, t.bg.gamma_multiply(0.7));
    }
    let is = |x: &Option<String>| x.as_deref() == Some(item.id.as_str());
    let (is_live, is_sel) = (is(&now.live), is(&now.selected));
    let edge = if is_sel { Stroke::new(2.0, t.accent) } else if is_live { Stroke::new(2.0, t.accent.gamma_multiply(0.6)) } else if r.hovered() { Stroke::new(1.0, t.line) } else { Stroke::NONE };
    ui.painter().rect_stroke(rect, t.radius, edge, StrokeKind::Inside);
    if r.clicked() {
        clicked.select = Some(item.id.clone());
    }
    rect
}

/// What can be seen on a card but for its switch.
fn face(v: &mut View, p: &egui::Painter, rect: Rect, item: &Item, now: &Moment, places: &(Vec<Vec<(f32, f32)>>, f32), time: f64) {
    let t = theme::current();
    let blocked = now.flash_safe && item.strobes;
    p.rect_filled(rect, t.radius, t.panel);
    let pic = Rect::from_min_size(rect.min + Vec2::splat(6.0), Vec2::new(CARD.x - 12.0, 66.0));
    p.rect_filled(pic, 3.0, Color32::BLACK);
    if item.own {
        let section = shown_in(item, None, Section::Drop);
        stage::paint_mini(p, pic, places.1, &places.0, &small_picture(v, &item.id, section, time).lights);
    } else if let Some(f) = frame_of(&item.id, now.beat, &now.audio, &now.pal) {
        clips::paint_thumb(p, pic, &f);
    }
    if !item.on || blocked {
        p.rect_filled(pic, 3.0, Color32::from_black_alpha(120));
    }
    if now.live.as_deref() == Some(item.id.as_str()) {
        let tag = Rect::from_min_size(pic.right_top() + Vec2::new(-40.0, 4.0), Vec2::new(36.0, 17.0));
        p.rect_filled(tag, 3.0, t.accent);
        p.text(tag.center(), Align2::CENTER_CENTER, "LIVE", theme::bold(t.text_size - 4.0), t.on_accent);
    }
    if item.strobes {
        let b = Rect::from_min_size(pic.left_top() + Vec2::new(4.0, 4.0), Vec2::new(50.0, 17.0));
        p.rect_filled(b, 3.0, Color32::from_black_alpha(200));
        p.text(b.center(), Align2::CENTER_CENTER, "strobe", FontId::proportional(t.text_size - 4.0), t.warn);
    }
    let mut left = rect.left() + 8.0;
    // (In an order of the DJ's own: its number, or a dash for one that won't play.)
    if let Some((_, n)) = now.order.as_ref().and_then(|o| o.iter().find(|x| x.0 == item.id)) {
        let (word, ink) = n.map_or(("–".to_string(), t.weak), |n| (n.to_string(), t.accent));
        left = p.text(egui::pos2(left, pic.bottom() + 4.0), Align2::LEFT_TOP, word, theme::bold(t.text_size - 1.0), ink).right() + 7.0;
    }
    let title = p.layout_no_wrap(item.title.clone(), theme::bold(t.text_size - 1.0), if item.on { t.text } else { t.weak });
    p.with_clip_rect(p.clip_rect().intersect(rect.shrink(6.0))).galley(egui::pos2(left, pic.bottom() + 4.0), title, t.text);
    let found = found_by(item, &v.s.looks.search);
    let under = match (item.yours, item.calm) {
        _ if found.is_some() => format!("{} · {}", item.parts(), found.unwrap_or_default()),
        (true, _) => format!("Library · {}", item.parts()),
        (false, true) => item.inside.clone(),
        (false, false) if !item.suits[4] => item.parts(),
        (false, false) => match item.drops {
            Drops::NotBiggest => format!("{} · not the biggest", item.parts()),
            Drops::OnlyBiggest => format!("{} · only the biggest", item.parts()),
            Drops::Any => item.parts(),
        },
    };
    let under = p.layout_no_wrap(under, FontId::proportional(t.text_size - 4.0), t.weak);
    p.with_clip_rect(p.clip_rect().intersect(Rect::from_min_max(rect.min, egui::pos2(rect.right() - 6.0, rect.bottom())))).galley(egui::pos2(rect.left() + 8.0, pic.bottom() + 22.0), under, t.weak);
}

/// The card the mouse is over, and whether it is over its right half: what is
/// held goes before it or after it. Beside or under the last one is after it.
fn beside(cards: &[Rect], at: egui::Pos2) -> Option<(usize, bool)> {
    if let Some(i) = cards.iter().position(|r| r.expand(GAP / 2.0).contains(at)) {
        return Some((i, at.x > cards[i].center().x));
    }
    let last = cards.last()?;
    (at.y > last.bottom() || at.y > last.top() && at.x > last.right()).then_some((cards.len() - 1, true))
}

/// A card is being dragged: it is seen under the mouse, and a line where it
/// would go. Let go, it is that move: what, and before which card.
#[allow(clippy::too_many_arguments)]
fn carry(v: &mut View, ui: &mut egui::Ui, shown: &[&Item], cards: &[Rect], order: &[(String, Option<usize>)], held: &str, now: &Moment, places: &(Vec<Vec<(f32, f32)>>, f32)) -> Option<(String, Option<String>)> {
    let t = theme::current();
    let at = ui.input(|i| i.pointer.interact_pos())?;
    let room = ui.clip_rect();
    let to = beside(cards, at).filter(|_| room.contains(at));
    let over = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("held_over_the_looks")));
    if let Some((i, after)) = to {
        let x = if after { cards[i].right() + GAP / 2.0 } else { cards[i].left() - GAP / 2.0 };
        over.with_clip_rect(room.expand(GAP)).vline(x, cards[i].y_range(), Stroke::new(3.0, t.accent));
    }
    if let Some(item) = shown.iter().find(|i| i.id == held) {
        let rect = Rect::from_min_size(at + Vec2::new(8.0, 8.0), Vec2::new(CARD.x, 112.0));
        over.add(egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(190) }.as_shape(rect, t.radius));
        face(v, &over, rect, item, now, places, ui.input(|i| i.time));
        over.rect_stroke(rect, t.radius, Stroke::new(1.0, t.line), StrokeKind::Inside);
    }
    // Near the edge the cards move on under it.
    let near = 36.0;
    if room.x_range().contains(at.x) && at.y > room.bottom() - near {
        ui.scroll_with_delta(Vec2::new(0.0, -10.0));
    } else if room.x_range().contains(at.x) && at.y < room.top() + near {
        ui.scroll_with_delta(Vec2::new(0.0, 10.0));
    }
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    if !ui.input(|i| i.pointer.any_released()) {
        return None;
    }
    // (After a card is before the one that follows it in the whole order, shown or not.)
    let (i, after) = to?;
    let place = order.iter().position(|x| x.0 == shown[i].id)?;
    let before = order.get(place + after as usize).map(|x| x.0.clone());
    Some((held.to_string(), before))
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
        let inside = ui.painter().layout(item.inside.clone(), FontId::proportional(t.text_size - 2.0), t.weak, w).size().y;
        let drops = item.has_say() && item.suits[4];
        // (In an order of the DJ's own each has one turn a round.)
        let often = item.has_say() && !ordered(&v.e.comp.director, item);
        let rows = [often, drops].iter().filter(|r| **r).count() as f32;
        let size = Vec2::new(w, (height - 230.0 - inside - rows * 62.0).clamp(96.0, w));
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
            if item.own && ui.add(egui::Button::new("Edit").min_size(Vec2::new(0.0, 28.0))).clicked() {
                clicked.edit = Some(item.id.clone());
            }
            let d = &v.e.comp.director;
            let mut m = d.look_modifiers.get(engine_id(&item.id)).copied().unwrap_or_default();
            // (One of the stage's own can have them on its groups instead.)
            let by_group = item.own && d.stage_looks.iter().any(|l| l.engine_id() == item.id && l.pieces.iter().any(|p| !p.modifiers.is_none()));
            let w = ui.available_width();
            if modifiers_ui::button(ui, &item.id, &item.title, if by_group { "Set by group" } else { "No modifiers" }, w, Opens::LeftOf(ui.max_rect().left() - 11.0), &mut m) {
                clicked.modifiers = Some((item.id.clone(), m));
            }
        });
        if often {
            ui.add_space(2.0);
            ui.label(RichText::new("How often").color(t.weak).size(t.text_size - 2.0));
            let all = [(Often::Less, "Less", "Half as often as the other looks for its part"), (Often::Normal, "Normal", "As often as the others"), (Often::More, "More", "Twice as often as the others, and first among the scenes when it is this stage's")];
            if let Some(often) = ui.push_id("often", |ui| choice(ui, item.often, &all, t.text_size - 1.5)).inner {
                clicked.often = Some((item.id.clone(), often));
            }
        }
        if drops {
            ui.add_space(2.0);
            ui.label(RichText::new("In which drops").color(t.weak).size(t.text_size - 2.0));
            let all = [
                (Drops::Any, "Any", "Any drop of a track"),
                (Drops::NotBiggest, "Not the biggest", "Every drop of a track but its biggest. By ear Kickline can't tell which that is: then it may play in any."),
                (Drops::OnlyBiggest, "Only the biggest", "Kept for a track's biggest drop. By ear Kickline can't tell which that is: then it may play in any."),
            ];
            if let Some(d) = ui.push_id("drops", |ui| choice(ui, item.drops, &all, t.text_size - 3.5)).inner {
                clicked.drops = Some((item.id.clone(), d));
            }
        }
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
        Item { title, yours, own: false, suits, strobes: false, on: is_on, often: Often::Normal, drops: Drops::Any, calm: true, stays_on: is_on && on.len() == 1, inside, id }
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
    let clicked = cards_and_detail(v, ui, &items, &shown, picked, None);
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
        Item { id: id.into(), title: id.into(), yours: false, own: false, suits, strobes, on, often: Often::Normal, drops: Drops::Any, calm: false, stays_on: false, inside: String::new() }
    }

    #[test]
    fn off_and_flash_safe_items_leave_a_part_empty() {
        let items = [item("a", 0, true, false), item("b", 1, false, false), item("c", 4, true, true)];
        assert_eq!(empty_parts(&items, false), vec![1, 2, 3]);
        assert_eq!(empty_parts(&items, true), vec![1, 2, 3, 4]);
    }

    /// The cards in the DJ's order: a number for each that will play, a dash for the others.
    #[test]
    fn only_what_will_play_has_a_number() {
        let items = [item("look:a", 4, true, false), item("look:b", 4, false, false), item("look:c", 4, true, true), item("look:d", 4, true, false), item("look:e", 0, true, false), item("fx:f", 4, true, false)];
        let order: Vec<String> = ["d", "c", "b", "e", "fx:f", "a", "gone"].map(String::from).to_vec();
        let of = |flash_safe| numbered(&items, &order, Section::Drop, flash_safe).into_iter().map(|(id, n)| format!("{} {}", id, n.unwrap_or(0))).collect::<Vec<_>>();
        assert_eq!(of(true), ["look:d 1", "look:c 0", "look:b 0", "fx:f 2", "look:a 3"]);
        assert_eq!(of(false), ["look:d 1", "look:c 2", "look:b 0", "fx:f 3", "look:a 4"]);
    }

    #[test]
    fn a_card_goes_beside_the_one_the_mouse_is_over() {
        // Two lines: three cards, and two.
        let at = |i: usize| Rect::from_min_size(egui::pos2((i % 3) as f32 * (CARD.x + GAP), (i / 3) as f32 * (CARD.y + GAP)), CARD);
        let cards: Vec<Rect> = (0..5).map(at).collect();
        let to = |i: usize, dx: f32, dy: f32| beside(&cards, at(i).min + Vec2::new(dx, dy));
        assert_eq!((to(1, 10.0, 50.0), to(1, 120.0, 50.0)), (Some((1, false)), Some((1, true))));
        assert_eq!(to(3, -2.0, 20.0), Some((3, false)), "between two lines it is the card beside it");
        // In the empty place after the last one, and under it.
        assert_eq!((to(5, 80.0, 60.0), to(4, 20.0, CARD.y + 40.0)), (Some((4, true)), Some((4, true))));
        assert_eq!((beside(&cards, egui::pos2(-60.0, 10.0)), beside(&[], egui::pos2(0.0, 0.0))), (None, None));
    }

    #[test]
    fn filters_combine() {
        let state = State { part: Some(0), show: Show::On, search: " A ".into(), ..Default::default() };
        assert!(matches(&state, &item("a", 0, true, false)));
        assert!(!matches(&state, &item("a", 0, false, false)));
        assert!(!matches(&state, &item("a", 1, true, false)));
        assert!(!matches(&state, &item("b", 0, true, false)));
        let more = State { show: Show::More, ..Default::default() };
        assert!(!matches(&more, &item("a", 0, true, false)));
        assert!(matches(&more, &Item { often: Often::More, ..item("a", 0, true, false) }));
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

    /// "a search on the effects or looks pages?" There was one, and it found names only.
    #[test]
    fn a_search_finds_a_look_by_what_is_in_it() {
        let fire = Item { title: "Fire breath".into(), inside: "Head: Bass bloom · Spine: Meteor · Eye left, Eye right: Kick flash".into(), suits: [false, false, false, false, true], ..item("fire", 4, true, false) };
        let finds = |search: &str| matches(&State { search: search.into(), ..Default::default() }, &fire);
        assert!(["fire", "METEOR", "drop", " bloom fire ", "spine", ""].iter().all(|s| finds(s)));
        assert!(!finds("radar") && !finds("fire radar"));
        let why = |search: &str| found_by(&fire, search);
        assert_eq!(why("meteor").as_deref(), Some("has Meteor"));
        assert_eq!(why("spine").as_deref(), Some("has Spine: Meteor"));
        assert_eq!((why("fire"), why("drop"), why("")), (None, None, None), "its card says so already");
    }

    #[test]
    fn effect_files_and_how_often_a_look_plays_are_set_by_their_card() {
        let mut d = DirectorSettings::default();
        allow(&mut d, "fx:ripples", true);
        allow(&mut d, "fx:ripples", true);
        assert_eq!(d.library_effects, ["ripples"]);
        allow(&mut d, "fx:ripples", false);
        assert!(d.library_effects.is_empty());
        set_often(&mut d, "look:drop-chase", Often::More);
        assert_eq!(d.fav_looks, ["drop-chase"]);
        set_often(&mut d, "look:drop-chase", Often::Less);
        assert_eq!((d.fav_looks.len(), d.often("drop-chase")), (0, Often::Less));
        d.stage_looks = vec![StageLook::new("fire", "Fire breath", Section::Drop, &[])];
        set_often(&mut d, "stage:fire", Often::Less);
        set_drops(&mut d, "stage:fire", Drops::NotBiggest);
        assert_eq!((d.stage_looks[0].often(), d.stage_looks[0].drops), (Often::Less, Drops::NotBiggest));
        set_drops(&mut d, "look:drop-chase", Drops::Any);
        assert_eq!(d.drops(playbook::find("drop-chase").unwrap()), Drops::Any);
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
