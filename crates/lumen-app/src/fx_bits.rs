//! What every page that shows effects has in common: their small moving
//! pictures, the colour to pick for one, and the buttons and notes beside it.

use crate::engine::Engine;
use crate::fx_library::Ask;
use crate::places::{Go, Nav};
use crate::{paths, theme};
use eframe::egui::{self, Color32, CornerRadius, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use lumen_core::fx::{self, EffectFile};
use lumen_core::palette::Rgb;
use lumen_core::{AudioBands, Frame, Generator, Paint, StripPixel};

pub fn c32(c: Rgb) -> Color32 {
    Color32::from_rgb((c[0].clamp(0.0, 1.0) * 255.0) as u8, (c[1].clamp(0.0, 1.0) * 255.0) as u8, (c[2].clamp(0.0, 1.0) * 255.0) as u8)
}

/// Colour button that treats the values as the 0..1 levels sent to the LEDs
/// (egui's own rgb button assumes linear light and shows them too bright).
pub fn rgb_button(ui: &mut egui::Ui, c: &mut Rgb) -> egui::Response {
    let mut b = c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    let r = ui.color_edit_button_srgb(&mut b);
    if r.changed() {
        *c = b.map(|v| v as f32 / 255.0);
    }
    r
}

pub fn swatch(ui: &mut egui::Ui, c: Rgb, size: Vec2, selected: bool) -> egui::Response {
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

/// The same, but never a black square: under what it shows now lies, dimmer,
/// the moment it has most to show. (Between two kicks a kick effect is dark,
/// and nothing told it from the others.)
pub fn thumb_lit(g: &Generator, beat: f64, audio: &AudioBands, palette: &[Rgb; 4], under: f32) -> Frame {
    let mut f = thumb(g, beat, audio, palette);
    let still = fullest(g, palette);
    for (now, most) in f.pixels.iter_mut().zip(&still.pixels) {
        // (As they come out on the black under them.)
        let up = |a: f32, b: f32| (a * now.a).max(b * most.a * under);
        *now = lumen_core::Rgba { r: up(now.r, most.r), g: up(now.g, most.g), b: up(now.b, most.b), a: 1.0 };
    }
    f
}

/// The moment of a bar in which an effect has most to show, with everything in the music at its height.
/// Worked out once for each effect as it is set, in these colours.
pub fn fullest(g: &Generator, palette: &[Rgb; 4]) -> std::rc::Rc<Frame> {
    use std::hash::{Hash, Hasher};
    thread_local!(static KEPT: std::cell::RefCell<std::collections::HashMap<u64, std::rc::Rc<Frame>>> = Default::default());
    let mut h = std::hash::DefaultHasher::new();
    format!("{g:?}{palette:?}").hash(&mut h);
    let key = h.finish();
    if let Some(f) = KEPT.with_borrow(|k| k.get(&key).cloned()) {
        return f;
    }
    let bright = |f: &Frame| f.pixels.iter().map(|p| p.a * p.r.max(p.g).max(p.b)).sum::<f32>();
    let loud = AudioBands { values: [1.0; 11], hits: [1; 5], raw: [1.0; 6] };
    let best = (0..16).map(|k| thumb(g, k as f64 * 0.25 + 0.05, &loud, palette)).max_by(|a, b| bright(a).total_cmp(&bright(b))).expect("sixteen of them");
    let best = std::rc::Rc::new(best);
    KEPT.with_borrow_mut(|k| {
        // (Dragging a slider makes a new one each time.)
        if k.len() > 200 {
            k.clear();
        }
        k.insert(key, best.clone());
    });
    best
}

pub fn thumb_strips(shade: &dyn Fn(StripPixel) -> lumen_core::Rgba) -> Frame {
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

pub fn wide(ui: &mut egui::Ui, width: f32, on: bool, b: egui::Button) -> egui::Response {
    ui.add_enabled_ui(on, |ui| ui.add_sized(Vec2::new(width, 28.0), b)).inner
}

/// A button filled with the accent colour.
pub fn main_button(ui: &mut egui::Ui, text: &str, width: f32, on: bool) -> egui::Response {
    let t = theme::current();
    let b = egui::Button::new(RichText::new(text).font(theme::bold(t.text_size)).color(if on { t.on_accent } else { t.weak }))
        .fill(if on { t.accent } else { t.raised });
    wide(ui, width, on, b)
}

/// A coloured box with a line or two in it.
pub fn notice(ui: &mut egui::Ui, color: Color32, add: impl FnOnce(&mut egui::Ui)) {
    let t = theme::current();
    egui::Frame::new().fill(t.panel).stroke(Stroke::new(1.0, color)).corner_radius(t.radius + 2).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
    ui.add_space(6.0);
}

pub fn new_badge(ui: &mut egui::Ui, n: usize) {
    let t = theme::current();
    if n > 0 {
        egui::Frame::new().fill(t.accent).corner_radius(CornerRadius::same(9)).inner_margin(egui::Margin::symmetric(8, 1)).show(ui, |ui| {
            ui.label(RichText::new(format!("{n} new")).font(theme::bold(t.text_size - 3.0)).color(t.on_accent));
        });
    }
}

/// Used by the Play page: why a clip's effect isn't showing, and what to do.
pub enum Trouble {
    Missing,
    Off(String),
}

pub fn trouble_with(g: &lumen_core::Generator) -> Option<Trouble> {
    let lumen_core::Generator::Library(c) = g else { return None };
    match lumen_core::fx::registry::get(&c.id) {
        lumen_core::fx::State::Missing => Some(Trouble::Missing),
        lumen_core::fx::State::Off { why, .. } => Some(Trouble::Off(why)),
        // The file is another kind of effect now.
        lumen_core::fx::State::Ready(e) if e.is_strip() != c.strip => Some(Trouble::Missing),
        _ => None,
    }
}

/// "Make your own", for the effect browser and the library page.
pub fn make_your_own(ui: &mut egui::Ui, width: f32) -> bool {
    main_button(ui, "+ Make your own", width, true).on_hover_text("Pick a shape, movement and colours. No code").clicked()
}

/// A small mark in the corner of a tile.
pub fn mark(ui: &egui::Ui, tile: egui::Rect, text: &str) {
    let t = theme::current();
    let b = egui::Rect::from_min_size(egui::pos2(tile.max.x - 52.0, tile.min.y + 5.0), Vec2::new(47.0, 16.0));
    ui.painter().rect_filled(b, CornerRadius::same(8), Color32::from_black_alpha(190));
    ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, text, theme::bold(t.text_size - 4.0), Color32::WHITE);
}

/// Buttons for one of the user's own effects.
pub fn own_buttons(engine: &mut Engine, fx: &crate::fx_library::Handle, nav: &mut Nav, ui: &mut egui::Ui, e: &EffectFile, file: Option<&str>) {
    let made_here = e.recipe().is_some();
    ui.horizontal_wrapped(|ui| {
        let why = "This one wasn't made in Kickline's effect maker";
        if ui.add_enabled(made_here, egui::Button::new("Edit")).on_disabled_hover_text(why).clicked() {
            nav.go(Go::Change { effect: Box::new(e.clone()), copy: false });
        }
        if ui.add_enabled(made_here, egui::Button::new("Make a copy")).on_disabled_hover_text(why).clicked() {
            nav.go(Go::Change { effect: Box::new(e.clone()), copy: true });
        }
        if let Some(f) = file {
            if ui.button("Share file").on_hover_text("Shows the file. Send it to a friend, and they drop it on Kickline").clicked() {
                paths::reveal(&paths::effects_dir().join(f));
            }
        }
        let may = !fx.in_show_mode();
        let t = theme::current();
        if ui.add_enabled(may, egui::Button::new(RichText::new("Remove").color(t.err))).on_hover_text("Clips that use it go dark. The file is kept").on_disabled_hover_text("Not in Show mode").clicked() {
            fx.ask(Ask::Remove(e.id.clone()));
            engine.comp.director.library_effects.retain(|x| *x != e.id);
        }
    });
}
