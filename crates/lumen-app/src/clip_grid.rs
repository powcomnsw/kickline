//! Your layers on the Live page: a row each, with its name, its lights and its
//! level, and its clips in columns. A clip is played with a click and dragged
//! to another slot; a layer is dragged up or down by the dots before its name.

use crate::engine::Engine;
use crate::clips::Inspect;
use crate::fx_bits::{paint_thumb, thumb_lit, trouble_with, Trouble};
use crate::util::{drop_menu, triangle, Point};
use crate::{theme};
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use lumen_core::drive::{Moment, LEVEL};
use lumen_core::grid::{Slot, MOST_COLUMNS};
use lumen_core::palette::Rgb;
use lumen_core::scenes::shown;
use lumen_core::{fx, AudioBands, Clip, Generator, Launch, Layer};

/// The column with each layer's name, lights and level.
const NAME_W: f32 = 172.0;
/// What the lines round the tiles add: the last row was cut off by as much.
const EDGES: f32 = 9.0;
/// Between the slots, and between the rows.
pub const SLOT_GAP: f32 = 6.0;
/// The buttons over the columns.
const HEAD_H: f32 = 30.0;
/// The button after them that adds one.
const PLUS_W: f32 = 30.0;

/// How wide each slot is: the columns share the room, and past a point the grid scrolls sideways.
pub fn slot_width(room: f32, columns: usize) -> f32 {
    let n = columns.max(1) as f32;
    ((room - NAME_W - PLUS_W - SLOT_GAP * (n + 1.0)) / n).clamp(84.0, 150.0).floor()
}

/// The height the grid would like: the buttons over it, and a row a layer.
pub fn grid_height(layers: usize, slot_h: f32) -> f32 {
    HEAD_H + EDGES + layers.max(1) as f32 * (slot_h + SLOT_GAP)
}

/// What is being dragged.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Held {
    Clip(Slot),
    Layer(usize),
}

/// The moment the clips' pictures are of.
#[derive(Clone, Copy)]
struct Now<'a> {
    beat: f64,
    audio: &'a AudioBands,
    colours: &'a [Rgb; 4],
    /// For the settings that move by themselves.
    at: &'a Moment,
}

/// How a slot is drawn.
#[derive(Clone, Copy, Default)]
struct Shown {
    playing: bool,
    hovered: bool,
    /// It starts on the next beat or bar: how much of the wait is over.
    waits: Option<f32>,
}

/// An empty slot: a dashed edge, and a + for adding an effect.
fn paint_empty(p: &egui::Painter, rect: Rect, hovered: bool) {
    let t = theme::current();
    let ink = if hovered { t.text } else { theme::mix(t.panel, t.weak, 0.6) };
    let e = rect.shrink(1.0);
    let edge = [e.left_top(), e.right_top(), e.right_bottom(), e.left_bottom(), e.left_top()];
    p.extend(egui::Shape::dashed_line(&edge, Stroke::new(1.0, theme::mix(t.panel, t.weak, if hovered { 0.8 } else { 0.35 })), 4.0, 3.0));
    p.text(rect.center(), Align2::CENTER_CENTER, "+", FontId::proportional(t.text_size + 2.0), ink);
}

/// A clip: its moving picture, and its name under it. The one playing is
/// outlined, on a tint, with a mark before its name.
fn paint_clip(p: &egui::Painter, rect: Rect, c: &Clip, how: Shown, now: Now) {
    let t = theme::current();
    let r = CornerRadius::same(t.radius + 1);
    p.rect_filled(rect, r, if how.playing { theme::mix(t.panel, t.accent, 0.18) } else if how.hovered { t.hover } else { t.raised });
    let foot = 24.0;
    let pic = Rect::from_min_max(rect.min + Vec2::splat(5.0), egui::pos2(rect.right() - 5.0, rect.bottom() - foot));
    p.rect_filled(pic, 3.0, Color32::BLACK);
    paint_thumb(p, pic, &thumb_lit(&c.now(now.at), now.beat, now.audio, now.colours, if how.playing { 0.3 } else { 0.7 }));
    let y = rect.bottom() - foot / 2.0;
    let mut x = rect.left() + 6.0;
    if how.playing {
        triangle(p, egui::pos2(x + 4.0, y), 9.0, Point::Right, t.accent);
        x += 13.0;
    }
    let (word, ink) = match trouble_with(&c.generator) {
        Some(Trouble::Missing) => ("File missing".into(), t.err),
        Some(Trouble::Off(_)) => ("Too slow: off".into(), t.warn),
        None => (shown(&c.name), if how.playing { t.accent } else { t.text }),
    };
    let mut job = egui::text::LayoutJob::simple_singleline(word.into_owned(), theme::bold(t.text_size - 3.5), ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.right() - 5.0 - x);
    let g = p.layout_job(job);
    p.galley(egui::pos2(x, y - g.size().y / 2.0), g, ink);
    if strobes(&c.generator) {
        let g = p.layout_no_wrap("strobe".into(), FontId::proportional(t.text_size - 5.0), theme::mix(t.err, Color32::WHITE, 0.25));
        let b = Rect::from_min_size(egui::pos2(pic.right() - g.size().x - 12.0, pic.top() + 3.0), g.size() + Vec2::new(9.0, 3.0));
        p.rect_filled(b, 3.0, Color32::from_black_alpha(210));
        p.rect_stroke(b, 3.0, Stroke::new(1.0, t.err), StrokeKind::Inside);
        p.galley(b.min + Vec2::new(4.5, 1.5), g, t.err);
    }
    if how.playing {
        p.rect_stroke(rect, r, Stroke::new(2.0, t.accent), StrokeKind::Inside);
    }
    if let Some(k) = how.waits {
        paint_wait(p, rect, pic, k);
    }
}

/// A clip that starts on the next beat or bar: a dashed edge, and a line that fills up to it.
pub fn paint_wait(p: &egui::Painter, rect: Rect, pic: Rect, k: f32) {
    let t = theme::current();
    let e = rect.shrink(1.0);
    let edge = [e.left_top(), e.right_top(), e.right_bottom(), e.left_bottom(), e.left_top()];
    p.extend(egui::Shape::dashed_line(&edge, Stroke::new(2.0, t.accent), 6.0, 4.0));
    let bar = pic.with_min_y(pic.bottom() - 5.0);
    p.rect_filled(bar, 0.0, Color32::BLACK);
    p.rect_filled(bar.with_max_x(bar.left() + bar.width() * k.clamp(0.0, 1.0)).with_min_y(bar.top() + 1.0), 0.0, t.accent);
}

/// Flashes hard: Flash-safe keeps Auto off these, but not you.
fn strobes(g: &Generator) -> bool {
    match g {
        Generator::Library(c) => fx::registry::ready(&c.id).is_some_and(|e| e.tags.strobe),
        _ => lumen_core::scenes::tags_for(&lumen_core::scenes::name(g)).strobe,
    }
}

/// A button over a column, or in the scenes: plays that column on every layer.
pub fn column_button(ui: &mut egui::Ui, column: usize, size: Vec2, on: bool) -> egui::Response {
    let t = theme::current();
    let r = ui.add_enabled(on, egui::Button::new("").min_size(size));
    let ink = if on { t.text } else { theme::mix(t.panel, t.weak, 0.5) };
    let c = r.rect.center();
    triangle(ui.painter(), c - Vec2::new(7.0, 0.0), 10.0, Point::Right, ink);
    ui.painter().text(c + Vec2::new(3.0, 0.0), Align2::LEFT_CENTER, format!("{}", column + 1), theme::bold(t.text_size - 2.0), ink);
    r
}

pub fn add_layer(engine: &mut Engine, play: &mut crate::clips::State) {
    let (n, cols) = (engine.comp.layers.len() + 1, engine.comp.columns);
    engine.comp.layers.insert(0, Layer::new(format!("Layer {n}"), cols));
    // (What was being looked at has moved down one.)
    play.inspect = None;
}

/// What is asked of the grid this frame, done once all of it is drawn.
#[derive(Default)]
struct Asked {
    add_layer: bool,
    play: Option<Slot>,
    column: Option<usize>,
    inspect: Option<Inspect>,
    browse: Option<Slot>,
    /// A clip put down: from, to, and whether a copy.
    put: Option<(Slot, Slot, bool)>,
    /// A layer put in the gap that many from the top.
    layer: Option<(usize, usize)>,
    /// Solo this layer (or let it go), and whether along with others.
    solo: Option<(usize, bool)>,
    add_column: Option<usize>,
    remove_column: Option<usize>,
}

/// Where the settings panel looks now that clips and layers have moved:
/// what it showed is what it goes on showing. `None`: that is gone.
fn follow(was: Inspect, moved: impl Fn(Slot) -> Option<Slot>) -> Option<Inspect> {
    match was {
        Inspect::Clip(l, c) => moved((l, c)).map(|(l, c)| Inspect::Clip(l, c)),
        // (A layer's own place is that of its row, whatever the column.)
        Inspect::Layer(l) => moved((l, usize::MAX)).map(|(l, _)| Inspect::Layer(l)),
        Inspect::Palette => Some(was),
    }
}

/// The gap between the rows nearest a height: 0 is over the first.
fn gap_at(rows: &[Rect], y: f32) -> usize {
    rows.iter().filter(|r| r.center().y < y).count()
}

/// Your layers. `title` heads the names ("On top").
pub fn grid(engine: &mut Engine, play: &mut crate::clips::State, ui: &mut egui::Ui, slot_h: f32, title: Option<&str>) {
    let mut asked = Asked::default();
    egui::ScrollArea::both().id_salt("layers_grid").auto_shrink([false, false]).show(ui, |ui| rows(engine, play, ui, slot_h, title, &mut asked));
    if asked.add_layer {
        add_layer(engine, play);
    }
    if let Some((l, c)) = asked.play {
        engine.comp.launch_clip(l, c);
    }
    if let Some(c) = asked.column {
        engine.comp.launch_column(c);
    }
    if let Some((l, too)) = asked.solo {
        engine.comp.solo(l, too);
    }
    if let Some(i) = asked.inspect {
        play.inspect = Some(i);
        play.browsing = false;
    }
    if let Some((l, c)) = asked.browse {
        play.inspect = Some(Inspect::Clip(l, c));
        play.browsing = true;
    }
    rearrange(engine, play, &asked);
}

/// Put down what was dragged, and add or take away a column.
fn rearrange(engine: &mut Engine, play: &mut crate::clips::State, asked: &Asked) {
    let c = &mut engine.comp;
    let look = &mut play.inspect;
    let mut keep = |moved: &dyn Fn(Slot) -> Option<Slot>| *look = look.and_then(|w| follow(w, moved));
    match asked.put {
        Some((from, to, true)) => {
            c.copy_clip(from, to);
        }
        Some((from, to, false)) if c.move_clip(from, to) => keep(&|s| Some(if s == from { to } else if s == to { from } else { s })),
        _ => {}
    }
    if let Some((from, gap)) = asked.layer {
        if let Some(to) = c.move_layer(from, gap) {
            keep(&|(l, x)| {
                let l = match l {
                    l if l == from => to,
                    l if l > from && l <= to => l - 1,
                    l if l < from && l >= to => l + 1,
                    l => l,
                };
                Some((l, x))
            });
        }
    }
    if let Some(at) = asked.add_column {
        if c.add_column(at) {
            keep(&|(l, x)| Some((l, if x != usize::MAX && x >= at { x + 1 } else { x })));
        }
    }
    if let Some(at) = asked.remove_column {
        if c.remove_column(at) {
            keep(&|(l, x)| if x == at { None } else { Some((l, if x != usize::MAX && x > at { x - 1 } else { x })) });
        }
    }
}

fn rows(engine: &mut Engine, play: &mut crate::clips::State, ui: &mut egui::Ui, slot_h: f32, title: Option<&str>, asked: &mut Asked) {
    let t = theme::current();
    let cols = engine.comp.columns;
    let beat = engine.comp.beat;
    let audio = engine.comp.audio;
    let palette = engine.comp.palettes.current(beat);
    let moment = engine.comp.moment();
    let (into, soloed) = (engine.comp.into_the_wait(), engine.comp.soloed());
    let selected = play.inspect;
    let groups = engine.output.group_names();
    let cell = Vec2::new(slot_width(ui.available_width(), cols), slot_h);
    let held = egui::DragAndDrop::payload::<Held>(ui.ctx()).map(|h| *h);
    // (Alt copies on a Mac, Ctrl on Windows: both do on both.)
    let copy = ui.input(|i| i.modifiers.command || i.modifiers.alt);
    let let_go = ui.input(|i| i.pointer.any_released());
    ui.spacing_mut().item_spacing = Vec2::splat(SLOT_GAP);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(NAME_W, HEAD_H), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_size(Vec2::new(NAME_W, HEAD_H));
            // (The name, the button and the menu just fit: the columns begin where the clips under them do.)
            ui.spacing_mut().button_padding.x = if title.is_some() { 5.0 } else { 6.0 };
            if let Some(title) = title {
                ui.label(RichText::new(title).font(theme::bold(t.text_size - 3.0)).color(t.accent));
            }
            let small = t.text_size - if title.is_some() { 4.0 } else { 2.0 };
            let w = if title.is_some() { 0.0 } else { 90.0 };
            let b = egui::Button::new(RichText::new("+ Layer").font(theme::bold(small))).min_size(Vec2::new(w, HEAD_H));
            asked.add_layer = ui.add(b).on_hover_text("Add an empty layer on top").clicked();
            launch_menu(ui, &mut engine.comp.launch, t.text_size - if title.is_some() { 4.5 } else { 3.5 });
        });
        for c in 0..cols {
            let clips = engine.comp.layers.iter().filter(|l| l.clips.get(c).is_some_and(|x| x.is_some())).count();
            let r = column_button(ui, c, Vec2::new(cell.x, HEAD_H), clips > 0);
            // (One with nothing to play hears no clicks: its menu is asked for on top of it.)
            let menu = if clips > 0 { r.clone() } else { ui.interact(r.rect, r.id.with("menu"), Sense::click()) };
            menu.context_menu(|ui| column_menu(ui, c, clips, cols, asked));
            if r.on_hover_text("Play this column on every layer. Right-click to add or remove one.").clicked() {
                asked.column = Some(c);
            }
        }
        let plus = egui::Button::new(RichText::new("+").color(t.weak).size(t.text_size + 2.0)).min_size(Vec2::new(PLUS_W, HEAD_H));
        let r = ui.add_enabled(cols < MOST_COLUMNS, plus).on_hover_text("Add a column");
        // (It has just moved over for the new column: both stay in sight.)
        let more = egui::Id::unique("column_added");
        if ui.data_mut(|d| d.remove_temp::<bool>(more)).unwrap_or(false) {
            r.scroll_to_me(None);
        }
        if r.clicked() {
            asked.add_column = Some(cols);
            ui.data_mut(|d| d.insert_temp(more, true));
        }
    });
    if engine.comp.layers.is_empty() {
        ui.add_space(6.0);
        let line = if title.is_some() { "No layers of yours yet. Add one and give it an effect: it plays on top of Auto." } else { "No layers yet. Click a look below and it fills three layers for you, or add one and pick its effects." };
        ui.label(RichText::new(line).color(t.weak).size(t.text_size - 1.0));
    }
    let mut places = Vec::new();
    for li in 0..engine.comp.layers.len() {
        let layer = &mut engine.comp.layers[li];
        let local = layer.local_beat(beat);
        let seen = !layer.bypass && (layer.solo || !soloed);
        let row = ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(NAME_W, slot_h), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_min_size(Vec2::new(NAME_W, slot_h));
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add_space((slot_h - 56.0).max(0.0) / 2.0);
                layer_head(ui, layer, (li, seen, selected == Some(Inspect::Layer(li))), &groups, &moment, asked);
            });
            for ci in 0..layer.clips.len() {
                let here = (li, ci);
                let active = layer.active == Some(ci);
                let (rect, r) = ui.allocate_exact_size(cell, Sense::click_and_drag());
                let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                if ui.is_rect_visible(rect) {
                    match &layer.clips[ci] {
                        Some(c) => paint_clip(&p, rect, c, Shown { playing: active && seen, hovered: r.hovered(), waits: layer.waiting.filter(|w| w.next.clip == Some(ci)).map(|_| into) }, Now { beat: if active { local } else { beat }, audio: &audio, colours: &palette, at: &moment }),
                        None => paint_empty(&p, rect, r.hovered()),
                    }
                }
                if selected == Some(Inspect::Clip(li, ci)) {
                    ui.painter().rect_stroke(rect.expand(1.0), t.radius + 2, Stroke::new(1.5, t.text), StrokeKind::Outside);
                }
                if let Some(Held::Clip(from)) = held {
                    if from == here && !copy {
                        // (Where it was, until it is put down.)
                        p.rect_filled(rect, t.radius + 1, t.panel.gamma_multiply(0.7));
                    } else if from != here && r.contains_pointer() {
                        let fits = !copy || layer.clips[ci].is_none();
                        let ink = if fits { t.accent } else { t.err };
                        p.rect_filled(rect, t.radius + 1, ink.gamma_multiply(0.18));
                        p.rect_stroke(rect, t.radius + 1, Stroke::new(2.0, ink), StrokeKind::Inside);
                        if !fits {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::NotAllowed);
                        }
                        if let_go {
                            asked.put = Some((from, here, copy));
                        }
                    }
                }
                if layer.clips[ci].is_none() {
                    if held.is_none() && r.on_hover_text("Add an effect").clicked() {
                        asked.browse = Some(here);
                    }
                    continue;
                }
                r.dnd_set_drag_payload(Held::Clip(here));
                if r.secondary_clicked() || r.double_clicked() {
                    asked.inspect = Some(Inspect::Clip(li, ci));
                }
                let r = if held.is_none() { r.on_hover_text(format!("Click to play it, right-click to change it. Drag it to another slot, or with {} held to copy it.", crate::util::CMD)) } else { r };
                if r.clicked() {
                    asked.play = Some(here);
                }
            }
        });
        places.push(row.response.rect);
    }
    let Some(held) = held else { return };
    let Some(at) = ui.ctx().pointer_latest_pos() else { return };
    let over = egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("held_over_the_grid"));
    match held {
        Held::Clip(from) => {
            if let Some(c) = engine.comp.clip_at(from) {
                let rect = Rect::from_min_size(at + Vec2::new(10.0, 8.0), Vec2::new(cell.x, slot_h.min(84.0)));
                let p = ui.ctx().layer_painter(over);
                p.add(egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(190) }.as_shape(rect, t.radius + 1));
                paint_clip(&p, rect, c, Shown { hovered: true, ..Default::default() }, Now { beat, audio: &audio, colours: &palette, at: &moment });
            }
        }
        Held::Layer(from) => {
            let inside = ui.clip_rect().expand(8.0).contains(at);
            let gap = gap_at(&places, at.y);
            if let Some(l) = engine.comp.layers.get(from).filter(|_| inside) {
                let y = match (gap.checked_sub(1).and_then(|k| places.get(k)), places.get(gap)) {
                    (Some(a), Some(b)) => (a.bottom() + b.top()) / 2.0,
                    (Some(a), None) => a.bottom() + SLOT_GAP / 2.0,
                    (None, Some(b)) => b.top() - SLOT_GAP / 2.0,
                    (None, None) => return,
                };
                let wide = places[0].x_range();
                ui.painter().hline(wide, y, Stroke::new(3.0, t.accent));
                let p = ui.ctx().layer_painter(over);
                let g = p.layout_no_wrap(l.name.clone(), theme::bold(t.text_size - 1.0), t.text);
                let tag = Rect::from_min_size(at + Vec2::new(12.0, 6.0), g.size() + Vec2::new(24.0, 14.0));
                p.rect_filled(tag, t.radius, t.hover);
                p.rect_stroke(tag, t.radius, Stroke::new(1.0, t.accent), StrokeKind::Inside);
                p.galley(tag.min + Vec2::new(12.0, 7.0), g, t.text);
                if let_go {
                    asked.layer = Some((from, gap));
                }
            }
        }
    }
    keep_in_sight(ui, at);
}

/// When a clip that is clicked starts.
fn launch_menu(ui: &mut egui::Ui, launch: &mut Launch, size: f32) {
    drop_menu(ui, launch.name(), size, Vec2::new(ui.available_width(), HEAD_H), |ui| {
        ui.set_min_width(230.0);
        for (l, word) in [(Launch::AtOnce, "At once"), (Launch::Beat, "On the next beat"), (Launch::Bar, "On the next bar")] {
            ui.selectable_value(launch, l, word);
        }
    })
    .on_hover_text("When a clip or a column you click starts. A scene or a pad on your controller goes by it too.");
}

/// What is dragged to the edge of the grid brings the rest of it into sight.
fn keep_in_sight(ui: &egui::Ui, at: Pos2) {
    let view = ui.clip_rect();
    if !view.expand(12.0).contains(at) {
        return;
    }
    let near = |low: f32, high: f32, x: f32| if x < low + 24.0 { 9.0 } else if x > high - 24.0 { -9.0 } else { 0.0 };
    let by = Vec2::new(near(view.left(), view.right(), at.x), near(view.top(), view.bottom(), at.y));
    if by != Vec2::ZERO {
        ui.scroll_with_delta(by);
    }
}

fn column_menu(ui: &mut egui::Ui, c: usize, clips: usize, cols: usize, asked: &mut Asked) {
    let t = theme::current();
    ui.set_min_width(190.0);
    if ui.add_enabled(cols < MOST_COLUMNS, egui::Button::new("Add a column before it")).clicked() {
        asked.add_column = Some(c);
        ui.close();
    }
    if ui.add_enabled(cols < MOST_COLUMNS, egui::Button::new("Add a column after it")).clicked() {
        asked.add_column = Some(c + 1);
        ui.close();
    }
    let word = match clips {
        0 => format!("Remove column {}", c + 1),
        1 => format!("Remove column {} and its clip", c + 1),
        n => format!("Remove column {} and its {n} clips", c + 1),
    };
    if ui.add_enabled(cols > 1, egui::Button::new(RichText::new(word).color(t.err))).on_hover_text("Undo brings it back").clicked() {
        asked.remove_column = Some(c);
        ui.close();
    }
}

/// Six dots: what a layer is dragged by.
fn grip(ui: &mut egui::Ui) -> egui::Response {
    let t = theme::current();
    let (rect, r) = ui.allocate_exact_size(Vec2::new(9.0, 24.0), Sense::drag());
    let ink = if r.hovered() || r.dragged() { t.text } else { theme::mix(t.panel, t.weak, 0.6) };
    for k in 0..6 {
        let at = Vec2::new((k % 2) as f32 * 4.5 - 2.25, (k / 2) as f32 * 4.5 - 4.5);
        ui.painter().circle_filled(rect.center() + at, 1.2, ink);
    }
    r.on_hover_cursor(egui::CursorIcon::Grab)
}

/// A layer's own part of its row: its name (click it for its settings, drag it
/// to move the layer), the lights it plays on, its level, its solo and its mute.
/// `seen`: what it plays shows on the lights.
fn layer_head(ui: &mut egui::Ui, layer: &mut Layer, (li, seen, selected): (usize, bool, bool), groups: &[String], now: &Moment, asked: &mut Asked) {
    let t = theme::current();
    ui.horizontal(|ui| {
        ui.set_min_height(26.0);
        ui.allocate_ui_with_layout(Vec2::new(NAME_W - 76.0, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(NAME_W - 76.0);
            grip(ui).on_hover_text("Drag to move this layer up or down").dnd_set_drag_payload(Held::Layer(li));
            let ink = if selected { t.accent } else if seen { t.text } else { t.weak };
            let name = egui::Label::new(RichText::new(&layer.name).font(theme::bold(t.text_size - 1.0)).color(ink)).truncate().sense(Sense::click_and_drag());
            let r = ui.add(name).on_hover_text("Layer settings").on_hover_cursor(egui::CursorIcon::PointingHand);
            r.dnd_set_drag_payload(Held::Layer(li));
            if r.clicked() {
                asked.inspect = Some(Inspect::Layer(li));
            }
        });
        ui.spacing_mut().button_padding = Vec2::new(6.0, 2.0);
        let on = layer.target.clone().unwrap_or_else(|| "All".into());
        let short: String = if on.chars().count() > 6 { on.chars().take(5).chain(['…']).collect() } else { on.clone() };
        drop_menu(ui, &short, t.text_size - 4.0, Vec2::new(66.0, 24.0), |ui| {
            ui.selectable_value(&mut layer.target, None, "All lights");
            for g in groups {
                ui.selectable_value(&mut layer.target, Some(g.clone()), g);
            }
        })
        .on_hover_text(format!("The lights this layer plays on: {}", if layer.target.is_none() { "all of them" } else { on.as_str() }));
    });
    ui.push_id(("layer_head", li), |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().slider_width = NAME_W - 110.0;
            let mut level = layer.level(now);
            let moves = layer.drives.contains_key(LEVEL);
            let r = ui.add_enabled(!moves, egui::Slider::new(&mut level, 0.0..=1.0).show_value(false));
            if r.on_hover_text("This layer's level").on_disabled_hover_text("This layer's level moves by itself: click its name to change that").changed() {
                layer.opacity = level;
            }
            ui.add_sized([36.0, 20.0], egui::Label::new(RichText::new(format!("{:.0}%", level * 100.0)).font(theme::bold(t.text_size - 4.0))));
            let button = |word: &str, lit: Option<Color32>| {
                let ink = if lit.is_some() { t.on_accent } else { t.weak };
                egui::Button::new(RichText::new(word).font(theme::bold(t.text_size - 4.0)).color(ink)).fill(lit.unwrap_or(t.raised)).min_size(Vec2::new(22.0, 20.0))
            };
            if ui.add(button("S", layer.solo.then_some(t.accent))).on_hover_text(format!("Solo: only this layer is seen. With {} held, along with others that are soloed.", crate::util::CMD)).clicked() {
                asked.solo = Some((li, ui.input(|i| i.modifiers.command || i.modifiers.shift)));
            }
            if ui.add(button("M", layer.bypass.then_some(t.warn))).on_hover_text("Mute this layer").clicked() {
                layer.bypass = !layer.bypass;
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The columns share the room, with the button that adds one still in it.
    #[test]
    fn all_the_columns_and_the_button_after_them_fit() {
        for (room, n) in [(860.0, 6), (1200.0, 8), (700.0, 5)] {
            let w = slot_width(room, n);
            let all = NAME_W + n as f32 * (w + SLOT_GAP) + SLOT_GAP + PLUS_W;
            assert!(all <= room && w >= 84.0, "{n} columns take {all} of {room}");
        }
        assert_eq!(slot_width(400.0, 12), 84.0, "no narrower than a name can be read: it scrolls");
    }

    /// The settings on the right are those of the clip that was clicked, also
    /// after it, or another in its place, has been dragged away.
    #[test]
    fn the_settings_shown_go_with_what_they_are_of() {
        let swap = |s: Slot| Some(if s == (0, 1) { (2, 0) } else if s == (2, 0) { (0, 1) } else { s });
        assert_eq!(follow(Inspect::Clip(0, 1), swap), Some(Inspect::Clip(2, 0)));
        assert_eq!(follow(Inspect::Clip(2, 0), swap), Some(Inspect::Clip(0, 1)));
        assert_eq!(follow(Inspect::Layer(2), swap), Some(Inspect::Layer(2)));
        assert_eq!(follow(Inspect::Clip(1, 1), |_| None), None, "its column was removed");
        assert_eq!(follow(Inspect::Palette, |_| None), Some(Inspect::Palette));
    }

    #[test]
    fn a_layer_is_put_in_the_nearest_gap() {
        let rows: Vec<Rect> = (0..3).map(|k| Rect::from_min_size(egui::pos2(0.0, k as f32 * 82.0), Vec2::new(500.0, 76.0))).collect();
        assert_eq!([-20.0, 30.0, 50.0, 130.0, 210.0, 900.0].map(|y| gap_at(&rows, y)), [0, 0, 1, 2, 3, 3]);
    }
}
