//! Cues on the Live page, in the place of the scenes: what played, saved
//! under a name, each with its picture. Click one to go back to it, or go
//! through them in order with Go (G, or a pad).

use crate::engine::Engine;
use crate::perform::{self, tiles_across, Words, TILE_GAP, TILE_H};
use crate::{stage, theme};
use eframe::egui::{self, RichText, Vec2};
use lumen_core::cues::{Cue, Plays};
use lumen_core::scenes::shown;
use lumen_core::Composition;

/// A cue being dragged to another place in the order.
#[derive(Clone, Copy)]
struct Held(usize);

/// What a cue plays, in a line: "Radar · Solid · 80%".
fn made_of(comp: &Composition, cue: &Cue) -> String {
    let clip = |id: u64| comp.layers.iter().flat_map(|l| l.clips.iter().flatten()).find(|c| c.id == id);
    let on: Vec<u64> = cue.layers.iter().filter(|l| !l.muted && l.level > 0.0).filter_map(|l| l.clip).collect();
    let names: Vec<String> = on.iter().filter_map(|id| clip(*id)).map(|c| shown(&c.name).into_owned()).collect();
    let mine = if !names.is_empty() { names.join(" · ") } else if on.is_empty() { "Dark".into() } else { "Its clips are gone".into() };
    let mut line = match cue.plays {
        Plays::Mine => mine,
        Plays::Both if names.is_empty() => "Auto, with your layers".into(),
        Plays::Both => format!("{mine} over Auto"),
        Plays::Auto => format!("Auto · {}", cue.palette),
    };
    if cue.master < 0.995 {
        line += &format!(" · {:.0}%", cue.master * 100.0);
    }
    line
}

/// What was asked for, done once all is drawn.
enum Asked {
    Go(usize),
    Rename(usize),
    Update(usize),
    Delete(usize),
    Move(usize, usize),
}

/// The row over the tiles, and the tiles.
pub fn tiles(engine: &mut Engine, play: &mut crate::clips::State, ui: &mut egui::Ui) {
    let t = theme::current();
    let next = engine.comp.next_cue();
    let mut asked = None;
    ui.horizontal(|ui| {
        ui.set_height(30.0);
        perform::tabs(play, ui);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let word = |s: &str| RichText::new(s).font(theme::bold(t.text_size - 2.0));
            // (It is there from the start and always as wide: when "Save" moved
            // over for it, a second press landed on "Go".)
            let words = next.map_or("Go ›".into(), |i| format!("Go: {} ›", engine.comp.cues[i].name));
            let go = |ui: &mut egui::Ui| ui.add_sized([150.0, 30.0], egui::Button::new(word(&words)).truncate());
            let go = ui.add_enabled_ui(next.is_some(), go).inner.on_hover_text("Go to the next cue (G)");
            if let Some(i) = next.filter(|_| go.clicked()) {
                asked = Some(Asked::Go(i));
            }
            let roomy = ui.available_width() > 200.0;
            let save = egui::Button::new(word(if roomy { "+ Save this as a cue" } else { "+ Save" })).min_size(Vec2::new(0.0, 30.0));
            if ui.add(save).on_hover_text("Saves what plays now: your clips, their levels and mutes, the colours, the master, and whether Auto is on").clicked() {
                engine.comp.save_cue();
                let c = &engine.comp.cues[engine.comp.cues.len() - 1];
                play.renaming = Some((c.id, c.name.clone(), true));
            }
        });
    });
    ui.add_space(8.0 - ui.spacing().item_spacing.y);
    if engine.comp.cues.is_empty() {
        ui.add_space(8.0);
        ui.label(RichText::new("No cues yet. Get the lights the way you want them, then save them here: one press brings them back.").color(t.weak).size(t.text_size - 1.0));
        return;
    }
    let shape = stage::lights_shape(engine);
    let places = stage::mini_places(&engine.output);
    let held = egui::DragAndDrop::payload::<Held>(ui.ctx()).map(|h| h.0);
    let let_go = ui.input(|i| i.pointer.any_released());
    let mut seen = Vec::new();
    egui::ScrollArea::vertical().id_salt("cue_tiles").auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(TILE_GAP);
        let (across, w) = tiles_across(ui.available_width());
        let cues = engine.comp.cues.clone();
        for (k, line) in cues.chunks(across).enumerate() {
            ui.horizontal(|ui| {
                for (j, cue) in line.iter().enumerate() {
                    let i = k * across + j;
                    let (rect, r) = ui.allocate_exact_size(Vec2::new(w, TILE_H), egui::Sense::click_and_drag());
                    let naming = play.renaming.as_ref().filter(|n| n.0 == cue.id).map(|n| n.2);
                    if naming == Some(true) {
                        ui.scroll_to_rect(rect, None);
                    }
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    let naming = naming.is_some();
                    let id = format!("cue:{}", cue.id);
                    let last = engine.comp.cue_now == Some(cue.id);
                    let now = last && engine.comp.cue_is_on(cue);
                    let words = Words {
                        title: if naming { format!("{}", i + 1) } else { format!("{}  {}", i + 1, cue.name) },
                        line: made_of(&engine.comp, cue),
                        mark: if now { Some("Now") } else if next == Some(i) { Some("Next") } else if last { Some("Last") } else { None },
                        lit: now,
                        more: false,
                    };
                    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                    let title = perform::tile(&p, rect, &words, (shape, &places, play.tiles.picture(&id)), r.hovered() && held.is_none());
                    if engine.comp.cue_waits.is_some_and(|c| c.cue == cue.id) {
                        crate::clip_grid::paint_wait(&p, rect, rect.shrink(6.0), engine.comp.into_the_wait());
                    }
                    if naming {
                        name_box(engine, play, ui, egui::Rect::from_min_max(title.left_top() + Vec2::new(12.0, -4.0), egui::pos2(rect.right() - 6.0, title.top() + 18.0)));
                    }
                    r.dnd_set_drag_payload(Held(i));
                    if held.is_some_and(|h| h != i) && r.contains_pointer() {
                        let after = ui.ctx().pointer_latest_pos().is_some_and(|at| at.x > rect.center().x);
                        let x = if after { rect.right() + TILE_GAP / 2.0 } else { rect.left() - TILE_GAP / 2.0 };
                        ui.painter().vline(x, rect.y_range(), egui::Stroke::new(3.0, t.accent));
                        if let_go {
                            asked = held.map(|h| Asked::Move(h, i + after as usize));
                        }
                    }
                    r.context_menu(|ui| {
                        ui.set_min_width(210.0);
                        for (word, what) in [("Rename", Asked::Rename(i)), ("Set it to what plays now", Asked::Update(i))] {
                            if ui.button(word).clicked() {
                                asked = Some(what);
                                ui.close();
                            }
                        }
                        if ui.button(RichText::new("Delete").color(t.err)).on_hover_text("Undo brings it back").clicked() {
                            asked = Some(Asked::Delete(i));
                            ui.close();
                        }
                    });
                    if held.is_none() && !naming && r.on_hover_text(format!("{}\nClick to go to it, right-click to change it, drag it to another place.", words.line)).clicked() {
                        asked = Some(Asked::Go(i));
                    }
                    seen.push(id);
                }
            });
        }
    });
    let time = ui.input(|i| i.time);
    perform::refresh_pictures(play, time, &seen, |id| {
        let cue = engine.comp.cues.iter().find(|c| id.strip_prefix("cue:") == Some(&c.id.to_string()))?;
        Some(engine.lights_of_cue(cue))
    });
    match asked {
        Some(Asked::Go(i)) => engine.go_to_cue(i),
        Some(Asked::Rename(i)) => play.renaming = engine.comp.cues.get(i).map(|c| (c.id, c.name.clone(), true)),
        Some(Asked::Update(i)) => engine.comp.update_cue(i),
        Some(Asked::Delete(i)) if i < engine.comp.cues.len() => {
            engine.comp.cues.remove(i);
        }
        Some(Asked::Move(from, to)) => engine.comp.move_cue(from, to),
        _ => {}
    }
}

/// A cue's name, being typed: kept with Enter or a click elsewhere, as it was with Esc.
fn name_box(engine: &mut Engine, play: &mut crate::clips::State, ui: &mut egui::Ui, rect: egui::Rect) {
    let t = theme::current();
    let Some((id, mut name, fresh)) = play.renaming.take() else { return };
    let mut place = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    let r = place.add_sized(rect.size(), egui::TextEdit::singleline(&mut name).font(theme::bold(t.text_size - 3.0)).margin(egui::Margin::symmetric(4, 0)).align(egui::Align2::LEFT_CENTER));
    if fresh {
        // (The whole of it marked: what is typed takes its place.)
        use egui::text::{CCursor, CCursorRange};
        r.request_focus();
        let mut state = egui::TextEdit::load_state(ui.ctx(), r.id).unwrap_or_default();
        state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(name.chars().count()))));
        state.store(ui.ctx(), r.id);
    }
    if r.lost_focus() {
        let kept = !ui.input(|i| i.key_pressed(egui::Key::Escape)) && !name.trim().is_empty();
        if let Some(c) = engine.comp.cues.iter_mut().find(|c| c.id == id).filter(|_| kept) {
            c.name = name.trim().to_string();
        }
        return;
    }
    play.renaming = Some((id, name, false));
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumen_core::{Clip, Generator, Layer, Paint};

    #[test]
    fn a_cue_says_what_it_plays() {
        let mut c = Composition::new(4, 4, 2);
        for name in ["Radar", "Solid"] {
            let mut l = Layer::new(name, 2);
            l.clips[0] = Some(Clip::new(name, Generator::Solid { color: Paint::Slot(0) }));
            c.layers.push(l);
        }
        c.save_cue();
        c.trigger_column(0);
        c.save_cue();
        c.layers[0].bypass = true;
        c.master = 0.4;
        c.save_cue();
        c.director.on = true;
        c.master = 1.0;
        c.save_cue();
        c.director.mix = lumen_core::AutoMix::Layered;
        c.layers[0].bypass = false;
        c.save_cue();
        let colours = c.palettes.list[0].name.clone();
        let said: Vec<String> = c.cues.iter().map(|q| made_of(&c, q)).collect();
        assert_eq!(said, ["Dark", "Radar · Solid", "Solid · 40%", &format!("Auto · {colours}"), "Radar · Solid over Auto"]);
        c.layers[1].clips[0] = None;
        assert_eq!(made_of(&c, &c.cues[1]), "Radar");
        assert_eq!(made_of(&c, &c.cues[2]), "Its clips are gone · 40%");
    }
}
