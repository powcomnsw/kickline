//! The Play screen: the track and the waveform across the top, the stage as
//! large as it will go, and Auto in one slim column with Hold to build at its
//! foot. With Auto off, or playing under your own layers, the layers and the
//! scenes come to the front beside a smaller stage. Performance mode is the
//! same show read from two metres: the part, the look, three big buttons.

use crate::{auto, clips, looks, perform, stage, theme, util, Mode, Page, View};
use eframe::egui::{self, Color32, RichText, Vec2};
use lumen_core::director::AutoMix;

/// Whether your own layers lead the page: they are what plays (Auto off), or
/// they play on top of Auto.
pub fn layers_lead(auto_on: bool, mix: AutoMix) -> bool {
    !auto_on || mix == AutoMix::Layered
}

/// The stage's share of the width when the layers are showing beside it.
pub fn stage_width(room: f32, layers_showing: bool) -> f32 {
    if layers_showing {
        (room * 0.34).clamp(220.0, 420.0).min(room)
    } else {
        room
    }
}

/// "Now playing: X  ·  1:23" as the track and the time apart; the words
/// before the track ("rekordbox shows", "Now playing") are dropped.
pub fn track_and_time(line: &str) -> (String, String) {
    let line = line.strip_prefix("Now playing: ").unwrap_or(line);
    match line.rsplit_once("  ·  ") {
        Some((track, time)) if time.contains(':') && time.chars().all(|c| c.is_ascii_digit() || c == ':') => (track.to_string(), time.to_string()),
        _ => (line.to_string(), String::new()),
    }
}

fn pill(ui: &mut egui::Ui, word: &str, colour: Color32, filled: bool, size: f32) -> egui::Response {
    let t = theme::current();
    let text = RichText::new(word).font(theme::bold(size)).color(if filled { Color32::BLACK } else { colour });
    egui::Frame::new()
        .fill(if filled { colour } else { Color32::TRANSPARENT })
        .stroke(egui::Stroke::new(1.0, colour))
        .corner_radius(t.radius)
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| ui.label(text))
        .response
}

/// The trust badge, with the track's file on hover.
fn badge(v: &View, ui: &mut egui::Ui, size: f32) {
    let (word, colour, filled) = auto::trust(v);
    let r = pill(ui, word, colour, filled, size);
    if let Some(l) = &v.e.track_lock {
        r.on_hover_text(format!("{}\nIts music file: {}", l.track.label, l.track.map_status()));
    }
}

/// Across the top: the track, how far in, how far to trust the parts.
pub fn track_row(v: &mut View, ui: &mut egui::Ui) {
    let t = theme::current();
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.set_min_height(30.0);
        match v.e.now_playing(std::time::Instant::now()) {
            Some(line) => {
                let heard = v.e.track_lock.is_some();
                let (track, time) = track_and_time(&line);
                ui.label(RichText::new(if heard { "Now playing" } else { "Not heard yet" }).color(t.weak));
                let room = (ui.available_width() - 640.0).max(160.0);
                ui.allocate_ui(Vec2::new(room.min(520.0), 26.0), |ui| {
                    ui.add(egui::Label::new(RichText::new(track).font(theme::bold(t.text_size + 4.0)).color(if heard { t.text } else { t.weak })).truncate())
                        .on_hover_text("The track Kickline recognises in what it hears. While it shows, the lights can follow the track's own parts.");
                });
                if !time.is_empty() {
                    ui.label(RichText::new(time).size(t.text_size + 1.0));
                }
            }
            None => {
                ui.label(RichText::new("No track recognised").color(t.weak));
            }
        }
        ui.add_space(8.0);
        badge(v, ui, t.text_size - 1.0);
        // (The part itself is on the waveform, large: it is not said again here.)
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let wide = |ui: &mut egui::Ui, label: &str| ui.add(egui::Button::new(RichText::new(label).font(theme::bold(t.text_size))).min_size(Vec2::new(0.0, 30.0)));
            if wide(ui, "Perform  P").on_hover_text("The show read from two metres: the part, the look and three big buttons (P)").clicked() {
                v.s.mode = Mode::Perform;
            }
            if wide(ui, "Watch  W").on_hover_text("Just the lights, full size (W)").clicked() {
                v.s.mode = Mode::Watch;
            }
            ui.menu_button(RichText::new("Lights ›").font(theme::bold(t.text_size)), |ui| {
                ui.set_min_width(340.0);
                v.lights_card(ui);
            });
            ui.menu_button(RichText::new("Music ›").font(theme::bold(t.text_size)), |ui| {
                ui.set_min_width(380.0);
                v.music_card(ui);
            });
            ui.add_space(6.0);
            // (Laid out from the left, in the order they read: Link, Tap, the beat.)
            ui.allocate_ui_with_layout(Vec2::new(if v.e.clock_out.source == lumen_core::ClockSource::Manual { 280.0 } else { 190.0 }, 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| v.tempo_controls(ui));
        });
    });
    ui.add_space(4.0);
}

/// The stage, with what it needs to hand: mix, scenes, the rig's details.
pub fn stage_area(v: &mut View, ui: &mut egui::Ui) {
    let t = theme::current();
    let on = v.e.comp.director.on;
    let lead = layers_lead(on, v.e.comp.director.mix);
    // Your layers sit beside the stage when they lead. Scenes asked for in Auto
    // only open in a tray under it, so the stage and its buttons stay put.
    let showing = lead;
    if !lead && v.s.play.tray {
        let h = (ui.available_height() * 0.46).max(180.0);
        egui::Panel::bottom("play_scenes_tray").default_size(h).min_size(140.0).resizable(true).show_separator_line(false).show(ui, |ui| {
            ui.label(RichText::new("Click a look to play it now. Your own layers are paused in Auto only.").color(t.weak).size(t.text_size - 1.0));
            ui.add_space(4.0);
            clips::ui(v, ui);
        });
    }
    let room = ui.available_size();
    let w = stage_width(room.x - 8.0, showing);
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(w, room.y), egui::Layout::top_down(egui::Align::Min), |ui| {
            egui::Frame::new().fill(t.panel).corner_radius(t.radius + 2).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_height(ui.available_height());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(if showing { "Stage" } else { "Stage preview" }).font(theme::bold(t.text_size + 2.0)));
                    if v.e.blackout {
                        ui.colored_label(t.err, "Blackout");
                    } else if !v.e.output_enabled {
                        ui.label(RichText::new("Preview only").font(theme::bold(t.text_size)).color(t.accent)).on_hover_text("DMX is off: only this screen shows the lights");
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !lead {
                            // (One width for both words, so Stage mix beside it never moves.)
                            let label = if v.s.play.tray { "Close scenes" } else { "Scenes ›" };
                            if ui.add_sized([104.0, 24.0], egui::Button::new(label)).on_hover_text("Pick a look to play now. Auto goes back to choosing after a few bars, or with the next part.").clicked() {
                                v.s.play.tray = !v.s.play.tray;
                            }
                        }
                        let g = &v.e.comp.gains;
                        let all_full = g.left >= 0.995 && g.centre >= 0.995 && g.right >= 0.995 && (v.e.comp.crossfade - 0.5).abs() < 0.01;
                        ui.menu_button(if all_full { "Stage mix ▾" } else { "Stage mix · changed ▾" }, |ui| {
                            ui.set_min_width(300.0);
                            perform::mix_faders(v, ui);
                        });
                    });
                });
                let foot = t.text_size + 8.0;
                let size = ui.available_size() - Vec2::new(0.0, foot);
                // (Close up: the lights fill the room, not the stage's empty edges.)
                stage::paint_close_up(ui, v, &v.e.lights, size);
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    let n = v.e.output.fixtures.len();
                    let px: usize = v.e.lights.iter().map(|l| l.len()).sum();
                    ui.label(RichText::new(format!("{n} fixtures · {px} pixels · {} universes", v.e.dmx.len())).color(t.weak).size(t.text_size - 2.0));
                });
            });
        });
        if showing {
            ui.vertical(|ui| {
                if on {
                    let line = match looks::live(v) {
                        Some((_, look)) => format!("Your layers play on top. Underneath: Auto · {look}, stepped back to {:.0}% while you play.", v.e.comp.director.under_manual * 100.0),
                        None => "Your layers play on top; Auto fills in underneath.".to_string(),
                    };
                    ui.label(RichText::new(line).color(t.weak).size(t.text_size - 1.0));
                } else {
                    ui.label(RichText::new("Auto is off: your layers and scenes are what plays. Press A to turn Auto on.").color(t.weak).size(t.text_size - 1.0));
                }
                ui.add_space(4.0);
                clips::ui(v, ui);
            });
        }
    });
}

/// What each part of the rig is doing, folded away until asked for.
fn rig_details(v: &View, ui: &mut egui::Ui) {
    let t = theme::current();
    let d = &v.e.comp.director_rt;
    egui::CollapsingHeader::new(RichText::new("What each part of the rig is doing").color(t.weak)).id_salt("rig_details").show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let row = |ui: &mut egui::Ui, what: &str, name: &str| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(what).color(t.weak).size(t.text_size - 1.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(if name.is_empty() { "…" } else { name }).font(theme::bold(t.text_size - 1.0))).truncate());
                });
            });
        };
        for (what, name) in &d.now {
            row(ui, what, name);
        }
        if !d.palette_name.is_empty() {
            row(ui, "Palette", &d.palette_name);
        }
        if d.now.is_empty() {
            ui.label(RichText::new("Nothing yet").color(t.weak).size(t.text_size - 1.0));
        }
    });
}

/// The part of the song and the look, large: "Drop · Flash".
fn headline(v: &View, ui: &mut egui::Ui, size: f32) {
    let t = theme::current();
    let on = v.e.comp.director.on;
    let sec = v.e.comp.sections.current();
    let listening = v.e.comp.sections.listening();
    let now = looks::live(v);
    let font = theme::bold(size);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = size * 0.25;
        if v.e.comp.idle || !listening {
            ui.label(RichText::new(if on { now.as_ref().map_or(looks::SLOW_BREATHE, |n| n.1.as_str()) } else { "Between tracks" }).font(font).color(looks::BETWEEN));
            return;
        }
        ui.label(RichText::new(sec.name()).font(font.clone()).color(stage::section_color(sec)));
        if !on {
            return;
        }
        match &now {
            // (A look's name begins with its part: "Drop flash" reads "Drop · Flash".)
            Some((_, title)) => {
                let short = title.strip_prefix(sec.name()).map(|s| s.trim_start_matches([' ', '·'])).filter(|s| !s.is_empty()).unwrap_or(title);
                let mut c = short.chars();
                let short: String = c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default();
                ui.label(RichText::new(format!("· {short}")).font(font));
            }
            None => {
                ui.label(RichText::new("· nothing on").font(font).color(t.warn));
            }
        }
    });
}

fn big_button(ui: &mut egui::Ui, enabled: bool, width: f32, height: f32, label: &str, lit: bool) -> egui::Response {
    let t = theme::current();
    // (Taller buttons, on the Performance page, are read from further away.)
    let text = RichText::new(label).font(theme::bold(if height > 60.0 { 24.0 } else { t.text_size + 1.0 })).color(if lit { Color32::BLACK } else { t.text });
    ui.add_enabled_ui(enabled, |ui| ui.add_sized([width, height], egui::Button::new(text).fill(if lit { t.warn } else { t.raised }))).inner
}

/// Hold, Skip and Never use, the same three in the same places in every state.
fn three_buttons(v: &mut View, ui: &mut egui::Ui, height: f32, never: bool) {
    let on = v.e.comp.director.on;
    let held = v.e.comp.director_rt.hold;
    let can = on && looks::live(v).is_some() && !v.e.comp.idle;
    let n = if never { 3.0 } else { 2.0 };
    let w = ((ui.available_width() - ui.spacing().item_spacing.x * (n - 1.0)) / n).floor();
    ui.horizontal(|ui| {
        if big_button(ui, on, w, height, if held { "Release  H" } else { "Hold  H" }, held).on_hover_text("Keep this look until you release it (H)").clicked() {
            v.e.comp.director_rt.hold = !held;
        }
        if big_button(ui, can && !held, w, height, "Skip", false).on_hover_text("Move on to another look for this part now").clicked() {
            v.e.comp.director_rt.skip = true;
        }
        if never && big_button(ui, can, w, height, "Never use", false).on_hover_text("Switch this off for good: Auto moves on now and never picks it again. Undo brings it back.").clicked() {
            looks::never_use_live(v);
        }
    });
}

/// Two halves of one switch, across the full width.
fn mix_switch(v: &mut View, ui: &mut egui::Ui) {
    let t = theme::current();
    let w = ((ui.available_width() - ui.spacing().item_spacing.x) / 2.0).floor();
    ui.horizontal(|ui| {
        for m in AutoMix::ALL {
            let sel = v.e.comp.director.mix == m;
            let b = egui::Button::new(RichText::new(m.name()).font(theme::bold(t.text_size)).color(if sel { t.on_accent } else { t.text })).fill(if sel { t.accent } else { t.raised });
            if ui.add_sized([w, 34.0], b).on_hover_text(m.note()).clicked() {
                v.e.comp.director.mix = m;
                v.s.play.tray = false;
            }
        }
    });
}

/// Hold to build: the one manual override, large, in the accent colour.
fn hold_to_build(v: &mut View, ui: &mut egui::Ui) {
    let t = theme::current();
    ui.label(RichText::new("Manual override · Space bar").color(t.weak).size(t.text_size - 1.0));
    ui.add_space(2.0);
    perform::drop_button_sized(v, ui, 52.0);
}

/// Auto, in one slim column: what is live, the three buttons, its settings,
/// and Hold to build at the foot.
pub fn auto_column(v: &mut View, ui: &mut egui::Ui) {
    let t = theme::current();
    let on = v.e.comp.director.on;
    let lead = layers_lead(on, v.e.comp.director.mix);
    // Hold to build keeps its place at the foot, whatever is above it.
    egui::Panel::bottom("play_hold_to_build").frame(egui::Frame::new().inner_margin(egui::Margin { left: 8, right: 0, top: 8, bottom: 8 })).show_separator_line(false).show(ui, |ui| hold_to_build(v, ui));
    let room = ui.available_height();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(6.0);
        // (DMX off is said twice already: the top bar, and "Preview only" on the stage.)
        let only_preview = !v.e.blackout && !v.e.output.fixtures.is_empty() && v.e.health.state(v.e.output_enabled) == crate::engine::OutputState::Off;
        let mut card_h = room - 12.0;
        if perform::state(v).0 != perform::Level::Ok && !only_preview {
            let before = ui.cursor().top();
            perform::state_line(v, ui);
            card_h -= ui.cursor().top() - before;
        }
        egui::Frame::new().fill(t.panel).corner_radius(t.radius + 2).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            // The card runs the height of the column; its last lines sit at its foot.
            ui.set_min_height((card_h - 28.0).max(200.0));
            let foot = ui.cursor().top() + (card_h - 28.0).max(200.0);
            ui.horizontal(|ui| {
                let b = egui::Button::new(RichText::new(if on { "Auto on  A" } else { "Auto off  A" }).font(theme::bold(t.text_size + 1.0)).color(if on { t.on_accent } else { t.text }))
                    .fill(if on { t.accent } else { t.raised })
                    .min_size(Vec2::new(104.0, 36.0));
                if ui.add(b).on_hover_text("Kickline picks effects, colours and changes by itself, following the music (A)").clicked() {
                    auto::toggle_auto(v);
                }
                if on {
                    // (The style's box takes what the two buttons leave.)
                    let room = ui.available_width() - 72.0 - ui.spacing().item_spacing.x * 2.0;
                    auto::genre_combo(v, ui, (room - 8.0).max(90.0));
                    if ui.add_sized([72.0, 36.0], egui::Button::new(RichText::new("Looks ›").font(theme::bold(t.text_size)))).on_hover_text("Choose what Auto may play, each with its picture").clicked() {
                        v.s.mode = Mode::Setup;
                        v.s.page = Page::Looks;
                    }
                }
            });
            ui.add_space(12.0);
            if !on {
                ui.label(RichText::new("KICKLINE HEARS").font(theme::bold(t.text_size - 1.0)).color(t.weak));
                headline(v, ui, 34.0);
                ui.add_space(4.0);
                ui.label(RichText::new("It still follows the song, but your layers and scenes drive the lights. Press A to turn Auto on.").color(t.weak));
                return;
            }
            ui.label(RichText::new(if lead { "UNDERNEATH: AUTO" } else { "LIVE NOW" }).font(theme::bold(t.text_size - 1.0)).color(t.accent));
            ui.add_space(2.0);
            headline(v, ui, if lead { 28.0 } else { 36.0 });
            ui.label(RichText::new(looks::next_words(v)).color(theme::mix(t.weak, t.text, 0.5)).size(t.text_size + 2.0));
            ui.add_space(10.0);
            three_buttons(v, ui, 46.0, true);
            // A slot of its own, always there, so nothing under it jumps.
            ui.horizontal(|ui| {
                ui.set_min_height(24.0);
                if let Some((_, title)) = v.s.looks.removed.clone() {
                    ui.add(egui::Label::new(RichText::new(format!("Switched off: {title}")).color(t.warn).size(t.text_size - 1.0)).truncate());
                    if ui.small_button("Undo").clicked() {
                        looks::undo_never(v);
                    }
                }
            });
            ui.separator();
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Energy").font(theme::bold(t.text_size)));
                ui.spacing_mut().slider_width = (ui.available_width() - 56.0).max(80.0);
                ui.add(egui::Slider::new(&mut v.e.comp.director.energy, 0.0..=1.0).show_value(false)).on_hover_text("How energetic Auto is overall");
                ui.label(RichText::new(format!("{:.0}%", v.e.comp.director.energy * 100.0)).font(theme::bold(t.text_size)));
            });
            ui.add_space(4.0);
            ui.columns(2, |c| {
                c[0].checkbox(&mut v.e.comp.director.flash_safe, RichText::new("Flash-safe").font(theme::bold(t.text_size))).on_hover_text("Auto never picks strobing effects. Your own clips and scenes are not held back by this.");
                let mut lock = !v.e.comp.director.palettes;
                if c[1].checkbox(&mut lock, RichText::new("Lock colours").font(theme::bold(t.text_size))).on_hover_text("Auto keeps the palette you picked instead of changing it").changed() {
                    v.e.comp.director.palettes = !lock;
                }
            });
            ui.add_space(8.0);
            mix_switch(v, ui);
            if lead {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Auto steps back to").color(t.weak));
                    let mut pc = (v.e.comp.director.under_manual * 100.0).round();
                    if ui.add(egui::DragValue::new(&mut pc).range(0.0..=100.0).speed(1.0).suffix("%")).on_hover_text("How bright Auto stays under a layer of yours that is playing. Where none of yours plays, Auto shows at full.").changed() {
                        v.e.comp.director.under_manual = (pc / 100.0).clamp(0.0, 1.0);
                    }
                    ui.label(RichText::new("while you play").color(t.weak));
                });
            }
            ui.add_space(6.0);
            rig_details(v, ui);
            // The last two lines, at the foot of the card.
            let gap = foot - 62.0 - ui.cursor().top();
            if gap > 0.0 {
                ui.add_space(gap);
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new("Change about every").color(t.weak));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| auto::bars_combo(v, ui, "play_bars"));
            });
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.menu_button(RichText::new("Set history ›").font(theme::bold(t.text_size)).color(t.accent), |ui| {
                        ui.set_min_width(360.0);
                        perform::set_strip(v, ui);
                    });
                });
            });
        });
    });
}

/// Whether the rig is wide enough to want the page's full width (its lights'
/// width over their height): a row of panels is, a face is not.
pub fn wide_rig(shape: f32) -> bool {
    shape > 1.3
}

/// Performance mode: for a glance from two metres, mid-set.
pub fn perform_page(v: &mut View, ui: &mut egui::Ui) {
    let t = theme::current();
    let on = v.e.comp.director.on;
    let sec = v.e.comp.sections.current();
    let listening = v.e.comp.sections.listening();
    ui.horizontal(|ui| {
        match v.e.now_playing(std::time::Instant::now()) {
            Some(line) => {
                let (track, time) = track_and_time(&line);
                ui.label(RichText::new(track).font(theme::bold(24.0)));
                ui.label(RichText::new(time).size(20.0).color(t.weak));
            }
            None => {
                ui.label(RichText::new("No track recognised").size(22.0).color(t.weak));
            }
        }
        ui.add_space(10.0);
        badge(v, ui, 16.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new("P or Esc to go back").color(t.weak));
        });
    });
    ui.add_space(8.0);
    let room = ui.available_size();
    let (word, colour) = if v.e.comp.idle || !listening { ("BETWEEN TRACKS".to_string(), looks::BETWEEN) } else { (sec.name().to_uppercase(), stage::section_color(sec)) };
    let look = match (on, looks::live(v)) {
        (false, _) => "Your layers".to_string(),
        (true, None) => "Nothing on for this part".to_string(),
        (true, Some((_, title))) => title.strip_prefix(sec.name()).map(|s| s.trim_start_matches([' ', '·'])).filter(|s| !s.is_empty()).unwrap_or(&title).to_string(),
    };
    let next = if on { looks::next_words(v) } else { "Auto off · press A".to_string() };
    let tempo = |v: &View, ui: &mut egui::Ui| {
        ui.label(RichText::new(format!("{:.1}", v.e.comp.bpm)).font(theme::bold(40.0)));
        ui.label(RichText::new("BPM").size(18.0).color(t.weak));
        util::beat_dots(ui, v.e.comp.beat);
        if on {
            ui.label(RichText::new(format!("Auto on · {}", v.e.comp.director.genre.name())).size(18.0).color(t.weak));
        }
    };
    if wide_rig(stage::lights_shape(v)) {
        // A wide rig has the full width: the words in a band above it, the buttons in a row under it.
        egui::Panel::bottom("perform_buttons_row").frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 8))).show_separator_line(false).show(ui, |ui| {
            let w = ((ui.available_width() - ui.spacing().item_spacing.x) * 0.5).floor();
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(Vec2::new(w, 84.0), egui::Layout::top_down(egui::Align::Min), |ui| three_buttons(v, ui, 84.0, false));
                ui.allocate_ui_with_layout(Vec2::new(w, 84.0), egui::Layout::top_down(egui::Align::Min), |ui| perform::drop_button_sized(v, ui, 84.0));
            });
        });
        let size = (room.y * 0.16).clamp(56.0, 130.0).min(room.x * 0.5 / (word.chars().count() as f32 * 0.74));
        ui.horizontal(|ui| {
            ui.add(egui::Label::new(RichText::new(word).font(theme::bold(size)).color(colour)).extend());
            ui.add_space(24.0);
            ui.vertical(|ui| {
                ui.add(egui::Label::new(RichText::new(look).font(theme::bold((size * 0.5).max(30.0)))).truncate());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(next).size(24.0));
                    ui.add_space(16.0);
                    tempo(v, ui);
                });
            });
        });
        ui.add_space(6.0);
        let size = ui.available_size();
        stage::paint_close_up(ui, v, &v.e.lights, size);
    } else {
        let left = (room.x * 0.44).floor();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(left, room.y), egui::Layout::top_down(egui::Align::Min), |ui| {
                // The buttons keep the foot, whatever the words above come to.
                egui::Panel::bottom("perform_buttons").frame(egui::Frame::new()).show_separator_line(false).show(ui, |ui| {
                    three_buttons(v, ui, 84.0, false);
                    ui.add_space(6.0);
                    perform::drop_button_sized(v, ui, 64.0);
                });
                // (Shrunk to fit on one line: "BETWEEN TRACKS" is three times as long as "DROP".)
                let size = (room.y * 0.2).clamp(60.0, 170.0).min(left / (word.chars().count() as f32 * 0.74));
                ui.add(egui::Label::new(RichText::new(word).font(theme::bold(size)).color(colour)).extend());
                ui.add(egui::Label::new(RichText::new(look).font(theme::bold((room.y * 0.085).clamp(30.0, 64.0)))).truncate());
                ui.add_space(4.0);
                ui.label(RichText::new(next).size(24.0));
                ui.horizontal(|ui| tempo(v, ui));
            });
            ui.vertical(|ui| {
                let size = ui.available_size();
                stage::paint_close_up(ui, v, &v.e.lights, size);
            });
        });
    }
    if v.e.blackout {
        ui.colored_label(t.err, "BLACKOUT");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With Auto off, or with Auto under your layers, the page is an
    /// instrument: the layers and scenes are in front without a click. In Auto
    /// only they are paused, and stay out of the way until asked for.
    #[test]
    fn your_layers_come_to_the_front_when_they_are_what_plays() {
        assert!(layers_lead(false, AutoMix::Alone));
        assert!(layers_lead(false, AutoMix::Layered));
        assert!(layers_lead(true, AutoMix::Layered));
        assert!(!layers_lead(true, AutoMix::Alone));
    }

    /// The stage is what you watch: alone it has all the room, and beside the
    /// layers it keeps about a third, never so little that the face is a smudge.
    #[test]
    fn the_stage_has_all_the_room_until_the_layers_show() {
        assert_eq!(stage_width(900.0, false), 900.0);
        let beside = stage_width(900.0, true);
        assert!((280.0..=340.0).contains(&beside), "{beside}");
        assert_eq!(stage_width(400.0, true), 220.0, "a narrow window keeps a stage you can read");
        assert_eq!(stage_width(2400.0, true), 420.0, "and a wide one gives the room to the layers");
    }

    /// On the Performance page a wide rig (panels in a row) is drawn across
    /// the full width, where a tall one (the face) sits beside the words.
    #[test]
    fn a_wide_rig_gets_the_full_width_of_the_performance_page() {
        assert!(wide_rig(2.2));
        assert!(!wide_rig(0.7));
        assert!(!wide_rig(1.0), "a square rig sits beside the words");
    }

    /// The track row shows the name large and the time beside it; a track
    /// rekordbox shows but Kickline has not heard has no time, and a title
    /// with a dot or a colon in it is not cut.
    #[test]
    fn the_track_and_its_time_come_apart() {
        assert_eq!(track_and_time("Now playing: Ran-D - Zombie  ·  2:41"), ("Ran-D - Zombie".to_string(), "2:41".to_string()));
        assert_eq!(track_and_time("Now playing: Ran-D - Zombie"), ("Ran-D - Zombie".to_string(), String::new()));
        assert_eq!(track_and_time("rekordbox shows TNT - 2005: not heard yet"), ("rekordbox shows TNT - 2005: not heard yet".to_string(), String::new()));
        assert_eq!(track_and_time("Now playing: A  ·  B (Mix)  ·  0:07"), ("A  ·  B (Mix)".to_string(), "0:07".to_string()));
    }
}
