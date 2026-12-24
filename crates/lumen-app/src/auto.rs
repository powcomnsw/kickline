//! Auto mode controls: the card on the Play screen and the Set up → Auto page.
//!
//! The director itself lives in `lumen_core::director`; this is only the
//! buttons, the genre and mood settings, what Auto may use, and a readout of
//! what it is showing.

use crate::{stage, theme, View};
use eframe::egui::{self, Color32, RichText, Vec2};
use lumen_core::{playbook, scenes, AutoMix, Genre, Section};

/// Add `name` to `list` when it is switched off, take it out when it is on.
fn allow(list: &mut Vec<String>, name: &str, on: bool) {
    let present = list.iter().any(|n| n == name);
    if on && present {
        list.retain(|n| n != name);
    } else if !on && !present {
        list.push(name.to_string());
    }
}

/// "Auto-detect (Hard dance)" or the style picked by hand.
fn style_label(v: &View) -> String {
    let d = &v.e.comp.director;
    if d.auto_style { format!("Auto-detect ({})", d.genre.name()) } else { d.genre.name().to_string() }
}

fn genre_combo(v: &mut View, ui: &mut egui::Ui) {
    let label = style_label(v);
    let why = v.e.style_why.clone();
    let d = &mut v.e.comp.director;
    egui::ComboBox::from_id_salt("auto_genre").selected_text(label).width(190.0).show_ui(ui, |ui| {
        if ui
            .selectable_label(d.auto_style, "Auto-detect")
            .on_hover_text(match &why {
                Some(w) => format!("From each track: now {} ({w})", d.genre.name()),
                None => "From each track: rekordbox's genre tag, else the tempo and how often the kick lands".into(),
            })
            .clicked()
        {
            d.auto_style = true;
        }
        ui.separator();
        for g in Genre::ALL {
            if ui.selectable_label(!d.auto_style && d.genre == g, g.name()).on_hover_text(g.note()).clicked() {
                d.genre = g;
                d.auto_style = false;
            }
        }
    });
}

pub fn toggle_auto(v: &mut View) {
    v.e.comp.director.on = !v.e.comp.director.on;
    v.e.comp.director_rt.hold = false;
}

/// The Auto card on the Play screen.
pub fn card(v: &mut View, ui: &mut egui::Ui) {
    let t = theme::current();
    let on = v.e.comp.director.on;
    ui.horizontal(|ui| {
        let b = egui::Button::new(RichText::new(if on { "AUTO ON" } else { "AUTO OFF" }).font(theme::bold(t.text_size + 1.0)).color(if on { t.on_accent } else { t.weak }))
            .fill(if on { t.accent } else { t.raised })
            .min_size(Vec2::new(100.0, 30.0));
        if ui.add(b).on_hover_text("Kickline picks effects, colours and changes by itself, following the music (A)").clicked() {
            toggle_auto(v);
        }
        let hold = v.e.comp.director_rt.hold;
        let b = egui::Button::new(RichText::new("HOLD").font(theme::bold(t.text_size)).color(if hold { Color32::BLACK } else { t.weak }))
            .fill(if hold { t.warn } else { t.raised })
            .min_size(Vec2::new(60.0, 30.0));
        if ui.add_enabled(on, b).on_hover_text("Freeze the look Auto is showing now (H)").clicked() {
            v.e.comp.director_rt.hold = !hold;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("Pick looks…").on_hover_text("Choose which looks Auto plays, by sight").clicked() {
                v.s.mode = crate::Mode::Setup;
                v.s.page = crate::Page::Auto;
            }
        });
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        genre_combo(v, ui);
        ui.checkbox(&mut v.e.comp.director.flash_safe, "Flash-safe").on_hover_text("Never pick strobing effects");
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new("Calm").color(t.weak).size(t.text_size - 2.0));
        ui.spacing_mut().slider_width = 150.0;
        ui.add(egui::Slider::new(&mut v.e.comp.director.energy, 0.0..=1.0).show_value(false)).on_hover_text("How energetic Auto is overall");
        ui.label(RichText::new("Wild").color(t.weak).size(t.text_size - 2.0));
    });
    ui.horizontal(|ui| {
        for m in AutoMix::ALL {
            let sel = v.e.comp.director.mix == m;
            if ui.selectable_label(sel, m.name()).on_hover_text(m.note()).clicked() {
                v.e.comp.director.mix = m;
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new("Change every").color(t.weak).size(t.text_size - 2.0));
        ui.add(egui::DragValue::new(&mut v.e.comp.director.change_bars).range(1..=32).suffix(" bars"));
        let mut lock = !v.e.comp.director.palettes;
        if ui.checkbox(&mut lock, "Lock colours").on_hover_text("Auto keeps the palette you picked instead of changing it").changed() {
            v.e.comp.director.palettes = !lock;
        }
    });
    if !on {
        ui.label(RichText::new("Turn Auto on and Kickline follows the music. With Auto off, only your own layers play.").color(t.weak).size(t.text_size - 2.0));
        return;
    }
    if v.e.comp.director.mix == AutoMix::Alone && v.e.comp.layers.iter().any(|l| !l.bypass && l.active.is_some()) {
        ui.colored_label(t.warn, "Your layers are paused while Auto is on");
    }
    ui.add_space(4.0);
    let d = &v.e.comp.director_rt;
    let sec = v.e.comp.sections.current();
    let listening = v.e.comp.sections.listening();
    ui.horizontal(|ui| {
        let (txt, col) = if listening { (sec.name(), stage::section_color(sec)) } else { ("Waiting for music…", t.weak) };
        ui.label(RichText::new("●").color(col));
        ui.label(RichText::new(txt).color(col));
        ui.label(RichText::new(format!("energy {:.0}% · sure {:.0}%", d.energy * 100.0, v.e.comp.sections.reading.confidence * 100.0)).color(t.weak).size(t.text_size - 2.0));
    });
    // Where that part comes from: the track's own file, or listening (and why).
    let from = v.e.parts_note().unwrap_or_else(|| "by ear: place in the track not found yet".into());
    let hover = v.e.track_lock.as_ref().map_or(String::new(), |l| format!("{}\nIts music file: {}", l.track.label, l.track.map_status()));
    let note = ui.label(RichText::new(from).color(if v.e.part_by_track.is_some() { t.ok } else { t.weak }).size(t.text_size - 2.0));
    if !hover.is_empty() {
        note.on_hover_text(hover);
    }
    if !d.look_name.is_empty() {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Look").color(t.weak).size(t.text_size - 2.0));
            ui.label(RichText::new(look_title(&d.look_name)).size(t.text_size - 1.0));
        });
    }
    for (what, name) in &d.now {
        ui.horizontal(|ui| {
            ui.label(RichText::new(what).color(t.weak).size(t.text_size - 2.0));
            ui.label(RichText::new(if name.is_empty() { "…" } else { name }).size(t.text_size - 1.0));
        });
    }
    if !d.palette_name.is_empty() {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Palette").color(t.weak).size(t.text_size - 2.0));
            ui.label(RichText::new(&d.palette_name).size(t.text_size - 1.0));
        });
    }
    if d.hold {
        ui.colored_label(t.warn, "Held: Auto keeps this look until you release it");
    }
}

/// Set up → Auto.
pub fn page(v: &mut View, ui: &mut egui::Ui) {
    let t = theme::current();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        section_box(ui, "Auto mode", |ui| {
            ui.label(RichText::new("Kickline runs a wash, some motion and accents of its own, chosen from the effects and colours you allow below. It changes on the bar, crossfades, and follows the song: calm in a breakdown, building up, then full power on the drop. Choose below whether your own layers play too.").color(t.weak).size(t.text_size - 1.0));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.checkbox(&mut v.e.comp.director.on, "Auto on");
                ui.label(RichText::new("(A on the keyboard)").color(t.weak).size(t.text_size - 2.0));
            });
        });
        section_box(ui, "Looks for each part of a song", |ui| look_picker(v, ui));
        section_box(ui, "Style of music", |ui| {
            ui.label(RichText::new("This tells Kickline what a groove looks like (drum & bass and hip-hop have two kicks a bar, not four) and how fast to change.").color(t.weak).size(t.text_size - 2.0));
            ui.add_space(4.0);
            let auto = v.e.comp.director.auto_style;
            ui.horizontal(|ui| {
                if ui.selectable_label(auto, RichText::new("Auto-detect").font(theme::bold(t.text_size))).clicked() {
                    v.e.comp.director.auto_style = true;
                }
                let now = match (&v.e.style_why, auto) {
                    (Some(w), true) => format!("now {} ({w})", v.e.comp.director.genre.name()),
                    _ => "for each track: rekordbox's genre tag, else the tempo and how often the kick lands".to_string(),
                };
                ui.label(RichText::new(now).color(t.weak).size(t.text_size - 2.0));
            });
            for g in Genre::ALL {
                let sel = !auto && v.e.comp.director.genre == g;
                ui.horizontal(|ui| {
                    if ui.selectable_label(sel, RichText::new(g.name()).font(theme::bold(t.text_size))).clicked() {
                        v.e.comp.director.genre = g;
                        v.e.comp.director.auto_style = false;
                    }
                    ui.label(RichText::new(g.note()).color(t.weak).size(t.text_size - 2.0));
                });
            }
        });
        section_box(ui, "Mood and pace", |ui| {
            ui.horizontal(|ui| {
                ui.label("Energy");
                ui.spacing_mut().slider_width = 200.0;
                ui.add(egui::Slider::new(&mut v.e.comp.director.energy, 0.0..=1.0).custom_formatter(|x, _| if x < 0.34 { "calm".into() } else if x < 0.67 { "normal".into() } else { "wild".into() }));
            });
            ui.horizontal(|ui| {
                ui.label("Change every");
                ui.add(egui::DragValue::new(&mut v.e.comp.director.change_bars).range(1..=32).suffix(" bars"));
                ui.label(RichText::new("for motion; washes stay twice as long, accents half").color(t.weak).size(t.text_size - 2.0));
            });
            ui.horizontal(|ui| {
                ui.label("While Auto is on");
                for m in AutoMix::ALL {
                    let sel = v.e.comp.director.mix == m;
                    if ui.selectable_label(sel, m.name()).clicked() {
                        v.e.comp.director.mix = m;
                    }
                }
            });
            ui.label(RichText::new(v.e.comp.director.mix.note()).color(t.weak).size(t.text_size - 2.0));
            if v.e.comp.director.mix == AutoMix::Layered {
                ui.horizontal(|ui| {
                    ui.label("When you play a layer, Auto drops to");
                    ui.spacing_mut().slider_width = 120.0;
                    ui.add(egui::Slider::new(&mut v.e.comp.director.under_manual, 0.0..=1.0).custom_formatter(|x, _| format!("{:.0}%", x * 100.0)));
                });
            }
            ui.checkbox(&mut v.e.comp.director.flash_safe, "Flash-safe: never use strobing effects");
            ui.checkbox(&mut v.e.comp.director.palettes, "Let Auto change the colour palette");
            ui.checkbox(&mut v.e.comp.director.show_mode, "Show mode: keep output and Auto on all night, and keep looking for the music")
                .on_hover_text("Saved with the show. When the app opens it switches output and Auto on and keeps trying to find your last music source (for example rekordbox) until it does.");
        });
        let groups = v.e.output.group_names();
        let shapes = crate::engine::group_shapes(&v.e.output);
        section_box(ui, "Groups", |ui| {
            ui.label(RichText::new("Kickline reads the shape each group makes and gives it effects that show on that shape: things run along a line, round a loop, across a panel, and a small spot pulses.").color(t.weak).size(t.text_size - 2.0));
            if groups.is_empty() {
                ui.label(RichText::new("No groups yet, so Auto's motion covers all your lights. Make groups in Set up → Stage and each one gets its own motion.").color(t.weak).size(t.text_size - 2.0));
            }
            for g in &groups {
                let mut on = !v.e.comp.director.off_groups.contains(g);
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut on, g).on_hover_text("Untick to keep Auto's motion off this group").changed() {
                        allow(&mut v.e.comp.director.off_groups, g, on);
                    }
                    if let Some((_, sh)) = shapes.iter().find(|(n, _)| n == g) {
                        ui.label(RichText::new(sh.name()).color(t.weak).size(t.text_size - 2.0));
                    }
                });
            }
        });
        section_box(ui, "Effects Auto may use", |ui| {
            let files = lumen_core::fx::registry::all();
            let own: Vec<String> = if files.is_empty() { Vec::new() } else { v.s.fx.shown().items.into_iter().filter(|i| i.status == crate::fx_library::Status::Yours).map(|i| i.id).collect() };
            for (cat, note, list) in scenes::catalog() {
                ui.label(RichText::new(cat).font(theme::bold(t.text_size)));
                ui.label(RichText::new(note).color(t.weak).size(t.text_size - 3.0));
                for g in list {
                    let name = scenes::name(&g);
                    let tags = scenes::tags_for(&name);
                    let mut on = !v.e.comp.director.off_effects.contains(&name);
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut on, "").changed() {
                            allow(&mut v.e.comp.director.off_effects, &name, on);
                        }
                        left_label(ui, 150.0, RichText::new(&name).color(if on { t.text } else { t.weak }));
                        ui.label(RichText::new(tags.role.name()).color(t.weak).size(t.text_size - 3.0));
                        energy_bar(ui, tags.energy);
                        for s in Section::ALL {
                            let col = if tags.suits(s) { stage::section_color(s) } else { t.line };
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
                            ui.painter().circle_filled(r.center(), 3.5, col);
                        }
                        if tags.strobe {
                            ui.colored_label(t.warn, "strobe");
                        }
                    });
                }
                for e in files.iter().filter(|e| e.category() == cat) {
                    let mut on = v.e.comp.director.library_effects.contains(&e.id);
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut on, "").changed() {
                            let l = &mut v.e.comp.director.library_effects;
                            l.retain(|x| *x != e.id);
                            if on {
                                l.push(e.id.clone());
                            }
                        }
                        left_label(ui, 150.0, RichText::new(&e.name).color(if on { t.text } else { t.weak }));
                        ui.label(RichText::new(e.tags.role.name()).color(t.weak).size(t.text_size - 3.0));
                        energy_bar(ui, e.tags.energy);
                        for s in Section::ALL {
                            let col = if e.tags.suits(s) { stage::section_color(s) } else { t.line };
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
                            ui.painter().circle_filled(r.center(), 3.5, col);
                        }
                        ui.label(RichText::new(if own.contains(&e.id) { "Yours" } else { "Library" }).color(t.accent).size(t.text_size - 3.0));
                        if e.tags.strobe {
                            ui.colored_label(t.warn, if v.e.comp.director.flash_safe { "strobe: not while Flash-safe is on" } else { "strobe" });
                        }
                    });
                }
                ui.add_space(4.0);
            }
            if !files.is_empty() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Library and Yours").color(t.weak));
                    let l = &mut v.e.comp.director.library_effects;
                    if ui.button("Tick all").on_hover_text("In this show. Each show has its own ticks").clicked() {
                        *l = files.iter().map(|e| e.id.clone()).collect();
                    }
                    if ui.button("Untick all").clicked() {
                        l.clear();
                    }
                });
            }
            ui.label(RichText::new("Effects marked Library or Yours: the ticked ones take turns, about one change in three.").color(t.weak).size(t.text_size - 3.0));
            ui.label(RichText::new("Bar: how energetic the effect is. Dots: the parts of a song it suits (groove, melodic, build-up, pause, drop).").color(t.weak).size(t.text_size - 3.0));
        });
        let pals: Vec<(String, [[f32; 3]; 4])> = v.e.comp.palettes.list.iter().map(|p| (p.name.clone(), p.colors)).collect();
        section_box(ui, "Palettes Auto may use", |ui| {
            for (name, colors) in &pals {
                let mut on = !v.e.comp.director.off_palettes.contains(name);
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut on, "").changed() {
                        allow(&mut v.e.comp.director.off_palettes, name, on);
                    }
                    left_label(ui, 110.0, RichText::new(name).color(if on { t.text } else { t.weak }));
                    for c in colors {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(26.0, 14.0), egui::Sense::hover());
                        ui.painter().rect_filled(r, 3.0, Color32::from_rgb((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8));
                    }
                    energy_bar(ui, scenes::palette_energy(name));
                });
            }
        });
    });
}

/// "groove-bass-wash" as "Bass wash".
pub fn look_title(id: &str) -> String {
    let rest = id.split_once('-').map_or(id, |(_, r)| r).replace('-', " ");
    let mut c = rest.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

/// A label of a fixed width, text to the left.
fn left_label(ui: &mut egui::Ui, width: f32, text: RichText) {
    ui.allocate_ui_with_layout(Vec2::new(width, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.label(text);
    });
}

fn energy_bar(ui: &mut egui::Ui, range: (f32, f32)) {
    let t = theme::current();
    let (r, _) = ui.allocate_exact_size(Vec2::new(60.0, 8.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 2.0, t.raised);
    let a = r.min.x + r.width() * range.0;
    let b = r.min.x + r.width() * range.1;
    ui.painter().rect_filled(egui::Rect::from_min_max(egui::pos2(a, r.min.y), egui::pos2(b.max(a + 2.0), r.max.y)), 2.0, t.accent);
}

fn section_box(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    let t = theme::current();
    egui::Frame::new().fill(t.panel).corner_radius(t.radius + 2).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(title).font(theme::bold(t.text_size + 1.0)));
        ui.add_space(4.0);
        add(ui);
    });
    ui.add_space(8.0);
}

/// The look itself, small, as it is at this beat.
pub fn look_frame(l: &playbook::Look, beat: f64, audio: &lumen_core::AudioBands, pal: &[[f32; 3]; 4]) -> lumen_core::Frame {
    let mut f = lumen_core::Frame::black(32, 18);
    for m in l.moves() {
        if let Some(g) = playbook::generator_for(m, 0, l.section) {
            let one = crate::clips::thumb(&g, beat, audio, pal);
            lumen_core::blend::composite(&mut f, &one, lumen_core::BlendMode::Add, m.level.clamp(0.3, 1.0));
        }
    }
    f
}

/// Off/on for one look.
fn set_look(v: &mut View, id: &str, on: bool) {
    allow(&mut v.e.comp.director.off_looks, id, on);
}

/// Pick Auto's looks by sight: a tab per part of the song, a card per look
/// with the look itself playing in it. Click a card to switch it on or off,
/// right-click to see it on the lights now.
pub fn look_picker(v: &mut View, ui: &mut egui::Ui) {
    let t = theme::current();
    let id = ui.make_persistent_id("look_picker_section");
    let mut sec: Section = ui.data(|d| d.get_temp(id)).unwrap_or(Section::Groove);
    ui.horizontal_wrapped(|ui| {
        for s in Section::ALL {
            let all: Vec<_> = playbook::looks_for(s).collect();
            let on = all.iter().filter(|l| !v.e.comp.director.off_looks.iter().any(|o| o == l.id)).count();
            let label = RichText::new(format!("{}  {on}/{}", s.name(), all.len())).color(if on == 0 { t.warn } else { t.text });
            if ui.selectable_label(sec == s, label).on_hover_text(s.note()).clicked() {
                sec = s;
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(id, sec));
    let looks: Vec<&'static playbook::Look> = playbook::looks_for(sec).collect();
    ui.horizontal(|ui| {
        ui.label(RichText::new("Quick:").color(t.weak).size(t.text_size - 2.0));
        if ui.small_button("All on").clicked() {
            looks.iter().for_each(|l| set_look(v, l.id, true));
        }
        if ui.small_button("All off").clicked() {
            looks.iter().for_each(|l| set_look(v, l.id, false));
        }
        if ui.small_button("Calm only").on_hover_text("Only gentle looks, no strobes").clicked() {
            looks.iter().for_each(|l| set_look(v, l.id, l.calm()));
        }
        if ui.small_button("No strobes").clicked() {
            looks.iter().filter(|l| l.strobe()).for_each(|l| set_look(v, l.id, false));
        }
    });
    ui.label(RichText::new("Click a look to switch it on or off. Right-click to play it on the lights now.").color(t.weak).size(t.text_size - 3.0));
    ui.add_space(4.0);
    let pal = v.e.comp.palettes.current(v.e.comp.beat);
    let (beat, audio) = (v.e.comp.beat, v.e.bands);
    let playing = v.e.comp.director_rt.look_name.clone();
    let (mut toggle, mut preview) = (None, None);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(8.0);
        for l in &looks {
            let on = !v.e.comp.director.off_looks.iter().any(|o| o == l.id);
            let (rect, r) = ui.allocate_exact_size(Vec2::new(176.0, 146.0), egui::Sense::click());
            let p = ui.painter_at(rect);
            p.rect_filled(rect, t.radius, t.panel);
            // The look itself, playing.
            let pic = egui::Rect::from_min_size(rect.min, Vec2::new(rect.width(), 88.0));
            p.rect_filled(pic, t.radius, Color32::BLACK);
            let f = look_frame(l, beat, &audio, &pal);
            crate::clips::paint_thumb(&p, pic, &f);
            if !on {
                p.rect_filled(pic, t.radius, Color32::from_black_alpha(170));
            }
            let text = egui::Rect::from_min_max(egui::pos2(rect.min.x + 8.0, pic.max.y + 4.0), rect.max - Vec2::new(8.0, 4.0));
            p.text(text.left_top(), egui::Align2::LEFT_TOP, look_title(l.id), theme::bold(t.text_size - 1.0), if on { t.text } else { t.weak });
            let moves: Vec<&str> = l.moves().map(|m| m.effect).collect();
            let line = if moves.is_empty() { "dark".to_string() } else { moves.join(" + ") };
            let g = p.layout(line, egui::FontId::proportional(t.text_size - 3.5), t.weak, text.width());
            p.galley(text.left_top() + Vec2::new(0.0, 17.0), g, t.weak);
            // On/off badge, strobe warning, and "playing now".
            let badge = egui::Rect::from_min_size(pic.right_top() + Vec2::new(-44.0, 6.0), Vec2::new(38.0, 18.0));
            p.rect_filled(badge, 9.0, if on { t.accent } else { t.raised });
            p.text(badge.center(), egui::Align2::CENTER_CENTER, if on { "ON" } else { "OFF" }, theme::bold(t.text_size - 4.0), if on { t.on_accent } else { t.weak });
            if l.strobe() {
                let b = egui::Rect::from_min_size(pic.left_top() + Vec2::new(6.0, 6.0), Vec2::new(52.0, 18.0));
                p.rect_filled(b, 9.0, Color32::from_black_alpha(200));
                p.text(b.center(), egui::Align2::CENTER_CENTER, "strobe", egui::FontId::proportional(t.text_size - 4.0), t.warn);
            }
            let now = v.e.comp.director.on && playing == l.id;
            let edge = if now { stage::section_color(sec) } else if r.hovered() { t.line } else { Color32::TRANSPARENT };
            p.rect_stroke(rect, t.radius, egui::Stroke::new(if now { 2.0 } else { 1.0 }, edge), egui::StrokeKind::Inside);
            if r.clicked() {
                toggle = Some((l.id, !on));
            }
            if r.secondary_clicked() {
                preview = Some(l.id);
            }
            r.on_hover_text(if now { "Playing now" } else if on { "Auto may play this. Click to switch off." } else { "Off. Click to let Auto play it." });
        }
    });
    if let Some((id, on)) = toggle {
        set_look(v, id, on);
    }
    if let Some(id) = preview {
        if !v.e.comp.director.on {
            toggle_auto(v);
        }
        v.e.comp.director_rt.preview = Some(id);
    }
}
