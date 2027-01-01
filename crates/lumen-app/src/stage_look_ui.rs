//! Looks that belong to the stage in the show: making and changing one
//! (Looks › This stage › New look for this stage, or Edit).

use crate::engine::Engine;
use crate::modifiers_ui::{self, Opens};
use crate::{stage, theme};
use eframe::egui::{self, Color32, RichText, Sense, Stroke, StrokeKind, Vec2};
use lumen_core::fx::registry;
use lumen_core::stage_look::{self, Piece, StageLook};
use lumen_core::{scenes, Section};

/// One being made or changed. Nothing in the show changes before Save.
#[derive(Clone, Debug)]
pub struct Editing {
    pub look: StageLook,
    /// It isn't in the show yet.
    pub new: bool,
    /// The group last touched: outlined in the picture.
    pub group: Option<String>,
    /// Delete was pressed once: it asks before it does.
    pub sure: bool,
    lights: (f64, Vec<Vec<[u8; 3]>>),
}

impl Editing {
    pub fn of(look: StageLook, new: bool) -> Self {
        Editing { look, new, group: None, sure: false, lights: (0.0, Vec::new()) }
    }
}

/// "Kick flash", or the name of an effect file.
pub fn effect_name(effect: &str) -> String {
    match effect.strip_prefix("fx:") {
        Some(id) => registry::all().iter().find(|e| e.id == id).map_or_else(|| format!("{id} (missing)"), |e| e.name.clone()),
        None => scenes::shown(effect).to_string(),
    }
}

/// "Head: Bass bloom · Belly: Kick burst": what it is made of, two groups
/// that do the same thing together ("Eye left, Eye right: Kick flash").
pub fn made_of(l: &StageLook) -> String {
    let mut by: Vec<(String, Vec<&str>)> = Vec::new();
    for p in &l.pieces {
        let name = effect_name(&p.effect);
        match by.iter_mut().find(|b| b.0 == name) {
            Some(b) => b.1.push(&p.group),
            None => by.push((name, vec![&p.group])),
        }
    }
    by.iter().map(|(e, g)| format!("{}: {e}", g.join(", "))).collect::<Vec<_>>().join(" · ")
}

/// Start a new one, for the part of the song the page is showing.
pub fn start_new(engine: &mut Engine, editing: &mut Option<Editing>, part: Option<usize>) {
    let list = &engine.comp.director.stage_looks;
    let id = stage_look::free_id(list);
    let section = part.map_or(Section::Drop, |p| Section::ALL[p]);
    *editing = Some(Editing::of(StageLook::new(&id, "New look", section, &[]), true));
}

pub fn start_editing(engine: &mut Engine, editing: &mut Option<Editing>, id: &str) {
    if let Some(l) = engine.comp.director.stage_looks.iter().find(|l| l.id == id) {
        *editing = Some(Editing::of(l.clone(), false));
    }
}

/// Keep it in the show: in its old place, or after the others.
fn save(list: &mut Vec<StageLook>, mut look: StageLook) {
    look.name = look.name.trim().to_string();
    if look.name.is_empty() {
        look.name = "New look".into();
    }
    match list.iter_mut().find(|l| l.id == look.id) {
        Some(l) => *l = look,
        None => list.push(look),
    }
}

/// Put an effect on a group, or take what it has away ("").
fn choose(look: &mut StageLook, group: &str, effect: &str) {
    if effect.is_empty() {
        look.pieces.retain(|p| p.group != group);
    } else if let Some(p) = look.pieces.iter_mut().find(|p| p.group == group) {
        p.effect = effect.into();
    } else {
        look.pieces.push(Piece { group: group.into(), effect: effect.into(), slot: 0, level: 1.0, modifiers: Default::default() });
    }
}

const LABEL_W: f32 = 118.0;
const EFFECT_W: f32 = 170.0;
const PICTURE_W: f32 = 340.0;
const LEVEL_W: f32 = 136.0;
const MODIFIERS_W: f32 = 104.0;

/// The page while one is being made or changed.
/// `picked`: the look picked on the Looks page, for one that is kept.
pub fn page(engine: &mut Engine, editing: &mut Option<Editing>, picked: &mut Option<String>, backdrop: &crate::backdrop::State, ui: &mut egui::Ui) {
    let Some(mut ed) = editing.take() else { return };
    let t = theme::current();
    ui.label(RichText::new(if ed.new { "New look for this stage" } else { "Edit look" }).font(theme::bold(t.text_size + 6.0)));
    ui.label(RichText::new("Say what each part of the stage does. Leave a part on \"Nothing\" to keep it dark.").color(t.weak));
    ui.add_space(8.0);
    let mut stay = true;
    let height = ui.available_height();
    let left_w = (ui.available_width() - PICTURE_W - 24.0).clamp(420.0, 700.0);
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(left_w, height), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.horizontal(|ui| {
                column(ui, LABEL_W, RichText::new("Name").color(t.weak));
                ui.add(egui::TextEdit::singleline(&mut ed.look.name).char_limit(40).desired_width(260.0).background_color(t.raised));
            });
            ui.horizontal(|ui| {
                column(ui, LABEL_W, RichText::new("Part of the song").color(t.weak));
                for s in Section::ALL {
                    ui.selectable_value(&mut ed.look.section, s, s.name());
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                for (name, w) in [("Group", LABEL_W), ("Effect", EFFECT_W), ("Colour", 4.0 * 24.0 + 3.0 * ui.spacing().item_spacing.x), ("Brightness", LEVEL_W), ("Modifiers", MODIFIERS_W)] {
                    column(ui, w, RichText::new(name).color(t.weak).size(t.text_size - 1.0));
                }
            });
            egui::ScrollArea::vertical().id_salt("stage_look_groups").max_height((height - 195.0).max(120.0)).auto_shrink([false, true]).show(ui, |ui| {
                for (i, g) in engine.output.group_names().iter().enumerate() {
                    group_row(engine, ui, &mut ed, i, g);
                }
            });
            ui.label(RichText::new("The colours are the four of the palette that is playing, so the look changes with it.").color(t.weak).size(t.text_size - 2.0));
            ui.add_space(6.0);
            stay = buttons(engine, picked, ui, &mut ed);
        });
        ui.add_space(8.0);
        ui.allocate_ui_with_layout(Vec2::new(ui.available_width().max(PICTURE_W), height), egui::Layout::top_down(egui::Align::Min), |ui| picture(engine, backdrop, ui, &mut ed));
    });
    if stay {
        *editing = Some(ed);
    }
}

/// A label as wide as its column.
fn column(ui: &mut egui::Ui, width: f32, text: RichText) {
    ui.allocate_ui_with_layout(Vec2::new(width, 26.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(width);
        ui.label(text);
    });
}

/// One group: what it does, in which colour, how bright.
fn group_row(engine: &Engine, ui: &mut egui::Ui, ed: &mut Editing, i: usize, group: &str) {
    let t = theme::current();
    let chosen = ed.group.as_deref() == Some(group);
    let mut touched = false;
    let r = egui::Frame::new().fill(t.panel).stroke(crate::theme::edge()).corner_radius(t.radius).inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(LABEL_W, 26.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_width(LABEL_W);
                crate::util::dot(ui, stage::group_color(i));
                ui.add(egui::Label::new(RichText::new(group).font(theme::bold(t.text_size))).truncate());
            });
            let now = ed.look.piece(group).map(|p| p.effect.clone()).unwrap_or_default();
            let says = if now.is_empty() { "Nothing".to_string() } else { effect_name(&now) };
            egui::ComboBox::from_id_salt(("stage_look_effect", group)).width(EFFECT_W).height(420.0).selected_text(says).show_ui(ui, |ui| {
                let mut pick = |ui: &mut egui::Ui, effect: &str, name: String| {
                    if ui.selectable_label(now == effect, name).clicked() {
                        choose(&mut ed.look, group, effect);
                        touched = true;
                    }
                };
                pick(ui, "", "Nothing".into());
                for (title, _, list) in scenes::catalog() {
                    ui.label(RichText::new(title).color(t.weak).size(t.text_size - 2.0));
                    for g in &list {
                        let name = scenes::name(g);
                        pick(ui, &name, effect_name(&name));
                    }
                }
                let files: Vec<_> = registry::all().iter().filter(|e| registry::ready(&e.id).is_some()).cloned().collect();
                if !files.is_empty() {
                    ui.label(RichText::new("Library and yours").color(t.weak).size(t.text_size - 2.0));
                    for e in files {
                        pick(ui, &format!("fx:{}", e.id), e.name.clone());
                    }
                }
            });
            let Some(p) = ed.look.pieces.iter_mut().find(|p| p.group == group) else { return };
            let pal = engine.comp.palettes.current(engine.comp.beat);
            for (s, c) in pal.iter().enumerate() {
                let (rect, r) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                let c = Color32::from_rgb((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8);
                ui.painter().rect_filled(rect.shrink(3.0), 3.0, c);
                if p.slot as usize == s {
                    ui.painter().rect_stroke(rect, 4.0, Stroke::new(2.0, t.accent), StrokeKind::Inside);
                }
                if r.on_hover_text(format!("Colour {} of the palette", s + 1)).clicked() {
                    p.slot = s as u8;
                    touched = true;
                }
            }
            let mut percent = (p.level * 100.0).round();
            ui.spacing_mut().slider_width = LEVEL_W - 62.0;
            if ui.add(egui::Slider::new(&mut percent, 10.0..=100.0).suffix("%").integer()).on_hover_text("How bright").changed() {
                p.level = percent / 100.0;
                touched = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                touched |= modifiers_ui::button(ui, group, group, "None", MODIFIERS_W, Opens::Below, &mut p.modifiers);
            });
        });
    });
    if chosen {
        ui.painter().rect_stroke(r.response.rect, t.radius, Stroke::new(2.0, t.accent), StrokeKind::Inside);
    }
    if touched || r.response.interact(Sense::hover()).hovered() && ui.input(|i| i.pointer.any_pressed()) {
        ed.group = Some(group.to_string());
    }
}

/// Save, Cancel, Delete. False when the page is done with.
fn buttons(engine: &mut Engine, picked: &mut Option<String>, ui: &mut egui::Ui, ed: &mut Editing) -> bool {
    let t = theme::current();
    let mut stay = true;
    ui.horizontal(|ui| {
        let dark = ed.look.pieces.is_empty();
        let text = RichText::new("Save").font(theme::bold(t.text_size)).color(if dark { t.weak } else { t.on_accent });
        let b = egui::Button::new(text).fill(if dark { t.raised } else { t.accent }).min_size(Vec2::new(70.0, 30.0));
        if ui.add_enabled(!dark, b).on_disabled_hover_text("Give at least one part of the stage something to do").clicked() {
            save(&mut engine.comp.director.stage_looks, ed.look.clone());
            *picked = Some(ed.look.engine_id());
            stay = false;
        }
        if ui.add(egui::Button::new("Cancel").min_size(Vec2::new(70.0, 30.0))).clicked() {
            stay = false;
        }
        if !ed.new {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let says = if ed.sure { "Really delete it?" } else { "Delete this look" };
                if ui.add(egui::Button::new(RichText::new(says).color(t.err)).min_size(Vec2::new(0.0, 30.0))).clicked() {
                    if ed.sure {
                        engine.comp.director.stage_looks.retain(|l| l.id != ed.look.id);
                        engine.comp.director.look_modifiers.remove(&ed.look.engine_id());
                        stay = false;
                    }
                    ed.sure = true;
                }
            });
        }
    });
    stay
}

fn picture(engine: &mut Engine, backdrop: &crate::backdrop::State, ui: &mut egui::Ui, ed: &mut Editing) {
    let t = theme::current();
    egui::Frame::new().fill(t.panel).stroke(crate::theme::edge()).corner_radius(t.radius + 2).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let time = ui.input(|i| i.time);
        if time - ed.lights.0 > 0.032 || ed.lights.1.len() != engine.output.fixtures.len() {
            ed.lights = (time, engine.lights_of_look(&ed.look, 0.0));
        }
        let w = ui.available_width();
        let on: Vec<bool> = engine.output.fixtures.iter().map(|f| ed.group.as_ref().is_some_and(|g| f.groups.contains(g))).collect();
        stage::paint_close_up_outlined(ui, engine, backdrop, &ed.lights.1, Vec2::new(w, w), &|i| on.get(i).copied().unwrap_or(false).then_some(t.accent));
        ui.add_space(4.0);
        ui.label(RichText::new("Moving on your own stage as you change it. The group you are on is outlined.").color(t.weak).size(t.text_size - 2.0));
        ui.add_space(4.0);
        let flash = engine.comp.director.flash_safe && ed.look.strobe();
        let why = if flash { "It strobes, and Flash-safe is on. Switch Flash-safe off to try it." } else { "Plays it on your lights now, until Auto's next change. It needn't be saved first." };
        let b = egui::Button::new("Try it on the lights now").min_size(Vec2::new(ui.available_width(), 30.0));
        if ui.add_enabled(!flash && !ed.look.pieces.is_empty(), b).on_hover_text(why).on_disabled_hover_text(why).clicked() {
            engine.comp.director_rt.draft = Some(ed.look.clone());
            crate::auto::try_on_the_lights(engine, &ed.look.engine_id());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_is_given_something_to_do_and_kept_dark_again() {
        let mut l = StageLook::new("a", "A", Section::Drop, &[]);
        choose(&mut l, "Head", "Kick flash");
        l.pieces[0].slot = 2;
        choose(&mut l, "Head", "Meteor");
        assert_eq!((l.pieces.len(), l.pieces[0].effect.as_str(), l.pieces[0].slot), (1, "Meteor", 2), "another effect keeps its colour");
        choose(&mut l, "Head", "");
        assert!(l.pieces.is_empty());
    }

    #[test]
    fn saving_changes_the_one_it_was_and_adds_a_new_one() {
        let mut list = vec![StageLook::new("look-1", "One", Section::Drop, &[]), StageLook::new("look-2", "Two", Section::Drop, &[])];
        save(&mut list, StageLook::new("look-1", "  Uno ", Section::Groove, &[]));
        assert_eq!((list.len(), list[0].name.as_str(), list[0].section), (2, "Uno", Section::Groove));
        let id = stage_look::free_id(&list);
        save(&mut list, StageLook::new(&id, "", Section::Drop, &[]));
        assert_eq!((list[2].id.as_str(), list[2].name.as_str()), ("look-3", "New look"));
    }

    #[test]
    fn what_it_is_made_of_puts_groups_that_do_the_same_together() {
        let l = StageLook::new("a", "A", Section::Drop, &[("Head", "Bass bloom", 0, 1.0), ("Eye left", "Kick flash", 3, 1.0), ("Eye right", "Kick flash", 3, 1.0)]);
        assert_eq!(made_of(&l), "Head: Bass bloom · Eye left, Eye right: Kick flash");
    }
}
