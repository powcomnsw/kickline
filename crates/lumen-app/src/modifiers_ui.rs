//! The modifiers of a look, a group in a look, or a layer: one button that says
//! which are on, and one small panel that it opens. The same in all three places.

use crate::widgets::choice;
use crate::theme;
use eframe::egui::{self, RectAlign, RichText, Sense, Vec2};
use lumen_core::{Mirror, Modifiers};
use std::hash::Hash;

const LABEL_W: f32 = 100.0;
const PANEL_W: f32 = 350.0;

/// Where the panel goes: clear of what is being changed.
#[derive(Clone, Copy)]
pub enum Opens {
    Below,
    /// Left of this place across the window.
    LeftOf(f32),
}

/// The button, `wide` across, and the panel while it is open. `of`: what they
/// are on, for the panel's title. `none`: what it says when there are none.
/// True when something was changed.
pub fn button(ui: &mut egui::Ui, id: impl Hash + std::fmt::Debug, of: &str, none: &str, wide: f32, open: Opens, m: &mut Modifiers) -> bool {
    let t = theme::current();
    let words = m.words();
    ui.push_id(("modifiers", id), |ui| {
        let (rect, r) = ui.allocate_exact_size(Vec2::new(wide, 28.0), Sense::click());
        let is_open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&r));
        let says = if words.is_empty() { none } else { &words };
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Modifiers: {says}")));
        ui.painter().rect_filled(rect, t.radius, if is_open || r.hovered() { t.hover } else { t.raised });
        let colour = if words.is_empty() { t.text } else { t.accent };
        let mut job = egui::text::LayoutJob::simple_singleline(says.to_string(), egui::FontId::proportional(t.text_size - 1.0), colour);
        job.wrap = egui::text::TextWrapping::truncate_at_width(wide - 32.0);
        let g = ui.painter().layout_job(job);
        ui.painter().galley(egui::pos2(rect.left() + 9.0, rect.center().y - g.size().y / 2.0), g, colour);
        let c = egui::pos2(rect.right() - 13.0, rect.center().y);
        let points = vec![c + Vec2::new(-4.5, -3.0), c + Vec2::new(4.5, -3.0), c + Vec2::new(0.0, 3.5)];
        ui.painter().add(egui::Shape::convex_polygon(points, colour, egui::Stroke::NONE));
        let r = r.on_hover_text(if words.is_empty() { "Put something on top of the effect: mirror, rotate, trails and more".to_string() } else { format!("On top of the effect: {words}") });
        let was = *m;
        let frame = egui::Frame::popup(ui.style()).fill(t.panel).stroke(theme::edge()).corner_radius(t.radius + 2).inner_margin(egui::Margin::same(12));
        let (align, gap) = match open {
            Opens::Below => (RectAlign::BOTTOM_END, 8.0),
            Opens::LeftOf(x) => (RectAlign::LEFT_END, rect.left() - x + 8.0),
        };
        egui::Popup::from_toggle_button_response(&r).align(align).gap(gap).width(PANEL_W).frame(frame).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.set_width(PANEL_W);
            panel(ui, of, m);
        });
        *m != was
    })
    .inner
}

/// A name and its control. What it does is said over the name: over a slider it would hide the next one.
fn row<T>(ui: &mut egui::Ui, name: &str, tip: &str, add: impl FnOnce(&mut egui::Ui) -> T) -> T {
    let t = theme::current();
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(LABEL_W, 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(LABEL_W);
            ui.label(RichText::new(name).color(t.weak)).on_hover_text(tip);
        });
        ui.push_id(name, add).inner
    })
    .inner
}

fn panel(ui: &mut egui::Ui, of: &str, m: &mut Modifiers) {
    let t = theme::current();
    let size = t.text_size - 2.0;
    ui.spacing_mut().item_spacing.y = 5.0;
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add_enabled(!m.is_none(), egui::Button::new(RichText::new("Reset").size(size))).clicked() {
                *m = Modifiers::default();
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(format!("Modifiers: {of}")).font(theme::bold(t.text_size + 1.0))).truncate());
            });
        });
    });
    let tip = |x: Mirror| match x {
        Mirror::Off => "As it is",
        Mirror::Sides => "The left and right of the stage are each other's picture",
        Mirror::UpDown => "The top and bottom are each other's picture",
        Mirror::Both => "Both",
    };
    if let Some(x) = row(ui, "Mirror", "Two sides of the stage as each other's picture", |ui| choice(ui, m.mirror, &Mirror::ALL.map(|x| (x, x.name(), tip(x))), size)) {
        m.mirror = x;
    }
    let turns = [(0, "Off", "As it is"), (1, "90°", "A quarter turn clockwise: what went to the right goes down"), (2, "180°", "Upside down"), (3, "270°", "A quarter turn the other way: what went to the right goes up")];
    if let Some(x) = row(ui, "Rotate", "Turns the effect, clockwise", |ui| choice(ui, m.rotate, &turns, size)) {
        m.rotate = x;
    }
    let ways = [(false, "Off", "As it is"), (true, "On", "What went to the right goes to the left. An effect that moves up and down turns round with Rotate, 180°.")];
    if let Some(x) = row(ui, "Reverse", "The other way round", |ui| choice(ui, m.reverse, &ways, size)) {
        m.reverse = x;
    }
    let times = [(1, "Off", "Once, as it is"), (2, "2", "Twice, side by side and above each other"), (3, "3", "Three times"), (4, "4", "Four times")];
    if let Some(x) = row(ui, "Repeat", "The effect several times over, in each group", |ui| choice(ui, m.repeat, &times, size)) {
        m.repeat = x;
    }
    ui.spacing_mut().slider_width = 164.0;
    row(ui, "Zoom", "How many times as large", |ui| ui.add(egui::Slider::new(&mut m.zoom, 1.0..=4.0).step_by(0.1).fixed_decimals(1).suffix("×")));
    percent(ui, "Pump on kick", &mut m.pump, "How much larger still on each kick");
    percent(ui, "Trails", &mut m.trails, "How long light stays behind what moves");
    let chops = [(0, "Off", "Not chopped"), (1, "1", "On and off once a beat"), (2, "2", "Twice a beat"), (4, "4", "Four times a beat")];
    if let Some(x) = row(ui, "Chops a beat", "On and off so many times a beat", |ui| choice(ui, m.chop, &chops, size)) {
        m.chop = x;
    }
    ui.label(RichText::new("They go on top of the effect. Flash-safe still limits chops. Rotate does nothing along a single strip.").color(t.weak).size(size - 1.0));
}

fn percent(ui: &mut egui::Ui, name: &str, x: &mut f32, tip: &str) {
    let mut p = (*x * 100.0).round();
    if row(ui, name, tip, |ui| ui.add(egui::Slider::new(&mut p, 0.0..=100.0).integer().suffix("%"))).changed() {
        *x = p / 100.0;
    }
}
