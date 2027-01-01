//! The Play screen: the track and the waveform across the top, the stage as
//! large as it will go, and Auto in one slim column with Hold to build at its
//! foot. With Auto off, or playing under your own layers, the layers and the
//! scenes come to the front beside a smaller stage. Performance mode is the
//! same show read from two metres: the part, the look, three big buttons.

use std::sync::Mutex;
use crate::engine::Engine;
use crate::ahead::{Coming, SOON_BARS};
use crate::places::{Nav, Page};
use crate::{auto, cards, clip_grid, clips, looks, names, perform, stage, theme, util, wave, Mode};
use eframe::egui::{self, Color32, Rect, RichText, Vec2};
use lumen_core::director::AutoMix;

/// Whether your own layers lead the page: they are what plays (Auto off), or
/// they play on top of Auto.
pub fn layers_lead(auto_on: bool, mix: AutoMix) -> bool {
    !auto_on || mix == AutoMix::Layered
}

/// The stage's share of the width when the layers are showing beside it (as the board has it: 372 of 1248).
pub fn stage_width(room: f32, layers_showing: bool) -> f32 {
    if layers_showing {
        (room * 0.3).clamp(220.0, 480.0).min(room)
    } else {
        room
    }
}

/// Between the cards of the page.
const GAP: f32 = 8.0;
/// Inside a card.
const PAD: f32 = 12.0;
/// The row with the colours, along the foot of the page.
const FOOT_H: f32 = 54.0;

/// Draw in a part of the page that is worked out here, not by what is in it:
/// nothing on it can push its neighbours about.
fn at<R>(ui: &mut egui::Ui, rect: Rect, layout: egui::Layout, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
    child.shrink_clip_rect(rect.expand(3.0));
    add(&mut child)
}

fn down() -> egui::Layout {
    egui::Layout::top_down(egui::Align::Min)
}

fn along() -> egui::Layout {
    egui::Layout::left_to_right(egui::Align::Center)
}

/// A card's background. Returns the room inside it.
fn card(ui: &egui::Ui, rect: Rect) -> Rect {
    let t = theme::current();
    theme::card(ui.painter(), rect, t.radius + 3);
    rect.shrink(PAD)
}

/// A rect cut in two at `y` from its top, with a gap between.
fn split_down(r: Rect, y: f32, gap: f32) -> (Rect, Rect) {
    let y = (r.top() + y).clamp(r.top(), r.bottom());
    (Rect::from_min_max(r.min, egui::pos2(r.right(), y)), Rect::from_min_max(egui::pos2(r.left(), (y + gap).min(r.bottom())), r.max))
}

/// The same, across, at `x` from its left.
fn split_across(r: Rect, x: f32, gap: f32) -> (Rect, Rect) {
    let x = (r.left() + x).clamp(r.left(), r.right());
    (Rect::from_min_max(r.min, egui::pos2(x, r.bottom())), Rect::from_min_max(egui::pos2((x + gap).min(r.right()), r.top()), r.max))
}

/// How tall the scenes are, open under the stage, of the height they share:
/// two lines of tiles where that leaves the stage the larger part.
fn tray_height(room: f32) -> f32 {
    let row = 40.0;
    let two = perform::scenes_height(2) + row;
    if two <= room * 0.55 {
        two
    } else {
        perform::scenes_height(1).max(room * 0.55).min(room - 150.0).max(0.0)
    }
}

/// How tall the scenes' card is under a grid that would like `grid` of the `room`.
fn scenes_share(room: f32, grid: f32) -> f32 {
    (room - grid - GAP).max(perform::scenes_height(1) + PAD * 2.0).min(room)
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
fn badge(engine: &Engine, ui: &mut egui::Ui, size: f32) {
    let (word, colour, filled) = auto::trust(engine);
    let r = pill(ui, word, colour, filled, size);
    if let Some(l) = &engine.track.lock {
        r.on_hover_text(format!("{}\nIts music file: {}", l.track.label, l.track.map_status()));
    }
}

/// What the buttons at the right of the track row need, with Link, Tap and the beat.
const TRACK_BUTTONS_W: f32 = 690.0;

/// What has to be right before doors: each line, whether it is, and what it says.
fn ready_lines(e: &crate::engine::Engine, shared: bool) -> [(bool, String); 5] {
    let used = e.output.fixtures.len();
    let plays = e.comp.layers.iter().any(|l| l.active.is_some());
    let line = |ok: bool, yes: &str, no: &str| (ok, if ok { yes } else { no }.to_string());
    [
        (used > 0, if used > 0 { format!("{} in the show", util::count(used, "light")) } else { "No lights yet: Setup \u{203a} Output".into() }),
        line(!shared, "Every light has its own address", "Lights share an address: the red ones in Setup \u{203a} Output"),
        line(e.hand.sending(), "DMX is on", "DMX is off: your lights get nothing"),
        match (e.sound_is_on() && e.missing.is_none(), e.comp.sections.listening()) {
            (true, true) => (true, "Music is heard".into()),
            // (Before doors there is none, and that is right.)
            (true, false) => (true, "Listening, no music yet".into()),
            (false, _) => (false, "No music source: Setup \u{203a} Music".into()),
        },
        if e.comp.director.on { (true, "Auto is on".into()) } else { line(plays, "Your layers play", "Nothing plays: Auto is off") },
    ]
}

/// "Ready", or not, and why: Diagnostics' answer where a DJ looks before doors.
fn ready_button(engine: &mut Engine, play: &mut crate::clips::State, ui: &mut egui::Ui, h: f32) {
    let t = theme::current();
    // (Channel by channel: once a second is often enough.)
    let shared = match play.shared {
        Some((at, was)) if at.elapsed().as_millis() < 1000 => was,
        _ => !engine.output.conflicts().is_empty(),
    };
    if play.shared.is_none_or(|(at, _)| at.elapsed().as_millis() >= 1000) {
        play.shared = Some((std::time::Instant::now(), shared));
    }
    let lines = ready_lines(engine, shared);
    let ready = lines.iter().all(|l| l.0);
    let ink = if ready { t.ok } else { t.warn };
    let b = egui::Button::new(RichText::new(if ready { "Ready \u{203a}" } else { "Not ready \u{203a}" }).font(theme::bold(t.text_size - 1.0)).color(ink)).fill(theme::dim(ink, 0.18)).min_size(Vec2::new(0.0, h));
    egui::containers::menu::MenuButton::from_button(b).ui(ui, |ui| {
        ui.set_min_width(300.0);
        for (ok, words) in lines {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::hover());
                if ok {
                    util::tick(ui.painter(), r.center(), 12.0, t.ok);
                } else {
                    ui.painter().circle_filled(r.center(), 4.5, t.warn);
                }
                ui.label(RichText::new(words).color(if ok { t.weak } else { t.text }));
            });
        }
    });
}

/// Across the top: the track, how far in, how far to trust the parts.
pub fn track_row(engine: &mut Engine, play: &mut crate::clips::State, nodes: &lumen_output::NodeWatcher, rekordbox: &Mutex<crate::rekordbox::Status>, last_set: &mut crate::record_ui::Last, nav: &mut Nav, ui: &mut egui::Ui) {
    ui.style_mut().interaction.selectable_labels = false;
    let t = theme::current();
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.set_min_height(34.0);
        // (Tap and the tempo take more room while nothing else sets the tempo.)
        let manual = engine.clock_out.source == lumen_core::ClockSource::Manual;
        let buttons = TRACK_BUTTONS_W + if manual { 90.0 } else { 0.0 };
        match engine.now_playing(std::time::Instant::now()) {
            Some(line) => {
                let heard = engine.track.lock.is_some();
                let (track, time) = names::track_and_time(&line);
                // (The time and the badge keep their room: a long title is cut short.)
                let room = (ui.available_width() - buttons - 250.0).max(120.0);
                ui.allocate_ui(Vec2::new(room.min(520.0), 26.0), |ui| {
                    ui.add(egui::Label::new(RichText::new(track).font(theme::bold(t.text_size + 3.0)).color(if heard { t.text } else { t.weak })).truncate())
                        .on_hover_text("The track Kickline recognises in what it hears. While it shows, the lights can follow the track's own parts.");
                });
                if !time.is_empty() {
                    ui.label(RichText::new(time).color(theme::mix(t.weak, t.text, 0.5)));
                }
            }
            None => {
                ui.label(RichText::new(if engine.comp.idle { "Music stopped" } else { "No track recognised" }).color(t.weak));
            }
        }
        ui.add_space(8.0);
        badge(engine, ui, t.text_size - 1.0);
        // (The part itself is on the waveform, large: it is not said again here.)
        let note = auto::trust_note(auto::trust(engine).0, engine.comp.director.on);
        let g = ui.painter().layout_no_wrap(note.to_string(), egui::FontId::proportional(t.text_size - 2.0), t.weak);
        if !note.is_empty() && ui.available_width() > buttons + g.size().x {
            ui.label(g);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let h = 30.0;
            let word = |s: &str| RichText::new(s).font(theme::bold(t.text_size - 1.0));
            if ui.add(egui::Button::new(word("Perform  P")).min_size(Vec2::new(0.0, h))).on_hover_text("The show read from two metres: the part, the look and three big buttons (P)").clicked() {
                nav.mode = Mode::Perform;
            }
            if ui.add(egui::Button::new(word("Watch  W")).min_size(Vec2::new(0.0, h))).on_hover_text("Just the lights, full size (W)").clicked() {
                nav.mode = Mode::Watch;
            }
            let menu = |s: &str| egui::containers::menu::MenuButton::from_button(egui::Button::new(word(s)).min_size(Vec2::new(0.0, h)));
            menu("Lights ›").ui(ui, |ui| {
                ui.set_min_width(340.0);
                cards::lights(engine, nodes, nav, ui);
            });
            menu("Music ›").ui(ui, |ui| {
                ui.set_min_width(380.0);
                cards::music(engine, rekordbox, last_set, nav, ui);
            });
            ready_button(engine, play, ui, h);
            ui.add_space(6.0);
            // (Laid out from the left, in the order they read: Link, Tap, the beat.)
            ui.allocate_ui_with_layout(Vec2::new(if manual { 280.0 } else { 190.0 }, h), along(), |ui| cards::tempo(engine, ui));
        });
    });
    ui.add_space(6.0);
}

/// Whether Auto's column is there: whenever Auto is on, with your layers over
/// it or not. (With them it used to go, and its switches with it: there was no
/// telling how to get back.)
pub fn has_column(auto_on: bool) -> bool {
    auto_on
}

/// Everything under the waveform, left of Auto's column (where there is one).
pub fn page(engine: &mut Engine, play: &mut crate::clips::State, layout: &mut crate::layout::Layout, backdrop: &crate::backdrop::State, ui: &mut egui::Ui) {
    // (A drag across the page marked its headings like text in a document.)
    ui.style_mut().interaction.selectable_labels = false;
    let on = engine.comp.director.on;
    let room = ui.available_rect_before_wrap();
    if !layers_lead(on, engine.comp.director.mix) {
        return stage_first(engine, play, backdrop, ui, room);
    }
    // (A wide rig needs the width: at three tenths it was a small strip in a tall, empty card.)
    let wide = wide_rig(stage::lights_shape(engine));
    let (left, right) = split_across(room, if wide && room.width() > 800.0 { (room.width() * 0.43).clamp(220.0, 640.0) } else { stage_width(room.width(), true) }, PAD);
    stage_beside(engine, backdrop, ui, left);
    if on {
        layers_on_top(engine, play, ui, right);
    } else {
        layers_alone(engine, play, layout, ui, right);
    }
}

/// The tab that is open: the scenes, or the cues.
fn scenes_or_cues(engine: &mut Engine, play: &mut crate::clips::State, ui: &mut egui::Ui, note: &str) {
    if play.cues {
        crate::cues_ui::tiles(engine, play, ui);
    } else {
        perform::scene_tiles(engine, play, ui, note);
    }
}

/// Auto only: the stage as large as it will go, the colours along its foot.
/// The scenes open between the two, so no button moves when they do.
fn stage_first(engine: &mut Engine, play: &mut crate::clips::State, backdrop: &crate::backdrop::State, ui: &mut egui::Ui, room: Rect) {
    let t = theme::current();
    let inner = card(ui, room);
    let (above, foot) = split_down(inner, inner.height() - 36.0, 0.0);
    let above = above.with_max_y(above.bottom() - 10.0);
    foot_row(engine, play, ui, foot, true, true);
    if !play.tray {
        return stage_picture(engine, play, backdrop, ui, above, true);
    }
    let tray = tray_height(above.height());
    let (stage, tray) = split_down(above, above.height() - tray - 10.0, 10.0);
    stage_picture(engine, play, backdrop, ui, stage, false);
    // Your own layers in one line under the tiles, where there is room for it.
    let row = tray.height() >= perform::scenes_height(1) + 40.0;
    let (tiles, mine) = if row { split_down(tray, tray.height() - 32.0, 0.0) } else { (tray, Rect::NOTHING) };
    at(ui, if row { tiles.with_max_y(tiles.bottom() - 8.0) } else { tiles }, down(), |ui| scenes_or_cues(engine, play, ui, "Click a look to play it now"));
    if !row {
        return;
    }
    at(ui, mine, along(), |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(RichText::new("My layers").font(theme::bold(t.text_size - 2.0)));
        let n = engine.comp.layers.len();
        ui.label(RichText::new(if n == 0 { "none yet".to_string() } else { format!("{n}, paused in Auto only") }).color(t.weak).size(t.text_size - 3.0));
        ui.add_space(4.0);
        let mut column = None;
        for c in 0..engine.comp.columns.min(8) {
            let any = engine.comp.layers.iter().any(|l| l.clips.get(c).is_some_and(|x| x.is_some()));
            if clip_grid::column_button(ui, c, Vec2::new(52.0, 30.0), any).on_hover_text("Get this column ready on every layer: it shows once your layers play").clicked() {
                column = Some(c);
            }
        }
        if let Some(c) = column {
            engine.comp.launch_column(c);
        }
        if ui.add(egui::Button::new(RichText::new("+ Layer").font(theme::bold(t.text_size - 2.0))).min_size(Vec2::new(0.0, 30.0))).on_hover_text("Add an empty layer. Your layers show with Auto off, or on With my layers.").clicked() {
            clip_grid::add_layer(engine, play);
        }
    });
}

/// The colours, and beside them what the stage needs to hand: the mix of its
/// sides, and the scenes.
fn foot_row(engine: &mut Engine, play: &mut crate::clips::State, ui: &mut egui::Ui, rect: Rect, mix: bool, scenes: bool) {
    let t = theme::current();
    let left = at(ui, rect, egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if scenes {
            // (One width for both words, so Stage mix beside it never moves.)
            let word = RichText::new(if play.tray { "Close scenes" } else { "Scenes ›" }).font(theme::bold(t.text_size - 2.0));
            if ui.add_sized([108.0, 34.0], egui::Button::new(word)).on_hover_text("Pick a look to play now. Auto goes back to choosing after a few bars, or with the next part.").clicked() {
                play.tray = !play.tray;
            }
        }
        if mix {
            stage_mix(engine, ui, rect.width() > 1000.0);
        }
        ui.min_rect().left()
    });
    let room = if mix || scenes { rect.with_max_x(left - 10.0) } else { rect };
    at(ui, room, along(), |ui| clips::palette_row(engine, play, ui));
}

/// The sides of the stage and the crossfader, behind one button that says when they are not all up.
fn stage_mix(engine: &mut Engine, ui: &mut egui::Ui, roomy: bool) {
    let t = theme::current();
    let g = &engine.comp.gains;
    let all_full = g.left >= 0.995 && g.centre >= 0.995 && g.right >= 0.995 && (engine.comp.crossfade - 0.5).abs() < 0.01;
    let word = match (all_full, roomy) {
        (true, true) => "Stage mix · all 100%",
        (true, false) => "Stage mix",
        (false, _) => "Stage mix · changed",
    };
    util::drop_menu(ui, word, t.text_size - 2.0, Vec2::new(0.0, 34.0), |ui| {
        ui.set_min_width(300.0);
        perform::mix_faders(engine, ui);
    });
}

/// What the stage says about itself: only when something keeps the lights dark.
fn stage_state(engine: &Engine) -> Option<(&'static str, Color32, &'static str)> {
    let t = theme::current();
    if engine.hand.blackout() {
        Some(("Blackout", t.err, "All lights are dark. Press B to bring them back."))
    } else if !engine.hand.sending() {
        Some(("Preview only", t.accent, "DMX is off: only this screen shows the lights"))
    } else {
        None
    }
}

/// A word on a tint of its own colour.
fn tag(ui: &mut egui::Ui, word: &str, colour: Color32, size: f32) -> egui::Response {
    let t = theme::current();
    let text = RichText::new(word).font(theme::bold(size)).color(colour);
    egui::Frame::new().fill(theme::mix(t.panel, colour, 0.16)).corner_radius(t.radius).inner_margin(egui::Margin::symmetric(7, 1)).show(ui, |ui| ui.label(text)).response
}

/// The lights, filling `rect`. Its name and its numbers sit in the empty
/// corners beside a tall rig; a wide one has a line of its own above and below for them.
fn stage_picture(engine: &mut Engine, play: &mut crate::clips::State, backdrop: &crate::backdrop::State, ui: &mut egui::Ui, rect: Rect, details: bool) {
    let t = theme::current();
    ui.painter().rect_filled(rect, t.radius + 1, theme::current().bg);
    let wide = stage::lights_shape(engine) * rect.height() > rect.width() - 300.0;
    // (A wide rig has its words in lines of their own, above and below it.)
    let (head, foot) = (rect.with_max_y(rect.top() + 34.0), rect.with_min_y(rect.bottom() - 24.0));
    stage::dots(ui.painter(), if wide { Rect::from_min_max(head.left_bottom(), foot.right_top()) } else { rect });
    if wide {
        let r = t.radius + 1;
        ui.painter().rect_filled(head, egui::CornerRadius { nw: r, ne: r, sw: 0, se: 0 }, theme::mix(t.panel, t.raised, 0.35));
        ui.painter().rect_filled(foot, egui::CornerRadius { nw: 0, ne: 0, sw: r, se: r }, t.panel);
        ui.painter().hline(rect.x_range(), head.bottom(), theme::edge());
        ui.painter().hline(rect.x_range(), foot.top(), theme::edge());
    }
    ui.painter().rect_stroke(rect, t.radius + 1, theme::edge(), egui::StrokeKind::Inside);
    let lights = if wide { Rect::from_min_max(rect.min + Vec2::new(8.0, 34.0), rect.max - Vec2::new(8.0, 24.0)) } else { rect.shrink(4.0) };
    at(ui, lights, down(), |ui| stage::paint_live(ui, engine, backdrop, lights.size()));
    at(ui, rect.shrink2(Vec2::new(14.0, 8.0)), down(), |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let title = RichText::new("Stage preview").font(theme::bold(t.text_size + 1.0));
        let state = |ui: &mut egui::Ui| {
            if let Some((word, colour, why)) = stage_state(engine) {
                tag(ui, word, colour, t.text_size - 3.0).on_hover_text(why);
            }
        };
        if wide {
            ui.horizontal(|ui| {
                ui.label(title);
                state(ui);
            });
        } else {
            ui.label(title);
            state(ui);
        }
    });
    let n = engine.output.fixtures.len();
    let px: usize = engine.lights.iter().map(|l| l.len()).sum();
    let mut numbers = vec![util::count(n, "fixture"), util::count(px, "pixel"), util::count(engine.dmx.len(), "universe")];
    if engine.heads.any() {
        numbers.insert(2, util::count(engine.output.moving_heads().len(), "moving head"));
    }
    let words = if wide { numbers.join(" · ") } else { numbers.join("\n") };
    ui.painter().text(rect.left_bottom() + Vec2::new(14.0, if wide { -4.0 } else { -10.0 }), egui::Align2::LEFT_BOTTOM, words, egui::FontId::proportional(t.text_size - 3.0), t.weak);
    if details && rect.width() > 560.0 && rect.height() > 300.0 {
        rig_details(engine, play, ui, rect, wide);
    }
}

/// What each part of the rig is doing, over the stage's top right corner:
/// open where that is empty room, folded away on a wide rig until asked for.
fn rig_details(engine: &mut Engine, play: &mut crate::clips::State, ui: &mut egui::Ui, stage: Rect, wide: bool) {
    let t = theme::current();
    if !engine.comp.director.on {
        return;
    }
    let open = play.rig_open.unwrap_or(!wide);
    let d = &engine.comp.director_rt;
    let mut rows: Vec<(String, String)> = Vec::new();
    if open {
        rows.extend(d.now.iter().map(|(what, name)| (what.clone(), lumen_core::scenes::shown(name).into_owned())));
        if !d.palette_name.is_empty() {
            rows.push(("Palette".into(), d.palette_name.clone()));
        }
        // (As many as leave the numbers and the foot of the stage clear.)
        rows.truncate(((stage.height() - 60.0) / 22.0) as usize);
    }
    let size = Vec2::new(268.0, 28.0 + if open { rows.len().max(1) as f32 * 22.0 + 10.0 } else { 0.0 });
    let rect = Rect::from_min_size(egui::pos2(stage.right() - size.x - 8.0, stage.top() + if wide { 4.0 } else { 10.0 }), size);
    let p = ui.painter();
    if open {
        p.rect_filled(rect, t.radius + 3, t.panel);
        p.rect_stroke(rect, t.radius + 3, egui::Stroke::new(1.0, t.line), egui::StrokeKind::Inside);
    }
    let head = rect.with_max_y(rect.top() + 28.0);
    let r = ui.interact(head, ui.scope_id().with("rig_details"), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let ink = if open || r.hovered() { t.text } else { t.weak };
    let g = p.layout_no_wrap("What each part of the rig is doing".into(), theme::bold(t.text_size - 4.0), ink);
    let x = head.left() + 12.0;
    let after = x + g.size().x + 10.0;
    p.galley(egui::pos2(x, head.center().y - g.size().y / 2.0 + 1.0), g, ink);
    util::triangle(p, egui::pos2(after, head.center().y + 1.0), 8.0, if open { util::Point::Down } else { util::Point::Right }, ink);
    if open {
        let line = |k: usize, what: &str, name: &str| {
            let y = head.bottom() + 13.0 + k as f32 * 22.0;
            let name = if name.is_empty() { "…" } else { name };
            let g = p.layout_no_wrap(name.to_string(), theme::bold(t.text_size - 3.0), t.text);
            let from = rect.right() - 12.0 - g.size().x;
            p.galley(egui::pos2(from, y - g.size().y / 2.0), g, t.text);
            p.with_clip_rect(rect.with_max_x(from - 6.0)).text(egui::pos2(x, y), egui::Align2::LEFT_CENTER, what, egui::FontId::proportional(t.text_size - 3.0), t.weak);
        };
        if rows.is_empty() {
            line(0, "Nothing yet", " ");
        }
        for (k, (what, name)) in rows.iter().enumerate() {
            line(k, what, name);
        }
    }
    if r.clicked() {
        play.rig_open = Some(!open);
    }
}

/// The stage beside your layers: the lights, the mix at its corner, and with
/// Auto underneath, what is on top of what, in the order of the lights.
fn stage_beside(engine: &mut Engine, backdrop: &crate::backdrop::State, ui: &mut egui::Ui, rect: Rect) {
    let t = theme::current();
    let inner = card(ui, rect);
    ui.painter().rect_filled(inner, t.radius + 1, theme::current().bg);
    let on = engine.comp.director.on;
    let foot = if on { 118.0 } else { 26.0 };
    let head = 50.0;
    let lights = Rect::from_min_max(inner.min + Vec2::new(4.0, head), inner.max - Vec2::new(4.0, foot));
    // (In the middle of its room: a wide rig would hang from the top of it.)
    let h = lights.height().min(lights.width() / stage::lights_shape(engine).max(0.01));
    let lights = Rect::from_center_size(lights.center(), Vec2::new(lights.width(), h));
    at(ui, lights, down(), |ui| stage::paint_live(ui, engine, backdrop, lights.size()));
    let top = Rect::from_min_size(inner.min + Vec2::new(12.0, 8.0), Vec2::new(inner.width() - 20.0, head - 8.0));
    at(ui, top, down(), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(RichText::new(if inner.width() < 240.0 { "Stage" } else { "Stage preview" }).font(theme::bold(t.text_size)));
        if let Some((word, colour, why)) = stage_state(engine) {
            ui.label(RichText::new(word).font(theme::bold(t.text_size - 4.0)).color(colour)).on_hover_text(why);
        }
    });
    at(ui, top.with_max_y(top.top() + 34.0), egui::Layout::right_to_left(egui::Align::Center), |ui| stage_mix(engine, ui, false));
    if !on {
        let n = engine.output.fixtures.len();
        let px: usize = engine.lights.iter().map(|l| l.len()).sum();
        let words = [util::count(n, "fixture"), util::count(px, "pixel"), util::count(engine.dmx.len(), "universe")].join(" · ");
        ui.painter().text(inner.left_bottom() + Vec2::new(12.0, -6.0), egui::Align2::LEFT_BOTTOM, words, egui::FontId::proportional(t.text_size - 4.0), t.weak);
        return;
    }
    let (upper, lower) = split_down(Rect::from_min_max(egui::pos2(inner.left() + 8.0, inner.bottom() - foot + 6.0), inner.max - Vec2::splat(8.0)), (foot - 20.0) / 2.0, 6.0);
    let mine = your_clips(engine);
    let playing = engine.comp.user_playing();
    let small = egui::FontId::proportional(t.text_size - 4.0);
    let two = |rect: Rect, fill: Color32, edge: egui::Stroke, title: egui::text::LayoutJob, note: String, ink: Color32| {
        let p = ui.painter().with_clip_rect(rect);
        p.rect_filled(rect, t.radius + 1, fill);
        p.rect_stroke(rect, t.radius + 1, edge, egui::StrokeKind::Inside);
        let cut = |mut job: egui::text::LayoutJob| {
            job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 20.0);
            p.layout_job(job)
        };
        p.galley(rect.min + Vec2::new(10.0, 5.0), cut(title), t.text);
        p.galley(rect.min + Vec2::new(10.0, 26.0), cut(egui::text::LayoutJob::simple_singleline(note, small.clone(), ink)), ink);
    };
    let title = theme::bold(t.text_size - 2.0);
    let lead = if playing { t.accent } else { t.weak };
    two(
        upper,
        if playing { theme::mix(t.panel, t.accent, 0.18) } else { t.panel },
        egui::Stroke::new(if playing { 2.0 } else { 1.0 }, if playing { t.accent } else { t.line }),
        egui::text::LayoutJob::simple_singleline("On top: your layers".into(), title.clone(), lead),
        if mine.is_empty() { "Nothing playing: click a clip".into() } else { mine },
        if playing { t.text } else { t.weak },
    );
    let mut job = egui::text::LayoutJob::simple_singleline("Underneath: Auto".into(), title.clone(), t.text);
    let mut add = |s: &str, c: Color32| job.append(s, 0.0, egui::TextFormat::simple(title.clone(), c));
    if let Some((part, name)) = part_and_look(engine) {
        add(" · ", t.text);
        if let Some((word, colour)) = part {
            add(&word, colour);
            add(" · ", t.text);
        }
        add(&name, t.text);
    }
    let back = format!("Stepped back to {:.0}%", engine.comp.director.under_manual * 100.0);
    let how = if engine.comp.soloed() { "Dark while a layer is soloed".into() } else if playing { back } else { "At full, while nothing of yours plays".into() };
    two(lower, t.panel, egui::Stroke::new(1.0, t.line), job, how, t.weak);
}

/// What is playing on your layers, from the top: "Searchlights · Hi-hat sparkle".
fn your_clips(engine: &Engine) -> String {
    let names = engine.comp.layers.iter().filter(|l| engine.comp.shows(l) && l.opacity > 0.0).filter_map(|l| l.clip());
    names.map(|c| lumen_core::scenes::shown(&c.name).into_owned()).collect::<Vec<_>>().join(" · ")
}

/// Auto off: your layers, the scenes under them, the colours and Hold to build.
fn layers_alone(engine: &mut Engine, play: &mut crate::clips::State, layout: &mut crate::layout::Layout, ui: &mut egui::Ui, room: Rect) {
    let t = theme::current();
    let (strip, rest) = split_down(room, 42.0, GAP);
    theme::card(ui.painter(), strip, t.radius + 3);
    at(ui, strip.shrink2(Vec2::new(6.0, 4.0)), along(), |ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let sec = engine.comp.sections.current();
            let hears = engine.comp.sections.listening() && !engine.comp.idle;
            pill(ui, if hears { sec.name() } else { "no music" }, if hears { crate::theme::section_color(sec) } else { t.weak }, false, t.text_size - 2.0);
            ui.label(RichText::new("Kickline hears").color(t.weak).size(t.text_size - 2.0));
        });
    });
    // The switch where Auto's column has it, so it stays under the pointer when it is pressed.
    let switch = strip.with_min_x(auto_switch_x(strip.right(), layout.width("auto_column", 332.0)));
    at(ui, switch.shrink2(Vec2::new(0.0, 4.0)), along(), |ui| auto_switch(engine, ui, 34.0));
    let words = strip.with_max_x(switch.left() - 10.0);
    ui.painter().text(egui::pos2(words.right(), words.center().y), egui::Align2::RIGHT_CENTER, "press A to turn it on", egui::FontId::proportional(t.text_size - 1.0), theme::mix(t.weak, t.text, 0.4));
    let (rest, foot) = split_down(rest, rest.height() - FOOT_H, 0.0);
    let rest = rest.with_max_y(rest.bottom() - GAP);
    // (Lower rows where three would not fit: the third was cut off at 1280 × 800.)
    let rows = engine.comp.layers.len().clamp(1, 3) as f32;
    let least = perform::scenes_height(1) + PAD * 2.0;
    let slot_h = ((rest.height() - least - GAP - PAD * 2.0 - (clip_grid::grid_height(1, 0.0) - clip_grid::SLOT_GAP)) / rows - clip_grid::SLOT_GAP).clamp(50.0, 76.0).floor();
    let scenes = scenes_share(rest.height(), clip_grid::grid_height(engine.comp.layers.len(), slot_h) + PAD * 2.0);
    let (upper, lower) = split_down(rest, rest.height() - scenes - GAP, GAP);
    let inner = card(ui, upper);
    at(ui, inner, down(), |ui| clip_grid::grid(engine, play, ui, slot_h, None));
    let inner = card(ui, lower);
    at(ui, inner, down(), |ui| scenes_or_cues(engine, play, ui, "A look fills your layers"));
    foot_with_hold(engine, play, ui, foot);
}

/// The colours, with Hold to build in the corner.
fn foot_with_hold(engine: &mut Engine, play: &mut crate::clips::State, ui: &mut egui::Ui, foot: Rect) {
    let t = theme::current();
    let (colours, hold) = split_across(foot, foot.width() - (foot.width() * 0.31).clamp(170.0, 300.0) - GAP, GAP);
    theme::card(ui.painter(), colours, t.radius + 3);
    foot_row(engine, play, ui, colours.shrink2(Vec2::new(10.0, 8.0)), false, false);
    at(ui, hold, down(), |ui| perform::drop_button_sized(engine, ui, hold.size(), 17.0));
}

/// Your layers, over Auto: they have all the room beside the stage, or share
/// it with the scenes. Auto keeps its column, as in Auto only.
fn layers_on_top(engine: &mut Engine, play: &mut crate::clips::State, ui: &mut egui::Ui, room: Rect) {
    let t = theme::current();
    let (rest, foot) = split_down(room, room.height() - FOOT_H, 0.0);
    let rest = rest.with_max_y(rest.bottom() - GAP);
    let rows = engine.comp.layers.len();
    let open = play.tray;
    let upper = if open {
        let scenes = scenes_share(rest.height(), clip_grid::grid_height(rows, 76.0) + PAD * 2.0);
        let (upper, lower) = split_down(rest, rest.height() - scenes - GAP, GAP);
        let inner = card(ui, lower);
        at(ui, inner, down(), |ui| scenes_or_cues(engine, play, ui, "Plays underneath"));
        upper
    } else {
        rest
    };
    // (A tall window gives its rows more height.)
    let slot_h = ((upper.height() - PAD * 2.0 - clip_grid::grid_height(1, 0.0)) / rows.max(1) as f32 - 6.0).clamp(76.0, 110.0).floor();
    let inner = card(ui, upper);
    ui.painter().rect_stroke(upper, t.radius + 3, egui::Stroke::new(1.0, theme::mix(t.panel, t.accent, 0.5)), egui::StrokeKind::Inside);
    at(ui, inner, down(), |ui| clip_grid::grid(engine, play, ui, slot_h, Some("On top")));
    theme::card(ui.painter(), foot, t.radius + 3);
    foot_row(engine, play, ui, foot.shrink2(Vec2::new(10.0, 8.0)), false, true);
}

/// How far Auto steps back under your layers.
fn steps_back(engine: &mut Engine, ui: &mut egui::Ui) {
    let t = theme::current();
    ui.horizontal(|ui| {
        ui.label(RichText::new("Steps back to").color(t.weak).size(t.text_size - 1.0));
        ui.spacing_mut().slider_width = (ui.available_width() - 50.0).max(60.0);
        let under = &mut engine.comp.director.under_manual;
        ui.add(egui::Slider::new(under, 0.0..=1.0).show_value(false)).on_hover_text("How bright Auto stays under a layer of yours that is playing. Only Auto is dimmed. Where none of yours plays, Auto shows at full.");
        ui.label(RichText::new(format!("{:.0}%", *under * 100.0)).font(theme::bold(t.text_size - 1.0)));
    });
}

fn flash_safe(engine: &mut Engine, ui: &mut egui::Ui, word: &str) {
    util::tick_box(ui, &mut engine.comp.director.flash_safe, word).on_hover_text("Auto never picks strobing effects, and in a build-up nothing pulses over all the lights more than once a beat. Your own clips and scenes are not held back by this.");
}

/// The part (with its colour) and the look, apart: "Drop" and "Flash". The
/// part is left out where the look says it all ("Slow breathe").
fn part_and_look(engine: &Engine) -> Option<(Option<(String, Color32)>, String)> {
    let (_, title) = looks::live(&engine.comp)?;
    if engine.comp.idle || !engine.comp.sections.listening() {
        return Some((None, title));
    }
    let sec = part_of(&title).unwrap_or(engine.comp.sections.current());
    Some((Some((sec.name().to_string(), crate::theme::section_color(sec))), short_name(&title, sec.name())))
}

/// The part a look was made for, from its name: one for a drop can be tried
/// in a groove, and "Groove · Drop · Chase" is neither. None for an effect
/// file, which goes by the part that is playing.
fn part_of(title: &str) -> Option<lumen_core::Section> {
    lumen_core::Section::ALL.into_iter().find(|s| title.strip_prefix(s.name()).is_some_and(|r| r.starts_with(" ·")))
}

/// A look's name begins with its part: "Drop · Flash" is "Flash" beside "Drop".
fn short_name(title: &str, part: &str) -> String {
    let short = title.strip_prefix(part).map(|s| s.trim_start_matches([' ', '·'])).filter(|s| !s.is_empty()).unwrap_or(title);
    let mut c = short.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// Bold words in their colours, on one line: at `size`, or as much smaller as
/// it takes to fit (never under `least`).
fn one_line(ui: &egui::Ui, words: &[(String, Color32)], size: f32, least: f32) -> std::sync::Arc<egui::Galley> {
    let galley = |size: f32| {
        let mut job = egui::text::LayoutJob::default();
        for (s, c) in words {
            job.append(s, 0.0, egui::TextFormat::simple(theme::bold(size), *c));
        }
        job.wrap = egui::text::TextWrapping::no_max_width();
        ui.painter().layout_job(job)
    };
    let g = galley(size);
    if g.size().x > ui.available_width() {
        return galley((size * ui.available_width() / g.size().x).max(least));
    }
    g
}

/// "Drop in 4 bars", the part in its colour.
fn coming_words(c: &Coming, rest: Color32) -> Vec<(String, Color32)> {
    let (what, when) = c.words();
    vec![(what.to_string(), c.part.map_or(rest, crate::theme::section_color)), (format!(" {when}"), rest)]
}

/// The part of the song and the look, large: "Drop · Flash". On one line
/// always, smaller where the name is long, so nothing under it moves.
fn headline(engine: &Engine, ui: &mut egui::Ui, size: f32) {
    let t = theme::current();
    let mut words: Vec<(String, Color32)> = Vec::new();
    if engine.comp.idle || !engine.comp.sections.listening() {
        words.push((looks::live(&engine.comp).map_or(crate::names::SLOW_BREATHE.to_string(), |n| n.1), looks::BETWEEN));
    } else {
        let sec = engine.comp.sections.current();
        let (part, name) = part_and_look(engine).unwrap_or((Some((sec.name().to_string(), crate::theme::section_color(sec))), String::new()));
        words.extend(part);
        words.push(if name.is_empty() { (" · nothing on".into(), t.warn) } else { (format!(" · {name}"), t.text) });
    }
    let g = one_line(ui, &words, size, 14.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(g.size().x, size * 1.22), egui::Sense::hover());
    ui.painter().galley(egui::pos2(r.left(), r.center().y - g.size().y / 2.0), g, t.text);
}

/// Hold, Skip and Never use, the same three in the same places in every state.
fn three_buttons(engine: &mut Engine, ui: &mut egui::Ui, height: f32, never: bool) {
    let t = theme::current();
    let on = engine.comp.director.on;
    let held = engine.comp.director_rt.hold;
    let can = on && looks::live(&engine.comp).is_some() && !engine.comp.idle;
    let n = if never { 3.0 } else { 2.0 };
    let size = Vec2::new(((ui.available_width() - ui.spacing().item_spacing.x * (n - 1.0)) / n).floor(), height);
    // (Taller buttons, on the Performance page, are read from further away; low ones have one line.)
    let big = if height > 60.0 { 26.0 } else { t.text_size };
    let two = height > 48.0;
    let button = |ui: &mut egui::Ui, enabled: bool, word: &str, note: &str, lit: bool| {
        ui.add_enabled_ui(enabled, |ui| util::two_line_button(ui, size, word, if two { note } else { "" }, big, if lit { t.accent } else { t.raised }, if lit { t.on_accent } else { t.text })).inner
    };
    ui.horizontal(|ui| {
        let word = match (held, two) {
            (true, _) => "Release hold",
            (false, true) => "Hold",
            (false, false) => "Hold  H",
        };
        if button(ui, on, word, "H", held).on_hover_text("Keep this look until you release it (H)").clicked() {
            engine.set_hold(!held);
        }
        if button(ui, can && !held, "Skip", if height > 60.0 { "another look now" } else { "" }, false).on_hover_text("Move on to another look for this part now").clicked() {
            engine.skip_look();
        }
        if never && button(ui, can, "Never use", "", false).on_hover_text("Switch this off for good: Auto moves on now and never picks it again. Undo brings it back.").clicked() {
            looks::never_use_live(engine);
        }
    });
}

/// Two halves of one switch, in one box, across the full width.
fn mix_switch(engine: &mut Engine, play: &mut crate::clips::State, ui: &mut egui::Ui) {
    let t = theme::current();
    let (all, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), egui::Sense::hover());
    ui.painter().rect_filled(all, t.radius, t.raised);
    ui.painter().rect_stroke(all, t.radius, theme::edge(), egui::StrokeKind::Inside);
    let w = all.width() / AutoMix::ALL.len() as f32;
    for (i, m) in AutoMix::ALL.into_iter().enumerate() {
        let half = Rect::from_min_size(all.min + Vec2::new(w * i as f32, 0.0), Vec2::new(w, all.height())).shrink(2.0);
        let sel = engine.comp.director.mix == m;
        let b = egui::Button::new(RichText::new(m.name()).font(theme::bold(t.text_size - 1.0)).color(if sel { theme::on().1 } else { t.text }))
            .fill(if sel { theme::on().0 } else { Color32::TRANSPARENT })
            .stroke(egui::Stroke::NONE);
        if ui.put(half, b).on_hover_text(m.note()).clicked() {
            engine.comp.director.mix = m;
            play.tray = false;
        }
    }
}

/// Where Auto's switch starts, by the right edge of the page and the width of
/// Auto's column (its margin at the right and the card's own padding taken off).
fn auto_switch_x(right: f32, column: f32) -> f32 {
    right - (column - crate::places::PAGE_MARGIN as f32) + 14.0
}

fn auto_switch(engine: &mut Engine, ui: &mut egui::Ui, height: f32) {
    let t = theme::current();
    let on = engine.comp.director.on;
    let b = egui::Button::new(RichText::new(if on { "Auto on  A" } else { "Auto off  A" }).font(theme::bold(t.text_size - 1.0)).color(if on { theme::on().1 } else { t.text }))
        .fill(if on { theme::on().0 } else { t.raised })
        .min_size(Vec2::new(96.0, height));
    if ui.add(b).on_hover_text("Kickline picks effects, colours and changes by itself, following the music (A)").clicked() {
        auto::toggle_auto(engine);
    }
}

/// What comes next: the song's next part once it is near, else when the look
/// changes; in the accent colour while it is held, or being tried.
fn next_line(engine: &Engine, ui: &mut egui::Ui, size: f32, cut: bool) {
    let t = theme::current();
    let rt = &engine.comp.director_rt;
    let by_hand = rt.hold || (rt.trying() && !engine.comp.idle);
    if let Some(c) = looks::part_soon(engine).filter(|_| !by_hand) {
        ui.label(one_line(ui, &coming_words(&c, t.text), 18.0, 13.0));
        return;
    }
    let text = RichText::new(looks::next_words(engine)).size(size).color(if by_hand { t.accent } else { theme::mix(t.weak, t.text, 0.4) });
    let label = egui::Label::new(text);
    ui.add(if cut { label.truncate() } else { label.wrap() });
}

/// "Switched off: Groove · Updown", with Undo. A slot of its own, always
/// there, so nothing under it moves when the line comes and goes.
fn undo_line(engine: &mut Engine, ui: &mut egui::Ui, height: f32) {
    let t = theme::current();
    let gone = engine.switched_off.clone();
    // (The same height with a line in it and without.)
    let (slot, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), egui::Sense::hover());
    at(ui, slot, along(), |ui| {
        if let Some((_, title, _)) = gone {
            ui.add(egui::Label::new(RichText::new(format!("Switched off: {title}")).color(t.warn).size(t.text_size - 3.0)).truncate());
            let undo = egui::Label::new(RichText::new("Undo").font(theme::bold(t.text_size - 3.0)).color(t.accent)).sense(egui::Sense::click());
            if ui.add(undo).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Auto may play it again").clicked() {
                looks::undo_never(engine);
            }
        }
    });
}

/// How high some of Auto's column is, by the room there is for it.
struct Heights {
    build: f32,
    /// The name of what is live.
    name: f32,
    next: f32,
    buttons: f32,
}

impl Heights {
    /// In a low window all of these are lower: what is pressed during a set,
    /// and what Auto may do, are to be in sight there too.
    fn of(column: f32) -> Heights {
        if column < 440.0 {
            Heights { build: 60.0, name: 28.0, next: 20.0, buttons: 40.0 }
        } else {
            // (Next: two lines, which "Trying it…" takes, so the buttons stay put.)
            Heights { build: 72.0, name: 34.0, next: 38.0, buttons: 52.0 }
        }
    }
}

/// Auto, in one slim card: what is live, the three buttons, its settings; at
/// the foot what it may do, and Hold to build. The same whether it plays alone
/// or under your layers.
pub fn auto_column(engine: &mut Engine, play: &mut crate::clips::State, nav: &mut Nav, ui: &mut egui::Ui) {
    ui.style_mut().interaction.selectable_labels = false;
    let t = theme::current();
    let room = ui.available_rect_before_wrap();
    theme::card(ui.painter(), room, t.radius + 3);
    let inner = room.shrink(14.0);
    let high = Heights::of(inner.height());
    // Hold to build keeps its place at the foot, whatever is above it, and so
    // does what Auto may do: neither goes out of sight in a low window.
    let (above, build) = split_down(inner, inner.height() - high.build, 0.0);
    at(ui, build, down(), |ui| perform::drop_button_sized(engine, ui, build.size(), 19.0));
    let (above, may) = split_down(above.with_max_y(above.bottom() - 10.0), above.height() - 10.0 - 24.0, 0.0);
    at(ui, may, along(), |ui| what_auto_may_do(engine, ui));
    at(ui, above.with_max_y(above.bottom() - 8.0), down(), |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| auto_card(engine, play, nav, ui, &high));
    });
    // (The panel is as wide as what is in it says it is.)
    ui.expand_to_include_rect(room);
}

/// Two limits on Auto: no fast strobes, and no colours but the ones picked.
fn what_auto_may_do(engine: &mut Engine, ui: &mut egui::Ui) {
    flash_safe(engine, ui, "Flash-safe");
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let mut lock = !engine.comp.director.palettes;
        if util::tick_box(ui, &mut lock, "Lock colours").on_hover_text("Auto keeps the palette you picked instead of changing it").changed() {
            engine.comp.director.palettes = !lock;
        }
    });
}

fn auto_card(engine: &mut Engine, play: &mut crate::clips::State, nav: &mut Nav, ui: &mut egui::Ui, high: &Heights) {
    let t = theme::current();
    // (DMX off is said twice already: the top bar, and "Preview only" on the stage.)
    let only_preview = !engine.hand.blackout() && !engine.output.fixtures.is_empty() && engine.health.state(engine.hand.sending()) == crate::engine::OutputState::Off;
    // (Nor is a missing music source: that is where the music would be, on the waveform.)
    let no_source = engine.missing.is_some() && !engine.hand.blackout() && !engine.output.fixtures.is_empty();
    if perform::state(engine).0 != perform::Level::Ok && !only_preview && !no_source {
        perform::state_line(engine, ui);
    }
    ui.horizontal(|ui| {
        auto_switch(engine, ui, 36.0);
        // (The style's box takes what the two buttons leave.)
        let looks_w = 74.0;
        let room = ui.available_width() - looks_w - ui.spacing().item_spacing.x;
        ui.scope(|ui| {
            ui.spacing_mut().interact_size.y = 36.0;
            auto::genre_combo(engine, ui, room.max(80.0));
        });
        if ui.add_sized([looks_w, 36.0], egui::Button::new(RichText::new("Looks ›").font(theme::bold(t.text_size - 1.0)))).on_hover_text("Choose what Auto may play, each with its picture").clicked() {
            nav.setup(Page::Looks);
        }
    });
    // How Auto and your layers share the lights: the same switch in the same
    // place either way, so what was pressed to get here also leads back.
    ui.add_space(4.0);
    ui.scope(|ui| mix_switch(engine, play, ui));
    let under = engine.comp.director.mix == AutoMix::Layered;
    if under {
        steps_back(engine, ui);
    }
    ui.add_space(8.0);
    ui.label(RichText::new(if under { "UNDER YOUR LAYERS NOW" } else { "LIVE NOW" }).font(theme::bold(t.text_size - 3.0)).color(t.accent));
    headline(engine, ui, high.name);
    let (slot, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), high.next), egui::Sense::hover());
    at(ui, slot, down(), |ui| next_line(engine, ui, t.text_size, high.next < 30.0));
    three_buttons(engine, ui, high.buttons, true);
    // (With moving heads on the stage, their line has the slot while there is nothing to undo.)
    if engine.switched_off.is_some() || !crate::heads_ui::live_row(engine, ui) {
        undo_line(engine, ui, 24.0);
    }
    ui.separator();
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Energy").font(theme::bold(t.text_size - 1.0)));
        ui.spacing_mut().slider_width = (ui.available_width() - 54.0).max(80.0);
        ui.add(egui::Slider::new(&mut engine.comp.director.energy, 0.0..=1.0).show_value(false)).on_hover_text("How energetic Auto is overall");
        ui.label(RichText::new(format!("{:.0}%", engine.comp.director.energy * 100.0)).font(theme::bold(t.text_size - 1.0)));
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Change about every").color(t.weak).size(t.text_size));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| auto::bars_combo(engine, ui, "play_bars"));
    });
    ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
        let b = egui::Button::new(RichText::new("Set history ›").font(theme::bold(t.text_size - 2.0)).color(t.accent)).frame(false);
        // (Over the word: under it is Hold to build.)
        let word = ui.add(b);
        egui::Popup::menu(&word).align(egui::RectAlign::TOP_END).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.set_min_width(360.0);
            perform::set_strip(engine, ui);
        });
    });
}

/// Whether the rig is wide enough to want the page's full width (its lights'
/// width over their height): a row of panels is, a face is not.
pub fn wide_rig(shape: f32) -> bool {
    shape > 1.3
}

/// How many blocks the countdown has, and how many of them are still to go. A
/// first look of a part can stay longer than its usual time: then all are lit.
fn blocks(usual: u32, left: u32) -> (u32, u32) {
    let all = usual.clamp(1, 16).max(left.min(16));
    (all, left.min(all))
}

/// The bars until the next part once it is near, else until the next look, as
/// blocks that go out one by one. Nothing is drawn while neither is known, but
/// the room for it is kept.
fn countdown(engine: &Engine, ui: &mut egui::Ui) {
    let t = theme::current();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), egui::Sense::hover());
    let c = &engine.comp;
    let (all, left) = match looks::part_soon(engine) {
        Some(c) => blocks(SOON_BARS, c.bars),
        None => {
            let Some(left) = c.director_rt.next_in_bars.filter(|_| c.director.on && !c.idle && !c.director_rt.hold && c.sections.listening()) else { return };
            blocks(c.director.bars_between_looks(), left)
        }
    };
    let gap = 6.0;
    let w = (rect.width() - gap * (all - 1) as f32) / all as f32;
    for k in 0..all {
        let r = Rect::from_min_size(rect.min + Vec2::new(k as f32 * (w + gap), 4.0), Vec2::new(w, 22.0));
        ui.painter().rect_filled(r, t.radius, if k < all - left { t.hover } else { t.accent });
    }
}

/// How large the part and what comes next are written beside a tall rig: by the
/// page's height, and smaller when the buttons under them leave less than that takes.
fn words_sizes(page: f32, left: f32, gap: f32) -> (f32, f32) {
    let (word, next) = ((page * 0.2).clamp(60.0, 170.0), (page * 0.085).clamp(30.0, 64.0));
    // (Of the two lines, and under them the countdown, the look and the BPM.)
    let (lines, rest) = ((word + next) * LINE, UNDER_WORDS + 5.0 * gap);
    let k = ((left - rest) / lines).clamp(0.4, 1.0);
    (word * k, next * k)
}

/// How high a line of writing is for its size, and all that is under the two large ones.
const LINE: f32 = 1.25;
const UNDER_WORDS: f32 = 4.0 + 30.0 + 38.0 + 32.0;

/// Performance mode's colours, and Blackout as large as they are.
fn colours_and_blackout(engine: &mut Engine, ui: &mut egui::Ui, high: f32) {
    let t = theme::current();
    let dark = engine.hand.blackout();
    let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), high), egui::Sense::hover());
    let (left, right) = split_across(row, row.width() - (row.width() * 0.24).clamp(110.0, 190.0) - 10.0, 10.0);
    let mut pick = None;
    at(ui, left, along(), |ui| {
        let pals = &engine.comp.palettes;
        let n = pals.list.len().max(1) as f32;
        let gap = 8.0;
        // (Room for the ring round the first and the last.)
        let size = Vec2::new(((left.width() - 6.0 + gap) / n - gap).clamp(12.0, 120.0), high - 6.0);
        ui.spacing_mut().item_spacing.x = gap;
        ui.add_space(3.0);
        for (i, p) in pals.list.iter().enumerate() {
            if crate::clips::palette_chip(ui, p, i == pals.active, size).on_hover_text(&p.name).clicked() {
                pick = Some(i);
            }
        }
    });
    if let Some(i) = pick {
        engine.pick_colours(i);
    }
    at(ui, right, down(), |ui| {
        let (fill, ink) = if dark { (t.err, Color32::WHITE) } else { (theme::dim(t.err, 0.25), theme::mix(t.err, Color32::WHITE, 0.4)) };
        let word = if right.width() > 150.0 { "Blackout  B" } else { "Blackout" };
        if ui.add_sized(right.size(), egui::Button::new(RichText::new(word).font(theme::bold(20.0)).color(ink)).fill(fill)).on_hover_text("All lights dark, instantly (B)").clicked() {
            engine.hand.set_blackout(!dark);
        }
    });
}

/// Performance mode: for a glance from two metres, mid-set. The waveform with
/// the track's name on it, the part and what comes next, the set, three buttons.
pub fn perform_page(engine: &mut Engine, play: &mut crate::clips::State, backdrop: &crate::backdrop::State, history: &mut crate::wave::History, updates: &mut crate::updates_ui::State, nav: &mut Nav, ui: &mut egui::Ui) {
    ui.style_mut().interaction.selectable_labels = false;
    let t = theme::current();
    let on = engine.comp.director.on;
    let sec = engine.comp.sections.current();
    let listening = engine.comp.sections.listening();
    wave::perform_strip(engine, history, updates, nav, ui);
    // How to get out, small, under the strip's right end.
    let hint = ui.painter().layout_no_wrap("P or Esc to go back".into(), egui::FontId::proportional(15.0), t.weak);
    let hint_w = hint.size().x;
    ui.painter().galley(egui::pos2(ui.max_rect().right() - hint_w, ui.cursor().top() + 8.0), hint, t.weak);
    let room = ui.available_size();
    let (word, colour) = if engine.comp.idle || !listening { ("BETWEEN TRACKS".to_string(), looks::BETWEEN) } else { (sec.name().to_uppercase(), crate::theme::section_color(sec)) };
    let look = match (on, looks::live(&engine.comp)) {
        (false, _) => "Your layers".to_string(),
        (true, None) => "Nothing on for this part".to_string(),
        (true, Some((_, title))) => short_name(&title, sec.name()),
    };
    // What comes next, large: the part, once it is near, whoever plays the lights.
    let next = match looks::part_soon(engine) {
        Some(c) => coming_words(&c, t.text),
        None if on => vec![(looks::next_words(engine), t.text)],
        None => vec![("Auto off · press A".to_string(), t.text)],
    };
    let auto_word = if engine.comp.director_rt.hold && on { ("Held", t.accent) } else if on { ("Auto on", t.weak) } else { ("Auto off", t.weak) };
    let status = |engine: &Engine, ui: &mut egui::Ui| {
        ui.label(RichText::new(auto_word.0).size(20.0).color(auto_word.1));
        ui.add_space(8.0);
        ui.label(RichText::new(format!("{:.1}", engine.comp.bpm)).font(theme::bold(24.0)));
        ui.label(RichText::new("BPM").size(20.0).color(t.weak));
        util::beat_dots(ui, &engine.comp);
    };
    if wide_rig(stage::lights_shape(engine)) {
        // A wide rig has the full width: the words in a band above it, the buttons in a row under it.
        egui::Panel::bottom("perform_buttons_row").frame(egui::Frame::new().inner_margin(egui::Margin { left: 0, right: 0, top: 8, bottom: 0 })).show_separator_line(false).show(ui, |ui| {
            colours_and_blackout(engine, ui, 46.0);
            perform::own_look_buttons(engine, play, ui, false);
            let w = ((ui.available_width() - ui.spacing().item_spacing.x) * 0.5).floor();
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(Vec2::new(w, 84.0), egui::Layout::top_down(egui::Align::Min), |ui| three_buttons(engine, ui, 84.0, false));
                perform::drop_button_sized(engine, ui, Vec2::new(w, 84.0), 26.0);
            });
        });
        let size = (room.y * 0.16).clamp(56.0, 130.0).min(room.x * 0.5 / (word.chars().count() as f32 * 0.74));
        let high = (room.y * 0.16).clamp(56.0, 130.0) * 1.17;
        ui.spacing_mut().item_spacing.y = 0.0;
        let (band, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), high), egui::Sense::hover());
        let g = ui.painter().layout_no_wrap(word, theme::bold(size), colour);
        let words_x = band.left() + g.size().x + 28.0;
        ui.painter().galley(egui::pos2(band.left(), band.center().y - g.size().y / 2.0), g, colour);
        let words = Rect::from_min_max(egui::pos2(words_x, band.center().y - 46.0), egui::pos2(band.right() - hint_w - 16.0, band.center().y + 46.0));
        at(ui, words, down(), |ui| {
            let g = one_line(ui, &[(look.clone(), t.text)], 46.0, 20.0);
            let (slot, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), egui::Sense::hover());
            ui.painter().galley(egui::pos2(slot.left(), slot.center().y - g.size().y / 2.0), g, t.text);
            ui.horizontal(|ui| {
                ui.set_height(34.0);
                ui.label(one_line(ui, &next, 22.0, 14.0));
                ui.add_space(10.0);
                status(engine, ui);
            });
        });
        ui.add_space(2.0);
        let size = ui.available_size();
        stage::paint_live(ui, engine, backdrop, size);
    } else {
        ui.add_space(8.0);
        let room = ui.available_size();
        let left = (room.x * 0.44).floor();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(left, room.y), egui::Layout::top_down(egui::Align::Min), |ui| {
                // The buttons keep the foot, whatever the words above come to.
                egui::Panel::bottom("perform_buttons").frame(egui::Frame::new()).show_separator_line(false).show(ui, |ui| {
                    // (Lower in a low window: the words need the room.)
                    let k = (room.y / 620.0).clamp(0.75, 1.0);
                    colours_and_blackout(engine, ui, (46.0 * k).round());
                    perform::own_look_buttons(engine, play, ui, k < 0.85);
                    three_buttons(engine, ui, (84.0 * k).round(), false);
                    ui.add_space(6.0);
                    let w = ui.available_width();
                    perform::drop_button_sized(engine, ui, Vec2::new(w, (72.0 * k).round()), 24.0);
                });
                // (Shrunk to fit on one line: "BETWEEN TRACKS" is three times as long as "DROP".)
                // (And to what the buttons leave: with two rows of the stage's own looks the BPM ran into them.)
                let (size, next_size) = words_sizes(room.y, ui.available_height(), ui.spacing().item_spacing.y);
                let size = size.min(left / (word.chars().count() as f32 * 0.74));
                ui.add(egui::Label::new(RichText::new(word).font(theme::bold(size)).color(colour)).extend());
                ui.label(one_line(ui, &[(look, t.text)], next_size, 20.0));
                ui.add_space(4.0);
                countdown(engine, ui);
                ui.label(one_line(ui, &next, (next_size * 0.7).clamp(16.0, 26.0), 14.0));
                ui.horizontal(|ui| status(engine, ui));
            });
            ui.vertical(|ui| {
                // (Clear of the words at the top right.)
                ui.add_space(18.0);
                let size = ui.available_size();
                stage::paint_live(ui, engine, backdrop, size);
            });
        });
    }
    if engine.hand.blackout() {
        ui.colored_label(t.err, "BLACKOUT");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::{Kickline, Table};

    /// From the audit: in the smallest window both were under the fold, with
    /// nothing to say so, and in a larger one too while the music source was
    /// missing. "Both states are visible without scrolling and the build button
    /// stays put. Check Auto only and With my layers."
    #[test]
    fn flash_safe_and_the_colour_lock_are_always_in_sight() {
        for size in [Vec2::new(1060.0, 660.0), Vec2::new(1280.0, 800.0), Vec2::new(1920.0, 1080.0)] {
            let mut k = Kickline::with_the_face();
            k.glass.size = size;
            let build = k.place("Hold to build");
            for mix in ["Auto only", "With my layers"] {
                k.click(mix);
                for recording in [false, true] {
                    if recording {
                        let file = crate::paths::projects_dir().join(format!("column {} {mix}.json.gz", size.x));
                        k.engine().start_set_recording(file).unwrap();
                    }
                    let words: Vec<String> = k.words().into_iter().map(|w| w.0).collect();
                    for word in ["Flash-safe", "Lock colours", "Skip", "Never use"] {
                        assert!(words.iter().any(|w| w == word), "{size:?}, {mix}, recording {recording}: no {word}");
                    }
                    assert_eq!(k.place("Hold to build"), build, "{size:?}, {mix}");
                    let _ = k.engine().stop_set_recording();
                }
                // What is changed there is changed.
                let on = k.engine().comp.director.palettes;
                k.click("Lock colours");
                assert_eq!(k.engine().comp.director.palettes, !on);
                k.click("Lock colours");
            }
        }
    }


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

    /// From the DJ, on the page with his layers over Auto: "how do i get back
    /// to the auto page from this one". Auto's column, with the switch that
    /// had brought him there, was gone from it.
    #[test]
    fn autos_column_stays_when_your_layers_go_on_top() {
        assert!(has_column(true));
        assert!(!has_column(false), "with Auto off the page is yours");
    }

    /// The stage is what you watch: alone it has all the room, and beside the
    /// layers it keeps about 3 tenths, never so little that the face is a smudge.
    #[test]
    fn the_stage_has_all_the_room_until_the_layers_show() {
        assert_eq!(stage_width(900.0, false), 900.0);
        let beside = stage_width(900.0, true);
        assert!((250.0..=340.0).contains(&beside), "{beside}");
        assert_eq!(stage_width(400.0, true), 220.0, "a narrow window keeps a stage you can read");
        assert_eq!(stage_width(2400.0, true), 480.0, "and a wide one gives the room to the layers");
    }

    /// On the Performance page a wide rig (panels in a row) is drawn across
    /// the full width, where a tall one (the face) sits beside the words.
    #[test]
    fn a_wide_rig_gets_the_full_width_of_the_performance_page() {
        assert!(wide_rig(2.2));
        assert!(!wide_rig(0.7));
        assert!(!wide_rig(1.0), "a square rig sits beside the words");
    }

    /// The countdown's blocks go out as the bars pass; a look staying longer
    /// than usual has them all lit, never more lit than there are.
    #[test]
    fn the_countdown_never_has_more_to_go_than_blocks() {
        assert_eq!(blocks(8, 5), (8, 5));
        assert_eq!(blocks(8, 0), (8, 0));
        assert_eq!(blocks(8, 13), (13, 13));
        assert_eq!(blocks(64, 40), (16, 16));
    }

    /// A face with five looks of its own has two rows of buttons for them, and
    /// in a small window the BPM was written over the first.
    #[test]
    fn the_words_shrink_to_what_the_buttons_leave() {
        let high = |(a, b): (f32, f32)| (a + b) * LINE + UNDER_WORDS + 5.0 * 4.0;
        for (page, left) in [(600.0, 300.0), (600.0, 240.0), (470.0, 200.0)] {
            assert!(high(words_sizes(page, left, 4.0)) <= left + 0.1, "{page} {left}");
        }
        assert_eq!(words_sizes(600.0, 500.0, 4.0), (120.0, 51.0), "with room enough they are as large as ever");
    }

    /// A look's name begins with its part, which is said beside it already.
    #[test]
    fn the_part_is_not_said_twice() {
        assert_eq!(short_name("Drop · Flash", "Drop"), "Flash");
        assert_eq!(short_name("Aurora", "Drop"), "Aurora");
        assert_eq!(short_name("Groove · bass wash", "Groove"), "Bass wash");
        assert_eq!(part_of("Drop · Chase"), Some(lumen_core::Section::Drop), "its own part, whatever is playing");
        assert_eq!(part_of("Drop zone"), None, "an effect file's name");
    }

    /// The track row shows the name large and the time beside it; a track
    /// rekordbox shows but Kickline has not heard has no time, and a title
    /// with a dot or a colon in it is not cut.
    #[test]
    fn the_track_and_its_time_come_apart() {
        assert_eq!(names::track_and_time("Now playing: Ran-D - Zombie  ·  2:41"), ("Ran-D - Zombie".to_string(), "2:41".to_string()));
        assert_eq!(names::track_and_time("Now playing: Ran-D - Zombie"), ("Ran-D - Zombie".to_string(), String::new()));
        assert_eq!(names::track_and_time("rekordbox shows TNT - 2005: not heard yet"), ("rekordbox shows TNT - 2005: not heard yet".to_string(), String::new()));
        assert_eq!(names::track_and_time("Now playing: A  ·  B (Mix)  ·  0:07"), ("A  ·  B (Mix)".to_string(), "0:07".to_string()));
    }

    /// At 800 pixels tall the open scenes left the stage a thumbnail. The
    /// scenes get two lines of tiles where there is room, one where there is
    /// not, and the stage always keeps the larger part of a small window.
    #[test]
    fn the_open_scenes_leave_a_stage_you_can_read() {
        for room in [300.0, 420.0, 500.0, 620.0, 900.0] {
            let tray = tray_height(room);
            assert!(room - tray >= (room * 0.4).max(150.0).min(room), "{room}: {tray}");
            assert!(tray >= perform::scenes_height(1) - 1.0 || room < 340.0, "{room}: {tray}");
        }
        assert!(tray_height(520.0) >= perform::scenes_height(2), "two lines in the usual window");
    }

    /// With Auto off the grid takes what its layers need and the scenes the
    /// rest, but never less than one line of tiles; a long list of layers scrolls.
    #[test]
    fn the_grid_and_the_scenes_share_the_height() {
        let one = perform::scenes_height(1) + PAD * 2.0;
        assert_eq!(scenes_share(460.0, 300.0), 460.0 - 300.0 - GAP);
        assert_eq!(scenes_share(460.0, 900.0), one);
        assert!(scenes_share(460.0, 120.0) > 300.0);
        assert!(scenes_share(100.0, 300.0) <= 100.0);
    }

    /// From the review: "The largest line after DROP reads 'The other way
    /// round in 13 bars'. The look's name is small. The page has no colours, no
    /// large Blackout." For a wide rig and a tall one, in the smallest window too.
    #[test]
    fn performance_mode_leads_with_the_look_and_has_colours_and_blackout() {
        for show in [crate::example_stages::dragon_show(), crate::example_stages::face_show()] {
            for size in [None, Some(Vec2::new(1280.0, 800.0)), Some(Vec2::new(1920.0, 1080.0))] {
                let mut k = Kickline::with(show.clone());
                k.glass.size = size.unwrap_or(k.glass.size);
                k.app.nav.mode = Mode::Perform;
                k.click("Blackout");
                assert!(k.engine().hand.blackout(), "{size:?}");
                k.click("Blackout");
                assert!(!k.engine().hand.blackout());
                let whole = k.glass.rect();
                // (Notes come and go over the foot, and other tests bring some on.)
                let words: Vec<_> = k.words().into_iter().filter(|w| !w.0.contains("can't save") && !w.0.contains("back to what they were")).collect();
                for word in ["Hold", "Skip", "Hold to build"] {
                    let at = words.iter().find(|w| w.0 == word).unwrap_or_else(|| panic!("{size:?}: no {word}")).1;
                    assert!(whole.contains_rect(at), "{size:?}: {word}");
                }
                // No line of words on another.
                for (i, a) in words.iter().enumerate() {
                    for b in &words[..i] {
                        let both = a.1.shrink(3.0).intersect(b.1.shrink(3.0));
                        assert!(!both.is_positive() || a.0.trim().is_empty() || b.0.trim().is_empty(), "{size:?}: \"{}\" on \"{}\"", a.0, b.0);
                    }
                }
            }
        }
    }

    /// "At 1280 × 800 the third row of clips is cut off."
    #[test]
    fn three_layers_are_whole_with_auto_off() {
        let mut k = Kickline::with(crate::example_stages::dragon_show());
        k.glass.size = Vec2::new(1280.0 + if crate::chrome::own() { crate::chrome::BUTTONS_W } else { 0.0 }, 800.0);
        k.engine().set_auto(false);
        k.click("Groove sweep");
        for name in ["Beat pulse", "Left / right", "Palette"] {
            assert!(k.words().iter().filter(|w| w.0.starts_with(&name[..6])).count() > 0, "{name}");
        }
    }

    /// Ten minutes before doors: everything but the music is as it should be, and that is ready.
    #[test]
    fn ready_says_what_is_missing_and_no_music_yet_is_not() {
        let p = crate::example_stages::dragon_show();
        let mut e = crate::engine::Engine::new(p.composition, p.output);
        let bad = |e: &crate::engine::Engine, shared| ready_lines(e, shared).into_iter().filter(|l| !l.0).map(|l| l.1).collect::<Vec<_>>();
        e.set_auto(true);
        assert_eq!(bad(&e, false).len(), 2, "DMX, and a music source: {:?}", bad(&e, false));
        e.start_demo_audio();
        e.hand.send(true);
        assert_eq!(bad(&e, false), Vec::<String>::new());
        assert!(!e.comp.sections.listening(), "and there is no music yet");
        assert!(bad(&e, true)[0].contains("share an address"));
        e.set_auto(false);
        e.comp.layers.iter_mut().for_each(|l| l.active = None);
        assert!(bad(&e, false)[0].contains("Auto is off"));
        e.output.fixtures.clear();
        assert!(bad(&e, false)[0].contains("No lights yet"));
    }
}
