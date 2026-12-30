use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use lumen_core::{AudioBand, AudioBands, Frame, Rgba};

pub fn to_color(p: Rgba) -> Color32 {
    let [r, g, b] = p.to_u8();
    Color32::from_rgb(r, g, b)
}

pub fn band_color(b: AudioBand, k: f32) -> Color32 {
    let [r, g, bl] = b.color();
    Color32::from_rgb(
        (r * 255.0 * k) as u8,
        (g * 255.0 * k) as u8,
        (bl * 255.0 * k) as u8,
    )
}

pub fn to_screen(rect: Rect, u: f32, v: f32) -> Pos2 {
    rect.min + Vec2::new(u * rect.width(), v * rect.height())
}

pub fn to_canvas(rect: Rect, p: Pos2) -> (f32, f32) {
    (
        (p.x - rect.min.x) / rect.width(),
        (p.y - rect.min.y) / rect.height(),
    )
}

pub fn paint_frame(painter: &egui::Painter, r: Rect, frame: &Frame) {
    let cw = r.width() / frame.width as f32;
    let ch = r.height() / frame.height as f32;
    for y in 0..frame.height {
        for x in 0..frame.width {
            let min = r.min + Vec2::new(x as f32 * cw, y as f32 * ch);
            painter.rect_filled(
                Rect::from_min_size(min, Vec2::new(cw + 0.6, ch + 0.6)),
                0.0,
                to_color(frame.get(x, y)),
            );
        }
    }
}

/// "1 universe", "3 universes".
pub fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

/// Little lights that flash with what is heard, each with its name.
pub fn hit_dots(ui: &mut egui::Ui, bands: &AudioBands) {
    for b in AudioBand::HITS {
        let v = bands.get(b);
        let (r, p) = ui.allocate_painter(Vec2::splat(14.0), egui::Sense::hover());
        p.circle_filled(r.rect.center(), 5.0, band_color(b, 0.2 + 0.8 * v));
        let t = crate::theme::current();
        ui.label(egui::RichText::new(b.name()).color(t.weak).size(t.text_size - 3.0));
    }
}

pub fn band_combo(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    band: &mut AudioBand,
    only_hits: bool,
) {
    let list: &[AudioBand] = if only_hits {
        &AudioBand::HITS
    } else {
        &AudioBand::ALL
    };
    egui::ComboBox::from_id_salt(id)
        .width(90.0)
        .selected_text(band.name())
        .show_ui(ui, |ui| {
            for &b in list {
                ui.selectable_value(band, b, b.name());
            }
        });
}

/// Four dots showing the position in the bar; the current beat is lit.
/// (None lit while nothing is heard.)
pub fn beat_dots(ui: &mut egui::Ui, comp: &lumen_core::Composition) {
    let (beat, quiet) = (comp.beat, comp.quiet);
    let t = crate::theme::current();
    let b = beat.max(0.0);
    let idx = (b.floor() as i64).rem_euclid(4) as usize;
    let fade = 1.0 - b.fract() as f32;
    for i in 0..4 {
        let (r, p) = ui.allocate_painter(Vec2::new(12.0, 16.0), egui::Sense::hover());
        let lit = if i == 0 { t.accent } else { t.text };
        let k = if i == idx && !quiet { 0.35 + 0.65 * fade } else { 0.0 };
        p.circle_filled(r.rect.center(), if i == 0 { 4.5 } else { 3.5 }, crate::theme::mix(t.raised, lit, k));
    }
}

/// The key held for shortcuts, by the name it has on this computer's keyboard.
pub const CMD: &str = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };

/// A round coloured dot, as tall as a line of text. (Drawn, not a letter: the
/// app's fonts have no such symbol, and Windows puts a little picture there.)
pub fn dot(ui: &mut egui::Ui, colour: Color32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(12.0, ui.text_style_height(&egui::TextStyle::Body)), egui::Sense::hover());
    ui.painter().circle_filled(r.center(), 4.5, colour);
    resp
}

/// A line or two over the bottom of the window, for a few seconds. (All of
/// them have this one place: who shows one looks that no other is there.)
pub fn bottom_note(ctx: &egui::Context, id: &'static str, say: impl FnOnce(&mut egui::Ui)) {
    egui::Area::new(egui::Id::unique(id)).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -18.0]).order(egui::Order::Foreground).interactable(false).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).inner_margin(egui::Margin::symmetric(14, 9)).show(ui, |ui| ui.horizontal(say));
    });
}

/// Which way a triangle points.
#[derive(Clone, Copy)]
pub enum Point {
    Down,
    Right,
}

/// A small filled triangle: "opens a list" (down), "playing" (right).
pub fn triangle(p: &egui::Painter, c: Pos2, size: f32, way: Point, colour: Color32) {
    let (a, b) = (size * 0.5, size * 0.42);
    let pts = match way {
        Point::Down => [(-a, -b), (a, -b), (0.0, b)],
        Point::Right => [(-b, -a), (b, 0.0), (-b, a)],
    };
    p.add(egui::Shape::convex_polygon(pts.map(|(x, y)| c + Vec2::new(x, y)).to_vec(), colour, egui::Stroke::NONE));
}

/// A tick, drawn.
pub fn tick(p: &egui::Painter, c: Pos2, size: f32, colour: Color32) {
    let at = |x: f32, y: f32| c + Vec2::new(x, y) * size;
    p.add(egui::Shape::line(vec![at(-0.42, 0.02), at(-0.12, 0.32), at(0.42, -0.3)], egui::Stroke::new((size * 0.17).max(1.5), colour)));
}

/// A small button with a drawn pencil: change the name.
pub fn pencil_button(ui: &mut egui::Ui) -> egui::Response {
    let t = crate::theme::current();
    let r = ui.add(egui::Button::new("").small().min_size(Vec2::new(24.0, 20.0)));
    let at = |x: f32, y: f32| r.rect.center() + Vec2::new(x, y);
    let line = egui::Stroke::new(1.4, t.text);
    ui.painter().add(egui::Shape::closed_line(vec![at(-5.0, 5.0), at(-4.0, 1.5), at(2.5, -5.0), at(5.0, -2.5), at(-1.5, 4.0)], line));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), "Rename"));
    r
}

/// A button that opens a list, with a drawn triangle at its right end.
pub fn drop_menu(ui: &mut egui::Ui, word: &str, text: f32, size: Vec2, content: impl FnOnce(&mut egui::Ui)) -> egui::Response {
    let t = crate::theme::current();
    // (Four spaces keep the word clear of the triangle.)
    let b = egui::Button::new(egui::RichText::new(format!("{word}    ")).font(crate::theme::bold(text))).min_size(size);
    let (r, _) = egui::containers::menu::MenuButton::from_button(b).ui(ui, content);
    triangle(ui.painter(), Pos2::new(r.rect.right() - 13.0, r.rect.center().y), text * 0.58, Point::Down, t.text);
    r
}

/// A tick box with its word: the accent colour when it is on.
pub fn tick_box(ui: &mut egui::Ui, on: &mut bool, word: &str) -> egui::Response {
    let t = crate::theme::current();
    let g = ui.painter().layout_no_wrap(word.to_string(), crate::theme::bold(t.text_size), t.text);
    let (r, mut resp) = ui.allocate_exact_size(Vec2::new(26.0 + g.size().x, 24.0), egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *on, word));
    let b = Rect::from_center_size(Pos2::new(r.left() + 9.0, r.center().y), Vec2::splat(18.0));
    let fill = if *on { t.accent } else if resp.hovered() { t.hover } else { t.raised };
    ui.painter().rect_filled(b, 4.0, fill);
    if *on {
        tick(ui.painter(), b.center(), 13.0, t.on_accent);
    }
    ui.painter().galley(Pos2::new(r.left() + 26.0, r.center().y - g.size().y / 2.0), g, t.text);
    resp
}

/// A wide button of two lines: what it does, and smaller, its key or a note.
pub fn two_line_button(ui: &mut egui::Ui, size: Vec2, word: &str, note: &str, big: f32, fill: Color32, ink: Color32) -> egui::Response {
    let t = crate::theme::current();
    let r = ui.add_sized(size, egui::Button::new("").fill(fill));
    let ink = if ui.is_enabled() { ink } else { crate::theme::mix(ink, fill, 0.6) };
    // (Smaller where the words would not fit: "Release hold" is three times as long as "Hold".)
    let wide = ui.painter().layout_no_wrap(word.to_string(), crate::theme::bold(big), ink).size().x;
    let big = big * ((r.rect.width() - 8.0) / wide.max(1.0)).min(1.0);
    let small = (big * 0.62).clamp(12.0, 18.0);
    let c = r.rect.center();
    let p = ui.painter();
    // (The two lines together sit in the middle.)
    let up = if note.is_empty() { 0.0 } else { small * 0.65 };
    p.text(c - Vec2::new(0.0, up), egui::Align2::CENTER_CENTER, word, crate::theme::bold(big), ink);
    if !note.is_empty() {
        let wide = p.layout_no_wrap(note.to_string(), egui::FontId::proportional(small), ink).size().x;
        let small = small * ((r.rect.width() - 8.0) / wide.max(1.0)).min(1.0);
        p.text(c + Vec2::new(0.0, big * 0.62), egui::Align2::CENTER_CENTER, note, egui::FontId::proportional(small), crate::theme::mix(ink, fill, if ink == t.on_accent { 0.0 } else { 0.3 }));
    }
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), format!("{word}. {note}")));
    r
}

/// A page's search: Ctrl+F goes to it, Escape or the cross clears it.
pub fn search_box(ui: &mut egui::Ui, text: &mut String, hint: &str) {
    let t = crate::theme::current();
    let find = ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F));
    let clear = !text.is_empty() && ui.input(|i| i.key_pressed(egui::Key::Escape));
    let margin = egui::Margin { left: 34, right: 60, top: 6, bottom: 6 };
    let r = ui.add_sized(egui::Vec2::new(372.0, 34.0), egui::TextEdit::singleline(text).hint_text(hint).margin(margin).align(egui::Align2::LEFT_CENTER));
    if find {
        r.request_focus();
    }
    if r.has_focus() {
        ui.painter().rect_stroke(r.rect, t.radius, egui::Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
    }
    let ink = |c| egui::Stroke::new(1.8, c);
    let c = r.rect.left_center() + egui::Vec2::new(17.0, -1.0);
    ui.painter().circle_stroke(c, 5.5, ink(t.weak));
    ui.painter().line_segment([c + egui::Vec2::splat(4.2), c + egui::Vec2::splat(8.5)], ink(t.weak));
    if text.is_empty() {
        if !r.has_focus() {
            let keys = format!("{} F", CMD);
            ui.painter().text(r.rect.right_center() - egui::Vec2::new(10.0, 0.0), egui::Align2::RIGHT_CENTER, keys, egui::FontId::proportional(t.text_size - 3.0), t.weak);
        }
        return;
    }
    let cross = egui::Rect::from_center_size(r.rect.right_center() - egui::Vec2::new(17.0, 0.0), egui::Vec2::splat(26.0));
    let x = ui.interact(cross, r.id.with("clear"), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Clear the search (Esc)");
    for s in [1.0, -1.0] {
        ui.painter().line_segment([cross.center() + egui::Vec2::new(-4.5, -4.5 * s), cross.center() + egui::Vec2::new(4.5, 4.5 * s)], ink(if x.hovered() { t.text } else { t.weak }));
    }
    if x.clicked() || clear {
        text.clear();
    }
}

#[cfg(test)]
mod tests {
    /// What the app's own fonts can draw beyond Latin letters. Anything else
    /// is borrowed from the computer, and Windows lends a little blue picture.
    const DRAWN_BY_THE_FONTS: &str = "…—–›‹•−“”‘’";

    /// The part of a line of code that isn't a comment.
    fn code(line: &str) -> &str {
        match line.find("//") {
            // (Not the // of a web address.)
            Some(k) if !line[..k].ends_with(':') => &line[..k],
            _ => line,
        }
    }

    /// Reported from a Windows PC: arrows, triangles and ticks in buttons and
    /// headings came out as blue emoji boxes, which no picture taken on Linux
    /// or a Mac shows. Symbols are drawn as shapes, or said in words.
    #[test]
    fn no_words_in_the_app_use_a_symbol_the_fonts_lack() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut bad = Vec::new();
        for f in std::fs::read_dir(src).unwrap().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "rs")) {
            let text = std::fs::read_to_string(&f).unwrap();
            for (n, line) in text.lines().enumerate() {
                if code(line).chars().any(|c| c as u32 > 0xFF && !DRAWN_BY_THE_FONTS.contains(c)) {
                    bad.push(format!("{}:{}: {}", f.file_name().unwrap().to_string_lossy(), n + 1, line.trim()));
                }
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}
