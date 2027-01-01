//! What opens under the row at the top of Live: the tempo, the music, the lights.

use crate::engine::{self, Engine};
use crate::places::{Nav, Page};
use crate::{link, node_status, record_ui, rekordbox, stage, theme, util};
use eframe::egui::{self, Vec2};
use lumen_output::NodeWatcher;
use std::sync::Mutex;

/// Tempo: Link, Tap and the beat, and the tempo itself while nothing sets it.
pub fn tempo(engine: &mut Engine, ui: &mut egui::Ui) {
    let t = theme::current();
    let synced = engine.clock_out.source != lumen_core::ClockSource::Manual;
    let link = engine.sync.link_enabled;
    let b = egui::Button::new(egui::RichText::new("Link").font(theme::bold(t.text_size)).color(if link { theme::on().1 } else { t.weak })).fill(if link { theme::on().0 } else { t.raised }).min_size(Vec2::new(60.0, 30.0));
    if ui.add(b).on_hover_text(if link::LinkSync::AVAILABLE { "Follow tempo and beat from rekordbox via Ableton Link" } else { "This build was made without Ableton Link" }).clicked() {
        engine.sync.link_enabled = !link;
    }
    let tap = egui::Button::new(egui::RichText::new("Tap").color(t.weak)).frame(false).min_size(Vec2::new(36.0, 30.0));
    if ui.add_enabled(!synced, tap).on_hover_text("Tap the beat to set the tempo and line the beat up. Shift-tap on the 1 to start the bar there.").on_disabled_hover_text("Tempo comes from the music (or Ableton Link)").clicked() {
        let shift = ui.input(|i| i.modifiers.shift);
        engine.tap(shift);
    }
    if !synced {
        if ui.add(egui::DragValue::new(&mut engine.comp.bpm).range(20.0..=300.0).speed(0.25).max_decimals(1).suffix(" BPM")).changed() {
            engine.tempo_by_hand = true;
        }
    }
    util::beat_dots(ui, &engine.comp);
}

pub fn music(engine: &mut Engine, rekordbox: &Mutex<rekordbox::Status>, last: &mut record_ui::Last, nav: &mut Nav, ui: &mut egui::Ui) {
    let t = theme::current();
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(engine.audio.label()).color(t.weak));
        util::hit_dots(ui, &engine.bands);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("Audio…").clicked() {
                nav.setup(Page::Music);
            }
        });
    });
    if let Some(st) = &engine.link_status {
        if st.peers > 0 {
            ui.colored_label(t.ok, format!("Link: {} peer(s), {:.1} BPM", st.peers, st.tempo));
        } else {
            ui.colored_label(t.warn, "Link: waiting for rekordbox");
        }
    }
    if let Some(note) = engine.clock_out.note.clone() {
        ui.colored_label(t.warn, note);
    }
    for a in engine.monitor.active.clone() {
        let colour = if a.level == "error" { t.err } else { t.warn };
        ui.colored_label(colour, a.message.to_string()).on_hover_text(a.hint);
    }
    record_ui::ui(engine, last, ui);
    if let Ok(rb) = rekordbox.lock() {
        if let Some(p) = rb.now() {
            let phrases = rb.analysis.as_ref().and_then(|(_, a)| a.phrases.as_ref()).map_or(0, |p| p.list.len());
            let lock = rb.lock.as_ref().map_or(String::new(), |l| format!("  ·  {}", l.on_which(&rb.recent)));
            // Where the song's parts come from, while the place in the track is known.
            let parts = engine.parts_note().map_or(String::new(), |n| format!("  ·  {n}"));
            let about_parts = "\nA track whose music file Kickline has read is recognised by its sound: about 7 seconds in when it is in your rekordbox or Mixxx library. With the place in the track known, Kickline checks it against the sound; once confirmed, hard dance follows the parts worked out from the track's music file (build-up, drop, groove, breakdown), bar by bar. Otherwise the parts come from listening.";
            // The file of the track the lock is on: measured, or why not.
            let file = rb.lock.as_ref().map_or(String::new(), |l| format!("\nIts music file: {}.", l.track.map_status()));
            ui.label(egui::RichText::new(format!("{}: {}{lock}{parts}", p.played_in(), p.label())).size(t.text_size - 1.0))
                .on_hover_text(format!("{}{about_parts}{file}", if phrases > 0 { format!("{phrases} phrases from rekordbox's analysis") } else { "No phrases from rekordbox for this track".to_string() }));
        }
        // How far reading the library has got, while it isn't all ready.
        if let Some(note) = rb.library.lock().ok().and_then(|l| crate::library::reading_note(&l)) {
            ui.label(egui::RichText::new(note).size(t.text_size - 1.0).weak())
                .on_hover_text("Kickline reads each music file in your rekordbox and Mixxx libraries once, in the background, so it can recognise a track by its sound about 7 seconds in. Switch it off in Setup › Music.");
        }
    }
    ui.add_space(4.0);
    stage::section_card(engine, ui);
    stage::timeline(engine, ui);
}

pub fn lights(engine: &mut Engine, nodes: &NodeWatcher, nav: &mut Nav, ui: &mut egui::Ui) {
    let t = theme::current();
    if let Some(tst) = engine.hand.test() {
        let name = engine.output.fixtures.get(tst.fixture).map(|f| f.name.clone()).unwrap_or_default();
        ui.horizontal(|ui| {
            ui.colored_label(t.warn, format!("Testing {name}"));
            if ui.small_button("Stop test").clicked() {
                engine.hand.stop_test();
            }
        });
    }
    let seen = nodes.nodes();
    for i in 0..engine.output.lumiverses.len() {
        let l = &engine.output.lumiverses[i];
        let used = engine.output.universes_used(i);
        use lumen_output::usb::State as Usb;
        let (dot, note) = match node_status::node_status(&engine.output, i, &seen) {
            node_status::NodeStatus::Online(n) => (t.ok, format!("{} answering", n)),
            node_status::NodeStatus::Lost { name, .. } => (t.err, format!("{name} not answering")),
            _ if matches!(engine.routes.get(i), Some(lumen_output::RouteState::Usb(Usb::NotThere | Usb::Refused(_)))) && l.enabled => (t.err, "adapter not connected".to_string()),
            _ if engine.hand.sending() && l.enabled => (t.accent, "sending".to_string()),
            _ => (t.line, if l.enabled { "output off".to_string() } else { "disabled".to_string() }),
        };
        ui.horizontal(|ui| {
            crate::util::dot(ui, dot);
            ui.label(&l.name);
            let unis = if !l.protocol.has_universes() { l.protocol.name().into() } else if used.is_empty() { "no fixtures".to_string() } else { format!("U{}", engine::universe_ranges(used)) };
            ui.label(egui::RichText::new(format!("{unis} · {note}")).color(t.weak).size(t.text_size - 2.0));
        });
    }
    if engine.output.lumiverses.is_empty() {
        ui.weak("No outputs yet.");
    }
    if ui.small_button("Set up outputs…").clicked() {
        nav.setup(Page::Output);
    }
}
