//! Kickline's own small files: the theme, the music source, the panels'
//! widths, the last show…
//!
//! When one of them couldn't be written (the disk full, the folder locked), it
//! went by in silence, and the next start came up with the old settings. Now
//! it says so, and what was there stays.

use crate::{paths, theme, util, View};
use eframe::egui::{self, RichText};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The files that couldn't be written when that was last tried, and why.
static NOT_KEPT: Mutex<BTreeMap<PathBuf, String>> = Mutex::new(BTreeMap::new());

/// Keep `what` in `file` for the next start.
pub fn keep(file: &Path, what: &str) {
    if std::fs::read(file).is_ok_and(|there| there == what.as_bytes()) {
        return went(file, Ok(()));
    }
    let part = paths::part_of(file);
    let done = std::fs::write(&part, what).and_then(|()| {
        // (On Windows none can take the place of one that another program has open, a virus
        // scanner say. Writing into it still works, and there is room: the new one was just
        // written beside it.)
        std::fs::rename(&part, file).or_else(|e| if cfg!(windows) { std::fs::write(file, what) } else { Err(e) })
    });
    let _ = std::fs::remove_file(&part);
    went(file, done);
}

/// How it went with one that is written in a way of its own.
pub fn went(file: &Path, done: std::io::Result<()>) {
    let Ok(mut not_kept) = NOT_KEPT.lock() else { return };
    let Err(e) = done else {
        not_kept.remove(file);
        return;
    };
    // ("No space left on device (os error 28)": the number says nothing to most.)
    let why = e.to_string();
    let why = why.split(" (os error").next().unwrap_or(&why).to_string();
    if not_kept.insert(file.into(), why).is_none() {
        crate::log::warn("settings", format!("{} can't be saved: {e}", file.display()));
    }
}

/// One of the files that can't be kept, and why.
pub fn trouble() -> Option<(PathBuf, String)> {
    NOT_KEPT.lock().ok()?.first_key_value().map(|(f, e)| (f.clone(), e.clone()))
}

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
pub fn note(v: &mut View, ctx: &egui::Context) {
    // (After the one that says which show was opened: they have the same place.)
    if v.s.session.opened_note_until.is_some() {
        return;
    }
    let trouble = trouble();
    if !v.s.settings_note.shows(trouble.is_some(), Instant::now()) {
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

    /// Why this file isn't kept, if it isn't. (The other tests have theirs.)
    fn trouble_with(file: &Path) -> Option<String> {
        NOT_KEPT.lock().unwrap().get(file).cloned()
    }

    struct Folder(std::path::PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn folder(name: &str) -> Folder {
        let d = std::env::temp_dir().join(format!("kickline-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        Folder(d)
    }

    #[test]
    fn a_setting_that_cannot_be_kept_is_said_until_it_can() {
        let d = folder("said");
        let (theme, widths) = (d.0.join("theme.txt"), d.0.join("layout.txt"));
        // (The folder isn't there: as good as one that is locked.)
        keep(&theme, "Stage");
        keep(&widths, "nav 200");
        assert!(trouble_with(&theme).is_some() && trouble_with(&widths).is_some());
        std::fs::create_dir_all(&d.0).unwrap();
        keep(&theme, "Stage");
        assert!(trouble_with(&theme).is_none() && trouble_with(&widths).is_some(), "each by itself");
        keep(&widths, "nav 210");
        assert!(trouble_with(&widths).is_none());
        assert_eq!((std::fs::read_to_string(&theme).unwrap(), std::fs::read_to_string(&widths).unwrap()), ("Stage".into(), "nav 210".into()));
        let left: Vec<_> = std::fs::read_dir(&d.0).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left.len(), 2, "nothing half written is left there: {left:?}");
    }

    #[test]
    fn it_is_said_once_and_again_if_it_comes_back() {
        let (mut n, t) = (Note::default(), Instant::now());
        let at = |s: u64| t + Duration::from_secs(s);
        assert!(!n.shows(false, at(0)));
        assert!(n.shows(true, at(1)) && n.shows(true, at(12)));
        assert!(!n.shows(true, at(14)) && !n.shows(true, at(4000)), "not all night");
        assert!(!n.shows(false, at(4001)) && n.shows(true, at(4002)));
    }

    /// A virus scanner is reading it at that moment.
    #[cfg(windows)]
    #[test]
    fn one_that_another_program_has_open_is_kept_all_the_same() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = folder("open");
        std::fs::create_dir_all(&d.0).unwrap();
        let f = d.0.join("theme.txt");
        keep(&f, "Stage");
        // (Others may read it and write to it meanwhile, but not take it away.)
        let _reading = std::fs::OpenOptions::new().read(true).share_mode(1 | 2).open(&f).unwrap();
        keep(&f, "Gel");
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "Gel");
        assert!(trouble_with(&f).is_none() && !crate::paths::part_of(&f).exists());
    }

    /// With a full disk the old file was emptied before the new text didn't fit.
    #[test]
    fn what_was_there_stays_when_the_new_cannot_be_written() {
        let d = folder("stays");
        std::fs::create_dir_all(&d.0).unwrap();
        let f = d.0.join("audio_source.txt");
        keep(&f, "device:Mixer");
        // (No room for the new one: something else is where it would be written.)
        std::fs::create_dir_all(crate::paths::part_of(&f)).unwrap();
        keep(&f, "device:Headphones");
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "device:Mixer");
        assert!(trouble_with(&f).is_some());
    }
}
