//! Auto mode controls: the card on the Play screen and the Set up → Auto page.
//!
//! The director itself lives in `lumen_core::director`; this is only the
//! buttons, the genre and mood settings, what Auto may use, and a readout of
//! what it is showing.

use crate::{theme, View};
use eframe::egui::{self, Color32, RichText, Vec2};
use lumen_core::{playbook, scenes, AutoMix, Genre};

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

/// How often looks change, in the bars it really comes to in this style.
fn bars_combo(v: &mut View, ui: &mut egui::Ui, salt: &str) {
    let d = &mut v.e.comp.director;
    let now = d.bars_between_looks();
    let why = format!(
        "In a long part, a look moves on at the first eight-bar line after its time is up; a new part of the song brings a new look at once, and that first one can stay up to seven bars longer, until it meets a line. These are the lengths {} can have: change the style and the number may change with it. The wash, the motion and the accents change together, the wash fading over the slowest.",
        d.genre.name()
    );
    let mut pick = None;
    egui::ComboBox::from_id_salt(salt.to_string())
        .selected_text(format!("{now} bars"))
        .width(86.0)
        .show_ui(ui, |ui| {
            for n in d.bars_offered() {
                if ui.selectable_label(n == now, format!("{n} bars")).clicked() {
                    pick = Some(n);
                }
            }
        })
        .response
        .on_hover_text(why);
    if let Some(n) = pick {
        d.set_bars_between_looks(n);
    }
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
            if ui.small_button("Looks…").on_hover_text("Choose what Auto may play, each with its picture").clicked() {
                v.s.mode = crate::Mode::Setup;
                v.s.page = crate::Page::Looks;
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
        ui.label(RichText::new("Looks change about every").color(t.weak).size(t.text_size - 2.0));
        bars_combo(v, ui, "auto_bars");
    });
    ui.horizontal(|ui| {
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
    ui.add_space(6.0);
    // Where the parts come from, at a glance: it changes how far to trust them.
    let listening = v.e.comp.sections.listening();
    let (word, colour, filled) = if v.e.comp.idle || !listening {
        ("Between tracks", Color32::from_rgb(70, 200, 190), false)
    } else if v.e.part_by_track.is_some() {
        ("Following the track", t.ok, true)
    } else {
        ("By ear", t.text, false)
    };
    let from = v.e.parts_note().unwrap_or_else(|| "place in the track not found yet".into());
    let hover = v.e.track_lock.as_ref().map_or(String::new(), |l| format!("{}\nIts music file: {}", l.track.label, l.track.map_status()));
    ui.horizontal(|ui| {
        let text = RichText::new(word).font(theme::bold(t.text_size - 1.0)).color(if filled { Color32::BLACK } else { colour });
        let badge = egui::Frame::new().fill(if filled { colour } else { Color32::TRANSPARENT }).stroke(egui::Stroke::new(1.0, colour)).corner_radius(t.radius).inner_margin(egui::Margin::symmetric(8, 3)).show(ui, |ui| ui.label(text)).response;
        if !hover.is_empty() {
            badge.on_hover_text(hover);
        }
        ui.label(RichText::new(from).color(t.weak).size(t.text_size - 2.0));
    });
    ui.add_space(4.0);
    crate::looks::live_bar(v, ui);
    let d = &v.e.comp.director_rt;
    egui::CollapsingHeader::new(RichText::new("What each part of the rig is doing").color(t.weak).size(t.text_size - 2.0)).id_salt("auto_details").show(ui, |ui| {
        ui.label(RichText::new(format!("energy {:.0}% · sure {:.0}%", d.energy * 100.0, v.e.comp.sections.reading.confidence * 100.0)).color(t.weak).size(t.text_size - 2.0));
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
    });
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
        section_box(ui, "What Auto may play", |ui| {
            ui.label("The looks and the effects Auto may play are all chosen on one page now, each with its picture.");
            if ui.button("Open Looks").clicked() {
                v.s.page = crate::Page::Looks;
            }
        });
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
                ui.label("Looks change about every");
                bars_combo(v, ui, "auto_page_bars");
                ui.label(RichText::new("on an eight-bar line, or sooner with a new part of the song").color(t.weak).size(t.text_size - 2.0));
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

