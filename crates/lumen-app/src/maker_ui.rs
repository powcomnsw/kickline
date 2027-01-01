//! The effect maker: make an effect by picking a shape, how it moves, what it
//! reacts to and its colours. `lumen_core::fx::maker` turns the choices into
//! an effect file; here they are picked, seen and saved.

use crate::engine::Engine;
use crate::clips::Inspect;
use crate::engine::AudioSource;
use crate::fx_library::{Ask, Status};
use crate::fx_bits::{main_button, notice, paint_edit, paint_thumb, thumb_effect};
use crate::places::{Go, Mode, Nav};
use crate::{stage, theme};
use eframe::egui::{self, Color32, RichText, Sense, Stroke, StrokeKind, Vec2};
use lumen_core::fx::maker::{new_id, Change, Colouring, Details, Join, Part, React, Recipe, Shape, SPEEDS};
use lumen_core::fx::{check, registry, EffectFile, LibraryClip, Player, Trial};
use lumen_core::{AudioBands, Clip, Frame, Generator, Paint, Section, StripPixel};
use std::sync::mpsc::Receiver;
use std::sync::Arc;

type Palette = [[f32; 3]; 4];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    Start,
    Make,
    Save,
}

/// What a slower look at the effect found.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Verdict {
    strobes: bool,
    /// 1 is where Kickline would switch it off.
    heavy: f32,
}

/// Everything that's picked: recipe, name, song parts, for Auto.
type Choices = (Recipe, String, Vec<Section>, bool);

/// The effect being changed, when it isn't a new one.
#[derive(Clone, Debug, PartialEq)]
struct Editing {
    id: String,
    version: u32,
}

/// On its way to the Effects folder.
struct Saving {
    /// As it was before, when it's being changed.
    old: Option<Arc<EffectFile>>,
    new: EffectFile,
    answer: Receiver<Result<(), String>>,
}

/// The maker, when it's open, and ones put aside half done.
#[derive(Default)]
pub struct State {
    pub open: Option<Maker>,
    pub kept: Vec<Maker>,
}

/// The maker, open or put aside half done.
pub struct Maker {
    screen: Screen,
    recipe: Recipe,
    /// As it was when it was opened.
    first: Choices,
    /// Before each change, for Undo.
    before: Vec<Recipe>,
    /// Which of the two shapes is being changed.
    part: usize,
    editing: Option<Editing>,
    name: String,
    suits: Vec<Section>,
    for_auto: bool,
    /// Play it on the real lights.
    on_lights: bool,
    /// The empty clip it goes in when it's saved.
    slot: Option<(usize, usize)>,
    paint: Paint,
    /// Effects made for previews, so each is only worked out once.
    made: Vec<(Recipe, Result<Arc<EffectFile>, String>)>,
    verdict: Option<(Recipe, Verdict)>,
    checking: Option<(Recipe, Receiver<Verdict>)>,
    saving: Option<Saving>,
    /// Why it couldn't be saved.
    trouble: Option<String>,
    /// The rig as it would look, and when that was worked out.
    rig: (f64, Vec<Vec<[u8; 3]>>),
}

impl Maker {
    fn new(slot: Option<(usize, usize)>) -> Maker {
        let suits = vec![Section::Groove, Section::BuildUp, Section::Drop];
        let recipe = Recipe::new(Shape::Rings);
        Maker {
            screen: Screen::Start,
            first: (recipe.clone(), String::new(), suits.clone(), true),
            recipe,
            before: Vec::new(),
            part: 0,
            editing: None,
            name: String::new(),
            suits,
            for_auto: true,
            on_lights: false,
            slot,
            paint: Paint::Slot(1),
            made: Vec::new(),
            verdict: None,
            checking: None,
            saving: None,
            trouble: None,
            rig: (0.0, Vec::new()),
        }
    }

    fn begin(&mut self, r: Recipe) {
        *self = Maker { screen: Screen::Make, recipe: r, ..Maker::new(self.slot) };
        self.first = self.choices();
    }

    fn choices(&self) -> Choices {
        (self.recipe.clone(), self.name.clone(), self.suits.clone(), self.for_auto)
    }

    /// Is there something here worth keeping?
    fn changed(&self) -> bool {
        self.screen != Screen::Start && self.first != self.choices()
    }

    fn effect(&mut self, r: &Recipe) -> Result<Arc<EffectFile>, String> {
        if let Some(i) = self.made.iter().position(|m| m.0 == *r) {
            let m = self.made.remove(i); // the latest used goes last
            let e = m.1.clone();
            self.made.push(m);
            return e;
        }
        let e = r.effect().map(Arc::new);
        self.made.push((r.clone(), e.clone()));
        if self.made.len() > 80 {
            drop(self.made.remove(0));
        }
        e
    }

    /// Make a change that Undo can take back.
    fn change(&mut self, r: Recipe) {
        if r == self.recipe {
            return;
        }
        // One slider being dragged is one change.
        let now = moved(&self.recipe, &r);
        let sliding = self.before.last().and_then(|b| moved(b, &self.recipe)).zip(now).is_some_and(|(before, now)| before.iter().all(|i| now.contains(i)));
        if !sliding {
            self.before.push(self.recipe.clone());
            if self.before.len() > 60 {
                self.before.remove(0);
            }
        }
        self.recipe = r;
        self.part = self.part.min(self.recipe.parts.len() - 1);
    }

    pub fn undo(&mut self) {
        if let Some(r) = self.before.pop() {
            self.recipe = r;
            self.part = self.part.min(self.recipe.parts.len() - 1);
        }
    }

    /// Have the effect as it is now looked over on another thread (it takes up to a few seconds).
    fn look_over(&mut self) -> Option<Verdict> {
        if let Some((r, rx)) = &self.checking {
            match rx.try_recv() {
                Ok(v) => {
                    self.verdict = Some((r.clone(), v));
                    self.checking = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.checking = None,
                Err(_) => {}
            }
        }
        // What was found for another strength of the same thing says nothing.
        let known = self.verdict.as_ref().filter(|v| v.0 == self.recipe).map(|v| v.1);
        if known.is_none() && self.checking.is_none() {
            if let Ok(e) = self.effect(&self.recipe.clone()) {
                let (tx, rx) = std::sync::mpsc::channel();
                let started = std::thread::Builder::new().name("effect-check".into()).spawn(move || {
                    let limit = if e.is_strip() { lumen_core::fx::file::MAX_STRIP_STEPS } else { lumen_core::fx::formula::MAX_STEPS };
                    let heavy = (check::draw_ms(&e, 20) / registry::SLOW_MS).max(e.program.steps() as f32 / limit as f32 * 0.6);
                    let _ = tx.send(Verdict { strobes: check::flashes(&e), heavy });
                });
                if started.is_ok() {
                    self.checking = Some((self.recipe.clone(), rx));
                }
            }
        }
        known
    }
}

/// Which sliders differ, or `None` when something else does.
fn moved(a: &Recipe, b: &Recipe) -> Option<Vec<usize>> {
    let numbers = |r: &Recipe| r.parts.iter().flat_map(|p| [p.number, p.width, p.amount]).collect::<Vec<_>>();
    let bare = |r: &Recipe| {
        let mut r = r.clone();
        r.parts.iter_mut().for_each(|p| (p.number, p.width, p.amount) = (0.0, 0.0, 0.0));
        r
    };
    (bare(a) == bare(b)).then(|| numbers(a).iter().zip(numbers(b)).enumerate().filter(|(_, (x, y))| **x != *y).map(|(i, _)| i).collect())
}

impl State {
    /// Open the maker. An effect left half done is offered on its first page.
    pub fn start(&mut self, slot: Option<(usize, usize)>) {
        self.put_aside();
        self.open = Some(Maker::new(slot));
    }

    /// Close the maker, keeping what was being made if anything was changed.
    pub fn put_aside(&mut self) {
        if let Some(mut m) = self.open.take() {
            (m.on_lights, m.slot) = (false, None);
            if m.changed() {
                m.screen = Screen::Make;
                self.kept.push(m);
            }
        }
    }

    /// Another show was opened: nothing meant for the last one carries over.
    pub fn another_show(&mut self) {
        if let Some(m) = &mut self.open {
            (m.on_lights, m.slot) = (false, None);
        }
    }

    /// Open one that was made in the maker: to change it, or as the start of another.
    pub fn change(&mut self, e: &EffectFile, copy: bool, for_auto: &[String]) {
        let Some(r) = e.recipe() else { return };
        self.put_aside();
        let mut m = Maker::new(None);
        m.begin(r);
        m.suits = e.parts();
        m.name = if copy { format!("{} copy", e.name).chars().take(32).collect() } else { e.name.clone() };
        if !copy {
            m.editing = Some(Editing { id: e.id.clone(), version: e.version });
            m.for_auto = for_auto.contains(&e.id);
        }
        m.first = m.choices();
        self.open = Some(m);
    }
}

/// Every frame: the lights only try an effect while the maker is on screen.
pub fn keep_up(engine: &mut Engine, play: &mut crate::clips::State, maker: &mut State, nav: &mut Nav) {
    if let Some(answer) = maker.open.as_ref().and_then(|m| m.saving.as_ref()).map(|s| s.answer.try_recv()) {
        use std::sync::mpsc::TryRecvError;
        let mut m = maker.open.take().expect("just seen");
        match (answer, m.saving.take()) {
            (Ok(Ok(())), Some(s)) => saved(engine, play, nav, &m, s),
            (Err(TryRecvError::Empty), s) => {
                m.saving = s;
                maker.open = Some(m);
            }
            (r, _) => {
                m.trouble = Some(match r {
                    Ok(Err(e)) => e,
                    _ => "The effects part of Kickline has stopped. Open Kickline again.".into(),
                });
                maker.open = Some(m);
            }
        }
    }
    // Leaving the maker, or Show mode, ends it for good: it never comes back by itself.
    if nav.mode != Mode::Play || engine.comp.director.show_mode {
        if let Some(m) = &mut maker.open {
            m.on_lights = false;
        }
    }
    let want = match &mut maker.open {
        Some(m) if nav.mode == Mode::Play && m.on_lights && m.screen != Screen::Start => {
            let (r, color) = (m.recipe.clone(), m.paint);
            m.effect(&r).ok().map(|effect| Trial { effect, color })
        }
        _ => None,
    };
    engine.comp.trial = want;
}

/// Everything the drawing needs that isn't a choice.
struct Now {
    beat: f64,
    audio: AudioBands,
    palette: Palette,
    /// No music: it moves to a made-up beat.
    practice: bool,
}

pub fn ui(engine: &mut Engine, fx: &crate::fx_library::Handle, maker: &mut State, backdrop: &crate::backdrop::State, ui: &mut egui::Ui) {
    let Some(mut m) = maker.open.take() else { return };
    let beat = engine.comp.beat;
    let practice = matches!(engine.audio, AudioSource::Off);
    let now = Now { beat, audio: if practice { check::sound(beat) } else { engine.comp.audio }, palette: engine.comp.palettes.current(beat), practice };
    ui.ctx().request_repaint();
    let stay = match m.screen {
        Screen::Start => start(engine, fx, maker, ui, &mut m, &now),
        Screen::Make => make(engine, backdrop, ui, &mut m, &now),
        Screen::Save => save(engine, fx, ui, &mut m, &now),
    };
    match stay {
        Stay::Here => maker.open = Some(m),
        // `start` may have opened another one.
        Stay::Other => {}
        Stay::Leave => {
            maker.open = Some(m);
            maker.put_aside();
        }
    }
}

enum Stay {
    Here,
    /// Another effect was opened in its place.
    Other,
    /// Close, and keep it for next time.
    Leave,
}

fn title(ui: &mut egui::Ui, back: &mut bool, text: &str, note: &str, right: impl FnOnce(&mut egui::Ui)) {
    let t = theme::current();
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        *back = ui.button("‹ Back").clicked();
        ui.label(RichText::new(text).font(theme::bold(t.text_size + 6.0)));
        ui.label(RichText::new(note).color(t.weak));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
    });
    ui.add_space(6.0);
}

fn heading(ui: &mut egui::Ui, s: &str) {
    let t = theme::current();
    ui.label(RichText::new(s).font(theme::bold(t.text_size)));
}

fn weak(ui: &mut egui::Ui, s: &str) {
    let t = theme::current();
    ui.label(RichText::new(s).color(t.weak).size(t.text_size - 2.0));
}

/// A picture of an effect to click, with its name under it.
fn picture(ui: &mut egui::Ui, m: &mut Maker, r: &Recipe, now: &Now, w: f32, name: &str, picked: bool) -> egui::Response {
    let t = theme::current();
    let h = (w * 0.5625).round();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h + 18.0), Sense::click());
    let pic = egui::Rect::from_min_size(rect.min, Vec2::new(w, h));
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        p.rect_filled(pic, t.radius, Color32::BLACK);
        if let Ok(e) = m.effect(r) {
            paint_thumb(p, pic, &thumb_effect(&e, &Default::default(), m.paint, now.beat, &now.audio, &now.palette));
        }
        let (width, col) = if picked { (2.0, t.accent) } else if resp.hovered() { (1.5, t.weak) } else { (1.0, t.line) };
        p.rect_stroke(pic, t.radius, Stroke::new(width, col), StrokeKind::Inside);
        p.text(egui::pos2(pic.center().x, pic.max.y + 9.0), egui::Align2::CENTER_CENTER, name, if picked { theme::bold(t.text_size - 2.0) } else { egui::FontId::proportional(t.text_size - 2.0) }, if picked { t.text } else { t.weak });
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, picked, name));
    resp
}

fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let t = theme::current();
    egui::Frame::new().fill(t.panel).stroke(crate::theme::edge()).corner_radius(t.radius + 2).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
    ui.add_space(6.0);
}

// ---- 1: something to start from

fn start(engine: &mut Engine, fx: &crate::fx_library::Handle, maker: &mut State, ui: &mut egui::Ui, m: &mut Maker, now: &Now) -> Stay {
    let t = theme::current();
    let mut back = false;
    title(ui, &mut back, "Make your own effect", "Pick something to start from. You can change all of it.", |_| {});
    if back {
        return Stay::Leave;
    }
    let mut stay = Stay::Here;
    let kept: Vec<_> = maker.kept.iter().map(|k| (k.recipe.clone(), k.name.clone())).collect();
    let own: Vec<Arc<EffectFile>> = {
        let shown = fx.shown();
        shown.items.iter().filter(|i| i.status == Status::Yours).filter_map(|i| i.effect.clone()).filter(|e| e.recipe().is_some()).collect()
    };
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        for (i, (r, name)) in kept.into_iter().enumerate().rev() {
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    picture(ui, m, &r, now, 110.0, "", false);
                    ui.vertical(|ui| {
                        heading(ui, &format!("Carry on with {}", if name.is_empty() { r.parts[0].shape.name() } else { &name }));
                        weak(ui, "Not saved yet.");
                        ui.horizontal(|ui| {
                            if ui.button("Carry on").clicked() {
                                let mut k = maker.kept.remove(i);
                                k.slot = m.slot;
                                maker.open = Some(k);
                                stay = Stay::Other;
                            }
                            if ui.button("Throw away").clicked() {
                                maker.kept.remove(i);
                            }
                        });
                    });
                });
            });
        }
        let starts = Recipe::starts();
        for (head, strips) in [("Across your lights", false), ("Along each strip", true)] {
            heading(ui, head);
            ui.add_space(2.0);
            let gap = 12.0;
            let cols = ((ui.available_width() + gap) / (176.0 + gap)).floor().max(1.0);
            let w = ((ui.available_width() - gap * (cols - 1.0)) / cols).floor() - 1.0;
            let list: Vec<_> = starts.iter().filter(|s| s.2.is_strip() == strips).collect();
            for row in list.chunks(cols as usize) {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for (name, note, r) in row {
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            if picture(ui, m, r, now, w, name, false).on_hover_text(*note).clicked() {
                                m.begin(r.clone());
                            }
                        });
                    }
                });
                ui.add_space(6.0);
            }
        }
        heading(ui, "Yours so far");
        if own.is_empty() {
            weak(ui, "Nothing yet. Effects you save show up here and in the effect browser.");
        }
        ui.horizontal_wrapped(|ui| {
            for e in &own {
                let Some(r) = e.recipe() else { continue };
                ui.vertical(|ui| {
                    ui.set_width(180.0);
                    picture(ui, m, &r, now, 176.0, &e.name, false);
                    ui.horizontal(|ui| {
                        for (text, copy) in [("Edit", false), ("Make a copy", true)] {
                            if ui.small_button(text).clicked() {
                                maker.change(e, copy, &engine.comp.director.library_effects);
                                stay = Stay::Other;
                            }
                        }
                    });
                });
            }
        });
        ui.add_space(8.0);
        ui.label(RichText::new("Nothing here changes your lights.").color(t.weak));
    });
    stay
}

// ---- 2: the maker

fn make(engine: &mut Engine, backdrop: &crate::backdrop::State, ui: &mut egui::Ui, m: &mut Maker, now: &Now) -> Stay {
    let t = theme::current();
    let (mut back, mut undo, mut next) = (false, false, false);
    let can_undo = !m.before.is_empty();
    let head = match &m.editing {
        Some(_) => format!("Change {}", m.name),
        None => format!("New effect: {}", if m.name.is_empty() { m.recipe.parts[0].shape.name() } else { &m.name }),
    };
    let recipe = m.recipe.clone();
    let made = m.effect(&recipe);
    title(ui, &mut back, &head, "Not saved yet", |ui| {
        next = main_button(ui, "Save…", 110.0, made.is_ok()).clicked();
        undo = ui.add_enabled(can_undo, egui::Button::new("Undo change")).clicked();
    });
    if undo {
        m.undo();
    }
    if next {
        m.screen = Screen::Save;
        if m.name.is_empty() {
            m.name = format!("My {}", m.recipe.parts[0].shape.name().to_lowercase());
        }
    }
    let side = (ui.available_width() * 0.5).clamp(420.0, 620.0);
    egui::Panel::right("maker_choices").exact_size(side).resizable(false).show(ui, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let mut r = m.recipe.clone();
            choices(ui, m, &mut r, now);
            m.change(r);
        });
    });
    egui::CentralPanel::default().frame(egui::Frame::new().inner_margin(egui::Margin { right: 8, ..Default::default() })).show(ui, |ui| {
        match &made {
            Ok(e) => see(engine, backdrop, ui, m, e, now),
            Err(why) => notice(ui, t.err, |ui| {
                ui.label(RichText::new("That's too much for one effect").font(theme::bold(t.text_size)));
                ui.label("Take the second shape away, or pick simpler ones.");
                weak(ui, why);
            }),
        }
    });
    if back {
        return Stay::Leave;
    }
    Stay::Here
}

/// The effect, large; on the rig; and what there is to know about it.
fn see(engine: &mut Engine, backdrop: &crate::backdrop::State, ui: &mut egui::Ui, m: &mut Maker, e: &Arc<EffectFile>, now: &Now) {
    let t = theme::current();
    let w = ui.available_width();
    let h = (w * 0.5625).min(ui.available_height() * 0.52);
    let p = Player::new(e.clone(), &Default::default(), m.paint, now.beat, &now.audio, &now.palette);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let pic = egui::Rect::from_center_size(rect.center(), Vec2::new((h / 0.5625).min(w), h));
    ui.painter().rect_filled(pic, t.radius, Color32::BLACK);
    paint_thumb(ui.painter(), pic, &large(&p));
    let text = if now.practice { "No music playing: moving to a practice beat" } else { "Playing to your music" };
    ui.painter().text(pic.min + Vec2::new(8.0, 8.0), egui::Align2::LEFT_TOP, text, egui::FontId::proportional(t.text_size - 2.0), if now.practice { t.weak } else { t.ok });
    ui.add_space(6.0);
    let show_mode = engine.comp.director.show_mode;
    ui.columns(2, |c| {
        let ui = &mut c[0];
        heading(ui, "On your lights");
        if engine.output.fixtures.is_empty() {
            weak(ui, "No lights set up yet.");
        } else {
            // Fifteen times a second is plenty, and leaves the engine alone.
            let time = ui.input(|i| i.time);
            if time - m.rig.0 > 0.066 || m.rig.1.len() != engine.output.fixtures.len() {
                m.rig = (time, engine.lights_for(&p));
            }
            let size = Vec2::new(ui.available_width(), (ui.available_height() - 4.0).max(80.0));
            stage::paint_these_lights(ui, engine, backdrop, &m.rig.1, size, &|_| None);
        }
        about_it(&mut c[1], m, show_mode);
    });
}

fn about_it(ui: &mut egui::Ui, m: &mut Maker, show_mode: bool) {
    let t = theme::current();
    ui.add_enabled(!show_mode, egui::Checkbox::new(&mut m.on_lights, RichText::new("Try it on my lights").font(theme::bold(t.text_size)))).on_disabled_hover_text("Not in Show mode");
    weak(ui, if m.on_lights { "On: your lights show only this until you switch it off or leave." } else { "Off: your lights aren't changing." });
    ui.add_space(6.0);
    let verdict = m.look_over();
    strobe_line(ui, verdict);
    ui.add_space(6.0);
    heavy_line(ui, verdict);
}

fn strobe_line(ui: &mut egui::Ui, v: Option<Verdict>) {
    let t = theme::current();
    let (text, note, col) = match v {
        None => ("Checking for strobing…", "", t.weak),
        Some(v) if v.strobes => ("Strobes", "Auto won't use it while Flash-safe is on.", t.warn),
        Some(_) => ("No strobing found", "Three flashes a second or fewer, at any setting.", t.ok),
    };
    ui.label(RichText::new(text).font(theme::bold(t.text_size)).color(col));
    weak(ui, note);
}

fn heavy_line(ui: &mut egui::Ui, v: Option<Verdict>) {
    let t = theme::current();
    let k = v.map_or(0.0, |v| v.heavy);
    let (word, col) = match k {
        _ if v.is_none() => ("", t.weak),
        k if k < 0.45 => ("Light", t.ok),
        k if k < 0.75 => ("Medium", t.warn),
        _ => ("Heavy", t.err),
    };
    ui.horizontal(|ui| {
        heading(ui, "How heavy it is");
        ui.label(RichText::new(word).font(theme::bold(t.text_size)).color(col));
    });
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().min(260.0), 8.0), Sense::hover());
    ui.painter().rect_filled(r, 4.0, t.line);
    ui.painter().rect_filled(egui::Rect::from_min_size(r.min, Vec2::new(r.width() * k.clamp(0.0, 1.0), 8.0)), 4.0, col);
    weak(ui, if k >= 0.75 { "Once it's saved, Kickline may switch it off for being too slow. Simpler shapes are lighter." } else { "Kickline switches off effects that are too slow." });
}

fn large(p: &Player) -> Frame {
    let (w, h) = (48usize, 27usize);
    let mut f = Frame::transparent(w, h);
    if p.effect.is_strip() {
        for y in (0..h).filter(|y| y % 4 < 2) {
            for x in 0..w {
                f.pixels[y * w + x] = p.shade(StripPixel { fixture: y / 4, fixtures: h.div_ceil(4), index: x, count: w, x: x as f32 / (w - 1) as f32, y: 0.0 });
            }
        }
    } else {
        p.draw(&mut f);
    }
    f
}

/// A row of words to pick one from.
fn pick<T: Copy + PartialEq>(ui: &mut egui::Ui, now: T, all: &[(T, String)], mut picked: impl FnMut(T)) {
    ui.horizontal_wrapped(|ui| {
        for (x, name) in all {
            if ui.selectable_label(now == *x, name).clicked() {
                picked(*x);
            }
        }
    });
}

fn choices(ui: &mut egui::Ui, m: &mut Maker, r: &mut Recipe, now: &Now) {
    let t = theme::current();
    // Which shape, when there are two.
    card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            for i in 0..r.parts.len() {
                ui.selectable_value(&mut m.part, i, RichText::new(format!("Shape {}: {}", i + 1, r.parts[i].shape.name())).font(theme::bold(t.text_size)));
            }
            if r.parts.len() < 2 && ui.button("+ Add a second shape").on_hover_text("Put something on top, or cut holes in this one").clicked() {
                let shape = if r.is_strip() { Shape::StripSparkles } else { Shape::Sparkles };
                let mut p = Part::new(if r.parts[0].shape == shape { r.parts[0].shape.family()[0] } else { shape });
                (p.react, p.slot) = (React::Kick, Some(3));
                r.parts.push(p);
                r.keep.extend(["number2".to_string(), "amount2".to_string()]);
                m.part = 1;
            }
        });
        if r.parts.len() > 1 {
            ui.horizontal(|ui| {
                ui.label("Shape 2");
                for (j, name, tip) in [(Join::Add, "goes on top", "Both light up"), (Join::Cut, "cuts out", "It makes holes in shape 1")] {
                    ui.selectable_value(&mut r.join, j, name).on_hover_text(tip);
                }
                if ui.button("Remove it").clicked() {
                    r.parts.truncate(1);
                    r.keep.retain(|k| !k.ends_with('2'));
                    m.part = 0;
                }
            });
        }
    });
    let i = m.part.min(r.parts.len() - 1);
    // Pictures show this shape by itself.
    let alone = |r: &Recipe, f: &dyn Fn(&mut Part)| {
        let mut one = Recipe { parts: vec![r.parts[i]], ..r.clone() };
        f(&mut one.parts[0]);
        one
    };
    let width = |ui: &egui::Ui, n: usize| ((ui.available_width() - 6.0 * (n as f32 - 1.0)) / n as f32).floor().min(120.0);
    card(ui, |ui| {
        heading(ui, "Shape");
        let all = r.parts[i].shape.family();
        let w = width(ui, all.len().max(6));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(6.0);
            for s in all {
                let show = alone(r, &|p| p.become_shape(*s));
                if picture(ui, m, &show, now, w, s.name(), r.parts[i].shape == *s).on_hover_text(s.note()).clicked() {
                    r.parts[i].become_shape(*s);
                }
            }
        });
        let p = &mut r.parts[i];
        for (d, x) in [(p.shape.number(), &mut p.number), (p.shape.width(), &mut p.width)] {
            if let Some(d) = d {
                ui.add(egui::Slider::new(x, d.min..=d.max).max_decimals(if d.max > 2.0 { 1 } else { 2 }).text(d.name));
            }
        }
    });
    card(ui, |ui| {
        heading(ui, "Movement");
        let all = r.parts[i].shape.moves();
        let w = width(ui, all.len().max(6));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(6.0);
            for mv in all {
                let show = alone(r, &|p| p.moves = *mv);
                if picture(ui, m, &show, now, w, mv.name(), r.parts[i].moves == *mv).clicked() {
                    r.parts[i].moves = *mv;
                }
            }
        });
        let p = &mut r.parts[i];
        if p.has_speed() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("How fast").color(t.weak));
                for (s, name) in SPEEDS {
                    if ui.selectable_label((p.speed - s).abs() < 0.01, name).clicked() {
                        p.speed = s;
                    }
                }
            });
        } else if p.moves != lumen_core::fx::maker::Move::Still {
            weak(ui, "New ones come with each hit.");
        }
    });
    card(ui, |ui| {
        let p = &mut r.parts[i];
        heading(ui, "Reacts to");
        let (was, mut react) = (p.react, p.react);
        pick(ui, was, &React::ALL.map(|x| (x, x.name().to_string())), |x| react = x);
        p.react = react;
        if p.react != React::Nothing {
            let can: Vec<(Change, String)> = Change::ALL.into_iter().filter(|c| p.can_change(*c)).map(|c| (c, c.name().to_string())).collect();
            if !p.can_change(p.change) {
                p.change = Change::Brightness;
            }
            ui.label(RichText::new("It changes").color(t.weak));
            let mut change = p.change;
            pick(ui, p.change, &can, |x| change = x);
            p.change = change;
            ui.add(egui::Slider::new(&mut p.amount, 0.0..=1.0).text("How much").custom_formatter(|x, _| format!("{:.0}%", x * 100.0)));
            react_picture(ui, m, r, i, now);
        }
    });
    card(ui, |ui| {
        heading(ui, "Colour");
        let w = width(ui, 6);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(6.0);
            for c in Colouring::ALL {
                let show = Recipe { colour: c, ..r.clone() };
                if picture(ui, m, &show, now, w, if c == Colouring::Palette { "Palette" } else { c.name() }, r.colour == c).on_hover_text(c.name()).clicked() {
                    r.colour = c;
                }
            }
        });
        match r.colour {
            Colouring::Palette => {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{} in", r.parts[i].shape.name())).color(t.weak));
                    let slot = &mut r.parts[i].slot;
                    ui.selectable_value(slot, None, "all four");
                    for k in 0..4u8 {
                        let c = now.palette[k as usize].map(|x| (x * 255.0) as u8);
                        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                        ui.painter().rect_filled(rect, 4.0, Color32::from_rgb(c[0], c[1], c[2]));
                        if *slot == Some(k) {
                            ui.painter().rect_stroke(rect, 4.0, Stroke::new(2.0, t.text), StrokeKind::Inside);
                        }
                        if resp.on_hover_text(format!("Palette colour {}", k + 1)).clicked() {
                            *slot = Some(k);
                        }
                    }
                });
                weak(ui, "It follows when the palette changes.");
            }
            Colouring::Clip => {
                paint_edit(ui, &mut m.paint, &now.palette);
                weak(ui, "Picked again on each clip.");
            }
            _ => {}
        }
    });
}

/// Two bars of hits, and between them and on them side by side.
fn react_picture(ui: &mut egui::Ui, m: &mut Maker, r: &Recipe, i: usize, now: &Now) {
    let t = theme::current();
    let p = r.parts[i];
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 34.0), Sense::hover());
    let paint = ui.painter_at(rect);
    let level = |b: f64| {
        let a = check::sound(b);
        use lumen_core::AudioBand::*;
        match p.react {
            React::Kick => a.get(Kick),
            React::Snare => a.get(Snare),
            React::HiHats => a.get(HiHat),
            React::Bass => a.get(Bass),
            React::Beat => 1.0 - b.fract() as f32,
            React::Nothing => 0.0,
        }
    };
    let n = 160;
    let at = |k: usize| k as f64 / n as f64 * 7.999;
    let pts: Vec<egui::Pos2> = (0..n).map(|k| egui::pos2(rect.min.x + w * k as f32 / n as f32, rect.max.y - 2.0 - level(at(k)) * p.amount * (rect.height() - 6.0))).collect();
    for b in 0..8 {
        let x = rect.min.x + w * b as f32 / 8.0;
        paint.line_segment([egui::pos2(x, rect.min.y), egui::pos2(x, rect.max.y)], Stroke::new(1.0, t.line));
    }
    paint.add(egui::Shape::line(pts, Stroke::new(1.5, t.accent)));
    let x = rect.min.x + w * (now.beat.rem_euclid(8.0) / 8.0) as f32;
    paint.line_segment([egui::pos2(x, rect.min.y), egui::pos2(x, rect.max.y)], Stroke::new(1.5, t.text));
    weak(ui, "Two bars: up is on the hit.");
    // Between hits and on one, at the same moment otherwise.
    let one = Recipe { parts: vec![p], ..r.clone() };
    if let Ok(e) = m.effect(&one) {
        ui.horizontal(|ui| {
            let w = ((ui.available_width() - 12.0) / 2.0).min(150.0);
            for (name, on) in [("Between hits", false), ("On the hit", true)] {
                let mut a = AudioBands::default();
                if on {
                    use lumen_core::AudioBand::*;
                    [Kick, Snare, HiHat, Bass].into_iter().for_each(|b| a.set(b, 1.0));
                }
                // The beat itself is the hit when it reacts to that.
                let beat = 16.0 + if p.react == React::Beat && !on { 0.98 } else { 0.0 };
                let (rect, _) = ui.allocate_exact_size(Vec2::new(w, w * 0.5625 + 18.0), Sense::hover());
                let pic = egui::Rect::from_min_size(rect.min, Vec2::new(w, w * 0.5625));
                ui.painter().rect_filled(pic, t.radius, Color32::BLACK);
                paint_thumb(ui.painter(), pic, &thumb_effect(&e, &Default::default(), m.paint, beat, &a, &now.palette));
                ui.painter().text(egui::pos2(pic.center().x, pic.max.y + 9.0), egui::Align2::CENTER_CENTER, name, egui::FontId::proportional(t.text_size - 2.0), t.weak);
            }
        });
    }
}

// ---- 3: saving

fn save(engine: &mut Engine, fx: &crate::fx_library::Handle, ui: &mut egui::Ui, m: &mut Maker, now: &Now) -> Stay {
    let t = theme::current();
    let mut back = false;
    title(ui, &mut back, if m.editing.is_some() { "Save your changes" } else { "Save your effect" }, "It stays on this computer.", |_| {});
    if back && m.saving.is_none() {
        m.screen = Screen::Make;
        return Stay::Here;
    }
    let recipe = m.recipe.clone();
    let Ok(e) = m.effect(&recipe) else {
        m.screen = Screen::Make;
        return Stay::Here;
    };
    let show_mode = engine.comp.director.show_mode;
    let side = (ui.available_width() * 0.42).clamp(300.0, 480.0);
    egui::Panel::left("maker_seen").exact_size(side).resizable(false).show(ui, |ui| {
        let p = Player::new(e.clone(), &Default::default(), m.paint, now.beat, &now.audio, &now.palette);
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, w * 0.5625), Sense::hover());
        ui.painter().rect_filled(rect, t.radius, Color32::BLACK);
        paint_thumb(ui.painter(), rect, &large(&p));
        weak(ui, &m.recipe.says());
        ui.add_space(8.0);
        about_it(ui, m, show_mode);
    });
    egui::CentralPanel::default().show(ui, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            heading(ui, "Name");
            let field = ui.add(egui::TextEdit::singleline(&mut m.name).char_limit(32).desired_width(320.0));
            ui.painter().rect_stroke(field.rect.expand(1.0), t.radius, Stroke::new(1.0, if field.has_focus() { t.accent } else { t.weak }), StrokeKind::Outside);
            let name = m.name.trim().to_string();
            let other = registry::all().iter().any(|x| x.name.eq_ignore_ascii_case(&name) && m.editing.as_ref().is_none_or(|d| d.id != x.id));
            if other {
                ui.label(RichText::new("Another effect has this name. You can still use it.").color(t.warn).size(t.text_size - 2.0));
            }
            ui.add_space(10.0);
            heading(ui, "Which parts of a song does it suit?");
            ui.horizontal_wrapped(|ui| {
                for s in Section::ALL {
                    let on = m.suits.contains(&s);
                    let text = RichText::new(format!("• {}", s.name())).color(if on { t.on_accent } else { crate::theme::section_color(s) });
                    if ui.selectable_label(on, text).clicked() {
                        if on { m.suits.retain(|x| *x != s) } else { m.suits.push(s) }
                    }
                }
            });
            ui.add_space(10.0);
            heading(ui, "Which sliders stay on the clip?");
            weak(ui, "Eight at most. The others stay as they are now.");
            let kept = m.recipe.kept().len();
            for s in m.recipe.sliders() {
                let mut on = m.recipe.keep.contains(&s.id);
                let full = !on && kept >= lumen_core::fx::file::MAX_SETTINGS;
                if ui.add_enabled(!full, egui::Checkbox::new(&mut on, &s.name)).changed() {
                    let mut r = m.recipe.clone();
                    if on { r.keep.push(s.id) } else { r.keep.retain(|k| *k != s.id) }
                    m.change(r);
                }
            }
            ui.add_space(10.0);
            let verdict = m.look_over();
            if verdict.is_some_and(|v| v.strobes) {
                notice(ui, t.warn, |ui| {
                    ui.label(RichText::new("Strobes: Auto won't use it while Flash-safe is on").font(theme::bold(t.text_size)).color(t.warn));
                    ui.label("It can flash more than 3 times a second, now or at the end of a slider.");
                    ui.horizontal(|ui| {
                        if ui.button("Calm it down").clicked() {
                            let r = m.recipe.calmed();
                            m.change(r);
                        }
                        weak(ui, "Or save it as it is: you can still play it yourself.");
                    });
                });
            }
            ui.checkbox(&mut m.for_auto, RichText::new("Let Auto use this").font(theme::bold(t.text_size)));
            weak(ui, "Auto plays it now and then in the parts you ticked. Saved with this show.");
            ui.add_space(12.0);
            let why = if name.is_empty() {
                "Give it a name"
            } else if m.suits.is_empty() {
                "Tick at least one part of a song"
            } else if m.saving.is_some() {
                "Saving…"
            } else if verdict.is_none() {
                "Checking for strobing…"
            } else {
                ""
            };
            ui.horizontal(|ui| {
                if main_button(ui, "Save", 160.0, why.is_empty()).clicked() {
                    send(fx, m, &name, verdict.is_some_and(|v| v.strobes));
                }
                if ui.add_enabled(m.saving.is_none(), egui::Button::new("Keep changing it")).clicked() {
                    m.screen = Screen::Make;
                }
                weak(ui, why);
            });
            if let Some(e) = &m.trouble {
                ui.add_space(6.0);
                ui.label(RichText::new(format!("Not saved. {e}")).color(t.err));
            }
        });
    });
    Stay::Here
}

/// Send the file off to be written. `saved` carries on once it is.
fn send(fx: &crate::fx_library::Handle, m: &mut Maker, name: &str, strobe: bool) {
    let (id, version) = match &m.editing {
        Some(e) => (e.id.clone(), e.version.saturating_add(1)),
        None => {
            let all = registry::all();
            let salt = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_micros() as u32);
            (new_id(name, salt, &|s| all.iter().any(|e| e.id == s)), 1)
        }
    };
    let mut suits = m.suits.clone();
    suits.sort_by_key(|s| s.index());
    let text = m.recipe.file(&Details { id: id.clone(), name: name.to_string(), version, suits, strobe });
    match EffectFile::read(&text) {
        Ok(new) => {
            let (tx, rx) = std::sync::mpsc::channel();
            fx.ask(Ask::Save(text, strobe, tx));
            m.trouble = None;
            m.saving = Some(Saving { old: match registry::get(&id) {
                registry::State::Ready(e) | registry::State::Off { effect: e, .. } => Some(e),
                registry::State::Missing => None,
            }, new, answer: rx });
        }
        Err(e) => m.trouble = Some(e),
    }
}

/// It's written: put it on its clip, tell Auto, and show it.
fn saved(engine: &mut Engine, play: &mut crate::clips::State, nav: &mut Nav, m: &Maker, s: Saving) {
    let id = &s.new.id;
    let auto = &mut engine.comp.director.library_effects;
    auto.retain(|x| x != id);
    if m.for_auto {
        auto.push(id.clone());
    }
    // Clips that play it follow the change, apart from sliders moved by hand.
    if let Some(old) = &s.old {
        for c in engine.comp.layers.iter_mut().flat_map(|l| l.clips.iter_mut().flatten()) {
            if let Generator::Library(c) = &mut c.generator {
                if c.id == *id {
                    follow(c, old, &s.new);
                }
            }
        }
    }
    if let Some((l, c)) = m.slot {
        if let Some(slot @ None) = engine.comp.layers.get_mut(l).and_then(|x| x.clips.get_mut(c)) {
            let mut clip = LibraryClip::new(&s.new);
            clip.color = m.paint;
            *slot = Some(Clip::new(s.new.name.clone(), Generator::Library(clip)));
            play.inspect = Some(Inspect::Clip(l, c));
            play.browsing = false;
        }
    }
    // Made from a clip: back to it. Otherwise, to its page.
    if nav.mode == Mode::Play && play.inspect.is_none() {
        nav.go(Go::Effects(Some(id.clone())));
    }
}

/// Sliders that weren't moved take the effect's new settings.
fn follow(c: &mut LibraryClip, old: &EffectFile, new: &EffectFile) {
    c.name = new.name.clone();
    c.strip = new.is_strip();
    c.settings.retain(|id, v| new.settings.iter().any(|s| s.id == *id) && old.settings.iter().any(|o| o.id == *id && (o.default - *v).abs() > 1e-4));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_takes_back_a_choice_and_a_whole_slide() {
        let mut m = Maker::new(None);
        m.begin(Recipe::new(Shape::Rings));
        let first = m.recipe.clone();
        let mut r = first.clone();
        r.parts[0].react = React::Kick;
        m.change(r);
        let chosen = m.recipe.clone();
        for k in 1..20 {
            let mut r = m.recipe.clone();
            r.parts[0].number = 1.0 + k as f32 * 0.2;
            m.change(r);
        }
        assert_eq!(m.before.len(), 2);
        assert_eq!(m.before.pop(), Some(chosen));
        assert_eq!(m.before.pop(), Some(first));
    }

    #[test]
    fn only_something_changed_is_kept() {
        let mut m = Maker::new(None);
        assert!(!m.changed());
        m.begin(Recipe::new(Shape::Spiral));
        assert!(!m.changed(), "a starting picture as it comes");
        m.suits.pop();
        assert!(m.changed());
        m.begin(Recipe::new(Shape::Spiral));
        m.recipe.parts[0].react = React::Snare;
        assert!(m.changed());
    }

    #[test]
    fn the_effect_is_looked_over_and_again_after_a_change() {
        let mut m = Maker::new(None);
        m.begin(Recipe::new(Shape::Stripes));
        let wait = |m: &mut Maker| {
            for _ in 0..3000 {
                if let Some(v) = m.look_over() {
                    return v;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            panic!("never looked over");
        };
        assert!(!wait(&mut m).strobes);
        let mut r = m.recipe.clone();
        r.parts[0].speed = 4.0;
        m.change(r);
        assert!(m.look_over().is_none(), "the old answer isn't given for the new effect");
        assert!(wait(&mut m).strobes);
        // Calmed down enough times, it no longer does.
        for _ in 0..4 {
            let r = m.recipe.calmed();
            m.change(r);
        }
        assert!(!wait(&mut m).strobes);
    }

    #[test]
    fn clips_follow_an_edit_but_keep_sliders_moved_by_hand() {
        let make = |speed: f32, number: f32| {
            let mut r = Recipe::new(Shape::Rings);
            (r.parts[0].speed, r.parts[0].number) = (speed, number);
            r.effect().unwrap()
        };
        let (old, new) = (make(0.5, 3.0), make(0.25, 5.0));
        let mut c = LibraryClip::new(&old);
        c.settings.insert("number1".into(), 7.0);
        follow(&mut c, &old, &new);
        assert_eq!(c.settings.into_iter().collect::<Vec<_>>(), [("number1".to_string(), 7.0)]);
    }
}
