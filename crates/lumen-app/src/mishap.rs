//! When a page goes wrong.
//!
//! The lights are drawn by the engine's own thread and get over a fault of
//! theirs (`Engine::tick_guarded`); a fault in a page used to end Kickline, and
//! the lights with it (26 December 2026: it wouldn't open at all). Now the
//! window goes back to Live and says so. If Live itself is what goes wrong,
//! a plain page takes its place, tried again now and then.

use crate::engine::Engine;
use crate::{chrome, theme};
use eframe::egui::{self, RichText, Sense, Vec2};
use std::time::{Duration, Instant};

/// Faults this close together are one fault that going back to Live didn't cure.
const TOGETHER: Duration = Duration::from_secs(10);
const TOO_MANY: u32 = 3;
/// How long the plain page stays before the others are tried again.
const PLAIN_FOR: Duration = Duration::from_secs(30);
const NOTE_FOR: Duration = Duration::from_secs(10);

#[derive(Default)]
pub struct Mishaps {
    /// Faults, one soon after another.
    run: u32,
    last: Option<Instant>,
    plain_until: Option<Instant>,
    /// Faults still to be made on purpose (`--test-mishap`).
    pub test: u32,
}

impl Mishaps {
    pub fn failed(&mut self, now: Instant) {
        if self.last.is_none_or(|l| now.saturating_duration_since(l) > TOGETHER) {
            self.run = 0;
        }
        self.run += 1;
        self.last = Some(now);
        if self.run >= TOO_MANY {
            self.plain_until = Some(now + PLAIN_FOR);
        }
    }

    /// The plain page is to be shown.
    pub fn plain(&mut self, now: Instant) -> bool {
        if self.plain_until.is_some_and(|until| now >= until) {
            self.try_again(now);
        }
        self.plain_until.is_some()
    }

    /// The pages get one more go: another fault brings the plain page straight back.
    fn try_again(&mut self, now: Instant) {
        self.plain_until = None;
        self.run = TOO_MANY - 1;
        self.last = Some(now);
    }
}

/// A fault on purpose, to see what comes of it.
pub fn asked_for(mishaps: &Mishaps) {
    if mishaps.test > mishaps.run {
        panic!("test mishap requested with --test-mishap");
    }
}

/// For a few seconds afterwards, what happened.
pub fn note(mishaps: &mut Mishaps, ctx: &egui::Context) {
    if mishaps.last.is_none_or(|l| l.elapsed() > NOTE_FOR) {
        return;
    }
    let t = theme::current();
    crate::util::bottom_note(ctx, "mishap_note", |ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 4.0, t.warn);
        ui.label(RichText::new("That page hit an error, so it was closed. The lights carry on.").font(theme::bold(t.text_size)));
    });
}

/// Shown while the pages can't be: what happened, and the two things that matter.
pub fn plain_page(engine: &mut Engine, mishaps: &mut Mishaps, ui: &mut egui::Ui) {
    let t = theme::current();
    // (On Windows the top bar is the title bar: to move and close the window by.)
    if chrome::own() {
        egui::Panel::top("plain_top").exact_size(52.0).frame(egui::Frame::new().fill(t.panel)).show(ui, chrome::bar);
    }
    egui::CentralPanel::default().frame(egui::Frame::new().fill(t.bg)).show(ui, |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.36).max(20.0));
            ui.label(RichText::new("The lights carry on").font(theme::bold(t.text_size + 10.0)));
            ui.add_space(4.0);
            ui.label(RichText::new("Kickline's pages hit an error. They are tried again every half minute.").color(t.weak));
            ui.add_space(14.0);
            if ui.add(egui::Button::new("Try again now").min_size(Vec2::new(150.0, 32.0))).clicked() {
                mishaps.try_again(Instant::now());
            }
            ui.add_space(6.0);
            let word = if engine.hand.blackout() { "Lights back on" } else { "Blackout" };
            if ui.add(egui::Button::new(word).min_size(Vec2::new(150.0, 32.0))).clicked() {
                engine.hand.set_blackout(!engine.hand.blackout());
            }
        });
    });
    chrome::edges(ui);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build 197 on 26 December: the page it opened on went wrong every time.
    #[test]
    fn a_page_that_keeps_failing_gives_way_to_the_plain_one() {
        let (mut m, t) = (Mishaps::default(), Instant::now());
        let at = |s: u64| t + Duration::from_secs(s);
        m.failed(at(0));
        assert!(!m.plain(at(0)), "once: back to Live");
        m.failed(at(60));
        m.failed(at(61));
        assert!(!m.plain(at(61)), "a minute apart is not the same fault");
        m.failed(at(62));
        assert!(m.plain(at(62)) && m.plain(at(91)));
        assert!(!m.plain(at(93)), "tried again after half a minute");
        m.failed(at(93));
        assert!(m.plain(at(93)), "still wrong: straight back");
        m.try_again(at(94));
        assert!(!m.plain(at(94)));
        m.failed(at(200));
        assert!(!m.plain(at(200)), "all was well for long enough");
    }
}
