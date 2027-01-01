use crate::engine::Engine;
use crate::drive_ui::{self, Moves};
use crate::util::band_combo;
use crate::fx_bits::{self, c32, paint_edit, paint_thumb, rgb_button, thumb, trouble_with, Trouble};
use crate::places::{Go, Nav};
use crate::{theme};
use eframe::egui::{Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use lumen_core::{fx, AudioBands};
use eframe::egui;
use lumen_core::drive::{effect_id, Drives, LEVEL, SPEED, SPEEDS};
use lumen_core::palette::Rgb;
use lumen_core::params::Param;
use lumen_core::scenes::shown;
use lumen_core::{AudioBand, AudioLink, BlendMode, Clip, Effect, Generator, LayerLook, Paint, Palette, Section, Transport, StripClip, StripEffect};

/// One of a layer's effects: its name, and its numbers. The one that matters
/// most can move by itself. Whether it is to be taken off.
fn effect_row(ui: &mut egui::Ui, m: &mut Moves, (li, ei): (usize, usize), e: &mut Effect, drives: &mut Drives) -> bool {
    let mut off = false;
    ui.horizontal(|ui| {
        ui.label(e.name());
        if let Effect::AudioBrightness { band, .. } | Effect::AudioHue { band, .. } = e {
            band_combo(ui, ("fxband", li, ei), band, false);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| off = ui.small_button("×").on_hover_text("Take this effect off").clicked());
    });
    if let Some(p) = e.param() {
        m.of = e.name();
        if let Some(v) = drive_ui::slider(ui, m, drives, &Param { id: effect_id(ei), ..p }) {
            e.set_param(v);
        }
        m.of = "";
    }
    if let Effect::Pulse { per_beat, .. } = e {
        ui.add(egui::Slider::new(per_beat, 0.25..=8.0).text("per beat"));
    }
    off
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

/// What a strip clip has besides numbers.
fn strip_edit(ui: &mut egui::Ui, id: (usize, usize), sc: &mut StripClip) {
    match &mut sc.effect {
        StripEffect::Meteor { bounce, .. } => {
            ui.checkbox(bounce, "Bounce back");
        }
        StripEffect::Burst { band, .. } => {
            hit_band(ui, ("sb", id), band, "Burst on");
        }
        StripEffect::Segments { band, .. } => {
            hit_band(ui, ("ss", id), band, "New segment on");
        }
        StripEffect::Sparkle { band, .. } => {
            crate::util::band_combo(ui, ("sp", id), band, false);
        }
        StripEffect::Meter { band, .. } => {
            ui.horizontal(|ui| {
                ui.label("Follows");
                crate::util::band_combo(ui, ("sm", id), band, false);
            });
        }
        StripEffect::Alternate { band, .. } => {
            hit_band(ui, ("sa", id), band, "Swap on");
        }
        StripEffect::Fill { .. } | StripEffect::Dashes { .. } => {}
    }
    ui.separator();
    ui.horizontal(|ui| {
        ui.checkbox(&mut sc.reverse, "Reverse").on_hover_text("Run from the other end");
        ui.checkbox(&mut sc.mirror, "From the middle").on_hover_text("Mirror: run from the middle out to both ends");
    });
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
    /// Whether two lights share an address, and when that was looked at.
    pub shared: Option<(std::time::Instant, bool)>,
    pub rig_open: Option<bool>,
    /// The cues are shown in the scenes' place; the one being named (its number, the name so far, just begun).
    pub cues: bool,
    pub renaming: Option<(u64, String, bool)>,
    /// The small moving pictures on the scene tiles.
    pub tiles: crate::tiles::Tiles,
}

impl Default for State {
    fn default() -> Self {
        State { shared: None, inspect: None, browsing: false, paint: Paint::Slot(0), category: 0, tray: false, cues: false, renaming: None, rig_open: None, tiles: Default::default() }
    }
}

/// Effects by kind, for the browser. Colours are set separately.
pub fn catalog() -> Vec<(&'static str, &'static str, Vec<Generator>)> {
    lumen_core::scenes::catalog_with_library()
}

fn generator_name(g: &Generator) -> String {
    lumen_core::scenes::shown(&lumen_core::scenes::name(g)).into_owned()
}

const CHANGE_LABEL: &str = "Change";

/// The palettes, Next, when it changes, and Edit, along one line. The
/// swatches take the width the buttons leave, so all of them stay in sight.
pub fn palette_row(engine: &mut Engine, play: &mut State, ui: &mut egui::Ui) {
    let t = theme::current();
    let beat = engine.comp.beat;
    let pals = &mut engine.comp.palettes;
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
    // (Where not all the colours would be in sight, Next makes room for them: it is on C too.)
    let tight = ui.available_width() - after < n * 23.0;
    let after = if tight { after - width(ui, "Next ›") - 27.0 } else { after };
    let gap = if tight { 5.0 } else { 7.5 };
    // (In a narrow window the swatches need the room more than their name does.)
    if ui.available_width() - after - width(ui, "Colours") > n * 23.0 {
        ui.label(word("Colours"));
    }
    let room = (ui.available_width() - after).max(60.0);
    let chip = Vec2::new(((room - 6.0) / n - gap).clamp(12.0, 44.0), 26.0);
    egui::ScrollArea::horizontal().id_salt("palettes").max_width(room).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap - 0.5;
            // (Room for the ring round the first one.)
            ui.add_space(3.0);
            for (i, p) in pals.list.iter().enumerate() {
                if palette_chip(ui, p, i == pals.active, chip).on_hover_text(&p.name).clicked() {
                    pick = Some(i);
                }
            }
        });
    });
    if !tight && ui.add(egui::Button::new(word("Next ›")).min_size(Vec2::new(0.0, h))).on_hover_text("Move to the next palette").clicked() {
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
        play.inspect = Some(Inspect::Palette);
    }
}

pub fn palette_chip(ui: &mut egui::Ui, p: &Palette, active: bool, size: Vec2) -> egui::Response {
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
pub fn inspector(engine: &mut Engine, play: &mut State, fx: &crate::fx_library::Handle, nav: &mut Nav, ui: &mut egui::Ui, groups: &[String]) -> bool {
    let t = theme::current();
    let Some(what) = play.inspect else { return false };
    let mut open = true;
    let title = match what {
        Inspect::Layer(l) => engine.comp.layers.get(l).map(|l| l.name.clone()).unwrap_or_default(),
        Inspect::Clip(l, c) => match engine.comp.layers.get(l).and_then(|x| x.clips.get(c)) {
            Some(Some(clip)) if !play.browsing => shown(&clip.name).into_owned(),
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
        Inspect::Layer(l) if l < engine.comp.layers.len() => layer_inspector(engine, play, ui, l, groups),
        Inspect::Clip(l, c) if l < engine.comp.layers.len() && c < engine.comp.columns => clip_inspector(engine, play, fx, nav, ui, l, c),
        Inspect::Palette => palette_editor(engine, ui),
        _ => open = false,
    });
    open
}

fn section_label(ui: &mut egui::Ui, s: &str) {
    let t = theme::current();
    ui.add_space(8.0);
    ui.label(RichText::new(s).font(theme::bold(t.text_size - 1.0)).color(t.weak));
}

fn layer_inspector(engine: &mut Engine, play: &mut State, ui: &mut egui::Ui, li: usize, groups: &[String]) {
    let t = theme::current();
    let mut remove = false;
    let mut stop = false;
    let cols = engine.comp.columns;
    let side = ui.max_rect().left();
    let now = engine.comp.moment();
    let comp = &mut engine.comp;
    let layer = &mut comp.layers[li];
    let mut moves = Moves { now: &now, controls: &mut comp.controls, left_of: side, of: "" };
    egui::Grid::new(("layer_grid", li)).num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
        ui.label(RichText::new("Name").color(t.weak));
        ui.text_edit_singleline(&mut layer.name);
        ui.end_row();
        ui.label(RichText::new("Opacity").color(t.weak));
        ui.horizontal(|ui| {
            ui.set_min_height(drive_ui::high(ui));
            let p = Param { id: LEVEL.into(), name: "Opacity".into(), min: 0.0, max: 1.0, value: layer.opacity, log: false, whole: false, rate: false };
            match layer.drives.get(LEVEL) {
                Some(d) => drive_ui::moving(ui, d, &Param { name: String::new(), ..p.clone() }, &now),
                None => {
                    ui.add(egui::Slider::new(&mut layer.opacity, 0.0..=1.0).show_value(false));
                }
            }
            drive_ui::button(ui, &mut moves, &mut layer.drives, &p);
        });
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
    ui.weak("Used while \"Your layers follow the song\" is on (Live › Music).");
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
        if effect_row(ui, &mut moves, (li, ei), e, &mut layer.drives) {
            rm = Some(ei);
        }
    }
    if let Some(i) = rm {
        layer.remove_effect(i);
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
        engine.comp.stop(li);
    }
    if remove {
        engine.comp.layers.remove(li);
        play.inspect = None;
    }
}

fn clip_inspector(engine: &mut Engine, play: &mut State, fx: &crate::fx_library::Handle, nav: &mut Nav, ui: &mut egui::Ui, li: usize, ci: usize) {
    let t = theme::current();
    let beat = engine.comp.beat;
    let audio = engine.comp.audio;
    let palette = engine.comp.palettes.current(beat);
    let empty = engine.comp.layers[li].clips[ci].is_none();
    if empty || play.browsing {
        let shown = fx.shown();
        let mut library = false;
        egui::Frame::new().stroke(Stroke::new(1.0, t.accent)).corner_radius(t.radius).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("Effects library").font(theme::bold(t.text_size)));
                fx_bits::new_badge(ui, shown.new_ones());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    library = ui.button("Open").on_hover_text("More effects, without updating Kickline").clicked();
                });
            });
        });
        if library {
            nav.go(Go::Effects(None));
        }
        if fx_bits::make_your_own(ui, ui.available_width()) {
            nav.go(Go::Maker(empty.then_some((li, ci))));
        }
        let own: Vec<_> = shown.items.iter().filter(|i| i.status == crate::fx_library::Status::Yours).cloned().collect();
        let picked = browser(ui, engine, play, fx, nav, beat, &audio, &palette, &own);
        if let Some((name, g)) = picked {
            engine.comp.layers[li].clips[ci] = Some(Clip::new(name, g));
            engine.comp.trigger(li, ci);
            play.browsing = false;
        }
        if !empty && ui.button("Back to settings").clicked() {
            play.browsing = false;
        }
        return;
    }
    if let Some(g) = engine.comp.layers[li].clips[ci].as_ref().map(|c| c.generator.clone()) {
        effect_trouble(fx, nav, ui, &g);
    }
    let mut clear = false;
    let mut start = false;
    let now = engine.comp.moment();
    let comp = &mut engine.comp;
    let slot = &mut comp.layers[li].clips[ci];
    let Some(clip) = slot else { return };
    let mut moves = Moves { now: &now, controls: &mut comp.controls, left_of: ui.max_rect().left(), of: "" };
    ui.horizontal(|ui| {
        ui.label(RichText::new("Name").color(t.weak));
        ui.text_edit_singleline(&mut clip.name);
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("Effect: {}", generator_name(&clip.generator))).color(t.weak));
        if ui.button("Change…").clicked() {
            play.browsing = true;
        }
    });
    if let Some(paint) = clip.generator.paint_mut() {
        section_label(ui, "Colour");
        paint_edit(ui, paint, &palette);
    }
    section_label(ui, "Settings");
    gen_edit(ui, &mut moves, (li, ci), clip);
    section_label(ui, "Playback");
    transport_edit(ui, &mut moves, clip);
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        if ui.button("Play").clicked() {
            start = true;
        }
        if ui.button(RichText::new("Clear slot").color(t.err)).clicked() {
            clear = true;
        }
    });
    if clear {
        *slot = None;
        if engine.comp.layers[li].active == Some(ci) {
            engine.comp.stop(li);
        }
        play.inspect = None;
    }
    if start {
        engine.comp.trigger(li, ci);
    }
}

/// A clip whose effect is missing or switched off: why, and the way out.
fn effect_trouble(fx: &crate::fx_library::Handle, nav: &mut Nav, ui: &mut egui::Ui, g: &Generator) {
    let t = theme::current();
    let Generator::Library(c) = g else { return };
    let Some(bad) = trouble_with(g) else { return };
    let shown = fx.shown();
    let item = shown.items.iter().find(|i| i.id == c.id && i.status == crate::fx_library::Status::New);
    let listed = item.is_some();
    match bad {
        Trouble::Missing => {
            fx_bits::notice(ui, t.err, |ui| {
                ui.label(RichText::new("This clip is dark: its effect is missing").font(theme::bold(t.text_size)).color(t.err));
                ui.label(missing_note(&c.name, listed));
                ui.label(RichText::new("The other clips play as usual, and this one's settings are kept.").color(t.weak).size(t.text_size - 2.0));
            });
            if listed {
                let may = !fx.in_show_mode() || item.is_some_and(|i| i.effect.is_some());
                if fx_bits::main_button(ui, &format!("Get {}", c.name), ui.available_width(), may).on_disabled_hover_text(crate::fx_library::SHOW_MODE).clicked() {
                    fx.ask(crate::fx_library::Ask::Get(c.id.clone()));
                }
            } else if ui.button("Open the Effects library").clicked() {
                nav.go(Go::Effects(None));
            }
            if let Some(Err(e)) = &shown.note {
                ui.colored_label(t.err, e);
            }
        }
        Trouble::Off(why) => {
            fx_bits::notice(ui, t.warn, |ui| {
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
fn transport_edit(ui: &mut egui::Ui, m: &mut Moves, clip: &mut Clip) {
    let by_hand = !clip.drives.contains_key(SPEED);
    ui.horizontal(|ui| {
        ui.label("Speed");
        for (label, v) in [("¼×", 0.25), ("½×", 0.5), ("1×", 1.0), ("2×", 2.0), ("4×", 4.0)] {
            if ui.selectable_label(by_hand && (clip.speed - v).abs() < 1e-3, label).clicked() {
                clip.speed = v;
                clip.drives.remove(SPEED);
            }
        }
    })
    .response
    .on_hover_text("How fast this clip runs against the tempo.");
    let speed = Param { id: SPEED.into(), name: "speed ×".into(), min: SPEEDS.0, max: SPEEDS.1, value: clip.speed, log: true, whole: false, rate: false };
    if let Some(v) = drive_ui::slider(ui, m, &mut clip.drives, &speed) {
        clip.speed = v;
    }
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

/// Settings for an effect, without its colour (that's set separately): its
/// numbers, and what else it has.
fn gen_edit(ui: &mut egui::Ui, m: &mut Moves, id: (usize, usize), clip: &mut Clip) {
    match &clip.generator {
        Generator::Solid { .. } => {
            ui.weak("One colour everywhere.");
        }
        Generator::PaletteWash { .. } => {
            ui.weak("The four palette colours, blending into each other.");
        }
        Generator::Bands => {
            ui.weak("Sub, bass, low mid, high mid and highs as coloured bars.");
        }
        Generator::Throb { .. } | Generator::Grow { .. } => {
            ui.label("Follows the bass.");
        }
        Generator::Library(c) => {
            if let Some(e) = fx::registry::ready(&c.id) {
                ui.weak(&e.about);
            }
        }
        _ => {}
    }
    for p in clip.generator.params() {
        if let Some(v) = drive_ui::slider(ui, m, &mut clip.drives, &p) {
            clip.generator.set_param(&p.id, v);
        }
    }
    match &mut clip.generator {
        Generator::Strip(sc) => strip_edit(ui, id, sc),
        Generator::AudioFlash { band, .. } => {
            ui.horizontal(|ui| {
                ui.label("Follows");
                band_combo(ui, ("flashband", id), band, false);
            });
        }
        Generator::Sweep { inward, .. } => {
            ui.horizontal(|ui| {
                ui.selectable_value(inward, true, "Inwards");
                ui.selectable_value(inward, false, "Outwards");
            });
        }
        _ => {}
    }
}

/// Pick an effect: categories of live tiles, colour chosen on its own.
fn browser(ui: &mut egui::Ui, engine: &mut Engine, play: &mut State, fx: &crate::fx_library::Handle, nav: &mut Nav, beat: f64, audio: &AudioBands, palette: &[Rgb; 4], own: &[crate::fx_library::Item]) -> Option<(String, Generator)> {
    let t = theme::current();
    let mut cat = catalog();
    // The user's own have a place of their own, last.
    let mine: Vec<Generator> = own.iter().filter_map(|i| fx::registry::ready(&i.id)).map(|e| Generator::Library(fx::LibraryClip::new(&e))).collect();
    let yours = if mine.is_empty() { usize::MAX } else { cat.len() };
    if !mine.is_empty() {
        cat.push(("Yours", "Effects you made or added, on this computer", mine));
    }
    let mut picked = None;
    ui.add_space(4.0);
    let st = play;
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
                fx_bits::mark(ui, r.rect, if own.iter().any(|i| i.id == c.id) { "Yours" } else { "Library" });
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
                        fx_bits::own_buttons(engine, fx, nav, ui, &e, i.file.as_deref());
                    }
                });
            }
        }
    });
    picked
}

fn palette_editor(engine: &mut Engine, ui: &mut egui::Ui) {
    let t = theme::current();
    let beat = engine.comp.beat;
    let pals = &mut engine.comp.palettes;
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

    /// From the review: "Many clip tiles are black at rest (Meteor, Kick burst,
    /// Twinkle, Beat pulse), because each shows its live frame."
    #[test]
    fn no_clip_is_a_black_square_between_the_beats() {
        let quiet = AudioBands::default();
        let colours = lumen_core::palette::presets()[0].colors;
        let light = |f: &lumen_core::Frame| f.pixels.iter().map(|p| p.a * p.r.max(p.g).max(p.b)).fold(0.0, f32::max);
        let (mut seen, mut dark) = (0, 0);
        for l in lumen_core::playbook::LOOKS {
            for m in [l.wash, l.motion, l.accent].into_iter().flatten() {
                let Some(g) = lumen_core::playbook::generator_for(&m, 0, l.section) else { continue };
                for beat in [0.0, 0.6, 2.9] {
                    seen += 1;
                    dark += (light(&thumb(&g, beat, &quiet, &colours)) < 0.05) as u32;
                    for (under, least) in [(0.7, 0.25), (0.3, 0.1)] {
                        let now = light(&crate::fx_bits::thumb_lit(&g, beat, &quiet, &colours, under));
                        assert!(now > least, "{g:?} at {beat}: {now}");
                    }
                }
            }
        }
        assert!(seen > 50 && dark > 10, "it was so: {dark} of {seen}");
    }

    #[test]
    fn a_missing_clip_says_so() {
        let d = scratch();
        got(&d.0, FIRE);
        load_now(&d.0);
        let g = Generator::Library(fx::LibraryClip::new(&fx::registry::ready("fire").unwrap()));
        assert!(trouble_with(&g).is_none());
        fx::registry::switch_off("fire", "Too slow for this computer");
        assert!(matches!(trouble_with(&g), Some(Trouble::Off(_))));
        fx::registry::replace_all(vec![]);
        assert!(matches!(trouble_with(&g), Some(Trouble::Missing)));
        assert_eq!(missing_note("Fire", true), "Missing effect: Fire. Get it from the library.");
    }
}
