//! Setup › Moving heads: where each head points, the positions the moves use,
//! and the limits. Also the moves themselves, the second half of the Looks page, and the
//! "Heads" line in Auto's column on Live. (The mock-ups of 28 December 2026.)

use crate::engine::Engine;
use crate::heads::{put_examples, Aiming};
use crate::widgets::{choice, paint_often};
use crate::places::{Nav, Page};
use crate::{stage, theme, util, Mode};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use lumen_core::heads::{across, say, set_say, usual_aim, Aim, Eyes, Move, MoveSay, Playing, Strobes, OUT_MOST, POSITIONS, SIDE_MOST, SPEEDS};
use lumen_core::playbook::Often;
use lumen_core::Section;
use lumen_fixtures::FixtureType;

pub struct State {
    /// The head picked, by its place in the row.
    head: usize,
    mirror: bool,
    /// Where each points on the page, by its place in the row.
    aims: Vec<Aim>,
    /// The position they are at, until one is moved.
    at: Option<usize>,
    /// Something was aimed: the real ones follow the page.
    aiming: bool,
    only: bool,
    /// When the slow test began (the window's time).
    test: Option<f64>,
    area_open: bool,
    renaming: Option<(usize, String)>,
    /// The Looks page shows the moves.
    pub moves_open: bool,
    part: Option<Section>,
    picked: Move,
    /// Kinds of head whose wheels were looked for in the library.
    looked_up: Vec<String>,
}

impl Default for State {
    fn default() -> Self {
        State { head: 0, mirror: true, aims: Vec::new(), at: Some(0), aiming: false, only: false, test: None, area_open: false, renaming: None, moves_open: false, part: None, picked: Move::FanOut, looked_up: Vec::new() }
    }
}

/// How long the slow test takes (seconds).
const TEST_S: f64 = 16.0;
const NOT_TRIED: &str = "Not tried on a real light yet";
/// The part of a song a move can be for. (In a pause they stay as they are.)
const PARTS: [Section; 4] = [Section::Groove, Section::Melodic, Section::BuildUp, Section::Drop];

/// The heads go back to the show once the page is left.
pub fn watch_page(engine: &mut Engine, page: &mut State, nav: &mut Nav) {
    if nav.mode != Mode::Setup || nav.page != Page::Heads {
        (page.aiming, page.test, page.only) = (false, None, false);
        engine.heads.aiming = None;
    }
}

fn bold(words: &str, size: f32) -> RichText {
    RichText::new(words).font(theme::bold(size))
}

fn not_tried(ui: &mut egui::Ui) {
    let t = theme::current();
    let frame = egui::Frame::new().fill(theme::mix(t.bg, t.warn, 0.13)).stroke(Stroke::new(1.0, theme::mix(t.bg, t.warn, 0.4))).corner_radius(t.radius).inner_margin(egui::Margin::symmetric(9, 4));
    frame.show(ui, |ui| ui.label(RichText::new(NOT_TRIED).size(t.text_size - 1.5).color(t.warn))).response.on_hover_text("Kickline's moving heads were made without one to try them on. Check the first real one here, with nobody in front of it.");
}

/// A card as wide as its room, or `wide`.
fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let t = theme::current();
    egui::Frame::new().fill(t.panel).stroke(theme::edge()).corner_radius(t.radius + 2).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    }).inner
}

fn wide_button(ui: &mut egui::Ui, wide: f32, word: &str, lit: bool) -> egui::Response {
    let t = theme::current();
    let b = egui::Button::new(RichText::new(word).color(if lit { t.on_accent } else { t.text })).fill(if lit { t.accent } else { t.raised }).min_size(Vec2::new(wide, 30.0));
    ui.add(b)
}

/// Setup › Moving heads.
pub fn page(engine: &mut Engine, fe: &mut crate::fixture_editor::State, page: &mut State, backdrop: &crate::backdrop::State, nav: &mut Nav, ui: &mut egui::Ui) {
    let t = theme::current();
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.label(bold("Moving heads", t.text_size + 6.0));
        ui.label(RichText::new("Drag the dot to aim. Moves stay inside what you allow here.").color(t.weak));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), not_tried);
    });
    ui.add_space(8.0);
    let heads = engine.output.moving_heads();
    if heads.is_empty() {
        none_yet(engine, nav, ui);
        return;
    }
    let mut s = std::mem::take(page);
    // (Those added before wheels were read. Once each: opening the library takes a moment.)
    for t in engine.output.types.iter_mut().filter(|t| t.moves() && t.source.is_some() && t.slots.iter().flatten().all(|s| s.places.is_none())) {
        if !s.looked_up.contains(&t.name) {
            s.looked_up.push(t.name.clone());
            fe.library().fill_in(t);
        }
    }
    let n = heads.len();
    s.head = s.head.min(n - 1);
    if s.aims.len() != n {
        (s.at, s.aims) = (Some(0), go_to(engine, &heads, 0));
    }
    let now = ui.input(|i| i.time);
    if let Some(since) = s.test {
        let k = ((now - since) / TEST_S) as f32;
        if k >= 1.0 {
            s.test = None;
            s.aims = go_to(engine, &heads, s.at.unwrap_or(0));
        } else {
            let turn = k * std::f32::consts::TAU;
            let a = Aim::new(40.0 * turn.sin(), 24.0 - 22.0 * (2.0 * turn).cos());
            s.aims.iter_mut().for_each(|x| *x = a);
        }
    }
    let gap = 12.0;
    let (left, right) = (206.0, 246.0);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let (room, high) = (ui.available_width(), (ui.available_height() - 14.0).max(540.0));
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let down = egui::Layout::top_down(egui::Align::Min);
            ui.allocate_ui_with_layout(Vec2::new(left, high), down, |ui| {
                ui.set_width(left);
                ui.spacing_mut().item_spacing.y = 6.0;
                the_heads(engine, ui, &mut s, &heads);
            });
            let middle = (room - left - right - 2.0 * gap - 4.0).max(380.0);
            ui.allocate_ui_with_layout(Vec2::new(middle, high), down, |ui| {
                ui.set_width(middle);
                stage_and_pad(engine, backdrop, ui, &mut s, &heads, Vec2::new(middle, high));
            });
            ui.allocate_ui_with_layout(Vec2::new(right, high), down, |ui| {
                ui.set_width(right);
                ui.spacing_mut().item_spacing.y = 6.0;
                positions_and_limits(engine, ui, &mut s, &heads, now);
            });
        });
    });
    engine.heads.aiming = s.aiming.then(|| {
        let mut aims = vec![None; engine.output.fixtures.len()];
        heads.iter().zip(&s.aims).for_each(|(&fi, a)| aims[fi] = Some(*a));
        Aiming { aims, only: s.only.then(|| heads[s.head]) }
    });
    *page = s;
}

fn none_yet(engine: &mut Engine, nav: &mut Nav, ui: &mut egui::Ui) {
    let t = theme::current();
    ui.label("There are no moving heads on this stage yet.");
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button("Find yours in the Fixture library ›").clicked() {
            nav.setup(Page::Library);
        }
        if ui.button("Put four example heads on the stage").on_hover_text("To see the moves without a real one. They send nothing. Undo, or a button here, takes them off again.").clicked() {
            put_examples(&mut engine.output);
        }
    });
    ui.add_space(6.0);
    ui.label(RichText::new("The examples are only for the preview: they send nothing to your lights.").color(t.weak));
}

/// Where position `k` points them all.
fn go_to(engine: &Engine, heads: &[usize], k: usize) -> Vec<Aim> {
    heads.iter().enumerate().map(|(i, &fi)| engine.output.fixtures[fi].head.aim(k, across(i, heads.len()))).collect()
}

/// The other one of a head's pair; itself in the middle of an odd row.
fn other(i: usize, n: usize) -> usize {
    n - 1 - i
}

/// "Far left", "Left", "Middle": where in the row it is.
fn side_of(i: usize, n: usize) -> &'static str {
    let x = across(i, n);
    match x {
        _ if x.abs() < 0.01 => "Middle",
        _ if n < 4 => if x < 0.0 { "Left" } else { "Right" },
        _ if x < -0.7 => "Far left",
        _ if x > 0.7 => "Far right",
        _ if x < 0.0 => "Left",
        _ => "Right",
    }
}

fn the_heads(engine: &mut Engine, ui: &mut egui::Ui, s: &mut State, heads: &[usize]) {
    let t = theme::current();
    let n = heads.len();
    card(ui, |ui| {
        ui.label(bold("Heads", t.text_size));
        egui::ScrollArea::vertical().id_salt("heads").max_height(176.0).show(ui, |ui| {
            for (i, &fi) in heads.iter().enumerate() {
                let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
                let (on, pair) = (i == s.head, s.mirror && i == other(s.head, n));
                let fill = if on { t.accent } else if pair { theme::mix(t.panel, t.accent, 0.14) } else if r.hovered() { t.hover } else { t.raised };
                ui.painter().rect_filled(rect, t.radius, fill);
                ui.painter().rect_stroke(rect, t.radius, if on || pair { Stroke::new(1.0, t.accent) } else { theme::edge() }, StrokeKind::Inside);
                let ink = if on { t.on_accent } else { t.text };
                let name = &engine.output.fixtures[fi].name;
                let side = ui.painter().text(rect.right_center() - Vec2::new(10.0, 0.0), Align2::RIGHT_CENTER, side_of(i, n), FontId::proportional(t.text_size - 1.5), ink);
                ui.painter().with_clip_rect(rect.with_max_x(side.left() - 6.0)).text(rect.left_center() + Vec2::new(11.0, 0.0), Align2::LEFT_CENTER, name, theme::bold(t.text_size), ink);
                r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name));
                if r.clicked() {
                    s.head = i;
                }
            }
        });
        util::tick_box(ui, &mut s.mirror, "Mirrored pairs").on_hover_text("Aiming one aims the one opposite it the other way");
    });
    let me = heads[s.head];
    card(ui, |ui| {
        ui.label(bold("How it is put up", t.text_size));
        let floor = engine.output.fixtures[me].head.floor;
        if let Some(f) = choice(ui, floor, &[(false, "Hung", "Its base is up, on a truss or a bar"), (true, "On the floor", "Its base stands on the floor or a stand")], t.text_size - 1.5) {
            engine.output.fixtures[me].head.floor = f;
            if s.mirror {
                engine.output.fixtures[heads[other(s.head, n)]].head.floor = f;
            }
        }
        if !engine.output.types.get(engine.output.fixtures[me].type_id).is_some_and(|t| t.goes_dark()) {
            ui.label(RichText::new("Kickline can't make this one dark, so it takes no part in the moves: it stays at the first position. It stays lit while you aim it.").size(t.text_size - 1.5).color(t.warn));
        }
        ui.label(RichText::new("If the real one turns the wrong way:").size(t.text_size - 1.5).color(t.weak));
        ui.horizontal(|ui| {
            let h = &mut engine.output.fixtures[me].head;
            let w = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
            if wide_button(ui, w, "Flip pan", h.flip_pan).on_hover_text("For this head only").clicked() {
                h.flip_pan = !h.flip_pan;
            }
            if wide_button(ui, w, "Flip tilt", h.flip_tilt).on_hover_text("For this head only").clicked() {
                h.flip_tilt = !h.flip_tilt;
            }
        });
    });
    if let Some(ty) = engine.output.types.get_mut(engine.output.fixtures[me].type_id) {
        what_it_can_do(ui, ty);
    }
    ui.label(RichText::new("Add more in Output, like any other light.").size(t.text_size - 1.5).color(t.weak));
    if crate::heads::has_examples(&engine.output) && ui.button("Remove the examples").clicked() {
        crate::heads::remove_examples(&mut engine.output);
    }
}

/// The colours on its wheel, its gobos (with those Auto may use lit) and its strobe, as its fixture file has them.
fn what_it_can_do(ui: &mut egui::Ui, ty: &mut FixtureType) {
    let t = theme::current();
    let (wheel, gobos) = (ty.wheel(), ty.gobos().into_iter().map(str::to_string).collect::<Vec<_>>());
    if wheel.is_empty() && gobos.is_empty() && !ty.strobes() {
        return;
    }
    let small = |w: &str| RichText::new(w).size(t.text_size - 1.5).color(t.weak);
    card(ui, |ui| {
        ui.label(bold("What it can do", t.text_size));
        if !wheel.is_empty() {
            ui.label(small("Colours on its wheel"));
            let r = ui.horizontal_wrapped(|ui| {
                (ui.spacing_mut().item_spacing, ui.spacing_mut().interact_size.y) = (Vec2::splat(4.0), 16.0);
                for c in &wheel {
                    let (dot, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 8.0, Color32::from_rgb(c[0], c[1], c[2]));
                }
            });
            r.response.on_hover_text("It can't mix colours: it shows the one of these that is nearest to the look's");
        }
        if !gobos.is_empty() {
            ui.label(small("Gobos Auto may use"));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                ui.spacing_mut().button_padding = Vec2::ZERO;
                for (i, name) in gobos.iter().enumerate() {
                    let on = !ty.gobos_off.contains(&(i as u8));
                    let word = RichText::new(format!("{}", i + 1)).font(theme::bold(t.text_size - 2.0)).color(if on { t.on_accent } else { t.weak });
                    let b = egui::Button::new(word).fill(if on { t.accent } else { t.raised }).min_size(Vec2::splat(26.0));
                    let says = format!("{name}. Click to {}. It goes for every head of this kind.", if on { "leave it out" } else { "use it" });
                    if ui.add(b).on_hover_text(says).clicked() {
                        ty.gobos_off.retain(|g| *g != i as u8);
                        if on {
                            ty.gobos_off.push(i as u8);
                        }
                    }
                }
            });
        }
        ui.horizontal(|ui| {
            ui.label(small("Strobe"));
            let (word, tip) = if ty.strobes() { ("Its own", "Kickline uses its shutter") } else { ("With its light", "Its file says nothing of a strobe: Kickline switches its light on and off") };
            ui.label(RichText::new(word).font(theme::bold(t.text_size - 1.5))).on_hover_text(tip);
        });
    });
}

/// Aim head `i`, and the other of its pair with it.
fn aim(engine: &Engine, s: &mut State, i: usize, to: Aim) {
    let rig = &engine.output.heads;
    let to = to.within_reach();
    let to = if rig.keep_out { rig.eyes.clear(to) } else { to };
    let n = s.aims.len();
    s.aims[i] = to;
    if s.mirror && other(i, n) != i {
        s.aims[other(i, n)] = Aim { side: -to.side, ..to };
    }
    (s.at, s.aiming, s.test) = (None, true, None);
}

fn stage_and_pad(engine: &mut Engine, backdrop: &crate::backdrop::State, ui: &mut egui::Ui, s: &mut State, heads: &[usize], room: Vec2) {
    let t = theme::current();
    let n = heads.len();
    let top_h = (room.y * 0.54).min(room.x * 0.62).max(240.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(room.x, top_h), Sense::hover());
    theme::card(ui.painter(), rect, t.radius + 2);
    let head = Pos2::new(rect.left() + 12.0, rect.top() + 18.0);
    ui.painter().text(head, Align2::LEFT_CENTER, "Your stage from the front", theme::bold(t.text_size), t.text);
    let place = match s.at {
        _ if s.test.is_some() => "Slow test".to_string(),
        Some(k) => format!("At: {}", engine.output.heads.positions.get(k).map_or("", |p| p)),
        None => "Not a saved position".to_string(),
    };
    ui.painter().text(Pos2::new(rect.right() - 12.0, head.y), Align2::RIGHT_CENTER, place, FontId::proportional(t.text_size), t.weak);
    let pic = Rect::from_min_max(rect.min + Vec2::new(1.0, 36.0), rect.max - Vec2::splat(1.0));
    stage_with(engine, backdrop, ui, pic, heads, &s.aims, &|i| if i == s.head { 1.0 } else if s.mirror && i == other(s.head, n) { 0.95 } else { 0.5 }, Some(s.head), false);

    ui.add_space(12.0);
    let low = Vec2::new(room.x, (room.y - top_h - 12.0).max(200.0));
    let (rect, _) = ui.allocate_exact_size(low, Sense::hover());
    theme::card(ui.painter(), rect, t.radius + 2);
    let inner = rect.shrink(12.0);
    let pad_w = (inner.width() - 172.0).min(inner.height() * 1.62);
    let pad = Rect::from_center_size(Pos2::new(inner.left() + pad_w / 2.0, inner.center().y), Vec2::new(pad_w, pad_w / 1.62));
    let floor = engine.output.fixtures[heads[s.head]].head.floor;
    the_pad(engine, ui, s, heads, pad, floor);
    let beside = Rect::from_min_max(Pos2::new(pad.right() + 16.0, inner.top()), inner.max);
    ui.scope_builder(egui::UiBuilder::new().max_rect(beside).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
        ui.add_space((beside.height() - 164.0).max(0.0) / 2.0);
        let pair = other(s.head, n);
        let name = &engine.output.fixtures[heads[s.head]].name;
        ui.add(egui::Label::new(bold(&if s.mirror && pair != s.head { format!("{name} and {}", engine.output.fixtures[heads[pair]].name) } else { name.clone() }, t.text_size)).truncate());
        let a = s.aims[s.head];
        let side = a.side.round();
        let words = if side == 0.0 { "Middle".into() } else { format!("{}° {}", side.abs(), if side < 0.0 { "left" } else { "right" }) };
        if let Some(by) = stepper(ui, "Pan", &words) {
            aim(engine, s, s.head, Aim { side: (a.side + by).round(), ..a });
        }
        if let Some(by) = stepper(ui, "Tilt", &format!("{}° {}", a.out.round(), if floor { "over" } else { "up" })) {
            aim(engine, s, s.head, over_the_eyes(a, by, engine.output.heads.keep_out.then_some(engine.output.heads.eyes)));
        }
    });
}

/// One step of tilt: at the edge of the eyes' area, to its other side.
fn over_the_eyes(a: Aim, by: f32, eyes: Option<Eyes>) -> Aim {
    let to = Aim { out: (a.out + by).round(), ..a };
    let Some(e) = eyes else { return to };
    let clear = e.clear(to);
    if (clear.out - a.out) * by > 0.0 || clear == to {
        return clear;
    }
    (1..=OUT_MOST as i32).map(|k| Aim { out: a.out + by.signum() * k as f32, ..a }).find(|x| (0.0..=OUT_MOST).contains(&x.out) && k_clear(&e, *x) && (x.out - a.out).abs() > 3.0).unwrap_or(a)
}

fn k_clear(e: &Eyes, a: Aim) -> bool {
    e.clear(a) == a
}

/// ‹ value ›, under its name. Returns the step (degrees).
fn stepper(ui: &mut egui::Ui, name: &str, value: &str) -> Option<f32> {
    let t = theme::current();
    ui.add_space(8.0);
    ui.label(RichText::new(name).size(t.text_size - 1.5).color(t.weak));
    arrows(ui, value).map(|up| if up { 2.0 } else { -2.0 })
}

/// ‹ value › across the room there is. True: the right one was pressed.
fn arrows(ui: &mut egui::Ui, value: &str) -> Option<bool> {
    let t = theme::current();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::hover());
    let mut by = None;
    for (up, sign) in [(false, "‹"), (true, "›")] {
        let x = if up { rect.right() - 30.0 } else { rect.left() };
        let r = ui.put(Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::splat(30.0)), egui::Button::new(sign).min_size(Vec2::splat(30.0)));
        // (Held down it goes on.)
        if r.clicked() || r.is_pointer_button_down_on() && ui.input(|i| i.pointer.press_start_time().is_some_and(|s| i.time - s > 0.4)) {
            by = Some(up);
        }
    }
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, value, theme::bold(t.text_size), t.text);
    by
}

/// The stage, dim, with the beams these aims make. `share`: how strong each is.
#[allow(clippy::too_many_arguments)]
fn stage_with(engine: &Engine, backdrop: &crate::backdrop::State, ui: &mut egui::Ui, pic: Rect, heads: &[usize], aims: &[Aim], share: &dyn Fn(usize) -> f32, picked: Option<usize>, gobos: bool) {
    let t = theme::current();
    let dim: Vec<Vec<[u8; 3]>> = engine.output.fixtures.iter().map(|f| vec![[58, 44, 78]; engine.output.types.get(f.type_id).map_or(0, |t| if t.moves() { 0 } else { t.pixel_count() })]).collect();
    let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(pic).layout(egui::Layout::centered_and_justified(egui::Direction::TopDown)));
    inside.set_clip_rect(pic);
    let whole = stage::paint_dim(&mut inside, engine, backdrop, &dim, pic.size(), if picked.is_some() { 0.3 } else { 0.0 });
    let p = ui.painter_at(pic);
    let pal = engine.comp.palettes.current(engine.comp.beat);
    for (i, (&fi, a)) in heads.iter().zip(aims).enumerate() {
        let fx = &engine.output.fixtures[fi];
        let at = util::to_screen(whole, fx.x, fx.y);
        stage::beam(&p, at, a.direction(), fx.head.floor, whole.height() * 0.95, colour(&pal, i, heads.len()), 0.8 * share(i), gobos);
        stage::lamp_body(&p, at, whole.height() / 380.0, picked == Some(i));
        if picked.is_some() {
            let up = if fx.head.floor { 15.0 } else { -13.0 };
            p.text(at + Vec2::new(0.0, up), Align2::CENTER_CENTER, format!("{}", i + 1), theme::bold(t.text_size - 3.0), if share(i) > 0.9 { t.accent } else { t.weak });
        }
    }
}

/// A head's colour of the palette, bright. (As `heads::Heads::step` has it.)
fn colour(pal: &[[f32; 3]; 4], i: usize, n: usize) -> [u8; 3] {
    let c = pal[1 + i.min(n - 1 - i) % 2];
    let most = c.iter().copied().fold(0.01, f32::max);
    c.map(|v| (v / most * 255.0) as u8)
}

/// Left and right is pan, up and down is tilt, as the beam goes.
fn the_pad(engine: &mut Engine, ui: &mut egui::Ui, s: &mut State, heads: &[usize], pad: Rect, floor: bool) {
    let t = theme::current();
    let r = ui.interact(pad, ui.scope_id().with("aim"), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::Crosshair);
    let to_pad = |a: Aim| {
        let up = a.out / OUT_MOST;
        Pos2::new(pad.center().x + a.side / SIDE_MOST * pad.width() / 2.0, if floor { pad.top() + up * pad.height() } else { pad.bottom() - up * pad.height() })
    };
    let from_pad = |p: Pos2| {
        let up = if floor { p.y - pad.top() } else { pad.bottom() - p.y };
        Aim::new((p.x - pad.center().x) / (pad.width() / 2.0) * SIDE_MOST, up / pad.height() * OUT_MOST)
    };
    if let Some(p) = r.interact_pointer_pos().filter(|_| r.dragged() || r.clicked()) {
        aim(engine, s, s.head, from_pad(p));
    }
    let p = ui.painter_at(pad);
    p.rect_filled(pad, t.radius, t.bg);
    let line = Stroke::new(1.0, t.raised);
    p.vline(pad.center().x, pad.y_range(), line);
    for out in [45.0, 90.0] {
        p.hline(pad.x_range(), to_pad(Aim::new(0.0, out)).y, line);
    }
    if engine.output.heads.keep_out {
        let e = engine.output.heads.eyes;
        stripes(&p, pad, t.err, &|q| e.meet(from_pad(q).direction(), 0.0));
        let mid = to_pad(Aim::new(0.0, (e.from + e.to) / 2.0));
        let g = p.layout_no_wrap("Kept out: people's eyes".into(), FontId::proportional(t.text_size - 1.5), theme::mix(t.err, Color32::WHITE, 0.5));
        if to_pad(Aim::new(0.0, e.from)).y.max(to_pad(Aim::new(0.0, e.to)).y) - to_pad(Aim::new(0.0, e.from)).y.min(to_pad(Aim::new(0.0, e.to)).y) > 26.0 {
            let b = Rect::from_center_size(mid, g.size() + Vec2::new(12.0, 4.0));
            p.rect_filled(b, 4.0, t.bg);
            p.galley(b.min + Vec2::new(6.0, 2.0), g, t.text);
        }
    }
    let small = FontId::proportional(t.text_size - 2.0);
    let (top, bottom) = if floor { ("Straight up", "Down") } else { ("Up", "Straight down") };
    p.text(pad.left_top() + Vec2::new(8.0, 6.0), Align2::LEFT_TOP, top, small.clone(), t.weak);
    p.text(pad.left_bottom() + Vec2::new(8.0, -6.0), Align2::LEFT_BOTTOM, bottom, small, t.weak);
    for k in 0..engine.output.heads.positions.len() {
        let a = engine.output.fixtures[heads[s.head]].head.aim(k, across(s.head, heads.len()));
        p.circle_stroke(to_pad(a), 4.0, Stroke::new(1.5, t.weak));
    }
    let dot = to_pad(s.aims[s.head]);
    let dot = Pos2::new(dot.x.clamp(pad.left() + 9.0, pad.right() - 9.0), dot.y.clamp(pad.top() + 9.0, pad.bottom() - 9.0));
    p.circle(dot, 9.0, t.accent, Stroke::new(2.0, t.on_accent));
    p.rect_stroke(pad, t.radius, theme::edge(), StrokeKind::Inside);
}

/// Slanted stripes wherever `inside` says so.
fn stripes(p: &egui::Painter, rect: Rect, ink: Color32, inside: &dyn Fn(Pos2) -> bool) {
    const STEP: f32 = 4.0;
    let ink = ink.gamma_multiply(0.42);
    let mut m = egui::Mesh::default();
    let mut y = rect.top();
    while y < rect.bottom() {
        let mut x = rect.left();
        while x < rect.right() {
            // (Runs of a row that are both in a stripe and in the area, as one piece each.)
            let slant = |x: f32| (x + y).rem_euclid(12.0) < 5.5;
            let from = x;
            while x < rect.right() && slant(x) && inside(Pos2::new(x, y + STEP / 2.0)) {
                x += 1.0;
            }
            if x > from {
                let k = m.vertices.len() as u32;
                for (dx, dy) in [(from, 0.0), (x, 0.0), (x - STEP, STEP), (from - STEP, STEP)] {
                    m.colored_vertex(Pos2::new(dx, y + dy), ink);
                }
                m.add_triangle(k, k + 1, k + 2);
                m.add_triangle(k, k + 2, k + 3);
            }
            x += 1.0;
        }
        y += STEP;
    }
    p.add(m);
}

fn positions_and_limits(engine: &mut Engine, ui: &mut egui::Ui, s: &mut State, heads: &[usize], now: f64) {
    let t = theme::current();
    let small = |w: &str| RichText::new(w).size(t.text_size - 1.5).color(t.weak);
    card(ui, |ui| {
        ui.label(bold("Positions", t.text_size));
        ui.label(small("What Hold still, Gather and Snap use. Aim the heads, then press Set."));
        let mut remove = None;
        for k in 0..engine.output.heads.positions.len() {
            let name = engine.output.heads.positions[k].clone();
            if let Some((_, text)) = s.renaming.as_mut().filter(|r| r.0 == k) {
                let r = ui.add_sized([ui.available_width(), 30.0], egui::TextEdit::singleline(text).char_limit(24));
                r.request_focus();
                if r.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    if !text.trim().is_empty() {
                        engine.output.heads.positions[k] = text.trim().to_string();
                    }
                    s.renaming = None;
                }
                continue;
            }
            ui.horizontal(|ui| {
                let set_w = 48.0;
                let w = ui.available_width() - set_w - ui.spacing().item_spacing.x;
                let on = s.at == Some(k);
                let b = egui::Button::new(bold(&name, t.text_size).color(if on { t.on_accent } else { t.text })).right_text("").fill(if on { t.accent } else { t.raised }).min_size(Vec2::new(w, 30.0));
                let r = ui.add(b).on_hover_text("Point them there. Right-click to rename it.");
                if r.clicked() {
                    s.aims = go_to(engine, heads, k);
                    (s.at, s.aiming, s.test) = (Some(k), true, None);
                }
                r.context_menu(|ui| {
                    if ui.button("Rename").clicked() {
                        s.renaming = Some((k, name.clone()));
                        ui.close();
                    }
                    if k >= POSITIONS.len() && ui.button("Remove").clicked() {
                        remove = Some(k);
                        ui.close();
                    }
                });
                if wide_button(ui, set_w, "Set", false).on_hover_text(format!("\"{name}\" is where they point now")).clicked() {
                    for (&fi, a) in heads.iter().zip(&s.aims) {
                        engine.output.fixtures[fi].head.set_aim(k, *a);
                    }
                    s.at = Some(k);
                }
            });
        }
        if let Some(k) = remove {
            engine.output.heads.positions.remove(k);
            for fx in &mut engine.output.fixtures {
                if k < fx.head.aims.len() {
                    fx.head.aims.remove(k);
                }
            }
            s.at = None;
        }
        if engine.output.heads.positions.len() < 8 && ui.button("+ Position").on_hover_text("A new one, where they point now").clicked() {
            let k = engine.output.heads.positions.len();
            engine.output.heads.positions.push(format!("Position {}", k + 1));
            for (&fi, a) in heads.iter().zip(&s.aims) {
                engine.output.fixtures[fi].head.set_aim(k, *a);
            }
            s.at = Some(k);
        }
    });
    card(ui, |ui| {
        ui.label(bold("Limits", t.text_size));
        util::tick_box(ui, &mut engine.output.heads.keep_out, "Keep out of people's eyes");
        ui.label(small("A move that crosses the stripes goes dark until it's past them."));
        if ui.add(egui::Button::new("Change the area").selected(s.area_open)).clicked() {
            s.area_open = !s.area_open;
        }
        if s.area_open {
            let e = &mut engine.output.heads.eyes;
            ui.horizontal(|ui| {
                ui.label(small("From"));
                ui.add(egui::DragValue::new(&mut e.from).range(10.0..=e.to - 10.0).suffix("°").max_decimals(0));
                ui.label(small("to"));
                ui.add(egui::DragValue::new(&mut e.to).range(e.from + 10.0..=OUT_MOST).suffix("°").max_decimals(0));
            });
            if ui.button("As it was").clicked() {
                *e = Eyes::default();
            }
        }
        ui.horizontal(|ui| {
            let fastest = &mut engine.output.heads.fastest;
            ui.label(RichText::new("Fastest").size(t.text_size - 1.0));
            ui.spacing_mut().slider_width = (ui.available_width() - 50.0).max(60.0);
            ui.add(egui::Slider::new(fastest, 0.1..=1.0).show_value(false)).on_hover_text("How fast the motors may turn. 100% is about as fast as most heads can.");
            ui.label(bold(&format!("{:.0}%", *fastest * 100.0), t.text_size - 1.0));
        });
    });
    card(ui, |ui| {
        ui.label(bold("Check on the lights", t.text_size));
        ui.horizontal(|ui| {
            ui.spacing_mut().button_padding.x = 3.0;
            ui.spacing_mut().item_spacing.x = 6.0;
            let w = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
            if wide_button(ui, w, "This head only", s.only).on_hover_text("The others go dark, to see which one it is").clicked() {
                s.only = !s.only;
                s.aiming = true;
            }
            if wide_button(ui, w, if s.test.is_some() { "Stop" } else { "Slow test" }, s.test.is_some()).on_hover_text("All of them slowly round together, the same way: one that goes another way needs a flip").clicked() {
                s.test = if s.test.is_some() { None } else { Some(now) };
                s.aiming = true;
                if s.test.is_none() {
                    s.aims = go_to(engine, heads, s.at.unwrap_or(0));
                }
            }
        });
        let says = match (s.aiming, engine.hand.sending()) {
            (true, true) => "White, and following this page until you leave it.",
            (true, false) => "DMX is off: nothing moves but the picture.",
            _ => "They play the show until you aim one.",
        };
        ui.label(small(says));
    });
}

/// "Heads  Fan out", in Auto's column: only with heads on the stage (false: there are none).
pub fn live_row(engine: &mut Engine, ui: &mut egui::Ui) -> bool {
    if !engine.heads.any() {
        return false;
    }
    let t = theme::current();
    ui.horizontal(|ui| {
        ui.label(bold("Heads", t.text_size - 1.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let now = engine.heads.playing();
            util::drop_menu(ui, now.name(), t.text_size - 1.0, Vec2::new(0.0, 24.0), |ui| {
                ui.set_width(250.0);
                for m in Move::ALL {
                    let part = say(&engine.comp.director.head_moves, m).parts.iter().map(|p| p.name()).collect::<Vec<_>>().join(", ");
                    let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
                    let on = m == now;
                    if on || r.hovered() {
                        ui.painter().rect_filled(rect, t.radius, if on { t.accent } else { t.hover });
                    }
                    let ink = if on { t.on_accent } else { t.text };
                    ui.painter().text(rect.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, m.name(), theme::bold(t.text_size), ink);
                    ui.painter().text(rect.right_center() - Vec2::new(10.0, 0.0), Align2::RIGHT_CENTER, part, FontId::proportional(t.text_size - 2.0), ink);
                    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, m.name()));
                    if r.clicked() {
                        play(engine, m);
                        ui.close();
                    }
                }
                ui.separator();
                let stays = if engine.comp.director.on { "Your pick stays until the next look. Then Auto chooses again." } else { "Auto is off: your pick stays." };
                ui.label(RichText::new(stays).size(t.text_size - 2.0).color(t.weak));
            })
            .on_hover_text("What the moving heads do now");
        });
    });
    true
}

fn play(engine: &mut Engine, m: Move) {
    engine.pressed("heads", m.name());
    let beat = engine.comp.beat;
    engine.heads.picker.by_hand(m, beat);
}

/// Looks | Moves for heads, beside the page's name.
pub fn halves(page: &mut State, ui: &mut egui::Ui) {
    let t = theme::current();
    ui.add_space(8.0);
    ui.allocate_ui_with_layout(Vec2::new(236.0, 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        let all = [(false, "Looks", "What the lights show"), (true, "Moves for heads", "What the moving heads do")];
        if let Some(to) = choice(ui, page.moves_open, &all, t.text_size - 1.0) {
            page.moves_open = to;
        }
    });
}

/// Rounds of a move for its picture: one that builds up starts again, after a moment at its end.
fn picture_rounds(m: Move, beat: f64, speed: usize) -> f64 {
    let rounds = Playing { what: m, since: 0.0 }.rounds(beat, 4.0, speed, None);
    if m.builds() { ((beat / (SPEEDS[speed.min(3)] * 4.0)).fract() * 1.25).min(1.0) } else { rounds }
}

/// The other half of the Looks page.
pub fn moves_page(engine: &mut Engine, page: &mut State, backdrop: &crate::backdrop::State, ui: &mut egui::Ui) {
    let t = theme::current();
    ui.horizontal(|ui| {
        ui.label(bold("Looks", t.text_size + 6.0));
        halves(page, ui);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), not_tried);
    });
    ui.label(RichText::new("Auto only plays what is on. Colours come from the look that's playing. Click a move to see it large.").color(t.weak));
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Part of the song").color(t.weak));
        if ui.selectable_label(page.part.is_none(), "Any").clicked() {
            page.part = None;
        }
        for p in PARTS {
            let n = Move::ALL.iter().filter(|m| { let s = say(&engine.comp.director.head_moves, **m); s.on && s.parts.contains(&p) }).count();
            let on = page.part == Some(p);
            let word = RichText::new(format!("{} ({n})", p.name()));
            if ui.selectable_label(on, if n == 0 && !on { word.color(t.warn) } else { word }).on_hover_text(if n == 0 { "Nothing is on for it: they hold still" } else { p.note() }).clicked() {
                page.part = Some(p);
            }
        }
    });
    ui.add_space(8.0);
    let gap = 12.0;
    let detail_w = 346.0;
    let high = ui.available_height();
    ui.horizontal_top(|ui| {
        let grid_w = (ui.available_width() - detail_w - 20.0).max(200.0);
        ui.allocate_ui_with_layout(Vec2::new(grid_w, high), egui::Layout::top_down(egui::Align::Min), |ui| {
            egui::ScrollArea::vertical().id_salt("moves").auto_shrink([false, false]).show(ui, |ui| {
                let room = ui.available_width() - 8.0;
                let n = ((room + gap) / (186.0 + gap)).floor().max(1.0);
                let w = (room - gap * (n - 1.0)) / n;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(gap);
                    for m in Move::ALL {
                        let s = say(&engine.comp.director.head_moves, m);
                        if page.part.is_none_or(|p| s.parts.contains(&p)) {
                            move_card(engine, page, ui, m, s, w);
                        }
                    }
                });
            });
        });
        ui.allocate_ui_with_layout(Vec2::new(detail_w, high), egui::Layout::top_down(egui::Align::Min), |ui| {
            egui::ScrollArea::vertical().id_salt("move").show(ui, |ui| move_detail(engine, page, backdrop, ui));
        });
    });
}

fn change(engine: &mut Engine, m: Move, s: MoveSay) {
    set_say(&mut engine.comp.director.head_moves, m, s);
}

fn move_card(engine: &mut Engine, page: &mut State, ui: &mut egui::Ui, m: Move, s: MoveSay, w: f32) {
    let t = theme::current();
    let pic_h = w * 0.47;
    let (rect, r) = ui.allocate_exact_size(Vec2::new(w, pic_h + 86.0), Sense::click());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let picked = page.picked == m;
    theme::card(ui.painter(), rect, t.radius + 2);
    if picked || r.hovered() {
        ui.painter().rect_stroke(rect, t.radius + 2, Stroke::new(if picked { 2.0 } else { 1.0 }, if picked { t.accent } else { t.weak }), StrokeKind::Inside);
    }
    let pic = Rect::from_min_size(rect.min + Vec2::splat(6.0), Vec2::new(w - 12.0, pic_h));
    let p = ui.painter_at(pic);
    p.rect_filled(pic, 4.0, Color32::BLACK);
    let pal = engine.comp.palettes.current(engine.comp.beat);
    let rounds = picture_rounds(m, engine.comp.beat, s.speed);
    for i in 0..4 {
        let x = across(i, 4);
        let positions: Vec<Aim> = (0..POSITIONS.len()).map(|k| usual_aim(k, x)).collect();
        let a = m.aim(rounds, x, s.size, &positions);
        let at = Pos2::new(pic.left() + pic.width() * (0.2 + 0.2 * i as f32), pic.top() + if m == Move::Snap { pic_h * 0.5 } else { 6.0 });
        stage::beam(&p, at, a.direction(), false, pic_h * 1.0, colour(&pal, i, 4), if s.on { 0.9 } else { 0.4 }, s.gobos);
        stage::lamp_body(&p, at, 0.5, false);
    }
    let left = rect.left() + 10.0;
    let p = ui.painter_at(rect);
    p.text(Pos2::new(left, pic.bottom() + 8.0), Align2::LEFT_TOP, m.name(), theme::bold(t.text_size), if s.on { t.text } else { t.weak });
    let (words, ink) = match s.parts.as_slice() {
        [] => ("No part picked".to_string(), t.warn),
        [one] => (one.name().to_string(), crate::theme::section_color(*one)),
        more => (more.iter().map(|p| p.name()).collect::<Vec<_>>().join(", "), t.weak),
    };
    p.text(Pos2::new(left, pic.bottom() + 28.0), Align2::LEFT_TOP, words, FontId::proportional(t.text_size - 2.0), ink);
    let sw = Rect::from_min_size(Pos2::new(left, rect.bottom() - 28.0), Vec2::new(34.0, 18.0));
    let sr = ui.interact(sw, ui.scope_id().with(("move on", m.id())), Sense::click());
    sr.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, s.on, m.name()));
    ui.painter().rect_filled(sw, 9.0, if s.on { t.ok } else { t.raised });
    ui.painter().circle_filled(Pos2::new(if s.on { sw.right() - 9.0 } else { sw.left() + 9.0 }, sw.center().y), 6.5, if s.on { Color32::BLACK } else { t.weak });
    ui.painter().text(sw.right_center() + Vec2::new(8.0, 0.0), Align2::LEFT_CENTER, if s.on { "On" } else { "Off" }, FontId::proportional(t.text_size - 2.0), if s.on { t.ok } else { t.weak });
    paint_often(ui.painter(), Pos2::new(rect.right() - 18.0, sw.center().y), s.often);
    if sr.on_hover_text(if s.on { "On: Auto may play it" } else { "Off: Auto never picks it" }).clicked() {
        change(engine, m, MoveSay { on: !s.on, ..s });
    } else if r.clicked() {
        page.picked = m;
    }
}

fn move_detail(engine: &mut Engine, page: &mut State, backdrop: &crate::backdrop::State, ui: &mut egui::Ui) {
    let t = theme::current();
    let m = page.picked;
    let was = say(&engine.comp.director.head_moves, m);
    let mut s = was.clone();
    let weak = |w: &str| RichText::new(w).color(t.weak);
    card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        let heads = engine.output.moving_heads();
        let (pic, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 190.0), Sense::hover());
        let rounds = picture_rounds(m, engine.comp.beat, s.speed);
        let rig = &engine.output.heads;
        let aims: Vec<Aim> = heads.iter().enumerate().map(|(i, &fi)| {
            let x = across(i, heads.len());
            let positions: Vec<Aim> = (0..rig.positions.len()).map(|k| engine.output.fixtures[fi].head.aim(k, x)).collect();
            let a = m.aim(rounds, x, s.size, &positions);
            if rig.keep_out { rig.eyes.clear(a) } else { a }
        }).collect();
        stage_with(engine, backdrop, ui, pic, &heads, &aims, &|_| 1.0, None, s.gobos);
        ui.label(bold(m.name(), t.text_size + 3.0));
        ui.label(weak(m.about()));
        let label = |ui: &mut egui::Ui, w: &str| {
            let (r, _) = ui.allocate_exact_size(Vec2::new(62.0, 28.0), Sense::hover());
            ui.painter().text(r.left_center(), Align2::LEFT_CENTER, w, FontId::proportional(t.text_size - 1.0), t.weak);
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            ui.spacing_mut().button_padding.x = 6.0;
            label(ui, "Plays in");
            for p in PARTS {
                let on = s.parts.contains(&p);
                let b = egui::Button::new(RichText::new(p.name()).size(t.text_size - 1.5).color(if on { t.on_accent } else { t.text })).fill(if on { t.accent } else { t.raised }).min_size(Vec2::new(0.0, 28.0));
                if ui.add(b).clicked() {
                    s.parts = PARTS.into_iter().filter(|q| if *q == p { !on } else { s.parts.contains(q) }).collect();
                }
            }
        });
        let still = m == Move::Still;
        ui.add_enabled_ui(!still, |ui| {
            ui.horizontal(|ui| {
                label(ui, "Speed");
                let bars = SPEEDS[s.speed.min(3)];
                let words = if still { "Still".into() } else if bars == 1.0 { "Every bar".into() } else { format!("Every {bars} bars") };
                if let Some(up) = ui.push_id("speed", |ui| arrows(ui, &words)).inner.filter(|_| ui.input(|i| i.pointer.any_released())) {
                    s.speed = if up { (s.speed + 1).min(3) } else { s.speed.saturating_sub(1) };
                }
            });
            ui.horizontal(|ui| {
                label(ui, "Size");
                let words = if still { "Still".into() } else { format!("{:.0}%", s.size * 100.0) };
                if let Some(up) = ui.push_id("size", |ui| arrows(ui, &words)).inner.filter(|_| ui.input(|i| i.pointer.any_released())) {
                    s.size = ((s.size * 10.0).round() + if up { 1.0 } else { -1.0 }).clamp(2.0, 10.0) / 10.0;
                }
            });
        });
        let kinds: Vec<&FixtureType> = heads.iter().filter_map(|&fi| engine.output.types.get(engine.output.fixtures[fi].type_id)).collect();
        let some = kinds.iter().any(|k| !k.gobos().is_empty());
        ui.horizontal(|ui| {
            label(ui, "Beam");
            let all = [(false, "Open", "The beam as it is"), (true, "Gobos", if some { "Another gobo each time the move comes on. Setup › Moving heads has them, to choose from." } else { "None of these heads has gobos that Kickline knows of" })];
            if let Some(g) = ui.push_id("beam", |ui| choice(ui, s.gobos, &all, t.text_size - 1.0)).inner {
                s.gobos = g;
            }
        });
        ui.horizontal(|ui| {
            label(ui, "Strobe");
            let bar = if m.builds() { "The last bar before the drop" } else { "The first bar of it" };
            let all = [(Strobes::Off, "Off", "Steady"), (Strobes::Bar, "One bar", bar), (Strobes::All, "All of it", "As long as it plays")];
            if let Some(x) = ui.push_id("strobe", |ui| choice(ui, s.strobe, &all, t.text_size - 1.0)).inner {
                s.strobe = x;
            }
        });
        if s.strobe != Strobes::Off && engine.comp.director.flash_safe {
            ui.label(RichText::new("Flash-safe is on, so it won't strobe.").size(t.text_size - 1.5).color(t.warn));
        }
        ui.label(weak("How often"));
        let all = [(Often::Less, "Less", "Half as often as the other moves for its part"), (Often::Normal, "Normal", "As often as the others"), (Often::More, "More", "Twice as often as the others")];
        if let Some(o) = choice(ui, s.often, &all, t.text_size - 1.0) {
            s.often = o;
        }
        if wide_button(ui, ui.available_width(), "Try it on the lights now", false).on_hover_text("Until the next look").clicked() {
            play(engine, m);
        }
    });
    if s != was {
        change(engine, m, s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_of_tilt_goes_over_the_area_kept_out_and_back() {
        let e = Some(Eyes::default());
        let mut a = Aim::new(0.0, 40.0);
        let mut seen = Vec::new();
        for _ in 0..12 {
            a = over_the_eyes(a, 2.0, e);
            seen.push(a.out);
            assert!(!Eyes::default().meet(a.direction(), 3.0), "{a:?}");
        }
        assert!(seen.iter().any(|o| *o > 100.0), "{seen:?}");
        for _ in 0..14 {
            a = over_the_eyes(a, -2.0, e);
        }
        assert!(a.out < 50.0, "{a:?}");
        assert_eq!(over_the_eyes(Aim::new(0.0, 60.0), 2.0, None).out, 62.0);
    }

    #[test]
    fn heads_are_named_by_their_place_in_the_row() {
        assert_eq!((0..4).map(|i| side_of(i, 4)).collect::<Vec<_>>(), ["Far left", "Left", "Right", "Far right"]);
        assert_eq!((0..3).map(|i| side_of(i, 3)).collect::<Vec<_>>(), ["Left", "Middle", "Right"]);
        assert_eq!(side_of(0, 1), "Middle");
        assert_eq!((other(0, 4), other(1, 3)), (3, 1));
    }
}
