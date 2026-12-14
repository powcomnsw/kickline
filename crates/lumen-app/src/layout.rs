//! Panel widths the user dragged, remembered between launches.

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
