use crate::util::{band_combo, drop_menu, triangle, Point};
use crate::fx_library_ui::{self, trouble_with, Trouble};
use crate::{theme, View};
use eframe::egui::{Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use lumen_core::{fx, AudioBands, Frame};
use eframe::egui;
use lumen_core::palette::Rgb;
use lumen_core::scenes::shown;
use lumen_core::{AudioBand, AudioLink, BlendMode, Clip, Effect, Generator, Layer, LayerLook, Paint, Palette, Section, Transport, StripClip, StripEffect, StripPixel};

fn c32(c: Rgb) -> Color32 {
    Color32::from_rgb((c[0].clamp(0.0, 1.0) * 255.0) as u8, (c[1].clamp(0.0, 1.0) * 255.0) as u8, (c[2].clamp(0.0, 1.0) * 255.0) as u8)
}

/// Colour button that treats the values as the 0..1 levels sent to the LEDs
/// (egui's own rgb button assumes linear light and shows them too bright).
fn rgb_button(ui: &mut egui::Ui, c: &mut Rgb) -> egui::Response {
    let mut b = c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    let r = ui.color_edit_button_srgb(&mut b);
    if r.changed() {
        *c = b.map(|v| v as f32 / 255.0);
    }
    r
}

fn swatch(ui: &mut egui::Ui, c: Rgb, size: Vec2, selected: bool) -> egui::Response {
    let t = theme::current();
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    ui.painter().rect_filled(r, 3.0, c32(c));
    let stroke = if selected { Stroke::new(2.5, t.text) } else if resp.hovered() { Stroke::new(1.5, t.weak) } else { Stroke::new(1.0, t.line) };
    ui.painter().rect_stroke(r, 3.0, stroke, StrokeKind::Outside);
    resp
}

/// Colour picker for a clip: one of the four palette colours, or a fixed colour.
pub fn paint_edit(ui: &mut egui::Ui, paint: &mut Paint, palette: &[Rgb; 4]) {
    ui.horizontal(|ui| {
        ui.label("Colour");
        for i in 0..4u8 {
            let sel = *paint == Paint::Slot(i);
            if swatch(ui, palette[i as usize], Vec2::new(22.0, 22.0), sel).on_hover_text(format!("Palette colour {} (follows palette changes)", i + 1)).clicked() {
                *paint = Paint::Slot(i);
            }
        }
        ui.separator();
        let mut fixed = paint.resolve(palette);
        let was_fixed = matches!(paint, Paint::Rgb(_));
        let r = rgb_button(ui, &mut fixed).on_hover_text("A fixed colour that ignores the palette");
        if r.changed() || (r.clicked() && !was_fixed) {
            *paint = Paint::Rgb(fixed);
        }
        ui.label(RichText::new(if was_fixed { "fixed" } else { "palette" }).color(theme::current().weak));
    });
}

fn effect_row(ui: &mut egui::Ui, id: (usize, usize), e: &mut Effect) {
    ui.label(e.name());
    match e {
        Effect::Brightness(k) => {
            ui.add(egui::Slider::new(k, 0.0..=2.0));
        }
        Effect::HueShift(h) => {
            ui.add(egui::Slider::new(h, 0.0..=1.0));
        }
        Effect::Invert => {}
        Effect::Pulse { depth, per_beat } => {
            ui.add(egui::Slider::new(depth, 0.0..=1.0).text("depth"));
            ui.add(egui::Slider::new(per_beat, 0.25..=8.0).text("per beat"));
        }
        Effect::AudioBrightness { band, amount } | Effect::AudioHue { band, amount } => {
            band_combo(ui, ("fxband", id), band, false);
            ui.add(egui::Slider::new(amount, 0.0..=1.0).text("amount"));
        }
    }
}

/// The column with each layer's name, lights and level.
const NAME_W: f32 = 172.0;
/// Between the slots, and between the rows.
const SLOT_GAP: f32 = 6.0;
/// The buttons over the columns.
const HEAD_H: f32 = 30.0;

/// One clip slot: a live mini-preview of the clip with its name on top.
/// An effect drawn small (32 × 18), for thumbnails. Strip effects run along
/// four little strips so you can see them move.
pub fn thumb(g: &Generator, beat: f64, audio: &AudioBands, palette: &[Rgb; 4]) -> Frame {
    match g {
        Generator::Strip(sc) => thumb_strips(&|px| sc.shade(px, beat, audio, palette)),
        Generator::Library(c) if c.strip => match c.player(beat, audio, palette) {
            Some(p) => thumb_strips(&|px| p.shade(px)),
            None => Frame::transparent(32, 18),
        },
        _ => {
            let mut f = Frame::transparent(32, 18);
            g.render(&mut f, beat, audio, palette);
            f
        }
    }
}

fn thumb_strips(shade: &dyn Fn(StripPixel) -> lumen_core::Rgba) -> Frame {
    let mut f = Frame::transparent(32, 18);
    for (k, row) in [2usize, 6, 10, 14].into_iter().enumerate() {
        for x in 0..32 {
            let col = shade(StripPixel { fixture: k, fixtures: 4, index: x, count: 32, x: x as f32 / 31.0, y: 0.0 });
            f.pixels[row * 32 + x] = col;
            f.pixels[(row + 1) * 32 + x] = col;
        }
    }
    f
}

/// The same for an effect file, got or not.
pub fn thumb_effect(e: &std::sync::Arc<fx::EffectFile>, settings: &std::collections::BTreeMap<String, f32>, paint: Paint, beat: f64, audio: &AudioBands, palette: &[Rgb; 4]) -> Frame {
    let p = fx::Player::new(e.clone(), settings, paint, beat, audio, palette);
    if e.is_strip() {
        return thumb_strips(&|px| p.shade(px));
    }
    let mut f = Frame::transparent(32, 18);
    p.draw(&mut f);
    f
}

/// Paint a thumbnail frame into `inner`.
pub fn paint_thumb(p: &egui::Painter, inner: Rect, f: &Frame) {
    let (cw, ch) = (inner.width() / f.width as f32, inner.height() / f.height as f32);
    let painter = p.with_clip_rect(inner.shrink(1.0));
    for y in 0..f.height {
        for x in 0..f.width {
            let px = f.get(x, y);
            if px.a <= 0.0 {
                continue;
            }
            let k = px.a.clamp(0.0, 1.0);
            let col = Color32::from_rgb(
                (px.r.clamp(0.0, 1.0) * k * 255.0) as u8,
                (px.g.clamp(0.0, 1.0) * k * 255.0) as u8,
                (px.b.clamp(0.0, 1.0) * k * 255.0) as u8,
            );
            let r = Rect::from_min_size(inner.min + Vec2::new(x as f32 * cw, y as f32 * ch), Vec2::new(cw + 0.5, ch + 0.5));
            painter.rect_filled(r, 0.0, col);
        }
    }
}

fn clip_cell(ui: &mut egui::Ui, size: Vec2, clip: Option<&Clip>, active: bool, color: Color32, beat: f64, audio: &AudioBands, palette: &[Rgb; 4]) -> egui::Response {
    let t = theme::current();
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter_at(rect);
    let radius = CornerRadius::same(t.radius);
    match clip {
        None => {
            let fill = if resp.hovered() { t.raised } else { t.panel };
            p.rect_filled(rect, radius, fill);
            p.rect_stroke(rect.shrink(0.5), radius, Stroke::new(1.0, t.line), StrokeKind::Inside);
            p.text(rect.center(), Align2::CENTER_CENTER, "+", FontId::proportional(t.text_size + 2.0), theme::dim(t.weak, if resp.hovered() { 1.0 } else { 0.5 }));
        }
        Some(c) => {
            // Render the clip itself, small, as its thumbnail.
            let f = thumb(&c.generator, beat, audio, palette);
            let inner = rect;
            p.rect_filled(inner, radius, Color32::BLACK);
            paint_thumb(&p, inner, &f);
            // Name on a dark band at the bottom so it's readable over any colour.
            let band = Rect::from_min_max(egui::pos2(inner.min.x, inner.max.y - (size.y * 0.36).clamp(14.0, 22.0)), inner.max);
            p.rect_filled(band, CornerRadius { nw: 0, ne: 0, sw: t.radius, se: t.radius }, Color32::from_black_alpha(190));
            p.text(
                band.left_center() + Vec2::new(8.0, 0.0),
                Align2::LEFT_CENTER,
                shown(&c.name),
                FontId::proportional(if size.y < 50.0 { t.text_size - 4.0 } else { t.text_size - 2.0 }),
                if active { Color32::WHITE } else { t.text },
            );
            if let Some(bad) = trouble_with(&c.generator) {
                let (text, col) = match bad {
                    Trouble::Missing => ("File missing", t.err),
                    Trouble::Off(_) => ("Too slow: off", t.warn),
                };
                p.text(rect.min + Vec2::new(8.0, 8.0), Align2::LEFT_TOP, text, theme::bold(t.text_size - 3.0), col);
                p.rect_stroke(rect, radius, Stroke::new(1.5, col), StrokeKind::Inside);
            }
            if active {
                p.rect_stroke(rect, radius, Stroke::new(3.0, color), StrokeKind::Inside);
            } else if resp.hovered() {
                p.rect_stroke(rect, radius, Stroke::new(1.5, t.weak), StrokeKind::Inside);
            }
        }
    }
    resp
}

const CHANGE_ON: [Option<AudioBand>; 6] = [None, Some(AudioBand::Bar), Some(AudioBand::Beat), Some(AudioBand::Kick), Some(AudioBand::Snare), Some(AudioBand::HiHat)];

fn change_on_name(b: Option<AudioBand>) -> &'static str {
    match b {
        None => "Only when I pick",
        Some(AudioBand::Bar) => "Bar",
        Some(AudioBand::Beat) => "Beat",
        Some(AudioBand::Kick) => "Kick",
        Some(AudioBand::Snare) => "Snare",
        Some(AudioBand::HiHat) => "Hi-hat",
        Some(_) => "?",
    }
}

const HIT_BANDS: [AudioBand; 5] = [AudioBand::Kick, AudioBand::Snare, AudioBand::HiHat, AudioBand::Beat, AudioBand::Bar];

fn hit_band(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, band: &mut AudioBand, label: &str) {
    ui.horizontal(|ui| {
        ui.label(label);
        egui::ComboBox::from_id_salt(id).selected_text(band.name()).show_ui(ui, |ui| {
            for b in HIT_BANDS {
                ui.selectable_value(band, b, b.name());
            }
        });
    });
}

/// Settings for a strip clip.
fn strip_edit(ui: &mut egui::Ui, id: (usize, usize), sc: &mut StripClip) {
    match &mut sc.effect {
        StripEffect::Meteor { beats, tail, bounce, .. } => {
            ui.add(egui::Slider::new(beats, 0.25..=16.0).logarithmic(true).text("beats per run"));
            ui.add(egui::Slider::new(tail, 0.05..=1.0).text("tail length"));
            ui.checkbox(bounce, "Bounce back");
        }
        StripEffect::Fill { beats, .. } => {
            ui.add(egui::Slider::new(beats, 0.25..=32.0).logarithmic(true).text("beats to fill"));
        }
        StripEffect::Burst { band, .. } => {
            hit_band(ui, ("sb", id), band, "Burst on");
        }
        StripEffect::Segments { count, band, .. } => {
            ui.add(egui::Slider::new(count, 2..=16).text("segments"));
            hit_band(ui, ("ss", id), band, "New segment on");
        }
        StripEffect::Sparkle { density, band, .. } => {
            ui.add(egui::Slider::new(density, 0.05..=1.0).text("density"));
            crate::util::band_combo(ui, ("sp", id), band, false);
        }
        StripEffect::Meter { band, .. } => {
            ui.horizontal(|ui| {
                ui.label("Follows");
                crate::util::band_combo(ui, ("sm", id), band, false);
            });
        }
        StripEffect::Dashes { beats, count, .. } => {
            ui.add(egui::Slider::new(count, 1..=32).text("dashes"));
            ui.add(egui::Slider::new(beats, 0.25..=16.0).logarithmic(true).text("beats per step"));
        }
        StripEffect::Alternate { band, .. } => {
            hit_band(ui, ("sa", id), band, "Swap on");
        }
    }
    ui.separator();
    ui.horizontal(|ui| {
        ui.checkbox(&mut sc.reverse, "Reverse").on_hover_text("Run from the other end");
        ui.checkbox(&mut sc.mirror, "From the middle").on_hover_text("Mirror: run from the middle out to both ends");
    });
    ui.add(egui::Slider::new(&mut sc.stagger, 0.0..=4.0).text("ripple across strips (beats)"))
        .on_hover_text("Start each strip a little later than the one before, so the effect ripples across the rig. 0 = all together.");
}

/// What the settings panel on the right is showing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Inspect {
    Layer(usize),
    Clip(usize, usize),
    Palette,
}

pub struct State {
    pub inspect: Option<Inspect>,
    /// Show the effect browser for the clip being inspected.
    pub browsing: bool,
    /// Colour the browser gives new effects (kept separate from the effect).
    pub paint: Paint,
    /// Effect browser category.
    pub category: usize,
    /// The scenes are open: under the stage in Auto only, in the place of
    /// Auto's card with your layers on top.
    pub tray: bool,
    /// What each part of the rig is doing, over the stage: open or folded away
    /// by hand. (None: open where there is empty room beside the lights.)
    pub rig_open: Option<bool>,
    /// The small moving pictures on the scene tiles.
    pub tiles: crate::perform::Tiles,
}

impl Default for State {
    fn default() -> Self {
        State { inspect: None, browsing: false, paint: Paint::Slot(0), category: 0, tray: false, rig_open: None, tiles: Default::default() }
    }
}

/// Effects by kind, for the browser. Colours are set separately.
pub fn catalog() -> Vec<(&'static str, &'static str, Vec<Generator>)> {
    lumen_core::scenes::catalog_with_library()
}

fn generator_name(g: &Generator) -> String {
    lumen_core::scenes::shown(&lumen_core::scenes::name(g)).into_owned()
}

/// How wide each slot is: the columns share the room, and past a point the grid scrolls sideways.
pub fn slot_width(room: f32, columns: usize) -> f32 {
    let n = columns.max(1) as f32;
    ((room - NAME_W - SLOT_GAP * n) / n).clamp(84.0, 150.0).floor()
}

/// The height the grid would like: the buttons over it, and a row a layer.
pub fn grid_height(layers: usize, slot_h: f32) -> f32 {
    HEAD_H + layers.max(1) as f32 * (slot_h + SLOT_GAP)
}

/// One slot of the grid: the clip's moving picture, and its name under it.
/// The one playing is outlined, on a tint, with a mark before its name.
fn slot(ui: &mut egui::Ui, size: Vec2, clip: Option<&Clip>, playing: bool, now: (f64, &AudioBands, &[Rgb; 4])) -> egui::Response {
    let t = theme::current();
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let r = CornerRadius::same(t.radius + 1);
    let Some(c) = clip else {
        let ink = if resp.hovered() { t.text } else { theme::mix(t.panel, t.weak, 0.6) };
        let e = rect.shrink(1.0);
        let edge = [e.left_top(), e.right_top(), e.right_bottom(), e.left_bottom(), e.left_top()];
        p.extend(egui::Shape::dashed_line(&edge, Stroke::new(1.0, theme::mix(t.panel, t.weak, if resp.hovered() { 0.8 } else { 0.35 })), 4.0, 3.0));
        p.text(rect.center(), Align2::CENTER_CENTER, "+", FontId::proportional(t.text_size + 2.0), ink);
        return resp;
    };
    p.rect_filled(rect, r, if playing { theme::mix(t.panel, t.accent, 0.18) } else if resp.hovered() { t.hover } else { t.raised });
    let foot = 24.0;
    let pic = Rect::from_min_max(rect.min + Vec2::splat(5.0), egui::pos2(rect.right() - 5.0, rect.bottom() - foot));
    p.rect_filled(pic, 3.0, Color32::BLACK);
    paint_thumb(&p, pic, &thumb(&c.generator, now.0, now.1, now.2));
    let y = rect.bottom() - foot / 2.0;
    let mut x = rect.left() + 6.0;
    if playing {
        triangle(&p, egui::pos2(x + 4.0, y), 9.0, Point::Right, t.accent);
        x += 13.0;
    }
    let (word, ink) = match trouble_with(&c.generator) {
        Some(Trouble::Missing) => ("File missing".into(), t.err),
        Some(Trouble::Off(_)) => ("Too slow: off".into(), t.warn),
        None => (shown(&c.name), if playing { t.accent } else { t.text }),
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
    if playing {
        p.rect_stroke(rect, r, Stroke::new(2.0, t.accent), StrokeKind::Inside);
    }
    resp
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

pub fn add_layer(app: &mut View) {
    let (n, cols) = (app.e.comp.layers.len() + 1, app.e.comp.columns);
    app.e.comp.layers.insert(0, Layer::new(format!("Layer {n}"), cols));
    // (What was being looked at has moved down one.)
    app.s.play.inspect = None;
}

/// Your layers: a row each, with its name, its lights and its level, and its
/// clips in columns. `title` heads the names ("1 · On top: yours").
pub fn grid(app: &mut View, ui: &mut egui::Ui, slot_h: f32, title: Option<&str>) {
    let t = theme::current();
    let (mut trigger, mut column, mut inspect, mut browse_slot, mut add) = (None, None, None, None, false);
    let cols = app.e.comp.columns;
    let beat = app.e.comp.beat;
    let audio = app.e.comp.audio;
    let palette = app.e.comp.palettes.current(beat);
    let selected = app.s.play.inspect;
    let groups = app.e.output.group_names();
    let cell = Vec2::new(slot_width(ui.available_width(), cols), slot_h);
    egui::ScrollArea::both().id_salt("layers_grid").auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(SLOT_GAP);
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(NAME_W, HEAD_H), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_size(Vec2::new(NAME_W, HEAD_H));
                ui.spacing_mut().button_padding.x = 7.0;
                if let Some(title) = title {
                    ui.label(RichText::new(title).font(theme::bold(t.text_size - 3.0)).color(t.accent));
                }
                let w = if title.is_some() { 0.0 } else { 104.0 };
                let b = egui::Button::new(RichText::new("+ Layer").font(theme::bold(t.text_size - if title.is_some() { 4.0 } else { 2.0 }))).min_size(Vec2::new(w, HEAD_H));
                add = ui.add(b).on_hover_text("Add an empty layer on top").clicked();
            });
            for c in 0..cols {
                let any = app.e.comp.layers.iter().any(|l| l.clips.get(c).is_some_and(|x| x.is_some()));
                if column_button(ui, c, Vec2::new(cell.x, HEAD_H), any).on_hover_text("Play this column on every layer").clicked() {
                    column = Some(c);
                }
            }
        });
        if app.e.comp.layers.is_empty() {
            ui.add_space(6.0);
            let line = if title.is_some() { "No layers of yours yet. Add one and give it an effect: it plays on top of Auto." } else { "No layers yet. Click a look below and it fills three layers for you, or add one and pick its effects." };
            ui.label(RichText::new(line).color(t.weak).size(t.text_size - 1.0));
        }
        for li in 0..app.e.comp.layers.len() {
            let layer = &mut app.e.comp.layers[li];
            let local = (beat - layer.trigger_beat).max(0.0);
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(Vec2::new(NAME_W, slot_h), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_min_size(Vec2::new(NAME_W, slot_h));
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add_space((slot_h - 56.0).max(0.0) / 2.0);
                    if layer_head(ui, layer, li, &groups, selected == Some(Inspect::Layer(li))) {
                        inspect = Some(Inspect::Layer(li));
                    }
                });
                for ci in 0..layer.clips.len() {
                    let active = layer.active == Some(ci);
                    let playing = active && !layer.bypass;
                    let r = slot(ui, cell, layer.clips[ci].as_ref(), playing, (if active { local } else { beat }, &audio, &palette));
                    if selected == Some(Inspect::Clip(li, ci)) {
                        ui.painter().rect_stroke(r.rect.expand(1.0), t.radius + 2, Stroke::new(1.5, t.text), StrokeKind::Outside);
                    }
                    if layer.clips[ci].is_none() {
                        if r.on_hover_text("Add an effect").clicked() {
                            browse_slot = Some((li, ci));
                        }
                        continue;
                    }
                    if r.secondary_clicked() || r.double_clicked() {
                        inspect = Some(Inspect::Clip(li, ci));
                    }
                    if r.on_hover_text("Click to play it, right-click to change it").clicked() {
                        trigger = Some((li, ci));
                    }
                }
            });
        }
    });
    if add {
        add_layer(app);
    }
    if let Some((l, c)) = trigger {
        app.e.comp.trigger(l, c);
    }
    if let Some(c) = column {
        app.e.comp.trigger_column(c);
    }
    if let Some(i) = inspect {
        app.s.play.inspect = Some(i);
        app.s.play.browsing = false;
    }
    if let Some((l, c)) = browse_slot {
        app.s.play.inspect = Some(Inspect::Clip(l, c));
        app.s.play.browsing = true;
    }
}

/// A layer's own part of its row: its name (click it for its settings), the
/// lights it plays on, its level, and its mute. True when its settings are asked for.
fn layer_head(ui: &mut egui::Ui, layer: &mut Layer, li: usize, groups: &[String], selected: bool) -> bool {
    let t = theme::current();
    let mut open = false;
    ui.horizontal(|ui| {
        ui.set_min_height(26.0);
        ui.allocate_ui_with_layout(Vec2::new(NAME_W - 76.0, 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(NAME_W - 76.0);
            let ink = if selected { t.accent } else if layer.bypass { t.weak } else { t.text };
            let name = egui::Label::new(RichText::new(&layer.name).font(theme::bold(t.text_size - 1.0)).color(ink)).truncate().sense(Sense::click());
            open = ui.add(name).on_hover_text("Layer settings").on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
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
            ui.spacing_mut().slider_width = NAME_W - 84.0;
            ui.add(egui::Slider::new(&mut layer.opacity, 0.0..=1.0).show_value(false)).on_hover_text("This layer's level");
            ui.add_sized([36.0, 20.0], egui::Label::new(RichText::new(format!("{:.0}%", layer.opacity * 100.0)).font(theme::bold(t.text_size - 4.0))));
            let m = egui::Button::new(RichText::new("M").font(theme::bold(t.text_size - 4.0)).color(if layer.bypass { t.on_accent } else { t.weak }))
                .fill(if layer.bypass { t.warn } else { t.raised })
                .min_size(Vec2::new(22.0, 20.0));
            if ui.add(m).on_hover_text("Mute this layer").clicked() {
                layer.bypass = !layer.bypass;
            }
        });
    });
    open
}

const CHANGE_LABEL: &str = "Change";

/// The palettes, Next, when it changes, and Edit, along one line. The
/// swatches take the width the buttons leave, so all of them stay in sight.
pub fn palette_row(app: &mut View, ui: &mut egui::Ui) {
    let t = theme::current();
    let beat = app.e.comp.beat;
    let pals = &mut app.e.comp.palettes;
    let mut pick = None;
    let mut edit = false;
    let size = t.text_size - 2.0;
    let word = |s: &str| RichText::new(s).font(theme::bold(size));
    let h = 32.0;
    ui.spacing_mut().item_spacing.x = 7.0;
    ui.spacing_mut().interact_size.y = h;
    let n = pals.list.len().max(1) as f32;
    // What the three controls after the swatches need.
    let width = |ui: &egui::Ui, s: &str| ui.painter().layout_no_wrap(s.to_string(), theme::bold(size), t.text).size().x;
    let after = width(ui, "Next ›") + width(ui, change_on_name(pals.advance_on)) + width(ui, "Edit") + 20.0 * 3.0 + 26.0 + 7.0 * 3.0;
    // (In a narrow window the swatches need the room more than their name does.)
    if ui.available_width() - after - width(ui, "Colours") > n * 23.0 {
        ui.label(word("Colours"));
    }
    let room = (ui.available_width() - after).max(60.0);
    let chip = Vec2::new((room / n - 7.5).clamp(16.0, 44.0), 26.0);
    egui::ScrollArea::horizontal().id_salt("palettes").max_width(room).show(ui, |ui| {
        ui.horizontal(|ui| {
            // (Room for the ring round the first one.)
            ui.add_space(3.0);
            for (i, p) in pals.list.iter().enumerate() {
                if palette_chip(ui, p, i == pals.active, chip).on_hover_text(&p.name).clicked() {
                    pick = Some(i);
                }
            }
        });
    });
    if ui.add(egui::Button::new(word("Next ›")).min_size(Vec2::new(0.0, h))).on_hover_text("Move to the next palette").clicked() {
        pick = Some(pals.active + 1);
    }
    egui::ComboBox::from_id_salt("pal_change_on")
        .width(0.0)
        .selected_text(word(change_on_name(pals.advance_on)))
        .show_ui(ui, |ui| {
            for b in CHANGE_ON {
                ui.selectable_value(&mut pals.advance_on, b, change_on_name(b));
            }
        })
        .response
        .on_hover_text("When the colours change");
    if ui.add(egui::Button::new(word("Edit")).min_size(Vec2::new(0.0, h))).on_hover_text("Edit the colours").clicked() {
        edit = true;
    }
    if let Some(i) = pick {
        pals.select(i, beat);
    }
    if edit {
        app.s.play.inspect = Some(Inspect::Palette);
    }
}

fn palette_chip(ui: &mut egui::Ui, p: &Palette, active: bool, size: Vec2) -> egui::Response {
    let t = theme::current();
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    let w = r.width() / 4.0;
    for (k, c) in p.colors.iter().enumerate() {
        let cr = Rect::from_min_size(r.min + Vec2::new(k as f32 * w, 0.0), Vec2::new(w, r.height()));
        let rad = CornerRadius { nw: if k == 0 { 3 } else { 0 }, sw: if k == 0 { 3 } else { 0 }, ne: if k == 3 { 3 } else { 0 }, se: if k == 3 { 3 } else { 0 } };
        ui.painter().rect_filled(cr, rad, c32(*c));
    }
    let stroke = if active { Stroke::new(2.5, t.text) } else if resp.hovered() { Stroke::new(1.5, t.weak) } else { Stroke::new(1.0, t.line) };
    ui.painter().rect_stroke(r, 3.0, stroke, StrokeKind::Outside);
    resp
}

/// The right-hand panel on the Play screen when something is selected.
/// Returns false when it should close.
pub fn inspector(app: &mut View, ui: &mut egui::Ui, groups: &[String]) -> bool {
    let t = theme::current();
    let Some(what) = app.s.play.inspect else { return false };
    let mut open = true;
    let title = match what {
        Inspect::Layer(l) => app.e.comp.layers.get(l).map(|l| l.name.clone()).unwrap_or_default(),
        Inspect::Clip(l, c) => match app.e.comp.layers.get(l).and_then(|x| x.clips.get(c)) {
            Some(Some(clip)) if !app.s.play.browsing => shown(&clip.name).into_owned(),
            Some(_) => "Add an effect".into(),
            None => String::new(),
        },
        Inspect::Palette => "Colours".into(),
    };
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(theme::bold(t.text_size + 2.0)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("×").on_hover_text("Close").clicked() {
                open = false;
            }
        });
    });
    ui.separator();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match what {
        Inspect::Layer(l) if l < app.e.comp.layers.len() => layer_inspector(app, ui, l, groups),
        Inspect::Clip(l, c) if l < app.e.comp.layers.len() && c < app.e.comp.columns => clip_inspector(app, ui, l, c),
        Inspect::Palette => palette_editor(app, ui),
        _ => open = false,
    });
    open
}

fn section_label(ui: &mut egui::Ui, s: &str) {
    let t = theme::current();
    ui.add_space(8.0);
    ui.label(RichText::new(s).font(theme::bold(t.text_size - 1.0)).color(t.weak));
}

fn layer_inspector(app: &mut View, ui: &mut egui::Ui, li: usize, groups: &[String]) {
    let t = theme::current();
    let mut remove = false;
    let mut stop = false;
    let cols = app.e.comp.columns;
    let layer = &mut app.e.comp.layers[li];
    let side = ui.max_rect().left();
    egui::Grid::new(("layer_grid", li)).num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
        ui.label(RichText::new("Name").color(t.weak));
        ui.text_edit_singleline(&mut layer.name);
        ui.end_row();
        ui.label(RichText::new("Opacity").color(t.weak));
        ui.add(egui::Slider::new(&mut layer.opacity, 0.0..=1.0).show_value(false));
        ui.end_row();
        ui.label(RichText::new("Mix").color(t.weak));
        egui::ComboBox::from_id_salt(("blend", li)).selected_text(layer.blend.name()).show_ui(ui, |ui| {
            for m in BlendMode::ALL {
                ui.selectable_value(&mut layer.blend, m, m.name());
            }
        });
        ui.end_row();
        ui.label(RichText::new("Lights").color(t.weak)).on_hover_text("Which fixtures this layer lights. Make groups under Design.");
        let label = layer.target.clone().unwrap_or_else(|| "All fixtures".into());
        egui::ComboBox::from_id_salt(("target", li)).selected_text(label).show_ui(ui, |ui| {
            ui.selectable_value(&mut layer.target, None, "All fixtures");
            for g in groups {
                ui.selectable_value(&mut layer.target, Some(g.clone()), g);
            }
            if groups.is_empty() {
                ui.weak("No groups yet: make them under Design");
            }
        });
        ui.end_row();
        ui.label(RichText::new("Deck").color(t.weak)).on_hover_text("A and B are sides of the crossfader on the Play screen. Both ignores it.");
        ui.horizontal(|ui| {
            for (d, n) in [(lumen_core::Deck::Both, "Both"), (lumen_core::Deck::A, "A"), (lumen_core::Deck::B, "B")] {
                ui.selectable_value(&mut layer.deck, d, n);
            }
        });
        ui.end_row();
        ui.label(RichText::new("Reacts to").color(t.weak));
        ui.horizontal(|ui| {
            let mut link = layer.audio_opacity.unwrap_or(AudioLink { band: AudioBand::Bass, amount: 1.0 });
            let label = layer.audio_opacity.map(|l| l.band.name()).unwrap_or("Nothing");
            let mut on = layer.audio_opacity.is_some();
            egui::ComboBox::from_id_salt(("oplink", li)).width(90.0).selected_text(label).show_ui(ui, |ui| {
                if ui.selectable_label(!on, "Nothing").clicked() {
                    on = false;
                }
                for b in AudioBand::ALL {
                    if ui.selectable_label(on && link.band == b, b.name()).clicked() {
                        on = true;
                        link.band = b;
                    }
                }
            });
            if on {
                ui.spacing_mut().slider_width = 70.0;
                ui.add(egui::Slider::new(&mut link.amount, 0.0..=1.0).show_value(false)).on_hover_text("How much the music drives opacity");
            }
            layer.audio_opacity = on.then_some(link);
        });
        ui.end_row();
        ui.label(RichText::new("Next clip on").color(t.weak));
        let label = layer.advance_on.map(|b| b.name()).unwrap_or("Off");
        egui::ComboBox::from_id_salt(("adv", li)).selected_text(label).show_ui(ui, |ui| {
            ui.selectable_value(&mut layer.advance_on, None, "Off");
            for b in AudioBand::HITS {
                ui.selectable_value(&mut layer.advance_on, Some(b), b.name());
            }
        });
        ui.end_row();
        ui.label(RichText::new("Modifiers").color(t.weak));
        let name = layer.name.clone();
        let w = ui.available_width().clamp(100.0, 190.0);
        crate::modifiers_ui::button(ui, ("layer", li), &name, "None", w, crate::modifiers_ui::Opens::LeftOf(side), &mut layer.modifiers);
        ui.end_row();
    });

    section_label(ui, "In each part of the song");
    ui.weak("Used when Auto looks is on (Music card).");
    egui::Grid::new(("looks", li)).num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
        for s in Section::ALL {
            let [r, g, b] = s.color();
            ui.label(RichText::new(s.name()).color(c32([r, g, b])));
            let cur = &mut layer.looks[s.index()];
            let name = |l: &LayerLook, layer_clips: &Vec<Option<Clip>>| match l {
                LayerLook::Keep => "Keep playing".to_string(),
                LayerLook::Stop => "Off".to_string(),
                LayerLook::Play(c) => layer_clips.get(*c).and_then(|x| x.as_ref()).map(|x| format!("{} · {}", c + 1, shown(&x.name))).unwrap_or_else(|| format!("Column {}", c + 1)),
            };
            let text = name(cur, &layer.clips);
            egui::ComboBox::from_id_salt(("look", li, s.index())).width(150.0).selected_text(text).show_ui(ui, |ui| {
                ui.selectable_value(cur, LayerLook::Keep, "Keep playing");
                ui.selectable_value(cur, LayerLook::Stop, "Off");
                for c in 0..cols {
                    if let Some(Some(clip)) = layer.clips.get(c) {
                        ui.selectable_value(cur, LayerLook::Play(c), format!("{} · {}", c + 1, shown(&clip.name)));
                    }
                }
            });
            ui.end_row();
        }
    });

    section_label(ui, &format!("Effects ({})", layer.effects.len()));
    let mut rm = None;
    for (ei, e) in layer.effects.iter_mut().enumerate() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().slider_width = 90.0;
            effect_row(ui, (li, ei), e);
            if ui.small_button("×").clicked() {
                rm = Some(ei);
            }
        });
    }
    if let Some(i) = rm {
        layer.effects.remove(i);
    }
    ui.menu_button("+ Add effect", |ui| {
        let list = [
            Effect::Brightness(1.0),
            Effect::HueShift(0.0),
            Effect::Invert,
            Effect::Pulse { depth: 0.8, per_beat: 1.0 },
            Effect::AudioBrightness { band: AudioBand::Bass, amount: 1.0 },
            Effect::AudioHue { band: AudioBand::HighMid, amount: 0.5 },
        ];
        for e in list {
            if ui.button(e.name()).clicked() {
                layer.effects.push(e);
                ui.close();
            }
        }
    });
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        if ui.button("Stop layer").clicked() {
            stop = true;
        }
        if ui.button(RichText::new("Remove layer").color(t.err)).clicked() {
            remove = true;
        }
    });
    if stop {
        app.e.comp.stop(li);
    }
    if remove {
        app.e.comp.layers.remove(li);
        app.s.play.inspect = None;
    }
}

fn clip_inspector(app: &mut View, ui: &mut egui::Ui, li: usize, ci: usize) {
    let t = theme::current();
    let beat = app.e.comp.beat;
    let audio = app.e.comp.audio;
    let palette = app.e.comp.palettes.current(beat);
    let empty = app.e.comp.layers[li].clips[ci].is_none();
    if empty || app.s.play.browsing {
        let shown = app.s.fx.shown();
        let mut library = false;
        egui::Frame::new().stroke(Stroke::new(1.0, t.accent)).corner_radius(t.radius).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("Effects library").font(theme::bold(t.text_size)));
                fx_library_ui::new_badge(ui, shown.new_ones());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    library = ui.button("Open").on_hover_text("More effects, without updating Kickline").clicked();
                });
            });
        });
        if library {
            fx_library_ui::open(app, None);
        }
        if crate::maker_ui::make_your_own(ui, ui.available_width()) {
            crate::maker_ui::open(app, empty.then_some((li, ci)));
        }
        let own: Vec<_> = shown.items.iter().filter(|i| i.status == crate::fx_library::Status::Yours).cloned().collect();
        let picked = browser(ui, app, beat, &audio, &palette, &own);
        if let Some((name, g)) = picked {
            app.e.comp.layers[li].clips[ci] = Some(Clip::new(name, g));
            app.e.comp.trigger(li, ci);
            app.s.play.browsing = false;
        }
        if !empty && ui.button("Back to settings").clicked() {
            app.s.play.browsing = false;
        }
        return;
    }
    if let Some(g) = app.e.comp.layers[li].clips[ci].as_ref().map(|c| c.generator.clone()) {
        effect_trouble(app, ui, &g);
    }
    let mut clear = false;
    let mut play = false;
    let slot = &mut app.e.comp.layers[li].clips[ci];
    let Some(clip) = slot else { return };
    ui.horizontal(|ui| {
        ui.label(RichText::new("Name").color(t.weak));
        ui.text_edit_singleline(&mut clip.name);
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("Effect: {}", generator_name(&clip.generator))).color(t.weak));
        if ui.button("Change…").clicked() {
            app.s.play.browsing = true;
        }
    });
    if let Some(paint) = clip.generator.paint_mut() {
        section_label(ui, "Colour");
        paint_edit(ui, paint, &palette);
    }
    section_label(ui, "Settings");
    gen_edit(ui, (li, ci), &mut clip.generator);
    section_label(ui, "Playback");
    transport_edit(ui, clip);
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        if ui.button("Play").clicked() {
            play = true;
        }
        if ui.button(RichText::new("Clear slot").color(t.err)).clicked() {
            clear = true;
        }
    });
    if clear {
        *slot = None;
        if app.e.comp.layers[li].active == Some(ci) {
            app.e.comp.stop(li);
        }
        app.s.play.inspect = None;
    }
    if play {
        app.e.comp.trigger(li, ci);
    }
}

/// A clip whose effect is missing or switched off: why, and the way out.
fn effect_trouble(app: &mut View, ui: &mut egui::Ui, g: &Generator) {
    let t = theme::current();
    let Generator::Library(c) = g else { return };
    let Some(bad) = trouble_with(g) else { return };
    let shown = app.s.fx.shown();
    let item = shown.items.iter().find(|i| i.id == c.id && i.status == crate::fx_library::Status::New);
    let listed = item.is_some();
    match bad {
        Trouble::Missing => {
            fx_library_ui::notice(ui, t.err, |ui| {
                ui.label(RichText::new("This clip is dark: its effect is missing").font(theme::bold(t.text_size)).color(t.err));
                ui.label(missing_note(&c.name, listed));
                ui.label(RichText::new("The other clips play as usual, and this one's settings are kept.").color(t.weak).size(t.text_size - 2.0));
            });
            if listed {
                let may = !app.s.fx.in_show_mode() || item.is_some_and(|i| i.effect.is_some());
                if fx_library_ui::main_button(ui, &format!("Get {}", c.name), ui.available_width(), may).on_disabled_hover_text(crate::fx_library::SHOW_MODE).clicked() {
                    app.s.fx.ask(crate::fx_library::Ask::Get(c.id.clone()));
                }
            } else if ui.button("Open the Effects library").clicked() {
                fx_library_ui::open(app, None);
            }
            if let Some(Err(e)) = &shown.note {
                ui.colored_label(t.err, e);
            }
        }
        Trouble::Off(why) => {
            fx_library_ui::notice(ui, t.warn, |ui| {
                ui.label(RichText::new(format!("{} is switched off", c.name)).font(theme::bold(t.text_size)).color(t.warn));
                ui.label(format!("{why}. The rest of the show carried on."));
                if ui.button("Try again").clicked() {
                    fx::registry::try_again(&c.id);
                }
            });
        }
    }
}

fn missing_note(name: &str, listed: bool) -> String {
    if listed {
        format!("Missing effect: {name}. Get it from the library.")
    } else {
        format!("Missing effect: {name}. Put its file back in your Effects folder, or look for it in the library.")
    }
}

/// Speed, loop or one-shot, and fades for one clip.
fn transport_edit(ui: &mut egui::Ui, clip: &mut Clip) {
    ui.horizontal(|ui| {
        ui.label("Speed");
        for (label, v) in [("¼×", 0.25), ("½×", 0.5), ("1×", 1.0), ("2×", 2.0), ("4×", 4.0)] {
            if ui.selectable_label((clip.speed - v).abs() < 1e-3, label).clicked() {
                clip.speed = v;
            }
        }
    })
    .response
    .on_hover_text("How fast this clip runs against the tempo.");
    ui.add(egui::Slider::new(&mut clip.speed, 0.0625..=16.0).logarithmic(true).text("speed ×"));
    ui.horizontal(|ui| {
        ui.selectable_value(&mut clip.transport, Transport::Loop, "Loop");
        ui.selectable_value(&mut clip.transport, Transport::OneShot, "One-shot")
            .on_hover_text("Plays once from the trigger, then goes dark until it is triggered again.");
    });
    if clip.transport == Transport::OneShot {
        ui.add(egui::Slider::new(&mut clip.length_beats, 0.5..=64.0).text("length (beats)"));
    }
    ui.add(egui::Slider::new(&mut clip.fade_in, 0.0..=16.0).text("fade in (beats)"));
    ui.add(egui::Slider::new(&mut clip.fade_out, 0.0..=16.0).text("fade out (beats)"))
        .on_hover_text("At the end of a one-shot, and when the clip is stopped.");
}

/// Settings for an effect, without its colour (that's set separately).
fn gen_edit(ui: &mut egui::Ui, id: (usize, usize), g: &mut Generator) {
    let beats = |ui: &mut egui::Ui, v: &mut f32, label: &str| {
        ui.add(egui::Slider::new(v, 0.25..=32.0).logarithmic(true).text(label));
    };
    match g {
        Generator::Strip(sc) => strip_edit(ui, id, sc),
        Generator::Solid { .. } => {
            ui.weak("One colour everywhere.");
        }
        Generator::PaletteWash { beats_per_cycle } => {
            ui.weak("The four palette colours, blending into each other.");
            beats(ui, beats_per_cycle, "beats to drift");
        }
        Generator::Rainbow { scale, beats_per_cycle } => {
            ui.add(egui::Slider::new(scale, 0.1..=4.0).text("size"));
            beats(ui, beats_per_cycle, "beats per cycle");
        }
        Generator::Plasma { scale, speed } => {
            ui.add(egui::Slider::new(scale, 0.1..=4.0).text("size"));
            ui.add(egui::Slider::new(speed, 0.0..=4.0).text("speed"));
        }
        Generator::Chase { width, beats_per_cycle, .. } => {
            ui.add(egui::Slider::new(width, 0.02..=1.0).text("width"));
            beats(ui, beats_per_cycle, "beats per run");
        }
        Generator::Strobe { per_beat, duty, .. } => {
            ui.add(egui::Slider::new(per_beat, 0.25..=8.0).text("flashes per beat"));
            ui.add(egui::Slider::new(duty, 0.05..=0.95).text("on time"));
        }
        Generator::AudioFlash { band, .. } => {
            ui.horizontal(|ui| {
                ui.label("Follows");
                band_combo(ui, ("flashband", id), band, false);
            });
        }
        Generator::Bands => {
            ui.weak("Sub, bass, low mid, high mid and highs as coloured bars.");
        }
        Generator::Radar { beats_per_turn, tail, .. } => {
            beats(ui, beats_per_turn, "beats per turn");
            ui.add(egui::Slider::new(tail, 0.02..=1.0).text("tail"));
        }
        Generator::LeftRight { beats: b, width, .. } | Generator::Scanner { beats: b, width, .. } => {
            beats(ui, b, "beats there and back");
            ui.add(egui::Slider::new(width, 0.02..=1.0).text("width"));
        }
        Generator::Sweep { beats: b, width, inward, .. } => {
            beats(ui, b, "beats per sweep");
            ui.add(egui::Slider::new(width, 0.02..=1.0).text("width"));
            ui.horizontal(|ui| {
                ui.selectable_value(inward, true, "Inwards");
                ui.selectable_value(inward, false, "Outwards");
            });
        }
        Generator::Wipe { beats: b, .. } => beats(ui, b, "beats to fill and clear"),
        Generator::BeatPulse { per_beat, fade, .. } => {
            ui.add(egui::Slider::new(per_beat, 0.25..=4.0).text("pulses per beat"));
            ui.add(egui::Slider::new(fade, 0.05..=1.0).text("fade"));
        }
        Generator::Twinkle { density, per_beat, .. } => {
            ui.add(egui::Slider::new(density, 0.05..=1.0).text("how many"));
            ui.add(egui::Slider::new(per_beat, 0.25..=8.0).text("changes per beat"));
        }
        Generator::Breathe { beats: b, .. } => beats(ui, b, "beats per breath"),
        Generator::Checker { beats: b, .. } => beats(ui, b, "beats between swaps"),
        Generator::Burst { per_beat, .. } => {
            ui.add(egui::Slider::new(per_beat, 0.25..=4.0).text("rings per beat"));
        }
        Generator::Throb { .. } | Generator::Grow { .. } => {
            ui.label("Follows the bass.");
        }
        Generator::Library(c) => {
            let Some(e) = fx::registry::ready(&c.id) else { return };
            ui.weak(&e.about);
            for s in &e.settings {
                // Only written when it's moved: looking at a clip isn't changing the show.
                let mut v = c.settings.get(&s.id).copied().unwrap_or(s.default);
                if ui.add(egui::Slider::new(&mut v, s.min..=s.max).text(&s.name)).changed() {
                    c.settings.insert(s.id.clone(), v);
                }
            }
        }
    }
}

/// Pick an effect: categories of live tiles, colour chosen on its own.
fn browser(ui: &mut egui::Ui, app: &mut View, beat: f64, audio: &AudioBands, palette: &[Rgb; 4], own: &[crate::fx_library::Item]) -> Option<(String, Generator)> {
    let t = theme::current();
    let mut cat = catalog();
    // The user's own have a place of their own, last.
    let mine: Vec<Generator> = own.iter().filter_map(|i| fx::registry::ready(&i.id)).map(|e| Generator::Library(fx::LibraryClip::new(&e))).collect();
    let yours = if mine.is_empty() { usize::MAX } else { cat.len() };
    if !mine.is_empty() {
        cat.push(("Yours", "Effects you made or added, on this Mac", mine));
    }
    let mut picked = None;
    ui.add_space(4.0);
    let st = &mut app.s.play;
    paint_edit(ui, &mut st.paint, palette);
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        for (i, (name, _, _)) in cat.iter().enumerate() {
            ui.selectable_value(&mut st.category, i, *name);
        }
    });
    let at = st.category.min(cat.len() - 1);
    let (_, note, list) = &cat[at];
    let paint = st.paint;
    ui.label(RichText::new(*note).color(t.weak).size(t.text_size - 2.0));
    ui.add_space(4.0);
    let w = ((ui.available_width() - 12.0) / 2.0).floor();
    let size = Vec2::new(w, (w * 0.55).round());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        for g in list {
            let name = generator_name(g);
            let mut g = g.clone();
            if let Some(p) = g.paint_mut() {
                *p = paint;
            }
            let clip = Clip::new(name.clone(), g.clone());
            let r = clip_cell(ui, size, Some(&clip), false, t.accent, beat, audio, palette);
            if let Generator::Library(c) = &g {
                crate::maker_ui::mark(ui, r.rect, if own.iter().any(|i| i.id == c.id) { "Yours" } else { "Library" });
            }
            if r.on_hover_text("Use this effect").clicked() {
                picked = Some((name, g.clone()));
            }
            if at == yours {
                // Beside each of the user's own: what can be done with it.
                let item = own.iter().find(|i| matches!(&g, Generator::Library(c) if c.id == i.id));
                ui.vertical(|ui| {
                    ui.set_width(w);
                    if let Some((i, e)) = item.and_then(|i| Some((i, i.effect.clone()?))) {
                        ui.label(RichText::new(&e.about).color(t.weak).size(t.text_size - 3.0));
                        crate::maker_ui::own_buttons(app, ui, &e, i.file.as_deref());
                    }
                });
            }
        }
    });
    picked
}

fn palette_editor(app: &mut View, ui: &mut egui::Ui) {
    let t = theme::current();
    let beat = app.e.comp.beat;
    let pals = &mut app.e.comp.palettes;
    let mut pick = None;
    ui.horizontal_wrapped(|ui| {
        for (i, p) in pals.list.iter().enumerate() {
            if palette_chip(ui, p, i == pals.active, Vec2::new(56.0, 22.0)).on_hover_text(&p.name).clicked() {
                pick = Some(i);
            }
        }
    });
    ui.add_space(6.0);
    if let Some(p) = pals.list.get_mut(pals.active) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Name").color(t.weak));
            ui.text_edit_singleline(&mut p.name);
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Colours").color(t.weak));
            for c in p.colors.iter_mut() {
                rgb_button(ui, c);
            }
        });
    }
    ui.horizontal(|ui| {
        if ui.button("Duplicate").on_hover_text("Copy this palette to make your own").clicked() {
            if let Some(p) = pals.list.get(pals.active).cloned() {
                pals.list.insert(pals.active + 1, Palette { name: format!("{} copy", p.name), ..p });
                pick = Some(pals.active + 1);
            }
        }
        if pals.list.len() > 1 && ui.button("Remove").clicked() {
            pals.list.remove(pals.active);
            pals.active = pals.active.min(pals.list.len() - 1);
        }
    });
    section_label(ui, "Changing palettes");
    egui::Grid::new("pal_grid").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
        ui.label(RichText::new(CHANGE_LABEL).color(t.weak));
        egui::ComboBox::from_id_salt("pal_change_on2").selected_text(change_on_name(pals.advance_on)).show_ui(ui, |ui| {
            for b in CHANGE_ON {
                ui.selectable_value(&mut pals.advance_on, b, change_on_name(b));
            }
        });
        ui.end_row();
        if pals.advance_on.is_some() {
            ui.label(RichText::new("Every").color(t.weak));
            ui.add(egui::DragValue::new(&mut pals.every).range(1..=64));
            ui.end_row();
        }
        ui.label(RichText::new("Fade").color(t.weak));
        ui.add(egui::DragValue::new(&mut pals.fade_beats).range(0.0..=16.0).speed(0.05).suffix(" beats"));
        ui.end_row();
    });
    if let Some(i) = pick {
        pals.select(i, beat);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx_folder::testing::*;

    #[test]
    fn a_missing_clip_says_so() {
        let d = scratch();
        got(&d.0, FIRE);
        load_now(&d.0);
        let g = Generator::Library(fx::LibraryClip::new(&fx::registry::ready("fire").unwrap()));
        assert!(trouble_with(&g).is_none());
        fx::registry::switch_off("fire", "Too slow for this Mac");
        assert!(matches!(trouble_with(&g), Some(Trouble::Off(_))));
        fx::registry::replace_all(vec![]);
        assert!(matches!(trouble_with(&g), Some(Trouble::Missing)));
        assert_eq!(missing_note("Fire", true), "Missing effect: Fire. Get it from the library.");
    }
}
