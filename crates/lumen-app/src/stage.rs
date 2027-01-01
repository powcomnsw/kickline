//! Set up → Stage: groups of fixtures ("slices"), the looks for each part
//! of a song, and stage profiles (layout + groups + looks, saved to a file
//! and reused in other shows). Also the live song-section card.

use crate::places::{Example, Go, Nav};
use crate::engine::Engine;
use crate::theme::section_color;
use crate::{rules_ui, theme, util};
use eframe::egui::{self, Color32, CornerRadius, Rect, RichText, Sense, Stroke, Vec2};
use lumen_core::stage_look::StageLook;
use lumen_core::{Clip, Composition, Generator, GroupRules, LayerLook, Looks, Paint, Palettes, Section, StripClip};
use lumen_fixtures::{AdvancedOutput, Fixture, FixtureType, Lumiverse, WhiteMode};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct State {
    pub group: Option<String>,
    pub new_group: String,
    pub renaming: Option<(String, String)>,
    pub message: Option<String>,
    /// A guess at the roles, waiting for the user to accept or dismiss it.
    pub suggested: Option<lumen_core::RoleMap>,
}

/// A stage profile: the rig and how it looks in each part of a song.
#[derive(Clone, Serialize, Deserialize)]
pub struct StageProfile {
    pub kind: String,
    pub output: AdvancedOutput,
    pub palettes: Palettes,
    pub looks: Looks,
    /// The looks that belong to this stage (a profile from before December 2026 has none).
    #[serde(default)]
    pub stage_looks: Vec<StageLook>,
    /// What Auto may do on its groups.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub group_rules: BTreeMap<String, GroupRules>,
}

const PROFILE_KIND: &str = "kickline-stage-profile";

pub fn group_color(i: usize) -> Color32 {
    const C: [u32; 8] = [0x4FA3F7, 0xF0A030, 0x7CC47A, 0xE0607E, 0xB48CF0, 0x40C8C0, 0xF0D050, 0xA0A0A0];
    let h = C[i % C.len()];
    Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8)
}

/// Draw what every fixture is being sent, pixel by pixel. Returns the
/// canvas rect.
pub fn paint_lights(ui: &mut egui::Ui, engine: &Engine, backdrop: &crate::backdrop::State, size: Vec2, outline: &dyn Fn(usize) -> Option<Color32>) -> egui::Response {
    let resp = paint_these_lights(ui, engine, backdrop, &engine.lights, size, outline);
    beams_now(ui, engine, resp.rect);
    resp
}

/// The same, showing these colours instead.
pub fn paint_these_lights(ui: &mut egui::Ui, engine: &Engine, backdrop: &crate::backdrop::State, lights: &[Vec<[u8; 3]>], size: Vec2, outline: &dyn Fn(usize) -> Option<Color32>) -> egui::Response {
    paint_part_of(ui, engine, backdrop, lights, size, [0.0, 0.0, 1.0, 1.0], outline)
}

/// The same, close up: only the part of the stage that has lights on it, as large as fits in `size`, all of which it fills.
pub fn paint_close_up(ui: &mut egui::Ui, engine: &Engine, backdrop: &crate::backdrop::State, lights: &[Vec<[u8; 3]>], size: Vec2) -> egui::Response {
    paint_close_up_outlined(ui, engine, backdrop, lights, size, &|_| None)
}

/// The same, with some of the fixtures outlined.
pub fn paint_close_up_outlined(ui: &mut egui::Ui, engine: &Engine, backdrop: &crate::backdrop::State, lights: &[Vec<[u8; 3]>], size: Vec2, outline: &dyn Fn(usize) -> Option<Color32>) -> egui::Response {
    paint_part_of(ui, engine, backdrop, lights, size, close_up(engine, size), outline)
}

/// The part of the stage a close-up of this size shows.
fn close_up(engine: &Engine, size: Vec2) -> [f32; 4] {
    close_up_with(engine, size, 0.0)
}

fn close_up_with(engine: &Engine, size: Vec2, above: f32) -> [f32; 4] {
    let mut b = lights_box(&engine.output);
    b[1] -= (b[3] - b[1]) * above;
    // Widened or heightened to the picture's own shape, with the lights in the middle.
    let aspect = engine.output.aspect.max(0.1);
    let (w, h, want) = ((b[2] - b[0]) * aspect, b[3] - b[1], size.x / size.y.max(1.0));
    let (dw, dh) = ((h * want - w).max(0.0) / aspect / 2.0, (w / want - h).max(0.0) / 2.0);
    [b[0] - dw, b[1] - dh, b[2] + dw, b[3] + dh]
}

/// The lights as they are now, close up, with the moving heads' beams.
pub fn paint_live(ui: &mut egui::Ui, engine: &Engine, backdrop: &crate::backdrop::State, size: Vec2) -> egui::Response {
    let resp = paint_close_up(ui, engine, backdrop, &engine.lights, size);
    let whole = whole_stage(resp.rect, close_up(engine, size));
    beams_now(ui, engine, whole);
    resp
}

/// Close up, for a picture of something else than what the lights show. Says where the whole stage would be.
/// `above`: how much room to leave over it, as a share of its height (for beams that go up).
pub fn paint_dim(ui: &mut egui::Ui, engine: &Engine, backdrop: &crate::backdrop::State, lights: &[Vec<[u8; 3]>], size: Vec2, above: f32) -> Rect {
    let part = close_up_with(engine, size, above);
    let resp = paint_part_of(ui, engine, backdrop, lights, size, part, &|_| None);
    whole_stage(resp.rect, part)
}

/// Where the whole stage would be, for this part of it to fill the picture.
fn whole_stage(picture: Rect, part: [f32; 4]) -> Rect {
    let whole = Vec2::new(picture.width() / (part[2] - part[0]), picture.height() / (part[3] - part[1]));
    Rect::from_min_size(picture.min - Vec2::new(part[0] * whole.x, part[1] * whole.y), whole)
}

/// The heads' beams over a stage drawn in `whole`, as they are now.
fn beams_now(ui: &egui::Ui, engine: &Engine, whole: Rect) {
    for (fi, fx) in engine.output.fixtures.iter().enumerate() {
        let Some(h) = engine.heads.now.get(fi) else { continue };
        let c = engine.lights.get(fi).and_then(|l| l.first()).copied().filter(|_| h.seen()).unwrap_or([0, 0, 0]);
        let at = util::to_screen(whole, fx.x, fx.y);
        beam(ui.painter(), at, h.told.direction, fx.head.floor, whole.height() * 0.95, c, 0.75, h.gobo.is_some());
        lamp_body(ui.painter(), at, whole.height() / 420.0, false);
    }
}

/// The head itself, so that it can be seen where it is while it is dark.
pub fn lamp_body(p: &egui::Painter, at: egui::Pos2, k: f32, picked: bool) {
    let t = theme::current();
    let size = Vec2::new(18.0, 12.0) * k.clamp(0.5, 1.2);
    p.rect_filled(Rect::from_center_size(at, size), 3.0 * k.clamp(0.5, 1.2), if picked { t.accent } else { theme::mix(t.weak, t.text, 0.4) });
}

/// A beam from `at`, as seen from the front: `long` when it goes straight up,
/// down or to a side, and shorter and wider the more it comes towards you.
/// `share`: how strong it is. (It is light: it adds to what is under it.)
/// `gobo`: broken up into rays, as by a gobo.
#[allow(clippy::too_many_arguments)]
pub fn beam(p: &egui::Painter, at: egui::Pos2, d: [f32; 3], floor: bool, long: f32, c: [u8; 3], share: f32, gobo: bool) {
    if c == [0, 0, 0] {
        return;
    }
    let along = Vec2::new(d[0], if floor { -d[1] } else { d[1] });
    let near = d[2].max(0.0);
    let end = at + along * long;
    let wide = long * (0.055 + 0.075 * near);
    let way = if along.length() > 1e-3 { along.normalized() } else { Vec2::new(0.0, 1.0) };
    let across = Vec2::new(-way.y, way.x);
    let ink = |k: f32| {
        let v = |x: u8| (x as f32 * k * share) as u8;
        Color32::from_rgba_premultiplied(v(c[0]), v(c[1]), v(c[2]), 0)
    };
    let mut m = egui::Mesh::default();
    // Along it five times: bright at the lamp, gone at the end; and soft at both edges.
    const STEPS: u32 = 5;
    const WHOLE: [(f32, f32); 4] = [(-1.0, 0.0), (-0.55, 0.8), (0.55, 0.8), (1.0, 0.0)];
    const RAYS: [(f32, f32); 11] = [(-1.1, 0.0), (-0.92, 0.9), (-0.7, 0.05), (-0.5, 0.05), (-0.36, 0.95), (0.0, 0.08), (0.36, 0.95), (0.5, 0.05), (0.7, 0.05), (0.92, 0.9), (1.1, 0.0)];
    let over: &[(f32, f32)] = if gobo { &RAYS } else { &WHOLE };
    let n = over.len() as u32;
    for k in 0..=STEPS {
        let f = k as f32 / STEPS as f32;
        let (mid, half) = (at + (end - at) * f, long * 0.008 + (wide - long * 0.008) * f);
        let light = (1.0 - f).powf(1.2) * 0.9 + 0.05 * (1.0 - f);
        for (x, l) in over {
            m.colored_vertex(mid + across * half * *x, ink(light * l));
        }
        if k > 0 {
            let (a, b) = ((k - 1) * n, k * n);
            for j in 0..n - 1 {
                m.add_triangle(a + j, a + j + 1, b + j);
                m.add_triangle(a + j + 1, b + j + 1, b + j);
            }
        }
    }
    // The pool of light where it lands: one, or a ring of spots.
    let mut pool = |to: egui::Pos2, r: f32, light: f32| {
        let first = m.vertices.len() as u32;
        m.colored_vertex(to, ink(light));
        for k in 0..=20 {
            m.colored_vertex(to + Vec2::angled(k as f32 / 20.0 * std::f32::consts::TAU) * r, ink(0.0));
            if k > 0 {
                m.add_triangle(first, first + k, first + k + 1);
            }
        }
    };
    if gobo {
        for k in 0..6 {
            pool(end + Vec2::angled(k as f32 / 6.0 * std::f32::consts::TAU) * wide * 0.8, wide * 0.42, 0.5 + 0.4 * near);
        }
    } else {
        pool(end, wide * 1.35, 0.35 + 0.35 * near);
    }
    p.add(m);
}

/// The box the lights sit in, with a little room round it: left, top, right
/// and bottom, as fractions of the stage (it can reach a little past the edge).
fn lights_box(o: &AdvancedOutput) -> [f32; 4] {
    let aspect = o.aspect.max(0.1);
    // Worked out in stage heights, so a margin is as wide as it is tall.
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for fx in &o.fixtures {
        let Some(ty) = o.types.get(fx.type_id) else { continue };
        let few = ty.columns * ty.rows <= 16;
        for (u, v) in fx.pixel_positions(aspect, ty).into_iter().chain(few.then(|| fx.corners(aspect)).into_iter().flatten()) {
            for (k, x) in [u * aspect, v].into_iter().enumerate() {
                (lo[k], hi[k]) = (lo[k].min(x), hi[k].max(x));
            }
        }
    }
    if lo[0] > hi[0] {
        return [0.0, 0.0, 1.0, 1.0];
    }
    let long = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(0.1);
    for k in 0..2 {
        // A single strip still gets a picture with some height to it.
        let grow = ((long * 0.3 - (hi[k] - lo[k])) / 2.0).max(0.0) + long * 0.05;
        (lo[k], hi[k]) = (lo[k] - grow, hi[k] + grow);
    }
    [lo[0] / aspect, lo[1], hi[0] / aspect, hi[1]]
}

/// Where every light sits in a small picture of the rig, as fractions of the
/// picture: worked out once, for all the pictures of one frame.
pub fn mini_places(o: &AdvancedOutput) -> Vec<Vec<(f32, f32)>> {
    let b = lights_box(o);
    let (w, h) = ((b[2] - b[0]).max(0.001), (b[3] - b[1]).max(0.001));
    let place = |fx: &Fixture| match o.types.get(fx.type_id) {
        Some(ty) => fx.pixel_positions(o.aspect.max(0.1), ty).into_iter().map(|(u, v)| ((u - b[0]) / w, (v - b[1]) / h)).collect(),
        None => Vec::new(),
    };
    o.fixtures.iter().map(place).collect()
}

/// The rig, small, with these colours on it: as large as fits in `rect`.
/// (One mesh of little squares: a page of these is thousands of lights.)
pub fn paint_mini(p: &egui::Painter, rect: Rect, shape: f32, places: &[Vec<(f32, f32)>], lights: &[Vec<[u8; 3]>]) {
    p.rect_filled(rect, 3.0, theme::current().bg);
    let room = rect.shrink(2.0);
    let w = room.width().min(room.height() * shape);
    let r = Rect::from_center_size(room.center(), Vec2::new(w, w / shape));
    let dot = if places.iter().map(Vec::len).sum::<usize>() <= 24 { r.width() / 9.0 } else { (r.width().max(r.height()) / 48.0).clamp(1.2, 3.0) };
    let off = theme::current().raised;
    let mut mesh = egui::Mesh::default();
    for (fi, places) in places.iter().enumerate() {
        for (i, &(u, v)) in places.iter().enumerate() {
            let c = lights.get(fi).and_then(|l| l.get(i)).copied().unwrap_or([0, 0, 0]);
            let col = lamp(c, off);
            mesh.add_colored_rect(Rect::from_center_size(util::to_screen(r, u, v), Vec2::splat(dot)), col);
        }
    }
    p.add(mesh);
}

/// The shape of the part of the stage that has lights on it: width over height.
pub fn lights_shape(engine: &Engine) -> f32 {
    let b = lights_box(&engine.output);
    ((b[2] - b[0]) * engine.output.aspect.max(0.1) / (b[3] - b[1]).max(0.001)).max(0.01)
}

/// A light as it is drawn: one that is off can still be seen, and one that is
/// barely on is never darker than one that is off. Bright ones keep their own colour.
fn lamp(c: [u8; 3], off: Color32) -> Color32 {
    let k = 1.0 - ((c.iter().copied().max().unwrap_or(0) as f32 - 48.0) / 96.0).clamp(0.0, 1.0);
    let with = |v: u8, floor: u8| v.max((floor as f32 * k).round() as u8);
    Color32::from_rgb(with(c[0], off.r()), with(c[1], off.g()), with(c[2], off.b()))
}

/// The stage's floor: faint dots, so that a dark rig isn't a black hole. They keep
/// their places on the screen, so that two pictures side by side share one floor.
pub fn dots(p: &egui::Painter, rect: Rect) {
    const EVERY: f32 = 19.0;
    let t = theme::current();
    let ink = theme::mix(t.bg, t.line, 0.55);
    let mut mesh = egui::Mesh::default();
    let first = |from: f32| (from / EVERY).ceil() as i32;
    for y in first(rect.top())..first(rect.bottom()) {
        for x in first(rect.left())..first(rect.right()) {
            mesh.add_colored_rect(Rect::from_center_size(egui::pos2(x as f32 * EVERY, y as f32 * EVERY), Vec2::splat(1.3)), ink);
        }
    }
    p.add(mesh);
}

/// How large one lamp of a light is on a stage drawn in `whole`: a par fills
/// its box. (Strips and panels, with their many, stay dots.)
fn lens(fx: &Fixture, ty: &FixtureType, whole: Rect) -> f32 {
    let (across, down) = (ty.columns.max(1), ty.rows.max(1));
    if across * down > 16 {
        return 0.0;
    }
    (whole.width() * fx.w / across as f32).min(whole.height() * fx.h / down as f32) * 0.46
}

/// A lamp large enough to have a housing, a lens and a glow.
fn big_lamp(p: &egui::Painter, at: egui::Pos2, r: f32, c: [u8; 3]) {
    let t = theme::current();
    let col = Color32::from_rgb(c[0], c[1], c[2]);
    if c != [0, 0, 0] {
        for k in [1.9, 1.6, 1.3] {
            p.circle_filled(at, r * k, col.gamma_multiply(0.10));
        }
    }
    p.circle_filled(at, r, theme::mix(t.raised, t.weak, 0.25));
    // (Brighter towards the middle, in steps too small to see.)
    let (edge, much) = (lamp(c, t.raised), c.iter().copied().max().unwrap_or(0) as f32 / 255.0);
    for k in 0..12 {
        let x = k as f32 / 11.0;
        p.circle_filled(at, r * (0.9 - 0.75 * x), theme::mix(edge, Color32::WHITE, 0.45 * much * x * x));
    }
}

fn paint_part_of(ui: &mut egui::Ui, engine: &Engine, backdrop: &crate::backdrop::State, lights: &[Vec<[u8; 3]>], size: Vec2, part: [f32; 4], outline: &dyn Fn(usize) -> Option<Color32>) -> egui::Response {
    let t = theme::current();
    let aspect = engine.output.aspect.max(0.1);
    let (pw, ph) = (part[2] - part[0], part[3] - part[1]);
    let shape = pw * aspect / ph;
    let w = size.x.min(size.y * shape);
    let (resp, painter) = ui.allocate_painter(Vec2::new(w, w / shape), Sense::click());
    painter.rect_filled(resp.rect, t.radius, t.bg);
    dots(&painter, resp.rect);
    let r = whole_stage(resp.rect, part);
    crate::backdrop::paint(&painter, r, engine, backdrop);
    let dot = (r.width() / 300.0).clamp(1.3, 3.2);
    for (fi, fx) in engine.output.fixtures.iter().enumerate() {
        let Some(ty) = engine.output.types.get(fx.type_id) else { continue };
        let lit = lights.get(fi);
        let lamp_r = lens(fx, ty, r).max(dot);
        for (i, (u, vv)) in fx.pixel_positions(aspect, ty).into_iter().enumerate() {
            let c = lit.and_then(|l| l.get(i)).copied().unwrap_or([0, 0, 0]);
            let col = Color32::from_rgb(c[0], c[1], c[2]);
            let p = util::to_screen(r, u, vv);
            if lamp_r > dot {
                big_lamp(&painter, p, lamp_r, c);
                continue;
            }
            if c != [0, 0, 0] {
                painter.circle_filled(p, dot * 1.9, col.gamma_multiply(0.25));
            }
            painter.circle_filled(p, dot, lamp(c, t.raised));
        }
        if let Some(c) = outline(fi) {
            let pts: Vec<_> = fx.corners(aspect).iter().map(|&(u, vv)| util::to_screen(r, u, vv)).collect();
            painter.add(egui::Shape::closed_line(pts, Stroke::new(1.5, c)));
        }
    }
    resp
}

/// The live section, how sure Kickline is, and the auto-looks switch.
pub fn section_card(engine: &mut Engine, ui: &mut egui::Ui) {
    let t = theme::current();
    let cur = engine.comp.sections.current();
    let listening = engine.comp.sections.listening() && engine.sound_is_on();
    let (reading, beats_in) = (engine.comp.sections.reading, engine.comp.sections.beats_in);
    ui.horizontal(|ui| {
        for s in Section::ALL {
            let on = listening && s == cur;
            let fill = if on { section_color(s) } else { t.raised };
            let text = RichText::new(s.name()).size(t.text_size - 2.0).color(if on { Color32::BLACK } else { t.weak });
            let b = egui::Button::new(text).fill(fill).corner_radius(CornerRadius::same(t.radius)).min_size(Vec2::new(0.0, 22.0));
            if ui.add(b).on_hover_text(format!("{}\nClick to switch to this look now.", s.note())).clicked() {
                engine.comp.apply_look(s);
            }
        }
    });
    if !listening {
        ui.label(RichText::new("Waiting for music…").color(t.weak).size(t.text_size - 2.0));
    } else {
        // (The figures behind it are for who wants them.)
        let r = reading;
        ui.label(RichText::new(format!("{} for {beats_in} beats", cur.name())).color(t.weak).size(t.text_size - 2.0)).on_hover_text(format!(
            "{} kicks in the last bar, bass {:.0}% and level {:.0}% of the loudest part so far.\n\nIn a track it knows, the parts come from the track itself, on the bar and shown ahead. In any other it goes by what it hears and reacts within about a bar; the pause and the drop are caught on the beat.",
            r.kicks,
            r.bass * 100.0,
            r.level * 100.0
        ));
    }
    ui.horizontal(|ui| {
        let auto = &mut engine.comp.looks.auto;
        let label = if *auto { "Your layers follow the song: on" } else { "Your layers follow the song: off" };
        let b = egui::Button::new(RichText::new(label).font(theme::bold(t.text_size - 1.0)).color(if *auto { t.on_accent } else { t.weak }))
            .fill(if *auto { t.accent } else { t.raised });
        if ui.add(b).on_hover_text("Switch each layer's clip, the colours and the brightness when the song moves to a new part. Set what happens in each part in each layer's settings and in Setup › Stage.").clicked() {
            *auto = !*auto;
            if *auto {
                let s = engine.comp.sections.current();
                engine.comp.apply_look(s);
            }
        }
    });
}

/// The song so far: one coloured block per section, as wide as it was long.
pub fn timeline(engine: &Engine, ui: &mut egui::Ui) {
    let t = theme::current();
    let d = &engine.comp.sections;
    let mut parts: Vec<(Section, u32)> = d.past.iter().copied().filter(|p| p.1 > 0).collect();
    parts.push((d.current(), d.beats_in.max(1)));
    let total: u32 = parts.iter().map(|p| p.1).sum::<u32>().max(1);
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, t.radius, t.raised);
    let mut x = r.min.x;
    for (i, (s, n)) in parts.iter().enumerate() {
        let w = r.width() * *n as f32 / total as f32;
        let block = egui::Rect::from_min_size(egui::pos2(x, r.min.y), Vec2::new(w, r.height())).shrink2(Vec2::new(0.5, 0.0));
        let last = i + 1 == parts.len();
        p.rect_filled(block, 2.0, section_color(*s).gamma_multiply(if last { 1.0 } else { 0.6 }));
        if w > 46.0 {
            p.text(block.left_center() + Vec2::new(5.0, 0.0), egui::Align2::LEFT_CENTER, s.name(), egui::FontId::proportional(t.text_size - 4.0), Color32::BLACK);
        }
        x += w;
    }
}

pub fn ui(engine: &mut Engine, session: &mut crate::project::Session, layout: &mut crate::layout::Layout, page: &mut State, backdrop: &mut crate::backdrop::State, nav: &mut Nav, ui: &mut egui::Ui) {
    let t = theme::current();
    let groups = engine.output.group_names();
    if page.group.as_ref().is_some_and(|g| !groups.contains(g)) {
        page.group = None;
    }
    if page.group.is_none() {
        page.group = groups.first().cloned();
    }
    let w = layout.width("stage_groups", 250.0);
    let r = egui::Panel::left("stage_groups").default_size(w).min_size(240.0).max_size(500.0).resizable(true).show(ui, |ui| groups_list(engine, page, ui, &groups));
    layout.seen("stage_groups", r.response.rect.width());
    let w = layout.width("stage_looks", 360.0);
    let r = egui::Panel::right("stage_looks").default_size(w).min_size(260.0).max_size(800.0).resizable(true).show(ui, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| looks_panel(engine, session, page, nav, ui));
    });
    layout.seen("stage_looks", r.response.rect.width());
    egui::CentralPanel::default().show(ui, |ui| {
        let sel = page.group.clone();
        let room = ui.available_width();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Stage").font(theme::bold(t.text_size + 4.0)));
            match &sel {
                Some(g) => ui.label(RichText::new(format!("Click fixtures to add them to or take them out of \"{g}\"")).color(t.weak)),
                None => ui.label(RichText::new("Make a group on the left, then click fixtures to put them in it").color(t.weak)),
            };
        });
        ui.add_space(6.0);
        crate::backdrop::controls(engine, backdrop, ui);
        if backdrop.editing {
            let size = ui.available_size() - Vec2::new(0.0, 20.0);
            crate::backdrop::edit(engine, backdrop, ui, size);
            return;
        }
        let gi = sel.as_ref().and_then(|g| groups.iter().position(|x| x == g));
        let fixtures = engine.output.fixtures.clone();
        let resp = paint_lights(ui, engine, backdrop, Vec2::new(room, ui.available_height() - 60.0), &|fi| {
            let fx = &fixtures[fi];
            match (&sel, gi) {
                (Some(g), Some(i)) if fx.groups.contains(g) => Some(group_color(i)),
                _ => Some(Color32::from_white_alpha(40)),
            }
        });
        if resp.clicked() {
            if let (Some(pos), Some(g)) = (resp.interact_pointer_pos(), &sel) {
                let (u, vv) = util::to_canvas(resp.rect, pos);
                let aspect = engine.output.aspect;
                if let Some(fi) = engine.output.fixtures.iter().rposition(|f| f.contains(aspect, u, vv)) {
                    let gs = &mut engine.output.fixtures[fi].groups;
                    if let Some(k) = gs.iter().position(|x| x == g) {
                        gs.remove(k);
                    } else {
                        gs.push(g.clone());
                    }
                }
            }
        }
        // Legend: every group's colour and size.
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            for (i, g) in groups.iter().enumerate() {
                let n = engine.output.group_members(g).len();
                crate::util::dot(ui, group_color(i));
                ui.label(RichText::new(format!("{g} ({n})")).color(t.weak));
                ui.add_space(8.0);
            }
        });
    });
}

fn groups_list(engine: &mut Engine, page: &mut State, ui: &mut egui::Ui, groups: &[String]) {
    let t = theme::current();
    ui.add_space(8.0);
    ui.label(RichText::new("Groups").font(theme::bold(t.text_size + 1.0)));
    ui.label(RichText::new("Slices of your rig. Aim a layer at a group and it only lights those fixtures, with its effect spread across them.").color(t.weak).size(t.text_size - 2.0));
    ui.add_space(6.0);
    let mut remove = None;
    let mut rename_done = None;
    let palettes: Vec<String> = engine.comp.palettes.list.iter().map(|p| p.name.clone()).collect();
    let right = ui.max_rect().right();
    for (i, g) in groups.iter().enumerate() {
        let n = engine.output.group_members(g).len();
        let selected = page.group.as_ref() == Some(g);
        ui.horizontal(|ui| {
            crate::util::dot(ui, group_color(i));
            if let Some((from, to)) = &mut page.renaming {
                if from == g {
                    let r = ui.add(egui::TextEdit::singleline(to).desired_width(130.0));
                    if r.lost_focus() {
                        rename_done = Some((from.clone(), to.clone()));
                    }
                    r.request_focus();
                    return;
                }
            }
            if ui.selectable_label(selected, format!("{g}  ·  {n}")).clicked() {
                page.group = Some(g.clone());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("×").on_hover_text("Delete group (the fixtures stay)").clicked() {
                    remove = Some(g.clone());
                }
                if util::pencil_button(ui).on_hover_text("Rename").clicked() {
                    page.renaming = Some((g.clone(), g.clone()));
                }
            });
        });
        ui.horizontal(|ui| {
            ui.add_space(22.0);
            ui.label(RichText::new("Role").color(t.weak).size(t.text_size - 2.0));
            role_picker(&mut engine.output, ui, g);
            let stage = rules_ui::Stage { groups, roles: &engine.output.roles, palettes: &palettes };
            rules_ui::button(ui, &mut engine.comp.director, &stage, g, right);
        });
    }
    if let Some((from, to)) = rename_done {
        let to = to.trim().to_string();
        if !to.is_empty() && to != from {
            engine.output.rename_group(&from, &to);
            engine.comp.director.rename_group(&from, &to);
            for l in &mut engine.comp.layers {
                if l.target.as_deref() == Some(from.as_str()) {
                    l.target = Some(to.clone());
                }
            }
            page.group = Some(to);
        }
        page.renaming = None;
    }
    if let Some(g) = remove {
        engine.output.remove_group(&g);
        for l in &mut engine.comp.layers {
            if l.target.as_deref() == Some(g.as_str()) {
                l.target = None;
            }
        }
    }
    ui.add_space(6.0);
    roles_box(engine, page, ui, groups);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut page.new_group).hint_text("New group").desired_width(140.0));
        let name = page.new_group.trim().to_string();
        if ui.add_enabled(!name.is_empty() && !groups.contains(&name), egui::Button::new("+ Add")).clicked() {
            engine.output.groups.push(name.clone());
            page.group = Some(name);
            page.new_group.clear();
        }
    });
    if let Some(g) = page.group.clone() {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.small_button("Add every fixture").clicked() {
                for f in &mut engine.output.fixtures {
                    if !f.groups.contains(&g) {
                        f.groups.push(g.clone());
                    }
                }
            }
            if ui.small_button("Empty it").clicked() {
                for f in &mut engine.output.fixtures {
                    f.groups.retain(|x| x != &g);
                }
            }
        });
    }
}

/// What a group is for, so Auto's looks know where to put what.
fn role_picker(o: &mut AdvancedOutput, ui: &mut egui::Ui, g: &str) {
    let cur = o.roles.get(g);
    let mut pick = cur;
    egui::ComboBox::from_id_salt(("role", g))
        .selected_text(cur.map(|r| r.name()).unwrap_or("No role"))
        .width(86.0)
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut pick, None, "No role");
            for r in lumen_core::StageRole::ALL {
                ui.selectable_value(&mut pick, Some(r), r.name()).on_hover_text(r.note());
            }
        });
    if pick != cur {
        o.roles.set(g, pick);
    }
}

/// Suggest roles from the layout (never applied until accepted), and the
/// order and direction of a Path.
fn roles_box(engine: &mut Engine, page: &mut State, ui: &mut egui::Ui, groups: &[String]) {
    let t = theme::current();
    ui.label(RichText::new("Roles tell Auto what each group is for: Eyes get the accents, a Path carries the chases, Left and Right answer each other. With no roles every group plays everything.").color(t.weak).size(t.text_size - 2.0));
    ui.horizontal(|ui| {
        if ui.button("Suggest roles").on_hover_text("A guess from where things are. You choose whether to use it.").clicked() {
            let s = engine.output.suggest_roles();
            page.message = Some(if s.is_empty() { "Nothing to suggest: add some groups first.".into() } else { String::new() });
            page.suggested = (!s.is_empty()).then_some(s);
        }
    });
    if let Some(s) = page.suggested.clone() {
        ui.add_space(4.0);
        for (g, r) in &s.0 {
            ui.label(RichText::new(format!("{g}: {}", r.name())).color(t.weak));
        }
        ui.horizontal(|ui| {
            if ui.button("Use these").clicked() {
                for g in groups {
                    engine.output.roles.set(g, s.get(g));
                }
                page.suggested = None;
            }
            if ui.button("Not now").clicked() {
                page.suggested = None;
            }
        });
    }
    // The selected group's path order, when it is a Path.
    if let Some(g) = page.group.clone().filter(|g| engine.output.roles.get(g) == Some(lumen_core::StageRole::Path)) {
        ui.add_space(6.0);
        ui.label(RichText::new(format!("{g}: order along the path")).font(theme::bold(t.text_size)));
        let m = engine.output.group_members(&g);
        let mut swap = None;
        for (k, &fi) in m.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(format!("{}. {}", k + 1, engine.output.fixtures[fi].name));
                if ui.add_enabled(k > 0, egui::Button::new("Up").small()).clicked() {
                    swap = Some((k, k - 1));
                }
                if ui.add_enabled(k + 1 < m.len(), egui::Button::new("Down").small()).clicked() {
                    swap = Some((k, k + 1));
                }
                ui.checkbox(&mut engine.output.fixtures[fi].path_reverse, "runs backwards");
            });
        }
        if let Some((a, b)) = swap {
            let mut order = m.clone();
            order.swap(a, b);
            for (k, fi) in order.into_iter().enumerate() {
                engine.output.fixtures[fi].path_order = k as u16 + 1;
            }
        }
    }
}

fn looks_panel(engine: &mut Engine, session: &mut crate::project::Session, page: &mut State, nav: &mut Nav, ui: &mut egui::Ui) {
    let t = theme::current();
    ui.add_space(8.0);
    ui.label(RichText::new("Song sections").font(theme::bold(t.text_size + 1.0)));
    section_card(engine, ui);
    timeline(engine, ui);
    ui.add_space(10.0);
    ui.label(RichText::new("Looks").font(theme::bold(t.text_size + 1.0)));
    ui.label(RichText::new("Colours and brightness for each part of the song. Which clip each layer plays is in that layer's settings (on the Live page, click the layer's name).").color(t.weak).size(t.text_size - 2.0));
    ui.add_space(4.0);
    let names: Vec<String> = engine.comp.palettes.list.iter().map(|p| p.name.clone()).collect();
    egui::Grid::new("looks_grid").num_columns(3).spacing([8.0, 8.0]).show(ui, |ui| {
        ui.label("");
        ui.label(RichText::new("Colours").color(t.weak));
        ui.label(RichText::new("Brightness").color(t.weak));
        ui.end_row();
        for s in Section::ALL {
            let i = s.index();
            ui.label(RichText::new(s.name()).color(section_color(s)));
            let looks = &mut engine.comp.looks;
            let text = looks.palette[i].and_then(|p| names.get(p).cloned()).unwrap_or_else(|| "Keep".into());
            egui::ComboBox::from_id_salt(("look_pal", i)).width(120.0).selected_text(text).show_ui(ui, |ui| {
                ui.selectable_value(&mut looks.palette[i], None, "Keep");
                for (k, n) in names.iter().enumerate() {
                    ui.selectable_value(&mut looks.palette[i], Some(k), n);
                }
            });
            ui.spacing_mut().slider_width = 90.0;
            ui.add(egui::Slider::new(&mut looks.level[i], 0.0..=1.0).custom_formatter(|x, _| format!("{:.0}%", x * 100.0)));
            ui.end_row();
        }
    });
    ui.add_space(6.0);
    // What each layer does, at a glance.
    egui::CollapsingHeader::new(RichText::new("Layers in each section").color(t.weak)).default_open(true).show(ui, |ui| {
        egui::Grid::new("looks_layers").num_columns(6).spacing([6.0, 4.0]).striped(true).show(ui, |ui| {
            ui.label("");
            for s in Section::ALL {
                ui.label(RichText::new(&s.name()[..s.name().len().min(5)]).color(section_color(s)).size(t.text_size - 3.0));
            }
            ui.end_row();
            for l in &engine.comp.layers {
                ui.label(RichText::new(&l.name).size(t.text_size - 2.0));
                for s in Section::ALL {
                    let txt = match l.looks[s.index()] {
                        LayerLook::Keep => "·".to_string(),
                        LayerLook::Stop => "off".to_string(),
                        LayerLook::Play(c) => format!("{}", c + 1),
                    };
                    ui.label(RichText::new(txt).color(t.weak).size(t.text_size - 2.0));
                }
                ui.end_row();
            }
        });
    });

    ui.add_space(12.0);
    ui.separator();
    ui.label(RichText::new("Stage profile").font(theme::bold(t.text_size + 1.0)));
    ui.label(RichText::new("Your rig (outputs, fixtures, groups, roles and path order) with its colours and looks, in one file. Load it into any show.").color(t.weak).size(t.text_size - 2.0));
    ui.horizontal_wrapped(|ui| {
        if ui.button("Save profile…").clicked() {
            let msg = save_profile(engine, session);
            page.message = msg;
        }
        if ui.button("Load profile…").on_hover_text("Replaces this show's rig, colours and looks; your clips stay").clicked() {
            let msg = load_profile(engine);
            page.message = msg;
        }
    });
    ui.add_space(4.0);
    if ui.button("Start a show from the example stage").on_hover_text("Two LED panels, a centre matrix, a triangle and a square on an H807SA, with groups and a look for every section").clicked() {
        nav.go(Go::Example(Example::Booth));
        page.message = Some("Opened a new show from the example stage.".into());
    }
    ui.horizontal(|ui| {
        if ui.button("Face example").on_hover_text("A head outline, two eyes, brows, a nose and a mouth: tests focal points and a closed outline").clicked() {
            nav.go(Go::Example(Example::Face));
            page.message = Some("Opened a new show from the face example.".into());
        }
        if ui.button("Dragon example").on_hover_text("A long spine wired as one chain, two wings, a head, eyes and a belly").clicked() {
            nav.go(Go::Example(Example::Dragon));
            page.message = Some("Opened a new show from the dragon example.".into());
        }
    });
    if let Some(m) = &page.message {
        ui.label(RichText::new(m).color(t.weak).size(t.text_size - 2.0));
    }
}

fn profiles_dir() -> std::path::PathBuf {
    let d = crate::paths::projects_dir().join("Stage profiles");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn save_profile(engine: &mut Engine, session: &mut crate::project::Session) -> Option<String> {
    let p = StageProfile { kind: PROFILE_KIND.into(), output: engine.output.clone(), palettes: engine.comp.palettes.clone(), looks: engine.comp.looks.clone(), stage_looks: engine.comp.director.stage_looks.clone(), group_rules: engine.comp.director.group_rules.clone() };
    let name = format!("{} stage.json", session.name());
    let path = rfd::FileDialog::new().set_directory(profiles_dir()).set_title("Save stage profile").set_file_name(name).save_file()?;
    let json = serde_json::to_string_pretty(&p).ok()?;
    Some(match std::fs::write(&path, json) {
        Ok(()) => format!("Saved {}", path.display()),
        Err(e) => format!("Couldn't save: {e}"),
    })
}

fn load_profile(engine: &mut Engine) -> Option<String> {
    let path = rfd::FileDialog::new().set_directory(profiles_dir()).set_title("Load stage profile").add_filter("Stage profile", &["json"]).pick_file()?;
    let text = std::fs::read_to_string(&path).ok()?;
    match serde_json::from_str::<StageProfile>(&text) {
        Ok(p) if p.kind == PROFILE_KIND => {
            engine.output = p.output;
            engine.comp.palettes = p.palettes;
            engine.comp.looks = p.looks;
            // (The stage before takes its own with it.)
            engine.comp.director.stage_looks = p.stage_looks;
            engine.comp.director.group_rules = p.group_rules;
            engine.comp.director.off_groups.clear();
            Some(format!("Loaded {}", path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()))
        }
        _ => Some("That file isn't a Kickline stage profile.".into()),
    }
}

/// The example stage: left and right LED panels, a centre matrix, a
/// triangle and a square, all on one H807SA, with groups, layers aimed at
/// them and a look for every part of a song.
pub fn example_show() -> crate::show::Project {
    let mut o = AdvancedOutput { aspect: 16.0 / 9.0, ..Default::default() };
    let aspect = o.aspect;
    o.lumiverses.push(Lumiverse::new("H807SA", 0));
    o.types.push(FixtureType::new("LED panel 16x32", 16, 32, "RGB"));
    o.types.push(FixtureType::new("LED matrix 32x16", 32, 16, "RGB"));
    o.types.push(FixtureType::new("Pixel strip 60 RGB", 60, 1, "RGB"));
    o.types.push(FixtureType::new("Pixel strip 30 RGB", 30, 1, "RGB"));
    // H807SA set to 4 universes per output: output N starts on universe 4(N-1).
    let fx = |name: &str, type_id: usize, out: u16, address: u16, x: f32, y: f32, w: f32, h: f32, rot: f32, snake: bool, groups: &[&str]| Fixture {
        name: name.into(),
        type_id,
        lumiverse: 0,
        address,
        x,
        y,
        w,
        h,
        rotation: rot,
        snake,
        reverse: false,
        universe_offset: (out - 1) * 4,
        path_order: 0,
        path_reverse: false,
        head: Default::default(),
        white: WhiteMode::default(),
        groups: groups.iter().map(|g| g.to_string()).collect(),
    };
    o.fixtures.push(fx("Left panel", 0, 1, 1, 0.09, 0.5, 0.11, 0.8, 0.0, true, &["Left panel", "Panels"]));
    o.fixtures.push(fx("Right panel", 0, 2, 1, 0.91, 0.5, 0.11, 0.8, 0.0, true, &["Right panel", "Panels"]));
    o.fixtures.push(fx("Centre matrix", 1, 3, 1, 0.5, 0.3, 0.36, 0.36, 0.0, true, &["Centre matrix"]));
    // Edges of a shape, in square (pixel) space, as strips.
    let mut edges = |name: &str, type_id: usize, out: u16, px: u16, cx: f32, cy: f32, r: f32, sides: usize, group: &str| {
        let pts: Vec<(f32, f32)> = (0..sides)
            .map(|k| {
                let a = (-90.0f32 + 360.0 * k as f32 / sides as f32 + if sides == 4 { 45.0 } else { 0.0 }).to_radians();
                (cx * aspect + r * a.cos(), cy + r * a.sin())
            })
            .collect();
        for k in 0..sides {
            let (a, b) = (pts[k], pts[(k + 1) % sides]);
            let (mx, my) = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
            let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
            let rot = (b.1 - a.1).atan2(b.0 - a.0).to_degrees();
            let address = 1 + (k as u16) * px * 3;
            o.fixtures.push(fx(&format!("{name} {}", k + 1), type_id, out, address, mx / aspect, my, len / aspect, 0.018, rot, false, &[group, "Shapes"]));
        }
    };
    edges("Triangle", 2, 4, 60, 0.33, 0.73, 0.2, 3, "Triangle");
    edges("Square", 3, 5, 30, 0.67, 0.73, 0.19, 4, "Square");
    o.groups = ["Panels", "Left panel", "Right panel", "Centre matrix", "Shapes", "Triangle", "Square"].iter().map(|s| s.to_string()).collect();
    use lumen_core::StageRole as R;
    for (g, r) in [("Panels", R::Fill), ("Left panel", R::Left), ("Right panel", R::Right), ("Centre matrix", R::Centre), ("Shapes", R::Outline), ("Triangle", R::Outline), ("Square", R::Outline)] {
        o.roles.set(g, Some(r));
    }

    let mut c = Composition::demo();
    c.layers.clear();
    let cols = c.columns;
    let strip = |name: &str| StripClip::presets().into_iter().find(|(n, _)| *n == name).map(|(_, s)| Generator::Strip(s)).unwrap();
    let mut layer = |name: &str, target: Option<&str>, clips: Vec<(&str, Generator)>, looks: [LayerLook; 5]| {
        let mut l = lumen_core::Layer::new(name, cols);
        l.target = target.map(|s| s.to_string());
        for (i, (n, g)) in clips.into_iter().enumerate() {
            l.clips[i] = Some(Clip::new(n, g));
        }
        l.looks = looks;
        c.layers.push(l);
    };
    use LayerLook::{Play, Stop};
    let s = |k: u8| Paint::Slot(k);
    // Order of looks: Groove, Melodic, Build-up, Pause, Drop.
    layer(
        "Shapes",
        Some("Shapes"),
        vec![("Meteor", strip("Meteor")), ("Fill to the bar", strip("Fill to the bar")), ("Hi-hat sparkle", strip("Hi-hat sparkle")), ("Kick burst", strip("Kick burst"))],
        [Play(0), Play(1), Play(2), Stop, Play(3)],
    );
    layer(
        "Centre",
        Some("Centre matrix"),
        vec![
            ("Radar", Generator::Radar { color: s(2), beats_per_turn: 4.0, tail: 0.3 }),
            ("Plasma", Generator::Plasma { scale: 1.0, speed: 0.5 }),
            ("Up / down", Generator::Scanner { color: s(1), beats: 2.0, width: 0.2 }),
            ("Kick flash", Generator::AudioFlash { band: lumen_core::AudioBand::Kick, color: Paint::WHITE }),
        ],
        [Play(0), Play(1), Play(2), Stop, Play(3)],
    );
    layer(
        "Panels",
        Some("Panels"),
        vec![
            ("Left / right", Generator::LeftRight { color: s(0), beats: 4.0, width: 0.3 }),
            ("Twinkle", Generator::Twinkle { color: s(3), density: 0.3, per_beat: 1.0 }),
            ("Sweep in", Generator::Sweep { color: s(1), beats: 1.0, width: 0.2, inward: true }),
            ("Beat pulse", Generator::BeatPulse { color: s(0), per_beat: 1.0, fade: 0.5 }),
            ("Wipe", Generator::Wipe { color: s(2), beats: 4.0 }),
        ],
        [Play(0), Play(1), Play(2), Stop, Play(3)],
    );
    layer(
        "Background",
        None,
        vec![("Palette wash", Generator::PaletteWash { beats_per_cycle: 16.0 }), ("Deep colour", Generator::Solid { color: s(3) })],
        [Play(0), Play(1), Stop, Stop, Play(1)],
    );
    for l in &mut c.layers {
        l.blend = lumen_core::BlendMode::Add;
    }
    if let Some(bg) = c.layers.last_mut() {
        bg.blend = lumen_core::BlendMode::Normal;
        bg.opacity = 0.35;
    }
    c.looks = Looks { auto: true, palette: [Some(0), Some(1), Some(2), None, Some(0)], level: [0.8, 0.6, 0.9, 0.1, 1.0] };
    c.apply_look(Section::Groove);
    crate::show::Project { composition: c, output: o }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// From the review: "With four RGB pars, each light is a dot a few pixels
    /// wide in a preview 890 pixels wide."
    #[test]
    fn a_par_fills_its_box_and_a_strip_stays_dots() {
        let whole = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(890.0, 500.0));
        let light = |w: f32, h: f32| Fixture { w, h, ..AdvancedOutput::demo().fixtures[0].clone() };
        let par = FixtureType::new("Par", 1, 1, "RGB");
        assert!(lens(&light(0.1, 0.18), &par, whole) > 35.0, "a par");
        let bar = FixtureType::new("Bar", 8, 1, "RGB");
        let r = lens(&light(0.4, 0.09), &bar, whole);
        assert!(r > 15.0 && r * 2.0 < 890.0 * 0.4 / 8.0 + 1.0, "a bar's lamps lie side by side: {r}");
        assert_eq!(lens(&light(0.4, 0.09), &FixtureType::new("Strip", 60, 1, "RGB"), whole), 0.0);
        // And the picture has room for all of it.
        let mut o = AdvancedOutput::demo();
        o.types = vec![par];
        o.fixtures = vec![Fixture { type_id: 0, x: 0.1, y: 0.5, ..light(0.2, 0.3) }, Fixture { type_id: 0, x: 0.9, y: 0.5, ..light(0.2, 0.3) }];
        let b = lights_box(&o);
        assert!(b[0] <= 0.0 && b[2] >= 1.0, "{b:?}");
    }


    /// In the softer theme a light that was off was drawn dark grey, and one
    /// nearly off black: the dragon's eyes were two holes in the stage.
    #[test]
    fn a_light_barely_on_is_never_drawn_darker_than_one_that_is_off() {
        let off = Color32::from_rgb(36, 41, 52);
        let sum = |c: Color32| c.r() as u32 + c.g() as u32 + c.b() as u32;
        assert_eq!(lamp([0, 0, 0], off), off);
        for v in 0..=255u8 {
            assert!(sum(lamp([v, v, v], off)) >= sum(off), "{v}");
        }
        assert!(sum(lamp([10, 0, 0], off)) + 20 > sum(off));
        assert_eq!(lamp([255, 0, 0], off), Color32::from_rgb(255, 0, 0));
    }

    #[test]
    fn example_stage_is_addressed_like_an_h807sa() {
        let p = example_show();
        let o = &p.output;
        // Every output's first pixel is channel 1 of universe 4 x (output - 1).
        let starts: Vec<(u16, u16)> = o.fixtures.iter().filter(|f| f.address == 1).map(|f| (f.universe_offset, f.address)).collect();
        assert_eq!(starts, vec![(0, 1), (4, 1), (8, 1), (12, 1), (16, 1)]);
        // Nothing spills into the next output's universes.
        for f in &o.fixtures {
            for s in o.layout(f) {
                assert!(s.universe_offset < f.universe_offset + 4, "{} spills", f.name);
            }
        }
        assert_eq!(o.group_members("Triangle").len(), 3);
        assert_eq!(o.group_members("Square").len(), 4);
        assert_eq!(o.group_members("Panels").len(), 2);
        assert!(p.composition.looks.auto);
        // Every layer is aimed at a group that exists.
        for l in &p.composition.layers {
            if let Some(g) = &l.target {
                assert!(o.group_names().contains(g), "{g}");
            }
        }
    }

    /// The face fills the middle third of a wide stage: close up, the box
    /// round it is all that is drawn, and every light is in it.
    #[test]
    fn the_close_up_holds_every_light_and_little_else() {
        let mut o = crate::example_stages::face_show().output;
        let b = lights_box(&o);
        assert!(b[2] - b[0] < 0.6, "{b:?}");
        for f in &o.fixtures {
            for (u, v) in f.pixel_positions(o.aspect, &o.types[f.type_id]) {
                assert!((b[0]..=b[2]).contains(&u) && (b[1]..=b[3]).contains(&v), "{} at {u},{v} is outside {b:?}", f.name);
            }
        }
        // One strip: still a picture with some height. None: the whole stage.
        o.fixtures.truncate(1);
        let b = lights_box(&o);
        let (w, h) = ((b[2] - b[0]) * o.aspect, b[3] - b[1]);
        assert!(w.max(h) / w.min(h) < 4.0, "{w} x {h}");
        o.fixtures.clear();
        assert_eq!(lights_box(&o), [0.0, 0.0, 1.0, 1.0]);
    }

    #[test]
    fn profile_roundtrip() {
        let p = crate::example_stages::dragon_show();
        let prof = StageProfile { kind: PROFILE_KIND.into(), output: p.output.clone(), palettes: p.composition.palettes.clone(), looks: p.composition.looks.clone(), stage_looks: p.composition.director.stage_looks.clone(), group_rules: [("Eyes".to_string(), GroupRules { wash: false, ..Default::default() })].into() };
        let s = serde_json::to_string(&prof).unwrap();
        let back: StageProfile = serde_json::from_str(&s).unwrap();
        assert_eq!(back.output.fixtures.len(), p.output.fixtures.len());
        assert_eq!(back.looks, p.composition.looks);
        assert_eq!(back.stage_looks.len(), 5);
        assert_eq!(back.stage_looks, p.composition.director.stage_looks);
        assert!(!back.group_rules["Eyes"].wash);
        // One saved before there were any still loads.
        let mut old: serde_json::Value = serde_json::from_str(&s).unwrap();
        old.as_object_mut().unwrap().remove("stage_looks").unwrap();
        old.as_object_mut().unwrap().remove("group_rules").unwrap();
        assert!(serde_json::from_value::<StageProfile>(old).unwrap().stage_looks.is_empty());
    }
}
