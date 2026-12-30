//! Kickline's own small files: the theme, the music source, the panels'
//! widths, the last show…
//!
//! When one of them couldn't be written (the disk full, the folder locked), it
//! went by in silence, and the next start came up with the old settings. Now
//! it says so, and what was there stays.

use crate::paths;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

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
