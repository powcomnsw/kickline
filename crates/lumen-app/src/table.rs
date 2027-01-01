//! For tests: Kickline's pages without a window. What is drawn can be read,
//! and clicked by its words, as someone in front of it would.

use crate::{chrome, example_stages, fx_library, guide, project, theme, updates, Behind, Engine, LumenApp};
use eframe::egui::{self, vec2, Event, Modifiers, PointerButton, Pos2, Rect, Shape, Vec2};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// Every word that can be seen, and where.
pub type Words = Vec<(String, Rect)>;

/// What it is drawn on.
pub struct Glass {
    pub ctx: egui::Context,
    pub size: Vec2,
}

impl Glass {
    /// As small as Kickline's window gets. (On Windows it has its own three
    /// buttons in the top bar, and is wider by them.)
    pub fn smallest() -> Glass {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        theme::apply(&ctx);
        Glass { ctx, size: vec2(1060.0 + if chrome::own() { chrome::BUTTONS_W } else { 0.0 }, 660.0) }
    }

    /// One picture, after `events`.
    pub fn draw(&self, events: Vec<Event>, page: impl FnMut(&mut egui::Ui)) -> Words {
        let input = egui::RawInput { screen_rect: Some(self.rect()), events, ..Default::default() };
        let mut out = self.ctx.run_ui(input, page);
        out.textures_delta.clear();
        let mut words = Vec::new();
        for s in &out.shapes {
            let mut here = Vec::new();
            words_in(&s.shape, &mut here);
            words.extend(here.into_iter().filter(|(_, r)| s.clip_rect.contains_rect(r.shrink(2.0))));
        }
        words
    }

    pub fn rect(&self) -> Rect {
        Rect::from_min_size(Pos2::ZERO, self.size)
    }
}

fn words_in(shape: &Shape, out: &mut Words) {
    match shape {
        Shape::Text(t) => out.push((t.galley.text().to_string(), t.visual_bounding_rect())),
        Shape::Vec(v) => v.iter().for_each(|s| words_in(s, out)),
        _ => {}
    }
}

/// Something that is drawn on a glass, to be read and clicked there.
pub trait Table {
    fn glass(&self) -> &Glass;

    /// One picture of it, after `events`.
    fn look(&mut self, events: Vec<Event>) -> Words;

    /// What it shows once it has settled.
    fn words(&mut self) -> Words {
        for _ in 0..3 {
            self.look(Vec::new());
        }
        self.look(Vec::new())
    }

    fn sees(&mut self, word: &str) -> bool {
        self.words().iter().any(|(w, _)| w.contains(word))
    }

    /// Where a word is: one that is just that, or else has it in it.
    fn place(&mut self, word: &str) -> Rect {
        let words = self.words();
        let exact = words.iter().find(|(w, _)| w == word).or_else(|| words.iter().find(|(w, _)| w.contains(word)));
        exact.unwrap_or_else(|| panic!("\"{word}\" isn't to be seen. There is: {:?}", words.iter().map(|w| w.0.as_str()).collect::<Vec<_>>())).1
    }

    fn click(&mut self, word: &str) {
        let at = self.place(word).center();
        self.click_at(at);
    }

    fn click_at(&mut self, at: Pos2) {
        assert!(self.glass().rect().contains(at), "{at:?} is off the screen");
        let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        self.look(vec![Event::PointerMoved(at)]);
        self.look(vec![button(true)]);
        self.look(vec![button(false)]);
    }

    /// Clicks into a box and writes in it.
    fn write(&mut self, into: &str, text: &str) {
        self.click(into);
        self.look(vec![Event::Text(text.into())]);
    }

    /// Presses a key and lets it go.
    fn press(&mut self, key: egui::Key) {
        let e = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
        self.look(vec![e(true)]);
        self.look(vec![e(false)]);
    }

    /// Turns the wheel over this word, until another one can be seen.
    fn scroll_down(&mut self, over: &str, until: &str) {
        let at = self.place(over).center();
        for _ in 0..40 {
            if self.sees(until) {
                return;
            }
            let wheel = Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -40.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Modifiers::NONE };
            self.look(vec![Event::PointerMoved(at), wheel]);
        }
        panic!("\"{until}\" doesn't come into sight");
    }
}

/// All of Kickline over a show, with nothing going on behind it: no sound, no
/// network, no lights. (What it saves goes to the tests' own home.)
pub struct Kickline {
    pub glass: Glass,
    pub app: LumenApp,
}

impl Kickline {
    pub fn with(show: crate::show::Project) -> Kickline {
        let engine = Arc::new(Mutex::new(Engine::new(show.composition, show.output)));
        // (A file of its own: tests run side by side.)
        static NTH: AtomicUsize = AtomicUsize::new(1);
        let nowhere = crate::paths::projects_dir().join(format!("On the table {}.json", NTH.fetch_add(1, Ordering::Relaxed)));
        let behind = Behind { nodes: lumen_output::NodeWatcher::idle(), rekordbox: Default::default(), control: Default::default(), fx: fx_library::Handle::to_nobody(), updates: updates::Handle::to_nobody() };
        let mut app = LumenApp::over(engine, project::Session::new(nowhere, true), guide::Guide::starting(false), behind);
        app.layout = Default::default(); // (not the panels as another test left them)
        Kickline { glass: Glass::smallest(), app }
    }

    /// The stage most of this is tried on: 19 lights in ten groups.
    pub fn with_the_face() -> Kickline {
        Kickline::with(example_stages::face_show())
    }

    pub fn engine(&self) -> MutexGuard<'_, Engine> {
        self.app.engine.lock().expect("nobody else has it")
    }
}

impl Table for Kickline {
    fn glass(&self) -> &Glass {
        &self.glass
    }

    fn look(&mut self, events: Vec<Event>) -> Words {
        let Kickline { glass, app } = self;
        let engine = app.engine.clone();
        glass.draw(events, |ui| {
            let ctx = ui.ctx().clone();
            let mut e = engine.lock().expect("nobody else has it");
            let _ = app.pages(&mut e, ui, &ctx); // (What there is to save isn't saved.)
        })
    }
}

/// It draws, and it can be clicked: Live, and Setup's pages.
#[test]
fn every_page_can_be_drawn_without_a_window() {
    let mut k = Kickline::with_the_face();
    for (word, sees) in [("Setup", "Light controllers"), ("Music", "Where the music comes from"), ("Diagnostics", "Kickline"), ("Looks", "Auto"), ("Design", "Stage"), ("Live", "Hold to build")] {
        k.click(word);
        assert!(k.sees(sees), "{word}");
    }
}

/// It stopped the Mac build of 0.15.6: a test had left the list of lights wide,
/// and what another one looked for had no room beside it.
#[test]
fn a_table_is_never_as_another_test_left_it() {
    let mut left = crate::layout::Layout::load();
    left.seen("ao_left", 420.0);
    left.save_when_idle(&egui::Context::default());
    let k = Kickline::with_the_face();
    assert_eq!(k.app.layout.width("ao_left", 262.0), 262.0);
}
