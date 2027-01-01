//! "Record set": the button, and where the last one was saved.

use crate::engine::Engine;
use crate::{paths, theme};
use eframe::egui;

/// Where the last recording was saved, or why it wasn't.
pub type Last = Option<Result<std::path::PathBuf, String>>;

/// Start or stop recording the set (to the Desktop).
pub fn toggle(engine: &mut Engine, last: &mut Last) {
    if engine.set_rec.is_some() {
        *last = engine.stop_set_recording();
    } else {
        let (_, stamp) = paths::timestamp();
        let path = paths::reports_dir().join(format!("kickline-set-{stamp}.json.gz"));
        *last = engine.start_set_recording(path).err().map(Err);
    }
}

pub fn ui(engine: &mut Engine, last: &mut Last, ui: &mut egui::Ui) {
    let t = theme::current();
    ui.horizontal(|ui| {
        if let Some(r) = &engine.set_rec {
            let (secs, mark) = (r.seconds(), r.mark);
            let name = lumen_core::recording::section_for_mark(mark).map_or("none", |s| s.name());
            if ui.button("Stop recording").clicked() {
                toggle(engine, last);
            }
            ui.colored_label(t.err, format!("REC {:.0}:{:02.0}", (secs / 60.0).floor(), secs % 60.0));
            ui.label(egui::RichText::new(format!("part you marked: {name} (keys 1 Groove · 2 Melodic · 3 Build-up · 4 Pause · 5 Drop · 0 none)")).color(t.weak).size(t.text_size - 2.0));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        } else {
            let start = ui.button("Record set").on_hover_text("Records what Kickline hears and decides (not the music itself) and rekordbox's tracks, about 7 MB an hour, so the set can be replayed and the lights tuned. Saved on the Desktop when you stop.");
            if start.clicked() {
                toggle(engine, last);
            }
            match last {
                Some(Ok(p)) => {
                    ui.colored_label(t.ok, format!("Saved {}", p.display()));
                }
                Some(Err(e)) => {
                    ui.colored_label(t.err, e);
                }
                None => {}
            }
        }
    });
}
