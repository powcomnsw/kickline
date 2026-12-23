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
            let _ = std::fs::write(file(), text(&self.widths));
            self.dirty = false;
        }
    }
}

/// Where eframe keeps the window and everything egui remembers.
pub fn saved_file() -> std::path::PathBuf {
    crate::paths::data_dir().join("window.ron")
}

const WHERE_KEY: &str = "where";

/// Remember the page that is open, for the next launch.
pub fn remember(storage: &mut dyn eframe::Storage, mode: crate::Mode, page: crate::Page) {
    eframe::set_value(storage, WHERE_KEY, &(mode, page));
}

/// The page to open on: last time's, or the usual start. (Never straight
/// into the full-screen lights, which hide every control.)
pub fn recall(storage: &dyn eframe::Storage) -> (crate::Mode, crate::Page) {
    let (mode, page) = eframe::get_value(storage, WHERE_KEY).unwrap_or((crate::Mode::Play, crate::Page::Output));
    (if mode == crate::Mode::Watch { crate::Mode::Play } else { mode }, page)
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
    use crate::{Mode, Page};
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
        assert_eq!(recall(&s), (Mode::Setup, Page::Stage));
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
