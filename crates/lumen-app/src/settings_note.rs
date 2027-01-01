//! A word on it when a setting couldn't be saved (`settings`).

use crate::{settings, theme, util};
use eframe::egui::{self, RichText};
use std::time::{Duration, Instant};

const NOTE_FOR: Duration = Duration::from_secs(12);

/// Whether the note about it has been shown.
#[derive(Default)]
pub struct Note {
    until: Option<Instant>,
}

impl Note {
    /// Said once when it begins, and again if it had gone and comes back.
    fn shows(&mut self, trouble: bool, now: Instant) -> bool {
        if !trouble {
            self.until = None;
            return false;
        }
        now < *self.until.get_or_insert(now + NOTE_FOR)
    }
}

/// For a few seconds, that what is set now won't be there at the next start.
pub fn note(session: &mut crate::project::Session, last: &mut Note, ctx: &egui::Context) {
    // (After the one that says which show was opened: they have the same place.)
    if session.opened_note_until.is_some() {
        return;
    }
    let trouble = settings::trouble();
    if !last.shows(trouble.is_some(), Instant::now()) {
        return;
    }
    let (t, why) = (theme::current(), trouble.map_or(String::new(), |t| t.1));
    util::bottom_note(ctx, "settings_note", |ui| {
        util::dot(ui, t.warn);
        ui.vertical(|ui| {
            ui.label(RichText::new("Kickline can't save its settings").font(theme::bold(t.text_size)));
            ui.label(RichText::new(format!("{why}. Next time, they'll be back to what they were.")).color(t.weak).size(t.text_size - 1.0));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_said_once_and_again_if_it_comes_back() {
        let (mut n, t) = (Note::default(), Instant::now());
        let at = |s: u64| t + Duration::from_secs(s);
        assert!(!n.shows(false, at(0)));
        assert!(n.shows(true, at(1)) && n.shows(true, at(12)));
        assert!(!n.shows(true, at(14)) && !n.shows(true, at(4000)), "not all night");
        assert!(!n.shows(false, at(4001)) && n.shows(true, at(4002)));
    }
}
