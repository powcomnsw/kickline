//! The Effects library page under Set up: what there is, one effect up
//! close, and what came of getting it.

use crate::engine::AudioSource;
use crate::clips::{paint_edit, paint_thumb, thumb_effect};
use crate::fx_library::{visible, Ask, Filter, Item, Status, Which, SHOW_MODE};
use crate::{paths, stage, theme, Mode, Page, View};
use eframe::egui::{self, Color32, CornerRadius, RichText, Sense, Stroke, StrokeKind, Vec2};
use lumen_core::fx::{Colour, EffectFile, Player};
use lumen_core::{AudioBands, Frame, Paint, Section, StripPixel};
use std::collections::BTreeMap;

type Palette = [[f32; 3]; 4];

#[derive(Default)]
pub struct State {
    query: String,
    filter: Filter,
    /// The effect being looked at up close.
    pub detail: Option<String>,
    /// Its settings and colour, as tried out on the page.
    settings: BTreeMap<String, f32>,
    paint: Option<Paint>,
    /// The page was on screen last frame.
    open: bool,
}

/// Notice the page being opened and left: opening it looks for new effects,
/// leaving it means the new ones have been seen.
pub fn watch_page(v: &mut View) {
    let show_mode = v.e.comp.director.show_mode;
    v.s.fx.set_show_mode(show_mode);
    let open = v.s.mode == Mode::Setup && v.s.page == Page::Effects;
    if open != v.s.fx_page.open {
        v.s.fx_page.open = open;
        v.s.fx.ask(if open { Ask::Open } else { Ask::Saw });
        if !open {
            v.s.fx.ask(Ask::ForgetNote);
        }
    }
}

pub fn open(v: &mut View, effect: Option<String>) {
    v.s.mode = Mode::Setup;
    v.s.page = Page::Effects;
    look_at(&mut v.s.fx_page, effect);
}

fn look_at(st: &mut State, effect: Option<String>) {
    st.detail = effect;
    st.settings.clear();
    st.paint = None;
}

/// "Groove", "Drop"... with their colours.
fn parts(ui: &mut egui::Ui, e: &EffectFile) {
    let t = theme::current();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for s in Section::ALL.into_iter().filter(|s| e.tags.suits(*s)) {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 3.5, stage::section_color(s));
            ui.label(RichText::new(s.name()).size(t.text_size - 3.0));
            ui.add_space(4.0);
        }
    });
}

fn strobes(ui: &mut egui::Ui) {
    let t = theme::current();
    egui::Frame::new().stroke(Stroke::new(1.0, t.warn)).corner_radius(CornerRadius::same(9)).inner_margin(egui::Margin::symmetric(7, 1)).show(ui, |ui| {
        ui.label(RichText::new("Strobes").font(theme::bold(t.text_size - 3.0)).color(t.warn));
    });
}

/// A button filled with the accent colour.
pub fn main_button(ui: &mut egui::Ui, text: &str, width: f32, on: bool) -> egui::Response {
    let t = theme::current();
    let b = egui::Button::new(RichText::new(text).font(theme::bold(t.text_size)).color(if on { t.on_accent } else { t.weak }))
        .fill(if on { t.accent } else { t.raised });
    wide(ui, width, on, b)
}

fn wide(ui: &mut egui::Ui, width: f32, on: bool, b: egui::Button) -> egui::Response {
    ui.add_enabled_ui(on, |ui| ui.add_sized(Vec2::new(width, 28.0), b)).inner
}

/// Get, Update available, Got: whichever it is.
fn get_button(ui: &mut egui::Ui, i: &Item, width: f32, may: bool, asks: &mut Vec<Ask>) {
    let t = theme::current();
    // One whose file is already on this Mac needs no fetching.
    let may = may || (i.status == Status::New && i.effect.is_some());
    let why = if may { "" } else { SHOW_MODE };
    match i.status {
        Status::New => {
            if main_button(ui, "Get", width, may).on_disabled_hover_text(why).clicked() {
                asks.push(Ask::Get(i.id.clone()));
            }
        }
        Status::Update => {
            let b = egui::Button::new(RichText::new("Update available").font(theme::bold(t.text_size - 1.0)).color(t.accent)).stroke(Stroke::new(1.0, t.accent));
            if wide(ui, width, may, b).on_hover_text("Changes how it looks in shows that use it").on_disabled_hover_text(why).clicked() {
                asks.push(Ask::Get(i.id.clone()));
            }
        }
        Status::Got => {
            ui.label(RichText::new("Got").font(theme::bold(t.text_size)).color(t.ok));
        }
        Status::Yours => {
            ui.label(RichText::new("Yours").font(theme::bold(t.text_size)).color(t.ok));
        }
        Status::NeedsNewerKickline => {
            ui.label(RichText::new("Needs a newer Kickline").color(t.weak));
        }
    }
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

fn ago(then: u64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let s = |n: u64, what: &str| format!("Checked {n} {what}{} ago", if n == 1 { "" } else { "s" });
    match now.saturating_sub(then) {
        _ if then == 0 => "Not checked yet".into(),
        x if x < 60 => "Checked just now".into(),
        x if x < 3600 => s(x / 60, "minute"),
        x if x < 86_400 => s(x / 3600, "hour"),
        x => s(x / 86_400, "day"),
    }
}

pub fn ui(v: &mut View, ui: &mut egui::Ui) {
    let t = theme::current();
    let shown = v.s.fx.shown();
    let beat = v.e.comp.beat;
    // With no music playing, previews move to a made-up beat instead of sitting dark.
    let audio = if matches!(v.e.audio, AudioSource::Off) { lumen_core::fx::check::sound(beat) } else { v.e.comp.audio };
    let palette = v.e.comp.palettes.current(beat);
    let may = !v.s.fx.in_show_mode();
    let mut asks: Vec<Ask> = Vec::new();
    ui.add_space(6.0);
    let detail = v.s.fx_page.detail.clone().and_then(|id| shown.items.iter().find(|i| i.id == id && i.effect.is_some()).cloned());
    if let Some(i) = detail {
        effect_page(v, ui, &i, may, beat, &audio, &palette, &mut asks);
        note(ui, &shown.note, &mut asks);
        asks.into_iter().for_each(|a| v.s.fx.ask(a));
        return;
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new("Effects library").font(theme::bold(t.text_size + 6.0)));
        new_badge(ui, shown.new_ones());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Back to Play").clicked() {
                v.s.mode = Mode::Play;
            }
            if crate::maker_ui::make_your_own(ui, 150.0) {
                crate::maker_ui::open(v, None);
            }
        });
    });
    ui.label(RichText::new("New lighting effects without updating Kickline. Nothing is added until you press Get.").color(t.weak));
    ui.add_space(4.0);
    if !may {
        notice(ui, t.warn, |ui| {
            ui.label("Show mode is on, so nothing is fetched. Everything you've got works as usual.");
        });
    } else if let Some(e) = &shown.trouble {
        notice(ui, t.warn, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(e).font(theme::bold(t.text_size)));
                ui.label("Everything you've got works offline.");
                if ui.button("Try again").clicked() {
                    asks.push(Ask::Open);
                }
            });
        });
    }
    note(ui, &shown.note, &mut asks);
    let st = &mut v.s.fx_page;
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut st.query).hint_text("Search effects: name or what it does").desired_width(280.0));
        for (w, name) in Which::ALL {
            let n = shown.items.iter().filter(|i| w.holds(i.status)).count();
            ui.selectable_value(&mut st.filter.which, w, format!("{name} {n}"));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add_enabled(may && shown.busy.is_none(), egui::Button::new("Check again")).on_disabled_hover_text(if may { "" } else { SHOW_MODE }).clicked() {
                asks.push(Ask::Open);
            }
            ui.label(RichText::new(shown.busy.clone().unwrap_or_else(|| ago(shown.checked))).color(t.weak).size(t.text_size - 2.0));
        });
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new("Suits").color(t.weak));
        for s in Section::ALL {
            let on = st.filter.part == Some(s);
            if ui.selectable_label(on, s.name()).clicked() {
                st.filter.part = if on { None } else { Some(s) };
            }
        }
        ui.checkbox(&mut st.filter.no_strobe, "No strobing effects");
    });
    ui.add_space(6.0);
    let list = visible(&shown.items, &st.query, &st.filter);
    let foot = 34.0 + 20.0 * shown.errors.len().min(3) as f32;
    let mut look = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).max_height((ui.available_height() - foot).max(120.0)).show(ui, |ui| {
        if list.is_empty() {
            ui.add_space(20.0);
            ui.label(RichText::new(if shown.items.is_empty() { "No effects here yet. They show up once Kickline has reached the library." } else { "Nothing matches. Clear the search or the filters." }).color(t.weak));
        }
        let gap = 12.0;
        let cols = ((ui.available_width() + gap) / (190.0 + gap)).floor().max(1.0);
        let w = ((ui.available_width() - gap * (cols - 1.0)) / cols).floor() - 1.0;
        for row in list.chunks(cols as usize) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for i in row {
                    if tile(ui, i, w, may, beat, &audio, &palette, &mut asks) {
                        look = Some(i.id.clone());
                    }
                }
            });
            ui.add_space(gap);
        }
    });
    if look.is_some() {
        look_at(st, look);
    }
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(RichText::new("Got an effect file? Drop it on this window, or put it in your Effects folder.").color(t.weak).size(t.text_size - 2.0));
        if ui.small_button("Show folder").clicked() {
            paths::reveal(&paths::effects_dir().join("."));
        }
        let mut on = shown.check_at_launch;
        if ui.checkbox(&mut on, RichText::new("Check for new effects when Kickline opens").color(t.weak).size(t.text_size - 2.0)).changed() {
            asks.push(Ask::CheckAtLaunch(on));
        }
    });
    for (f, why) in shown.errors.iter().take(3) {
        ui.label(RichText::new(format!("{f} wasn't loaded. {why}")).color(t.err).size(t.text_size - 2.0));
    }
    asks.into_iter().for_each(|a| v.s.fx.ask(a));
}

/// What came of the last button or dropped file.
pub fn note(ui: &mut egui::Ui, note: &Option<Result<String, String>>, asks: &mut Vec<Ask>) {
    let t = theme::current();
    let Some(n) = note else { return };
    let (text, color) = match n {
        Ok(s) => (s, t.ok),
        Err(s) => (s, t.err),
    };
    notice(ui, color, |ui| {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("OK").clicked() {
                    asks.push(Ask::ForgetNote);
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true), |ui| ui.label(text));
            });
        });
    });
}

pub fn new_badge(ui: &mut egui::Ui, n: usize) {
    let t = theme::current();
    if n > 0 {
        egui::Frame::new().fill(t.accent).corner_radius(CornerRadius::same(9)).inner_margin(egui::Margin::symmetric(8, 1)).show(ui, |ui| {
            ui.label(RichText::new(format!("{n} new")).font(theme::bold(t.text_size - 3.0)).color(t.on_accent));
        });
    }
}

/// One effect on the page. True when it was clicked to see more.
#[allow(clippy::too_many_arguments)]
fn tile(ui: &mut egui::Ui, i: &Item, w: f32, may: bool, beat: f64, audio: &AudioBands, palette: &Palette, asks: &mut Vec<Ask>) -> bool {
    let t = theme::current();
    let mut look = false;
    let inner = w - 12.0;
    egui::Frame::new().fill(t.panel).stroke(crate::theme::edge()).corner_radius(t.radius + 2).inner_margin(egui::Margin::same(5)).show(ui, |ui| {
        ui.allocate_ui_with_layout(Vec2::new(inner, 254.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_min_size(Vec2::new(inner, 254.0));
            ui.set_max_width(inner);
            ui.spacing_mut().item_spacing.y = 4.0;
            let (r, resp) = ui.allocate_exact_size(Vec2::new(inner, (inner * 0.5625).min(110.0)), Sense::click());
            ui.painter().rect_filled(r, t.radius, Color32::BLACK);
            match &i.effect {
                Some(e) if ui.is_rect_visible(r) => {
                    paint_thumb(ui.painter(), r, &thumb_effect(e, &BTreeMap::new(), Paint::Slot(1), beat, audio, palette));
                    if resp.hovered() {
                        ui.painter().rect_stroke(r, t.radius, Stroke::new(1.5, t.weak), StrokeKind::Inside);
                    }
                }
                Some(_) => {}
                None => {
                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, "No preview yet", egui::FontId::proportional(t.text_size - 2.0), t.weak);
                }
            }
            if i.unseen && i.status == Status::New {
                let b = egui::Rect::from_min_size(r.min + Vec2::splat(6.0), Vec2::new(36.0, 17.0));
                ui.painter().rect_filled(b, 8.0, t.accent);
                ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, "New", theme::bold(t.text_size - 3.0), t.on_accent);
            }
            look = i.effect.is_some() && resp.on_hover_text("See it up close").clicked();
            ui.add_space(2.0);
            ui.label(RichText::new(&i.name).font(theme::bold(t.text_size)));
            if let Some(e) = &i.effect {
                ui.label(RichText::new(&e.about).color(t.weak).size(t.text_size - 2.0));
                parts(ui, e);
                if e.tags.strobe {
                    strobes(ui);
                }
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| get_button(ui, i, inner, may, asks));
        });
    });
    look
}

/// One effect up close: on a strip, on a panel, and across the canvas.
#[allow(clippy::too_many_arguments)]
fn effect_page(v: &mut View, ui: &mut egui::Ui, i: &Item, may: bool, beat: f64, audio: &AudioBands, palette: &Palette, asks: &mut Vec<Ask>) {
    let t = theme::current();
    let Some(e) = i.effect.clone() else { return };
    let mut back = false;
    let mut find = false;
    ui.horizontal(|ui| {
        back = ui.button("‹ Effects library").clicked();
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new(&i.name).font(theme::bold(t.text_size + 6.0)));
        ui.label(RichText::new(&e.about).color(t.weak));
    });
    if i.status == Status::Yours {
        crate::maker_ui::own_buttons(v, ui, &e, i.file.as_deref());
    }
    ui.add_space(4.0);
    let st = &mut v.s.fx_page;
    let mut paint = st.paint.unwrap_or(Paint::Slot(1));
    egui::Panel::right("fx_detail").default_size(290.0).resizable(false).show(ui, |ui| {
        ui.add_space(6.0);
        get_button(ui, i, ui.available_width(), may, asks);
        if i.status == Status::New {
            ui.label(RichText::new("Works offline once you've got it.").color(t.weak).size(t.text_size - 2.0));
        } else if i.status != Status::NeedsNewerKickline {
            find = ui.button("Use it: go to Play").clicked();
            let auto = &mut v.e.comp.director.library_effects;
            let mut on = auto.contains(&i.id);
            if ui.checkbox(&mut on, "Let Auto use this").on_hover_text("Auto plays it now and then, in the parts it suits. Saved with this show").changed() {
                auto.retain(|x| *x != i.id);
                if on {
                    auto.push(i.id.clone());
                }
            }
            if on && e.tags.strobe && v.e.comp.director.flash_safe {
                ui.label(RichText::new("It strobes, so not while Flash-safe is on.").color(t.warn).size(t.text_size - 2.0));
            }
        }
        let heading = |ui: &mut egui::Ui, s: &str| {
            ui.add_space(10.0);
            ui.label(RichText::new(s).font(theme::bold(t.text_size - 1.0)).color(t.weak));
        };
        heading(ui, "Try the settings");
        ui.label(RichText::new("The previews follow. Your lights don't change.").color(t.weak).size(t.text_size - 2.0));
        for s in &e.settings {
            let x = st.settings.entry(s.id.clone()).or_insert(s.default);
            ui.add(egui::Slider::new(x, s.min..=s.max).text(&s.name));
        }
        if e.colour == Colour::Clip {
            paint_edit(ui, &mut paint, palette);
        } else {
            ui.label(RichText::new(if e.colour == Colour::Palette { "Uses all four palette colours." } else { "Has colours of its own." }).color(t.weak));
        }
        heading(ui, "Suits these parts of a song");
        parts(ui, &e);
        heading(ui, "Strobes");
        ui.label(if e.tags.strobe { "Yes. Not for a flash-safe show." } else { if i.status == Status::Yours { "None found." } else { "No." } });
        heading(ui, "Where to find it");
        let yours = if i.status == Status::Yours { " and Yours" } else { "" };
        ui.label(format!("In the effect browser, under {}{yours}. In every show.", e.category()));
        heading(ui, "About this file");
        let from = if i.status == Status::Yours { "your own file" } else { "approved for the Kickline library" };
        ui.label(format!("Version {} · by {} · {from}", e.version, e.made_by));
        if matches!(i.status, Status::Got | Status::Update) {
            ui.add_space(12.0);
            let b = egui::Button::new(RichText::new("Remove").color(t.err));
            if ui.add_enabled(may, b).on_hover_text("Clips that use it stay dark until you get it again").on_disabled_hover_text("Not in Show mode").clicked() {
                asks.push(Ask::Remove(i.id.clone()));
            }
        }
    });
    st.paint = Some(paint);
    let settings = st.settings.clone();
    egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
        let p = Player::new(e.clone(), &settings, paint, beat, audio, palette);
        let room = ui.available_width() - 14.0;
        let show = |ui: &mut egui::Ui, title: &str, f: &Frame, size: Vec2| {
            ui.label(RichText::new(title).font(theme::bold(t.text_size - 1.0)).color(t.weak));
            let (r, _) = ui.allocate_exact_size(Vec2::new(room, size.y), Sense::hover());
            let r = egui::Rect::from_center_size(r.center(), size);
            ui.painter().rect_filled(r, t.radius, Color32::BLACK);
            paint_thumb(ui.painter(), r, f);
            ui.add_space(8.0);
        };
        show(ui, "On a strip", &on_strips(&p, 72, 1), Vec2::new(room, 22.0));
        let left = (ui.available_height() - 70.0).max(160.0);
        let panel = (left * 0.42).min(room);
        show(ui, "On a panel", &if e.is_strip() { on_strips(&p, 16, 16) } else { on_canvas(&p, 16, 16) }, Vec2::splat(panel));
        let h = (left * 0.58).min(room * 0.5625);
        show(ui, "Across the whole canvas", &if e.is_strip() { on_strips(&p, 64, 9) } else { on_canvas(&p, 64, 36) }, Vec2::new(h / 0.5625, h));
    });
    if back {
        look_at(&mut v.s.fx_page, None);
    }
    if find {
        v.s.mode = Mode::Play;
    }
}

fn on_canvas(p: &Player, w: usize, h: usize) -> Frame {
    let mut f = Frame::transparent(w, h);
    p.draw(&mut f);
    f
}

/// Along `n` strips, one under the other. A picture effect is seen through its middle row.
fn on_strips(p: &Player, w: usize, n: usize) -> Frame {
    if !p.effect.is_strip() {
        return on_canvas(p, w, n);
    }
    // A dark row between strips, unless there's only one.
    let rows = if n == 1 { 1 } else { n * 2 - 1 };
    let mut f = Frame::transparent(w, rows);
    for s in 0..n {
        for x in 0..w {
            f.pixels[s * 2 * w * usize::from(n > 1) + x] = p.shade(StripPixel { fixture: s, fixtures: n, index: x, count: w, x: x as f32 / (w - 1) as f32, y: 0.0 });
        }
    }
    f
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
