//! Looks: the one page where everything Auto may play is chosen. A card for
//! each built-in look and each effect file (from the library, or your own),
//! with the thing itself moving in it; filters by part of the song with a
//! count for each; a warning when a part has nothing on; what is live now,
//! with Skip and Never use; and the selected one large, on your own stage.
//!
//! The grid, the filters, the counts, the warning and the live bar follow a
//! test user's page ("Auto's effects"); selecting before switching, the
//! large preview and the stars follow the mock-up made for the redesign.

use crate::{auto, clips, stage, theme, View};
use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use lumen_core::fx::registry;
use lumen_core::{playbook, DirectorSettings, Paint, Section};
use std::collections::BTreeMap;

const CARD: Vec2 = Vec2::new(168.0, 132.0);
const DETAIL_W: f32 = 400.0;

/// One card: a built-in look, or an effect file.
#[derive(Clone, Debug)]
pub struct Item {
    /// "look:<id>" or "fx:<id>".
    pub id: String,
    pub title: String,
    /// An effect file (from the library, or your own), not a built-in look.
    pub yours: bool,
    /// The parts of a song it suits, as `Section::ALL`.
    pub suits: [bool; 5],
    pub strobes: bool,
    /// Auto may play it.
    pub on: bool,
    /// Starred: Auto plays it twice as often.
    pub fav: bool,
    /// What it is made of, in a few words.
    pub inside: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Show {
    #[default]
    All,
    On,
    Starred,
    Yours,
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
    }
}

fn star(d: &mut DirectorSettings, id: &str, on: bool) {
    if let Some(look) = id.strip_prefix("look:") {
        d.fav_looks.retain(|x| x != look);
        if on {
            d.fav_looks.push(look.to_string());
        }
    }
}

/// "Groove · Sweep": several parts have a Radar, a Bloom and a Bounce.
pub fn look_name(l: &playbook::Look) -> String {
    format!("{} · {}", l.section.name(), auto::look_title(l.id))
}

fn items(v: &View) -> Vec<Item> {
    let d = &v.e.comp.director;
    let looks = playbook::LOOKS.iter().map(|l| Item {
        id: format!("look:{}", l.id),
        title: auto::look_title(l.id),
        yours: false,
        suits: Section::ALL.map(|s| s == l.section),
        strobes: l.strobe(),
        on: look_on(d, l),
        fav: d.fav_looks.iter().any(|f| f == l.id),
        inside: l.moves().map(|m| m.effect).collect::<Vec<_>>().join(" + "),
    });
    let files = registry::all();
    let files = files.iter().map(|e| Item {
        id: format!("fx:{}", e.id),
        title: e.name.clone(),
        yours: true,
        suits: Section::ALL.map(|s| e.tags.suits(s)),
        strobes: e.tags.strobe,
        on: d.library_effects.contains(&e.id),
        fav: false,
        inside: format!("Effect file ({})", e.tags.role.name().to_lowercase()),
    });
    looks.chain(files).collect()
}

/// What Auto is playing: its card's id and its name in full.
pub fn live(v: &View) -> Option<(String, String)> {
    let name = &v.e.comp.director_rt.look_name;
    if !v.e.comp.director.on || name.is_empty() || name == playbook::IDLE.id {
        return None;
    }
    if let Some(l) = playbook::find(name) {
        return Some((format!("look:{}", l.id), look_name(l)));
    }
    let file = name.strip_prefix("fx:")?;
    let title = registry::all().iter().find(|e| e.id == file).map_or(file.to_string(), |e| e.name.clone());
    Some((name.clone(), title))
}

/// "Never use this": switched off for good, and Auto moves on at once. Undo brings it back.
pub fn never_use_live(v: &mut View) {
    if let Some((id, title)) = live(v) {
        allow(&mut v.e.comp.director, &id, false);
        v.s.looks.removed = Some((id, title));
    }
}

pub fn undo_never(v: &mut View) {
    if let Some((id, _)) = v.s.looks.removed.take() {
        allow(&mut v.e.comp.director, &id, true);
    }
}

/// The moving picture of a card, small.
fn frame_of(id: &str, beat: f64, audio: &lumen_core::AudioBands, pal: &[[f32; 3]; 4]) -> Option<lumen_core::Frame> {
    if let Some(l) = id.strip_prefix("look:").and_then(playbook::find) {
        return Some(auto::look_frame(l, beat, audio, pal));
    }
    let file = id.strip_prefix("fx:")?;
    let e = registry::ready(file)?;
    Some(clips::thumb_effect(&e, &BTreeMap::new(), Paint::Slot(1), beat, audio, pal))
}

/// That picture laid over the stage: what each pixel of each fixture would
/// show, near enough to judge it by (effects that run along strips are
/// drawn across the stage here).
fn on_the_stage(v: &View, f: &lumen_core::Frame) -> Vec<Vec<[u8; 3]>> {
    let aspect = v.e.output.aspect.max(0.1);
    v.e.output
        .fixtures
        .iter()
        .map(|fx| {
            let Some(ty) = v.e.output.types.get(fx.type_id) else { return Vec::new() };
            fx.pixel_positions(aspect, ty)
                .into_iter()
                .map(|(u, vv)| {
                    let x = ((u.clamp(0.0, 0.999)) * f.width as f32) as usize;
                    let y = ((vv.clamp(0.0, 0.999)) * f.height as f32) as usize;
                    let c = f.get(x, y);
                    let a = c.a.clamp(0.0, 1.0);
                    [(c.r * a).clamp(0.0, 1.0), (c.g * a).clamp(0.0, 1.0), (c.b * a).clamp(0.0, 1.0)].map(|x| (x * 255.0) as u8)
                })
                .collect()
        })
        .collect()
}

/// A five-pointed star, outlined or filled.
fn paint_star(p: &egui::Painter, c: egui::Pos2, r: f32, filled: bool, colour: Color32) {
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
fn switch(ui: &mut egui::Ui, rect: Rect, id: egui::Id, on: bool, blocked: bool) -> bool {
    let t = theme::current();
    let r = ui.interact(rect, id, Sense::click());
    let p = ui.painter();
    let fill = if on && blocked { t.warn } else if on { t.ok } else { t.raised };
    p.rect_filled(rect, rect.height() / 2.0, fill);
    let knob = if on { rect.right() - rect.height() / 2.0 } else { rect.left() + rect.height() / 2.0 };
    p.circle_filled(egui::pos2(knob, rect.center().y), rect.height() / 2.0 - 2.5, if on { Color32::BLACK } else { t.weak });
    r.on_hover_text(if on { "On: Auto may play it. Click to switch it off." } else { "Off: Auto never plays it. Click to switch it on." }).clicked()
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
    egui::Frame::new().fill(t.panel).corner_radius(t.radius).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(50.0);
        // In a narrow panel (the Play screen) the buttons get a line of their own.
        let narrow = ui.available_width() < 520.0;
        let buttons = |v: &mut View, ui: &mut egui::Ui| {
            let can = on && now.is_some() && !idle;
            if ui.add_enabled(on, egui::Button::new(if held { "Release hold" } else { "Hold" })).on_hover_text("Keep this look until you release it (H)").clicked() {
                v.e.comp.director_rt.hold = !held;
            }
            if ui.add_enabled(can && !held, egui::Button::new("Skip")).on_hover_text("Move on to another look for this part now").clicked() {
                v.e.comp.director_rt.skip = true;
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
                ui.label(RichText::new("Slow breathe").color(t.text));
            } else if let Some((_, title)) = &now {
                ui.label(RichText::new("●").color(stage::section_color(sec)));
                ui.label(RichText::new(title).font(theme::bold(t.text_size)));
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
                let next = v.e.comp.director_rt.next_in_bars.filter(|_| !idle && listening);
                let words = match (held, next) {
                    (true, _) => "Held: this look stays until you release it".to_string(),
                    (_, Some(1)) => "Next look in 1 bar".to_string(),
                    (_, Some(n)) => format!("Next look in {n} bars"),
                    _ => "The next look comes with the next part of the song".to_string(),
                };
                ui.label(RichText::new(words).color(t.weak).size(t.text_size - 2.0));
            } else {
                ui.label(RichText::new(" ").size(t.text_size - 2.0));
            }
        });
    });
}

const BETWEEN: Color32 = Color32::from_rgb(70, 200, 190);

/// Set up › Looks.
pub fn page(v: &mut View, ui: &mut egui::Ui) {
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
        if ui.selectable_label(v.s.looks.between, RichText::new("Between tracks").color(BETWEEN)).on_hover_text("What plays when the music has stopped").clicked() {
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
        ui.add(egui::TextEdit::singleline(&mut v.s.looks.search).hint_text("Search").desired_width(130.0));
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
    let live_id = live(v).map(|l| l.0);
    let (beat, audio) = (v.e.comp.beat, v.e.bands);
    let pal = v.e.comp.palettes.current(beat);
    let selected = v.s.looks.selected.clone().filter(|s| items.iter().any(|i| &i.id == s)).or_else(|| live_id.clone()).or_else(|| shown.first().map(|i| i.id.clone()));
    let (mut select, mut flip, mut flip_star) = (None, None, None);
    let height = ui.available_height();
    let grid_w = (ui.available_width() - DETAIL_W - 12.0).max(CARD.x + 8.0);
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(grid_w, height), egui::Layout::top_down(egui::Align::Min), |ui| {
            if shown.is_empty() {
                ui.label(RichText::new("Nothing matches. Clear the search or the filters.").color(t.weak));
            }
            egui::ScrollArea::vertical().id_salt("looks_grid").auto_shrink([false, false]).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(8.0);
                    for item in &shown {
                        let (rect, r) = ui.allocate_exact_size(CARD, Sense::click());
                        if !ui.is_rect_visible(rect) {
                            continue;
                        }
                        let (is_live, is_sel) = (live_id.as_deref() == Some(item.id.as_str()), selected.as_deref() == Some(item.id.as_str()));
                        let blocked = flash_safe && item.strobes;
                        let p = ui.painter_at(rect);
                        p.rect_filled(rect, t.radius, t.panel);
                        let pic = Rect::from_min_size(rect.min + Vec2::splat(6.0), Vec2::new(CARD.x - 12.0, 66.0));
                        p.rect_filled(pic, 3.0, Color32::BLACK);
                        if let Some(f) = frame_of(&item.id, beat, &audio, &pal) {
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
                        let parts: Vec<_> = Section::ALL.iter().zip(item.suits).filter(|(_, s)| *s).map(|(n, _)| n.name()).collect();
                        let under = if item.yours { format!("Library · {}", parts.join(", ")) } else { parts.join(", ") };
                        let under = p.layout_no_wrap(under, FontId::proportional(t.text_size - 4.0), t.weak);
                        p.with_clip_rect(Rect::from_min_max(rect.min, egui::pos2(rect.right() - 6.0, rect.bottom()))).galley(egui::pos2(left, pic.bottom() + 22.0), under, t.weak);
                        // The switch and the star have their own clicks; the rest of the card selects.
                        let sw = Rect::from_min_size(egui::pos2(left, rect.bottom() - 24.0), Vec2::new(34.0, 18.0));
                        if switch(ui, sw, ui.scope_id().with(("switch", &item.id)), item.on, blocked) {
                            flip = Some((item.id.clone(), !item.on));
                        }
                        let p = ui.painter_at(rect);
                        let (word, colour) = match (item.on, blocked) {
                            (true, true) => ("Flash-safe", t.warn),
                            (true, false) => ("On", t.ok),
                            (false, _) => ("Off", t.weak),
                        };
                        let word = p.layout_no_wrap(word.to_string(), FontId::proportional(t.text_size - 3.5), colour);
                        p.with_clip_rect(Rect::from_min_max(rect.min, egui::pos2(rect.right() - 26.0, rect.bottom()))).galley(egui::pos2(sw.right() + 6.0, sw.center().y - 7.0), word, colour);
                        if !item.yours {
                            let st = Rect::from_center_size(egui::pos2(rect.right() - 16.0, sw.center().y), Vec2::splat(20.0));
                            let sr = ui.interact(st, ui.scope_id().with(("star", &item.id)), Sense::click());
                            paint_star(ui.painter(), st.center(), 8.0, item.fav, if item.fav { t.accent } else { t.weak });
                            if sr.on_hover_text(if item.fav { "Starred: Auto plays it twice as often. Click to unstar." } else { "Star it and Auto plays it twice as often" }).clicked() {
                                flip_star = Some((item.id.clone(), !item.fav));
                            }
                        }
                        let edge = if is_sel { Stroke::new(2.0, t.accent) } else if is_live { Stroke::new(2.0, t.accent.gamma_multiply(0.6)) } else if r.hovered() { Stroke::new(1.0, t.line) } else { Stroke::NONE };
                        ui.painter().rect_stroke(rect, t.radius, edge, StrokeKind::Inside);
                        if r.clicked() {
                            select = Some(item.id.clone());
                        }
                    }
                });
            });
        });
        ui.add_space(4.0);
        ui.allocate_ui_with_layout(Vec2::new(DETAIL_W, height), egui::Layout::top_down(egui::Align::Min), |ui| {
            let Some(item) = selected.as_ref().and_then(|s| items.iter().find(|i| &i.id == s)) else { return };
            egui::Frame::new().fill(t.panel).corner_radius(t.radius + 2).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                ui.set_width(DETAIL_W - 20.0);
                // Large, on the stage itself.
                let lights = frame_of(&item.id, beat, &audio, &pal).map(|f| on_the_stage(v, &f)).unwrap_or_default();
                let w = ui.available_width();
                stage::paint_these_lights(ui, v, &lights, Vec2::new(w, w), &|_| None);
                ui.add_space(4.0);
                let part = Section::ALL.iter().zip(item.suits).filter(|(_, s)| *s).map(|(n, _)| n.name()).collect::<Vec<_>>().join(", ");
                ui.label(RichText::new(&item.title).font(theme::bold(t.text_size + 3.0)));
                ui.label(RichText::new(if item.yours { format!("Effect file · suits {part}") } else { format!("{part} look") }).color(t.weak).size(t.text_size - 2.0));
                ui.label(RichText::new(&item.inside).color(t.weak).size(t.text_size - 2.0));
                ui.add_space(6.0);
                let blocked = flash_safe && item.strobes;
                ui.horizontal(|ui| {
                    let text = RichText::new(if item.on { "On" } else { "Off" }).font(theme::bold(t.text_size)).color(if item.on { Color32::BLACK } else { t.weak });
                    if ui.add(egui::Button::new(text).fill(if item.on { t.ok } else { t.raised }).min_size(Vec2::new(64.0, 28.0))).on_hover_text("Whether Auto may play it").clicked() {
                        flip = Some((item.id.clone(), !item.on));
                    }
                    if !item.yours {
                        // (The star is drawn: the app's font has no star in it on Windows.)
                        let text = RichText::new(if item.fav { "      Starred" } else { "      Star" }).color(if item.fav { t.accent } else { t.text });
                        let r = ui.add(egui::Button::new(text).min_size(Vec2::new(0.0, 28.0)));
                        paint_star(ui.painter(), egui::pos2(r.rect.left() + 16.0, r.rect.center().y), 7.5, item.fav, if item.fav { t.accent } else { t.weak });
                        if r.on_hover_text("A starred look plays twice as often").clicked() {
                            flip_star = Some((item.id.clone(), !item.fav));
                        }
                    }
                });
                if item.on && blocked {
                    ui.label(RichText::new("It strobes, and Flash-safe is on: Auto won't play it.").color(t.warn).size(t.text_size - 2.0));
                }
                ui.add_space(6.0);
                let can_try = !item.yours && item.on && !blocked;
                let why = if item.yours {
                    "Effect files can't be tried from here yet: they play when Auto picks them"
                } else if !item.on {
                    "Switch it on first: Auto drops a look that is off straight away"
                } else if blocked {
                    "Flash-safe keeps it out"
                } else {
                    "Plays it on your lights now; Auto carries on from there"
                };
                if ui.add_enabled(can_try, egui::Button::new("Try it on the lights now").min_size(Vec2::new(ui.available_width(), 30.0))).on_hover_text(why).on_disabled_hover_text(why).clicked() {
                    if let Some(l) = item.id.strip_prefix("look:").and_then(playbook::find) {
                        if !v.e.comp.director.on {
                            auto::toggle_auto(v);
                        }
                        v.e.comp.director_rt.preview = Some(l.id.to_string());
                    }
                }
                ui.label(RichText::new("The picture shows it laid over your stage, near enough to judge it by.").color(t.weak).size(t.text_size - 4.0));
            });
        });
    });
    if let Some(id) = select {
        v.s.looks.selected = Some(id);
    }
    if let Some((id, on)) = flip {
        if v.s.looks.removed.as_ref().is_some_and(|r| r.0 == id) {
            v.s.looks.removed = None;
        }
        allow(&mut v.e.comp.director, &id, on);
    }
    if let Some((id, on)) = flip_star {
        star(&mut v.e.comp.director, &id, on);
    }
}

/// What plays when the music stops. One calm look for now.
fn between_tracks(v: &mut View, ui: &mut egui::Ui) {
    let t = theme::current();
    ui.add_space(8.0);
    egui::Frame::new().fill(t.panel).corner_radius(t.radius + 2).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
        ui.set_width(ui.available_width().min(560.0));
        ui.label(RichText::new("Between tracks").font(theme::bold(t.text_size + 2.0)).color(BETWEEN));
        ui.label("When the music has stopped for 12 seconds, the lights go to a calm look by themselves and stay there until the music is back.");
        ui.add_space(8.0);
        let (beat, audio) = (v.e.comp.beat, v.e.bands);
        let pal = v.e.comp.palettes.current(beat);
        let f = auto::look_frame(&playbook::IDLE, beat, &audio, &pal);
        let lights = on_the_stage(v, &f);
        stage::paint_these_lights(ui, v, &lights, Vec2::new(280.0, 220.0), &|_| None);
        ui.label(RichText::new("Slow breathe").font(theme::bold(t.text_size)));
        ui.label(RichText::new("On. A slow, dim breathing wash in your palette's first colour.").color(t.weak).size(t.text_size - 2.0));
        ui.add_space(6.0);
        ui.label(RichText::new("More calm looks to choose from here are planned.").color(t.weak).size(t.text_size - 3.0));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, part: usize, on: bool, strobes: bool) -> Item {
        let mut suits = [false; 5];
        suits[part] = true;
        Item { id: id.into(), title: id.into(), yours: false, suits, strobes, on, fav: false, inside: String::new() }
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
}
