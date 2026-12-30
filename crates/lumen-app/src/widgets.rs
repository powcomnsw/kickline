//! Small things to press that several pages have.

use crate::theme;
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, StrokeKind, Vec2};
use lumen_core::playbook::Often;

const BLUE: Color32 = Color32::from_rgb(66, 112, 226);
const ORANGE: Color32 = Color32::from_rgb(255, 160, 62);
const WHITE: Color32 = Color32::from_rgb(245, 240, 230);

/// Several halves of one switch, in one box as wide as the room. Those with
/// long words are as wide as their words. Returns the one clicked.
pub fn choice<T: Copy + PartialEq>(ui: &mut egui::Ui, now: T, all: &[(T, &str, &str)], size: f32) -> Option<T> {
    let t = theme::current();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::hover());
    ui.painter().rect_filled(rect, t.radius, t.raised);
    ui.painter().rect_stroke(rect, t.radius, theme::edge(), StrokeKind::Inside);
    let words: Vec<f32> = all.iter().map(|&(_, word, _)| ui.painter().layout_no_wrap(word.into(), theme::bold(size), t.text).size().x).collect();
    let n = all.len() as f32;
    let (total, longest) = (words.iter().sum::<f32>(), words.iter().copied().fold(0.0, f32::max));
    let even = longest + 12.0 < rect.width() / n;
    let mut x = rect.left();
    let mut clicked = None;
    for (&(what, word, why), w) in all.iter().zip(words) {
        let wide = if even { rect.width() / n } else { w + (rect.width() - total) / n };
        let part = Rect::from_min_size(egui::pos2(x, rect.top()), Vec2::new(wide, rect.height())).shrink(2.0);
        let on = what == now;
        let r = ui.interact(part, ui.scope_id().with(("choice", word)), Sense::click());
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, word));
        if on || r.hovered() {
            ui.painter().rect_filled(part, t.radius, if on { theme::on().0 } else { t.hover });
        }
        ui.painter().text(part.center(), Align2::CENTER_CENTER, word, theme::bold(size), if on { theme::on().1 } else { t.text });
        if r.on_hover_text(why).clicked() && !on {
            clicked = Some(what);
        }
        x += wide;
    }
    clicked
}

/// How often it plays, as three bars: one for less, two as a rule, all three for more.
pub fn paint_often(p: &egui::Painter, c: egui::Pos2, often: Often) {
    let t = theme::current();
    let lit = match often {
        Often::Less => 1,
        Often::Normal => 2,
        Often::More => 3,
    };
    for k in 0..3 {
        let x = c.x - 8.0 + k as f32 * 6.0;
        let bar = Rect::from_min_max(egui::pos2(x, c.y + 2.0 - k as f32 * 4.0), egui::pos2(x + 4.0, c.y + 7.0));
        p.rect_filled(bar, 1.0, if k >= lit { t.hover } else if often == Often::More { t.accent } else { t.weak });
    }
}

/// One look at the music in `area`, on `ground`.
pub fn column(p: &egui::Painter, area: Rect, x: f32, wide: f32, heights: [f32; 3], dimmed: f32, ground: Color32) {
    let (mid, half) = (area.center().y, area.height() / 2.0);
    for (val, col, k) in [(heights[0], BLUE, 1.0f32), (heights[1], ORANGE, 0.7), (heights[2], WHITE, 0.4)] {
        let h = val.clamp(0.0, 1.0) * half * k;
        if h > 0.3 {
            p.rect_filled(Rect::from_min_max(Pos2::new(x - wide * 0.5, mid - h), Pos2::new(x + wide * 0.5, mid + h)), 0.0, theme::mix(ground, col, dimmed));
        }
    }
}
