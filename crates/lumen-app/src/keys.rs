//! The keys that work during a show, by one list: Setup › Controllers shows it.

use crate::{theme, util, View};
use eframe::egui::{self, Key, RichText};
use std::time::{Duration, Instant};

/// Each key and what it does.
pub const LIST: [(&str, &str); 13] = [
    ("Space", "Hold to build, let go to drop"),
    ("H", "Hold Auto's look, or let it go"),
    ("S", "Skip to another look"),
    ("C", "Next colours"),
    ("B", "Blackout on / off"),
    ("A", "Auto on / off"),
    ("F", "Flash-safe on / off"),
    ("T", "Tap the tempo"),
    ("G", "Go to the next cue"),
    ("P", "Performance mode"),
    ("W", "Watch: just the lights"),
    ("Esc", "Back to Live"),
    ("1 to 5", "Mark the part, while recording"),
];

/// Say what a key did, where the page itself doesn't show it.
fn say(v: &mut View, words: String) {
    if v.s.mode != crate::Mode::Play {
        v.s.said = Some((words, Instant::now()));
    }
}

/// Skip, the colours, Tap and Flash-safe. (The others are in `pages`.)
pub fn rest(v: &mut View, ctx: &egui::Context) {
    // (A fresh press only: held down, they would run on.)
    let fresh = |k: Key| ctx.input(|i| !i.modifiers.command && crate::fresh_press(&i.events, k));
    if fresh(Key::S) {
        v.e.skip_look();
    }
    if fresh(Key::T) {
        // (As the button: not while the music gives the tempo.)
        if v.e.clock_out.source == lumen_core::ClockSource::Manual {
            v.e.tap(ctx.input(|i| i.modifiers.shift));
        } else {
            v.s.said = Some(("The tempo comes from the music".into(), Instant::now()));
        }
    }
    if fresh(Key::C) {
        v.e.next_colours();
        let p = &v.e.comp.palettes;
        if let Some(p) = p.list.get(p.active) {
            let words = format!("Colours: {}", p.name);
            say(v, words);
        }
    }
    if fresh(Key::F) {
        let on = !v.e.comp.director.flash_safe;
        v.e.set_flash_safe(on);
        say(v, format!("Flash-safe {}", if on { "on" } else { "off" }));
    }
}

/// What the last key did, for a moment.
pub fn note(v: &View, ctx: &egui::Context) -> bool {
    let Some((words, _)) = v.s.said.as_ref().filter(|(_, at)| at.elapsed() < Duration::from_secs(2)) else { return false };
    util::bottom_note(ctx, "key_note", |ui| {
        ui.label(RichText::new(words).font(theme::bold(theme::current().text_size)));
    });
    true
}

/// The list, for Setup › Controllers.
pub fn list(ui: &mut egui::Ui) {
    let t = theme::current();
    egui::Grid::new("keys_grid").num_columns(4).spacing([14.0, 6.0]).show(ui, |ui| {
        let half = LIST.len().div_ceil(2);
        for i in 0..half {
            for (key, does) in [LIST.get(i), LIST.get(i + half)].into_iter().flatten() {
                ui.label(RichText::new(*key).font(theme::bold(t.text_size)));
                ui.label(RichText::new(*does).color(t.weak));
            }
            ui.end_row();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::{Kickline, Table};
    use crate::Mode;

    /// From the review: "Skip, Never use, colours, scenes, Tap and Flash-safe
    /// have no key". In Performance mode nothing else shows what they did.
    #[test]
    fn skip_colours_tap_and_flash_safe_have_a_key() {
        for mode in [Mode::Play, Mode::Perform] {
            let mut k = Kickline::with_the_face();
            k.app.mode = mode;
            k.engine().set_auto(true);
            let was = k.engine().comp.palettes.active;
            let safe = k.engine().comp.director.flash_safe;
            k.press(Key::C);
            assert_eq!(k.engine().comp.palettes.active, was + 1, "{mode:?}");
            assert_eq!(k.sees("Colours: "), mode == Mode::Perform, "said where nothing else shows it");
            k.press(Key::F);
            assert_eq!(k.engine().comp.director.flash_safe, !safe);
            assert_eq!(k.sees(if safe { "Flash-safe off" } else { "Flash-safe on" }), mode == Mode::Perform);
            k.press(Key::S);
            assert!(k.engine().comp.director_rt.skip);
            k.press(Key::T);
            assert!(k.engine().tempo_by_hand);
        }
    }

    /// Next comes round to the first again.
    #[test]
    fn the_last_colours_are_followed_by_the_first() {
        let mut k = Kickline::with_the_face();
        let n = k.engine().comp.palettes.list.len();
        let was = k.engine().comp.palettes.active;
        (0..n).for_each(|_| k.press(Key::C));
        assert_eq!(k.engine().comp.palettes.active, was);
    }

    /// A tap when the music gives the tempo would do nothing but say it was typed.
    #[test]
    fn tap_leaves_a_tempo_from_the_music_alone() {
        let mut k = Kickline::with_the_face();
        k.engine().clock_out.source = lumen_core::ClockSource::Track;
        k.press(Key::T);
        assert!(k.sees("The tempo comes from the music"));
        assert!(!k.engine().tempo_by_hand);
    }
}
