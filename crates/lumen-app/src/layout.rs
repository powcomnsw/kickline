//! Panel widths the user dragged, remembered between launches, the page that
//! was open, and how loud the music is when it's full. (The window's size and place, open sections and the rest of
//! what egui itself keeps are saved by eframe, in `saved_file()`.)

use eframe::egui;
use std::collections::BTreeMap;

#[derive(Debug, Default)]
pub struct Layout {
    widths: BTreeMap<String, f32>,
    dirty: bool,
}

fn file() -> std::path::PathBuf {
    crate::paths::data_dir().join("layout.txt")
}

impl Layout {
    pub fn load() -> Self {
        let text = std::fs::read_to_string(file()).unwrap_or_default();
        Layout { widths: parse(&text), dirty: false }
    }

    /// The width to start a panel at: last time's, or `default`.
    pub fn width(&self, id: &str, default: f32) -> f32 {
        self.widths.get(id).copied().unwrap_or(default)
    }

    /// The panel's width this frame.
    pub fn seen(&mut self, id: &str, w: f32) {
        let w = w.round();
        if self.widths.get(id).is_none_or(|old| (old - w).abs() >= 1.0) {
            self.widths.insert(id.to_string(), w);
            self.dirty = true;
        }
    }

    /// Write changes once the mouse is let go.
    pub fn save_when_idle(&mut self, ctx: &egui::Context) {
        if self.dirty && !ctx.input(|i| i.pointer.any_down()) {
            crate::settings::keep(&file(), &text(&self.widths));
            self.dirty = false;
        }
    }
}

/// Seconds a window keeps its size before a drag of its edge counts as over.
const SETTLED: f64 = 0.35;
/// How far the window is moved, and moved back, in pixels of the screen.
const NUDGE: f32 = 1.0;

/// Reported on Windows 10: after the window's corner was dragged, everything in
/// it was drawn about a title bar's height too high, with an empty strip along
/// the bottom, until the window was maximised and restored. The page itself is
/// laid out for the right size; it is where Windows puts the finished picture
/// that is off. Other programs drawing the same way have it
/// (github.com/glfw/glfw/issues/2533), and there moving the window by one pixel
/// puts it right. So once a change of size has settled, move it one pixel and back.
#[derive(Debug, Default)]
pub struct Nudge {
    size: egui::Vec2,
    changed_at: Option<f64>,
    /// Where the window was, while it is a pixel to the side.
    back_to: Option<egui::Pos2>,
}

impl Nudge {
    /// Where the window should be moved to now, if anywhere. `at` and `size`
    /// are its place and size; `floating` is false while it is maximised,
    /// full screen or minimised, when it must be left where it is.
    fn step(&mut self, time: f64, at: egui::Pos2, size: egui::Vec2, pixel: f32, floating: bool) -> Option<egui::Pos2> {
        if let Some(home) = self.back_to.take() {
            // (Unless it has been moved somewhere else, or maximised, in between.)
            return (floating && (at - home).length() < 3.0 * pixel).then_some(home);
        }
        if self.size != size {
            // (The first size seen is the window opening, not a drag.)
            self.changed_at = (self.size != egui::Vec2::ZERO).then_some(time);
            self.size = size;
            return None;
        }
        if time - self.changed_at? < SETTLED {
            return None;
        }
        self.changed_at = None;
        if !floating {
            return None;
        }
        self.back_to = Some(at);
        Some(at + egui::vec2(NUDGE * pixel, 0.0))
    }

    /// Call every frame. Does nothing but on Windows.
    pub fn watch(&mut self, ctx: &egui::Context) {
        if !cfg!(windows) {
            return;
        }
        let (time, window, pixel) = ctx.input(|i| (i.time, i.viewport().clone(), 1.0 / i.pixels_per_point()));
        let (Some(outer), Some(inner)) = (window.outer_rect, window.inner_rect) else { return };
        let is = |x: Option<bool>| x.unwrap_or(false);
        let floating = !is(window.maximized) && !is(window.fullscreen) && !is(window.minimized);
        if let Some(to) = self.step(time, outer.min, inner.size(), pixel, floating) {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(to));
        }
    }
}

/// Where eframe keeps the window and everything egui remembers.
pub fn saved_file() -> std::path::PathBuf {
    crate::paths::data_dir().join("window.ron")
}

/// What eframe calls the window's size and place in there.
pub const WINDOW_KEY: &str = "window";

/// The least a page can be drawn in. (The window can't be dragged to less than
/// 1060 by 660, but it has no size at all while it is minimised.)
const LEAST: egui::Vec2 = egui::vec2(480.0, 320.0);

pub fn has_room(size: egui::Vec2) -> bool {
    size.x >= LEAST.x && size.y >= LEAST.y
}

/// Whether a window can be opened at what eframe saved of it. Windows calls a
/// minimised one 0 by 0, at -32000, -32000.
fn can_open(saved: &str) -> bool {
    let number = |s: &str, after: &str| s.split_once(after)?.1.split([',', ')']).next()?.trim().parse::<f32>().ok();
    let Some((_, size)) = saved.split_once("inner_size_points:(") else { return false };
    let size = (number(size, "x:"), number(size, "y:"));
    let place = saved.split_once("outer_position_pixels:Some(").map(|(_, p)| (number(p, "x:"), number(p, "y:")));
    let on_screen = |v: Option<f32>| v.is_some_and(|v| v > -30000.0);
    matches!(size, (Some(x), Some(y)) if has_room(egui::vec2(x, y))) && place.is_none_or(|(x, y)| on_screen(x) && on_screen(y))
}

/// Called when eframe has just put the window's size and place in `storage`:
/// if it can't be opened like that, what was `kept` before goes back in.
/// Returns what to keep for the next time.
pub fn keep_window(storage: &mut dyn eframe::Storage, kept: Option<String>) -> Option<String> {
    let now = storage.get_string(WINDOW_KEY).filter(|w| can_open(w));
    if now.is_none() {
        if let Some(k) = kept.as_ref().filter(|k| can_open(k)) {
            storage.set_string(WINDOW_KEY, k.clone());
        }
    }
    now.or(kept)
}

/// Before the window is made: a size and place it can't be opened at are taken
/// out of what was saved, and it opens as it did the first time.
///
/// 26 December 2026: the installer closed Kickline while it was minimised.
/// From then on it opened 64 pixels wide, with less than nothing left for a
/// panel, and stopped right there, at every start and in every version.
pub fn mend_saved_file(path: &std::path::Path) {
    let Ok(text) = std::fs::read_to_string(path) else { return };
    let is_window = |l: &str| l.trim_start().starts_with("\"window\":");
    if text.lines().any(|l| is_window(l) && !can_open(l)) {
        let mended: String = text.lines().filter(|l| !is_window(l)).map(|l| format!("{l}\n")).collect();
        crate::settings::keep(path, &mended);
    }
}

const WHERE_KEY: &str = "where";

/// Remember the page that is open, for the next launch.
pub fn remember(storage: &mut dyn eframe::Storage, mode: crate::places::Mode, page: crate::places::Page) {
    eframe::set_value(storage, WHERE_KEY, &(mode, page));
}

/// Where to open: always on Live, whatever was open last (it was Diagnostics
/// once, ten minutes before doors). Setup opens on the page it was left on.
pub fn recall(storage: &dyn eframe::Storage) -> (crate::places::Mode, crate::places::Page) {
    let (_, page): (crate::places::Mode, _) = eframe::get_value(storage, WHERE_KEY).unwrap_or((crate::places::Mode::Play, crate::places::Page::Output));
    (crate::places::Mode::Play, page)
}

const FULL_KEY: &str = "heard_full";

/// Remember how loud the low end was when the music was full (`Engine::heard_full_level`).
/// Nothing played this time (None) leaves what was kept before.
pub fn remember_full(storage: &mut dyn eframe::Storage, level: Option<f64>) {
    if let Some(l) = level {
        eframe::set_value(storage, FULL_KEY, &l);
    }
}

/// The full level kept from the last time music was played.
pub fn recall_full(storage: &dyn eframe::Storage) -> Option<f64> {
    eframe::get_value(storage, FULL_KEY)
}

fn parse(text: &str) -> BTreeMap<String, f32> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .filter(|(k, _)| !k.trim().is_empty())
        .filter_map(|(k, v)| v.trim().parse::<f32>().ok().filter(|w| w.is_finite() && *w > 0.0).map(|w| (k.trim().to_string(), w)))
        .collect()
}

fn text(w: &BTreeMap<String, f32>) -> String {
    w.iter().map(|(k, v)| format!("{k}={v}\n")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As it was in the DJ's file.
    const MINIMISED: &str = "(normal_geometry:(outer_position_pixels:Some((x:-32000.0,y:-32000.0)),scale_factor:1.0,inner_size_points:(x:0.0,y:0.0)),fullscreen:false,maximized:false)";
    const OPEN: &str = "(normal_geometry:(outer_position_pixels:Some((x:-1900.0,y:12.0)),scale_factor:1.5,inner_size_points:(x:1280.0,y:800.0)),fullscreen:false,maximized:true)";

    #[derive(Default)]
    struct Kept(BTreeMap<String, String>);
    impl eframe::Storage for Kept {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.into(), value);
        }
        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }
        fn flush(&mut self) {}
    }

    /// Closed while minimised, it opens next time where it was before that.
    #[test]
    fn a_minimised_window_is_not_what_is_remembered() {
        use eframe::Storage;
        assert!(can_open(OPEN) && !can_open(MINIMISED) && !can_open(""));
        assert!(can_open(&OPEN.replace("Some((x:-1900.0,y:12.0))", "None")));
        let mut s = Kept::default();
        s.set_string(WINDOW_KEY, OPEN.into());
        let kept = keep_window(&mut s, None);
        assert_eq!(kept.as_deref(), Some(OPEN));
        s.set_string(WINDOW_KEY, MINIMISED.into());
        let kept = keep_window(&mut s, kept);
        assert_eq!((s.get_string(WINDOW_KEY).as_deref(), kept.as_deref()), (Some(OPEN), Some(OPEN)));
    }

    /// A file saved like that by an earlier version is mended, and everything else in it stays.
    #[test]
    fn a_saved_size_that_cannot_be_opened_is_left_out() {
        let path = std::env::temp_dir().join(format!("kickline-window-{}.ron", std::process::id()));
        let file = |w: &str| format!("{{\n    \"heard_full\": \"0.18\",\n    \"window\": \"{w}\",\n    \"where\": \"(Play,Output)\",\n}}\n");
        std::fs::write(&path, file(MINIMISED)).unwrap();
        mend_saved_file(&path);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\n    \"heard_full\": \"0.18\",\n    \"where\": \"(Play,Output)\",\n}\n");
        std::fs::write(&path, file(OPEN)).unwrap();
        mend_saved_file(&path);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), file(OPEN));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn nothing_is_drawn_in_a_window_with_no_room_for_it() {
        assert!(!has_room(egui::Vec2::ZERO) && !has_room(egui::vec2(64.0, 64.0)));
        assert!(has_room(egui::vec2(1060.0, 660.0)));
    }

    #[test]
    fn widths_come_back_as_saved_and_junk_is_ignored() {
        let mut l = Layout::default();
        l.seen("play_side", 512.4);
        l.seen("nav", 180.0);
        assert!(l.dirty);
        let back = parse(&text(&l.widths));
        assert_eq!(back.get("play_side"), Some(&512.0));
        let junk = parse("play_side=wide\nnav=-4\n=3\nstage=300");
        assert_eq!(junk.len(), 1);
        assert_eq!(Layout { widths: junk, dirty: false }.width("play_side", 400.0), 400.0);
    }

    /// After the corner is dragged and let go the window moves a pixel and
    /// straight back, once; not while it is being dragged, not on opening,
    /// and never when it is maximised.
    #[test]
    fn a_resized_window_is_nudged_once_and_put_back() {
        use egui::{pos2, vec2};
        let mut n = Nudge::default();
        let at = pos2(100.0, 50.0);
        let mut moves = Vec::new();
        let mut step = |n: &mut Nudge, t: f64, w: f32, floating: bool| moves.push(n.step(t, at, vec2(w, 800.0), 1.0, floating));
        step(&mut n, 0.0, 1280.0, true);
        step(&mut n, 5.0, 1280.0, true);
        for k in 0..10 {
            step(&mut n, 6.0 + k as f64 * 0.1, 1270.0 - k as f32, true);
        }
        step(&mut n, 7.0, 1261.0, true);
        assert!(moves.iter().all(|m| m.is_none()), "{moves:?}");
        let mut step = |t: f64, w: f32, floating: bool| n.step(t, at, vec2(w, 800.0), 1.0, floating);
        assert_eq!(step(7.4, 1261.0, true), Some(pos2(101.0, 50.0)));
        assert_eq!(step(7.43, 1261.0, true), Some(at), "and back");
        assert_eq!(step(9.0, 1261.0, true), None, "once");
        // Maximised: a new size, but it stays where it is.
        assert_eq!(step(10.0, 1920.0, false), None);
        assert_eq!(step(11.0, 1920.0, false), None);
        assert_eq!(step(12.0, 1920.0, false), None);
    }

    #[test]
    fn tiny_jitter_is_not_a_change() {
        let mut l = Layout::default();
        l.seen("nav", 200.0);
        l.dirty = false;
        l.seen("nav", 200.3);
        assert!(!l.dirty);
    }
}

#[cfg(test)]
mod where_tests {
    use super::*;
    use crate::places::{Mode, Page};
    use eframe::Storage;

    #[derive(Default)]
    struct Mem(std::collections::HashMap<String, String>);
    impl eframe::Storage for Mem {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_string(), value);
        }
        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }
        fn flush(&mut self) {}
    }

    /// Reported: adjust things, quit, and next launch it's all back to the
    /// start. The page you were on comes back with the rest.
    #[test]
    fn the_page_you_were_on_comes_back() {
        let mut s = Mem::default();
        assert_eq!(recall(&s), (Mode::Play, Page::Output), "a first launch starts where it always did");
        remember(&mut s, Mode::Setup, Page::Stage);
        assert_eq!(recall(&s), (Mode::Play, Page::Stage), "Live first, and Setup is where it was");
        // Quitting from the full-screen lights doesn't start there next time.
        remember(&mut s, Mode::Watch, Page::Music);
        assert_eq!(recall(&s), (Mode::Play, Page::Music));
        // A file from another version, or a damaged one, is just a first launch.
        s.set_string(WHERE_KEY, "(mode: Nowhere, page: 7)".into());
        assert_eq!(recall(&s), (Mode::Play, Page::Output));
    }

    /// How loud the music is when it's full comes back too, so the first
    /// track of the night has something to be judged against.
    #[test]
    fn how_loud_full_was_comes_back() {
        let mut s = Mem::default();
        assert_eq!(recall_full(&s), None);
        remember_full(&mut s, Some(0.16));
        assert_eq!(recall_full(&s), Some(0.16));
        // A launch where nothing was played keeps what was known.
        remember_full(&mut s, None);
        assert_eq!(recall_full(&s), Some(0.16));
        s.set_string(FULL_KEY, "loud".into());
        assert_eq!(recall_full(&s), None);
    }
}
