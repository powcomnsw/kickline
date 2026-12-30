//! "Are you sure?", for the few clicks that take the lights down in the middle
//! of a set: another show, and DMX off. Only while there is something to lose;
//! with no music and nothing sent they do it at once, as always.

use crate::{project, theme, View};
use eframe::egui::{self, vec2, RichText};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// The DMX button: off, if it is on.
    DmxOff { on: bool },
    NewShow,
    /// This one, or one still to be picked.
    Open(Option<PathBuf>),
}

/// Music is being heard now.
fn music(v: &View) -> bool {
    v.e.sound_is_on() && v.e.comp.sections.listening() && !v.e.comp.idle
}

/// Do it, or ask first when it would be seen on the dance floor.
pub fn first(v: &mut View, what: Ask) {
    let matters = match what {
        Ask::DmxOff { on } => on && music(v),
        Ask::NewShow | Ask::Open(_) => music(v) || v.e.hand.sending(),
    };
    if matters {
        v.s.asking = Some(what);
    } else {
        go(v, what);
    }
}

fn go(v: &mut View, what: Ask) {
    match what {
        Ask::DmxOff { on } => v.e.hand.send(!on),
        Ask::NewShow => {
            project::new_show(v);
            v.s.guide.open();
        }
        Ask::Open(None) => project::open_dialog(v),
        Ask::Open(Some(p)) => project::open_path(v, p),
    }
}

/// The question, over everything. Esc, or a click beside it, is a no.
pub fn ui(v: &mut View, ctx: &egui::Context) {
    let Some(what) = v.s.asking.clone() else { return };
    let t = theme::current();
    let (title, why, yes) = match &what {
        Ask::DmxOff { .. } => ("Switch DMX off?", "Music is playing. Your lights will stop.", "Switch off"),
        Ask::NewShow => ("Start a new show?", "Your lights will change now. This show is saved, so you can open it again.", "New show"),
        Ask::Open(_) => ("Open another show?", "Your lights will change now. This show is saved, so you can open it again.", "Open"),
    };
    let r = egui::Modal::new(egui::Id::unique("ask")).show(ctx, |ui| {
        ui.set_width(340.0);
        ui.label(RichText::new(title).font(theme::bold(t.text_size + 4.0)));
        ui.add_space(4.0);
        ui.label(RichText::new(why).color(t.weak));
        ui.add_space(14.0);
        let mut answer = None;
        ui.horizontal(|ui| {
            // (What keeps the lights on is the one to go for.)
            let stay = egui::Button::new(RichText::new("Keep playing").font(theme::bold(t.text_size)).color(t.on_accent)).fill(t.accent);
            if ui.add(stay.min_size(vec2(150.0, 34.0))).clicked() {
                answer = Some(false);
            }
            if ui.add(egui::Button::new(RichText::new(yes).font(theme::bold(t.text_size))).min_size(vec2(120.0, 34.0))).clicked() {
                answer = Some(true);
            }
        });
        answer
    });
    match r.inner {
        Some(true) => {
            v.s.asking = None;
            go(v, what);
        }
        Some(false) => v.s.asking = None,
        None if r.should_close() => v.s.asking = None,
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::{Kickline, Table};
    use lumen_core::{AudioBand, AudioBands};

    fn playing(music: bool, dmx: bool) -> Kickline {
        let mut k = Kickline::with_the_face();
        k.glass.size.x += 200.0;
        {
            let mut e = k.engine();
            e.hand.send(dmx);
            if music {
                e.start_demo_audio();
                let mut a = AudioBands::default();
                a.raw[AudioBand::Level.index()] = 0.5;
                a.values[AudioBand::Level.index()] = 0.5;
                (0..64).for_each(|b| {
                    e.comp.sections.update(&a, b as f64);
                });
                e.comp.idle = false;
                assert!(e.comp.sections.listening());
            }
        }
        k
    }

    fn ask(k: &mut Kickline, what: Ask) {
        let engine = k.app.engine.clone();
        let mut e = engine.lock().unwrap();
        first(&mut View { e: &mut e, s: &mut k.app }, what);
    }

    /// From the review: "One click on \"DMX live\" switches DMX off."
    #[test]
    fn dmx_goes_off_in_the_middle_of_a_set_only_after_a_yes() {
        let mut k = playing(true, true);
        for (answer, on) in [("Keep playing", true), ("Switch off", false)] {
            ask(&mut k, Ask::DmxOff { on: true });
            assert!(k.sees("Switch DMX off?"));
            assert!(k.engine().hand.sending());
            k.click(answer);
            assert!(!k.sees("Switch DMX off?"));
            assert_eq!(k.engine().hand.sending(), on, "{answer}");
        }
        // On again is never asked, and neither is off with no music.
        ask(&mut k, Ask::DmxOff { on: false });
        assert!(k.engine().hand.sending() && k.app.asking.is_none());
        let mut k = playing(false, true);
        ask(&mut k, Ask::DmxOff { on: true });
        assert!(!k.engine().hand.sending());
    }

    /// "New show replaced the open show at once while music played: no lights."
    #[test]
    fn another_show_is_asked_about_while_there_is_something_to_lose() {
        for (music, dmx) in [(true, false), (false, true), (true, true)] {
            let mut k = playing(music, dmx);
            let lights = k.engine().output.fixtures.len();
            for (what, title) in [(Ask::NewShow, "Start a new show?"), (Ask::Open(Some("other.json".into())), "Open another show?")] {
                ask(&mut k, what);
                assert!(k.sees(title), "{music} {dmx}");
                // The keys are for the answer now.
                k.press(egui::Key::B);
                assert!(!k.engine().hand.blackout());
                k.press(egui::Key::Escape);
                assert!(!k.sees(title), "Esc is a no");
                assert_eq!(k.engine().output.fixtures.len(), lights);
            }
        }
        let mut k = playing(false, false);
        ask(&mut k, Ask::NewShow);
        assert!(k.app.asking.is_none() && k.engine().output.fixtures.is_empty());
    }
}
