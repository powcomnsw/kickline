//! The button beside a slider that lets it move by itself, and the panel it
//! opens: a wave on the beat, the drums, the sound, or a knob on a controller,
//! between two values (`lumen_core::drive`).

use crate::widgets::choice;
use crate::theme;
use eframe::egui::{self, Color32, Pos2, Rect, RectAlign, RichText, Sense, Stroke, StrokeKind, Vec2};
use lumen_core::controls::ControlMap;
use lumen_core::drive::{By, Drive, Drives, Moment, Shape};
use lumen_core::params::Param;
use lumen_core::AudioBand;

const PANEL_W: f32 = 348.0;
const LABEL_W: f32 = 62.0;
/// The panel with the most in it, its edges included.
const TALLEST: f32 = 372.0;

/// What the sliders of a panel need to know.
pub struct Moves<'a> {
    pub now: &'a Moment,
    pub controls: &'a mut ControlMap,
    /// The panels open to the left of this place, clear of what is being changed.
    pub left_of: f32,
    /// What the slider belongs to, where its name alone would not say.
    pub of: &'static str,
}

/// A number as it is said beside its slider.
fn say(p: &Param, v: f32) -> String {
    if p.whole || p.max >= 100.0 { format!("{v:.0}") } else { format!("{v:.2}") }
}

/// A slider with its name, and the button that lets it move by itself. The
/// value it was set to by hand, when it was.
pub fn slider(ui: &mut egui::Ui, m: &mut Moves, drives: &mut Drives, p: &Param) -> Option<f32> {
    let mut set = None;
    ui.push_id(("moves", &p.id), |ui| {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if p.rate {
                    ui.add_space(26.0);
                } else {
                    button(ui, m, drives, p);
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| match drives.get(&p.id) {
                    Some(d) => moving(ui, d, p, m.now),
                    None => {
                        let mut v = p.value;
                        let s = egui::Slider::new(&mut v, p.min..=p.max).logarithmic(p.log);
                        let r = ui.add(if p.whole { s.integer() } else { s });
                        if r.changed() {
                            set = Some(v);
                        }
                        name(ui, p).map(|l| r.labelled_by(l.id));
                    }
                });
            });
        });
    });
    set
}

/// How high a slider with its number is, so that nothing below it moves when it is let go.
pub fn high(ui: &egui::Ui) -> f32 {
    (ui.text_style_height(&egui::TextStyle::Button) + 2.0 * ui.spacing().button_padding.y).max(ui.spacing().interact_size.y)
}

/// A slider that moves by itself: how far it goes, and where it is now.
pub fn moving(ui: &mut egui::Ui, d: &Drive, p: &Param, now: &Moment) {
    let t = theme::current();
    let wide = ui.spacing().slider_width;
    let (rect, r) = ui.allocate_exact_size(Vec2::new(wide, high(ui)), Sense::hover());
    let k = |v: f32| {
        let v = v.clamp(p.min, p.max);
        if p.log { (v / p.min).ln() / (p.max / p.min).ln() } else { (v - p.min) / (p.max - p.min) }
    };
    let rail = Rect::from_center_size(rect.center(), Vec2::new(wide - 8.0, 8.0));
    let x = |v: f32| rail.left() + rail.width() * k(v);
    let q = ui.painter();
    q.rect_filled(rail, 4.0, t.raised);
    q.rect_filled(Rect::from_x_y_ranges(x(d.from.min(d.to))..=x(d.from.max(d.to)), rail.y_range()), 4.0, theme::mix(t.raised, t.accent, 0.45));
    let v = d.value(now).unwrap_or(p.value);
    let knob = Rect::from_center_size(Pos2::new(x(v), rail.center().y), Vec2::new(8.0, 18.0));
    q.rect_filled(knob, 4.0, t.accent);
    r.on_hover_text("It moves by itself: the button at the right says how");
    ui.add_sized([44.0, 20.0], egui::Label::new(RichText::new(say(p, v)).color(t.accent)).selectable(false));
    name(ui, p);
}

/// What a slider sets, cut short where the button beside it begins. (Whole when it is pointed at.)
fn name(ui: &mut egui::Ui, p: &Param) -> Option<egui::Response> {
    (!p.name.is_empty()).then(|| ui.add(egui::Label::new(p.name.as_str()).truncate().selectable(false)))
}

/// A little wave, drawn.
fn paint_wave(p: &egui::Painter, rect: Rect, shape: Shape, cycles: f64, stroke: Stroke) {
    let n = 40;
    let points: Vec<Pos2> = (0..=n).map(|i| {
        let k = i as f32 / n as f32;
        // (Not quite to the end, where the next cycle begins.)
        Pos2::new(rect.left() + rect.width() * k, rect.bottom() - rect.height() * shape.at(k as f64 * cycles * 0.9999))
    }).collect();
    p.add(egui::Shape::line(points, stroke));
}

/// The button: lit while the slider moves by itself. Opens the panel.
pub fn button(ui: &mut egui::Ui, m: &mut Moves, drives: &mut Drives, p: &Param) {
    let t = theme::current();
    let on = drives.contains_key(&p.id);
    // (Its own id: what is drawn before it changes when the slider is let go, and the panel would close.)
    let (rect, _) = ui.allocate_exact_size(Vec2::new(26.0, 24.0), Sense::hover());
    let r = ui.interact(rect, ui.scope_id().with(("moves by itself", &p.id)), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, format!("{} moves by itself", p.name)));
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&r));
    ui.painter().rect_filled(rect, t.radius, if on { t.accent } else if open || r.hovered() { t.hover } else { t.raised });
    paint_wave(ui.painter(), Rect::from_center_size(rect.center(), Vec2::new(14.0, 7.0)), Shape::Smooth, 1.5, Stroke::new(1.6, if on { t.on_accent } else { t.weak }));
    let r = r.on_hover_text("Let it move by itself: with the beat, the drums, the sound or a knob");
    let frame = egui::Frame::popup(ui.style()).fill(t.panel).stroke(theme::edge()).corner_radius(t.radius + 2).inner_margin(egui::Margin::same(14));
    // Its top stays where it is whatever is picked, so that the tabs never move from under the mouse.
    let bottom = ui.ctx().content_rect().bottom();
    let top = Pos2::new(m.left_of - 8.0 - PANEL_W - 30.0, (rect.center().y - 62.0).min(bottom - TALLEST - 10.0).max(10.0));
    egui::Popup::from_toggle_button_response(&r).at_position(top).align(RectAlign::BOTTOM_START).align_alternatives(&[]).gap(0.0).width(PANEL_W).frame(frame).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_width(PANEL_W);
        panel(ui, m, drives, p);
    });
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Hand,
    Wave,
    Hits,
    Sound,
    Knob,
}

fn kind(d: Option<&Drive>) -> Kind {
    match d.map(|d| &d.by) {
        None => Kind::Hand,
        Some(By::Wave { .. }) => Kind::Wave,
        Some(By::Hits { .. }) => Kind::Hits,
        Some(By::Sound { .. }) => Kind::Sound,
        Some(By::Knob { .. }) => Kind::Knob,
    }
}

/// How far a slider goes when it is first let go: enough to see, and a wide
/// range round where it was for one that is finer at the low end.
fn ends(p: &Param) -> (f32, f32) {
    if p.log {
        ((p.value / 2.0).max(p.min), (p.value * 2.0).min(p.max))
    } else {
        let wide = p.max - p.min;
        let round = |v: f32| if p.whole { v.round() } else { v };
        (round(p.min + wide * 0.1), round(p.min + wide * 0.75))
    }
}

/// Change what moves it. Its two ends stay.
fn change(drives: &mut Drives, p: &Param, to: Kind) {
    let by = match to {
        Kind::Hand => {
            drives.remove(&p.id);
            return;
        }
        Kind::Wave => By::Wave { shape: Shape::Smooth, beats: 4.0 },
        Kind::Hits => By::Hits { on: AudioBand::Kick, rise: 0.0, fall: 1.0 },
        Kind::Sound => By::Sound { band: AudioBand::Bass },
        Kind::Knob => By::Knob { source: None },
    };
    let (from, to) = drives.get(&p.id).map_or(ends(p), |d| (d.from, d.to));
    drives.insert(p.id.clone(), Drive { by, from, to });
}

fn row<T>(ui: &mut egui::Ui, name: &str, add: impl FnOnce(&mut egui::Ui) -> T) -> T {
    let t = theme::current();
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(LABEL_W, 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(LABEL_W);
            ui.label(RichText::new(name).color(t.weak).size(t.text_size - 1.5));
        });
        ui.push_id(name, add).inner
    })
    .inner
}

const EVERY: [(f32, &str, &str); 8] = [
    (0.25, "¼", "Four times a beat"),
    (0.5, "½", "Twice a beat"),
    (1.0, "1", "Once a beat"),
    (2.0, "2", "Every two beats"),
    (4.0, "4", "Once a bar"),
    (8.0, "8", "Every two bars"),
    (16.0, "16", "Every four bars"),
    (32.0, "32", "Every eight bars"),
];

fn panel(ui: &mut egui::Ui, m: &mut Moves, drives: &mut Drives, p: &Param) {
    let t = theme::current();
    let size = t.text_size - 2.0;
    ui.spacing_mut().item_spacing.y = 8.0;
    ui.spacing_mut().slider_width = 150.0;
    let title = format!("{} {}", m.of, p.name.split(" (").next().unwrap_or(&p.name));
    let title = title.trim();
    let title: String = title.chars().next().map(|c| c.to_uppercase().chain(title.chars().skip(1)).collect()).unwrap_or_default();
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(theme::bold(t.text_size + 1.0)));
        ui.label(RichText::new(if drives.contains_key(&p.id) { "moves by itself" } else { "stays where you set it" }).color(t.weak).size(size));
    });
    let kinds = [
        (Kind::Hand, "By hand", "It stays where you set it"),
        (Kind::Wave, "Wave", "Up and down with the beat"),
        (Kind::Hits, "Hits", "Up on every kick, snare, beat or bar, and back down"),
        (Kind::Sound, "Sound", "As loud as the bass, the highs or all of it"),
        (Kind::Knob, "Knob", "A knob, a fader or a pad on your controller"),
    ];
    if let Some(k) = choice(ui, kind(drives.get(&p.id)), &kinds, size) {
        change(drives, p, k);
    }
    let Some(d) = drives.get_mut(&p.id) else {
        ui.label(RichText::new("Pick what should move it. It goes between two values that you choose.").color(t.weak).size(size));
        return;
    };
    picture(ui, d, m.now);
    match &mut d.by {
        By::Wave { shape, beats } => {
            row(ui, "Shape", |ui| shapes(ui, shape));
            let now = EVERY.iter().find(|e| (e.0 - *beats).abs() < 1e-3).map_or(-1.0, |e| e.0);
            if let Some(b) = row(ui, "Beats", |ui| choice(ui, now, &EVERY, size)) {
                *beats = b;
            }
        }
        By::Hits { on, rise, fall } => {
            let hits = AudioBand::HITS.map(|b| (b, b.name(), "Every one of these lifts it"));
            if let Some(b) = row(ui, "On", |ui| choice(ui, *on, &hits, size)) {
                *on = b;
            }
            row(ui, "Up in", |ui| ui.add(egui::Slider::new(rise, 0.0..=4.0).max_decimals(2).suffix(" beats"))).on_hover_text("0: at once");
            row(ui, "Down in", |ui| ui.add(egui::Slider::new(fall, 0.1..=16.0).logarithmic(true).max_decimals(2).suffix(" beats")));
        }
        By::Sound { band } => {
            use AudioBand::*;
            let bands = [(Level, "All"), (Sub, "Sub"), (Bass, "Bass"), (LowMid, "Low mid"), (HighMid, "High mid"), (High, "Highs")];
            if let Some(b) = choice(ui, *band, &bands.map(|(b, w)| (b, w, "How loud this part of the sound is")), size - 0.5) {
                *band = b;
            }
        }
        By::Knob { source } => {
            if let Some(s) = m.controls.caught.take() {
                *source = Some(s);
                m.controls.catch = false;
            }
            let waits = source.is_none() || m.controls.catch;
            ui.horizontal(|ui| {
                let words = if waits { "Turn a knob, or move a fader…".to_string() } else { source.as_ref().map(|s| s.describe()).unwrap_or_default() };
                ui.label(RichText::new(words).color(if waits { t.warn } else { t.text }));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if source.is_some() && ui.selectable_label(waits, "Learn").on_hover_text("Choose another: press this, then turn it").clicked() {
                        m.controls.catch = !m.controls.catch;
                    }
                });
            });
            if source.is_none() {
                m.controls.catch = true;
            }
            if m.controls.midi_port.is_none() && m.controls.osc_in.is_none() {
                ui.label(RichText::new("No controller is chosen yet: see Setup › Controllers.").color(t.weak).size(size));
            }
        }
    }
    for (word, v) in [("Between", &mut d.from), ("and", &mut d.to)] {
        row(ui, word, |ui| {
            let s = egui::Slider::new(v, p.min..=p.max).logarithmic(p.log);
            ui.add(if p.whole { s.integer() } else { s.max_decimals(2) })
        });
    }
}

/// The six shapes, drawn.
fn shapes(ui: &mut egui::Ui, now: &mut Shape) {
    let t = theme::current();
    ui.spacing_mut().item_spacing.x = 4.0;
    let w = ((ui.available_width() - 4.0 * 5.0) / 6.0).floor().min(44.0);
    for s in Shape::ALL {
        let (rect, r) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::click());
        let on = *now == s;
        ui.painter().rect_filled(rect, t.radius, if on { t.accent } else if r.hovered() { t.hover } else { t.raised });
        let cycles = if s == Shape::Random { 5.0 } else { 1.0 };
        paint_wave(ui.painter(), Rect::from_center_size(rect.center(), Vec2::new(w - 18.0, 11.0)), s, cycles, Stroke::new(1.7, if on { t.on_accent } else { t.text }));
        if r.on_hover_text(s.name()).clicked() {
            *now = s;
        }
    }
}

/// Seconds that can be looked back on.
const BACK_S: f64 = 4.0;

/// Where it has been, up to now at the right.
fn picture(ui: &mut egui::Ui, d: &Drive, now: &Moment) {
    let t = theme::current();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 58.0), Sense::hover());
    let q = ui.painter();
    q.rect_filled(rect, t.radius, t.bg);
    q.rect_stroke(rect, t.radius, theme::edge(), StrokeKind::Inside);
    let inner = rect.shrink2(Vec2::new(8.0, 9.0));
    for y in [inner.top(), inner.bottom()] {
        q.extend(egui::Shape::dashed_line(&[Pos2::new(inner.left(), y), Pos2::new(inner.right(), y)], Stroke::new(1.0, theme::mix(t.bg, t.weak, 0.35)), 3.0, 4.0));
    }
    // (Upside down where it goes the other way: the picture is of the slider, not of what moves it.)
    let up = |h: f32| inner.bottom() - inner.height() * if d.from <= d.to { h } else { 1.0 - h };
    let time = ui.input(|i| i.time);
    let points: Vec<Pos2> = if let By::Wave { beats, .. } = &d.by {
        let n = 160;
        (0..=n).filter_map(|i| {
            let k = i as f32 / n as f32;
            let then = Moment { beat: now.beat - (1.0 - k) as f64 * beats.max(0.25) as f64 * 2.0, ..Default::default() };
            Some(Pos2::new(inner.left() + inner.width() * k, up(d.by.height(&then)?)))
        })
        .collect()
    } else {
        let id = ui.scope_id().with(("been", kind(Some(d)) as u8));
        let mut been: Vec<(f64, f32)> = ui.data_mut(|m| m.remove_temp(id)).unwrap_or_default();
        been.retain(|b| time - b.0 < BACK_S);
        been.extend(d.by.height(now).map(|h| (time, h)));
        let points = been.iter().map(|(at, h)| Pos2::new(inner.right() - inner.width() * ((time - at) / BACK_S) as f32, up(*h))).collect();
        ui.data_mut(|m| m.insert_temp(id, been));
        points
    };
    if let Some(last) = points.last().copied() {
        q.add(egui::Shape::line(points, Stroke::new(2.0, t.accent)));
        q.circle_filled(last, 4.0, Color32::WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn param(min: f32, max: f32, value: f32, log: bool, whole: bool) -> Param {
        let g = lumen_core::Generator::Radar { color: lumen_core::Paint::Slot(0), beats_per_turn: 4.0, tail: 0.3 };
        Param { min, max, value, log, whole, ..g.params().remove(1) }
    }

    /// A slider let go for the first time has to be seen to move, inside its range.
    #[test]
    fn it_starts_with_a_range_that_can_be_seen() {
        for p in [param(0.02, 1.0, 0.3, false, false), param(2.0, 16.0, 4.0, false, true), param(0.0625, 16.0, 1.0, true, false), param(0.0625, 16.0, 16.0, true, false)] {
            let (from, to) = ends(&p);
            assert!(p.min <= from && from < to && to <= p.max, "{p:?}: {from} to {to}");
            assert!(!p.whole || from.fract() == 0.0 && to.fract() == 0.0);
        }
    }

    #[test]
    fn changing_what_moves_it_keeps_how_far_it_goes() {
        let p = param(0.0, 1.0, 0.3, false, false);
        let mut d = Drives::new();
        change(&mut d, &p, Kind::Wave);
        (d.get_mut(&p.id).unwrap().from, d.get_mut(&p.id).unwrap().to) = (0.9, 0.2);
        for k in [Kind::Hits, Kind::Sound, Kind::Knob] {
            change(&mut d, &p, k);
            assert!(kind(d.get(&p.id)) == k && (d[&p.id].from, d[&p.id].to) == (0.9, 0.2));
        }
        change(&mut d, &p, Kind::Hand);
        assert!(d.is_empty());
    }
}
