//! Auto mode controls: the card on the Play screen and the Set up → Auto page.
//!
//! The director itself lives in `lumen_core::director`; this is only the
//! buttons, the genre and mood settings, what Auto may use, and a readout of
//! what it is showing.

use crate::{theme, View};
use eframe::egui::{self, Color32, RichText, Vec2};
use lumen_core::choreography::BeforeDrop;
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

/// Less air around the style's name than a button has: its box is a narrow one.
fn tighter(ui: &mut egui::Ui) {
    let s = ui.spacing_mut();
    (s.button_padding.x, s.icon_spacing) = (6.0, 3.0);
}

/// The size a style's name is written at in a box `width` wide: smaller where
/// it wouldn't fit. ("Hard dance" pushed everything in Auto's column off its
/// right edge at 1280 points.)
fn style_size(ui: &egui::Ui, name: &str, width: f32, size: f32) -> f32 {
    let s = ui.spacing();
    let room = width - 2.0 * s.button_padding.x - s.icon_width - s.icon_spacing;
    let wide = ui.painter().layout_no_wrap(name.to_string(), theme::bold(size), egui::Color32::WHITE).size().x;
    (size * (room / wide).min(1.0)).floor().max(11.0)
}

pub fn genre_combo(v: &mut View, ui: &mut egui::Ui, width: f32) {
    let t = theme::current();
    // (Just the style: "Auto-detect (Hard dance)" was wider than the column, and pushed it wider.)
    let name = v.e.comp.director.genre.name();
    tighter(ui);
    let label = RichText::new(name).font(theme::bold(style_size(ui, name, width, t.text_size)));
    let why = v.e.style_why.clone();
    let d = &mut v.e.comp.director;
    let auto_style = d.auto_style;
    egui::ComboBox::from_id_salt("auto_genre").selected_text(label).width(width).truncate().show_ui(ui, |ui| {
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
    })
    .response
    .on_hover_text(if auto_style { "The style of music, found from each track. Click to choose it yourself." } else { "The style of music, chosen by you. Auto-detect finds it from each track." });
}

/// How often looks change, in the bars it really comes to in this style.
pub fn bars_combo(v: &mut View, ui: &mut egui::Ui, salt: &str) {
    let d = &mut v.e.comp.director;
    let now = d.bars_between_looks();
    let why = format!(
        "In a long part, a look moves on at the first eight-bar line after its time is up; a new part of the song brings a new look at once, and that first one can stay up to seven bars longer, until it meets a line. These are the lengths {} can have: change the style and the number may change with it. The wash, the motion and the accents change together, the wash fading over the slowest.",
        d.genre.name()
    );
    let mut pick = None;
    egui::ComboBox::from_id_salt(salt.to_string())
        .selected_text(RichText::new(format!("{now} bars")).font(theme::bold(theme::current().text_size)))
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
    v.e.set_auto(!v.e.comp.director.on);
}

/// The Auto card on the Play screen.
/// Where the parts come from, at a glance: it changes how far to trust them.
/// The word, its colour, and whether the badge is filled in.
pub fn trust(v: &View) -> (&'static str, Color32, bool) {
    let t = theme::current();
    if v.e.comp.idle || !v.e.comp.sections.listening() {
        ("Between tracks", Color32::from_rgb(70, 200, 190), false)
    } else if v.e.part_by_track.is_some() {
        ("Following the track", t.ok, true)
    } else if v.e.track_lock.as_ref().is_some_and(|l| l.place_known) {
        ("Checking the track…", t.ok, false)
    } else {
        ("By ear", t.text, false)
    }
}

/// What the badge means, in a few words beside it. Nothing while music plays:
/// what is known ahead, or that nothing is, is on the waveform already.
pub fn trust_note(badge: &str, auto_on: bool) -> &'static str {
    match badge {
        "Between tracks" if auto_on => "a calm look plays",
        _ => "",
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
                let mut on = v.e.comp.director.on;
                if ui.checkbox(&mut on, "Auto on").changed() {
                    v.e.set_auto(on);
                }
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
        section_box(ui, "Through a track", |ui| {
            ui.horizontal(|ui| {
                let d = &mut v.e.comp.director;
                ui.label("Just before a drop").on_hover_text("On tracks Kickline knows. By ear there is no telling when the drop comes, and Auto plays on.");
                for b in BeforeDrop::ALL {
                    if ui.selectable_label(d.before_drop == b, b.name()).clicked() {
                        d.before_drop = b;
                    }
                }
                ui.add_enabled_ui(d.before_drop != BeforeDrop::Nothing, |ui| {
                    ui.label("for the last");
                    for n in BeforeDrop::BEATS {
                        let words = match n {
                            1 => "beat".to_string(),
                            4 => "bar".to_string(),
                            n => format!("{n} beats"),
                        };
                        if ui.selectable_label(d.before_drop_beats == n, words).clicked() {
                            d.before_drop_beats = n;
                        }
                    }
                });
            });
            if v.e.comp.director.before_drop == BeforeDrop::Eyes && v.e.output.roles.direct(lumen_core::StageRole::Eyes, &v.e.output.group_names()).is_empty() {
                ui.label(RichText::new("This stage has no eyes, so it goes dark. Give a group the role Eyes under Design.").color(t.weak).size(t.text_size - 2.0));
            }
            ui.checkbox(&mut v.e.comp.director.drops_develop, "A long drop keeps its look: the other way round, then in other colours, and only then another")
                .on_hover_text("Off, the look makes way for another each time its bars are up. Your own looks keep their colours.");
            if v.e.comp.director.drops_develop && v.e.comp.director.own_order[lumen_core::Section::Drop.index()].on {
                ui.label(RichText::new("Your drops go in your own order: there the next one comes instead.").color(t.weak).size(t.text_size - 2.0));
            }
            ui.checkbox(&mut v.e.comp.director.track_theme, "Each track has a theme: one kind of movement and its colours come back in every part")
                .on_hover_text("The theme opens a part where a look of its kind is on and suits the drop. After that the looks take turns as always. Another track, another theme.");
            ui.checkbox(&mut v.e.comp.director.bass_knob, "The lights follow your bass knob: low while the bass is out, and a hit when it slams back in")
                .on_hover_text("With Mixxx's add-on Kickline sees the knob. With rekordbox it hears that the bass a track should have is missing, so it works on tracks it knows, not in their last 16 seconds.");
        });
        let groups = v.e.output.group_names();
        let shapes = crate::engine::group_shapes(&v.e.output);
        section_box(ui, "Groups", |ui| {
            ui.label(RichText::new("Kickline reads the shape each group makes and gives it effects that show on that shape: things run along a line, round a loop, across a panel, and a small spot pulses.").color(t.weak).size(t.text_size - 2.0));
            if groups.is_empty() {
                ui.label(RichText::new("No groups yet, so Auto's motion covers all your lights. Make groups under Design and each one gets its own motion.").color(t.weak).size(t.text_size - 2.0));
            }
            for g in &groups {
                let mut rules = v.e.comp.director.rules(g);
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut rules.motion, g).on_hover_text("Untick to keep Auto's motion off this group").changed() {
                        v.e.comp.director.set_rules(g, rules);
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

pub(crate) fn section_box(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    let t = theme::current();
    egui::Frame::new().fill(t.panel).stroke(crate::theme::edge()).corner_radius(t.radius + 2).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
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


#[cfg(test)]
mod badge_tests {
    use super::trust_note;

    /// The part, what is known ahead, "Checking the place…" and "Listening"
    /// are all on the waveform, and saying things twice was asked to go.
    #[test]
    fn the_badge_explains_itself_only_when_there_is_something_to_add() {
        assert_eq!(trust_note("Following the track", true), "");
        assert_eq!(trust_note("Checking the track…", true), "");
        assert_eq!(trust_note("By ear", true), "");
        assert_eq!(trust_note("Between tracks", true), "a calm look plays");
        assert_eq!(trust_note("Between tracks", false), "", "with Auto off no calm look comes");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// From a picture of the Live page in the DJ's own style: "Hard dance"
    /// was wider than its box, and took the whole column 20 points off the page.
    #[test]
    fn every_style_fits_its_box_beside_the_two_buttons() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        theme::apply(&ctx);
        let mut out = ctx.run_ui(Default::default(), |ui| {
            tighter(ui);
            for g in Genre::ALL {
                let size = style_size(ui, g.name(), 101.0, 15.0);
                let wide = ui.painter().layout_no_wrap(g.name().to_string(), theme::bold(size), egui::Color32::WHITE).size().x;
                let s = ui.spacing();
                // (The two names too long even at the smallest size are cut short.)
                assert!(["EDM / Festival", "Hip-hop / R&B"].contains(&g.name()) || wide <= 101.0 - 2.0 * s.button_padding.x - s.icon_width - s.icon_spacing + 1.0, "{} at {size}: {wide}", g.name());
                assert!(size >= 11.0, "still to be read");
            }
        });
        out.textures_delta.clear();
    }
}
