//! The parts of tracks as their DJ has put them right, kept for good.
//!
//! One small file beside the shows (`Track parts.json`), so that it can be
//! copied to another computer with them. A track is known by the name of its
//! music file and how long it is: the same in rekordbox's library and in
//! Mixxx's, wherever the file is kept, and whatever is written in its tags.

use lumen_core::trackparts::{Mine, TrackParts};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Two files of one name whose grids end this far apart (seconds) are two tracks.
/// (Mixxx's grid goes on to the end of the file, rekordbox's to its last beat.)
const APART_S: f64 = 10.0;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct Track {
    file: String,
    length_s: f64,
    /// Only for whoever reads the file.
    #[serde(default)]
    title: String,
    parts: Vec<Mine>,
}

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct Kept {
    #[serde(default)]
    tracks: Vec<Track>,
}

impl Kept {
    fn of(&self, file: &str, length_s: f64) -> Option<&Track> {
        self.tracks.iter().find(|t| t.file == file && (t.length_s - length_s).abs() < APART_S)
    }

    fn put(&mut self, new: Track) {
        self.tracks.retain(|t| t.file != new.file || (t.length_s - new.length_s).abs() >= APART_S);
        if !new.parts.is_empty() {
            self.tracks.push(new);
        }
    }

    /// (A file that can't be read is put aside, not written over.)
    fn read(at: &Path) -> Kept {
        let Ok(text) = std::fs::read_to_string(at) else { return Kept::default() };
        serde_json::from_str(&text).unwrap_or_else(|e| {
            crate::log::warn("parts", format!("{}: {e}", at.display()));
            let _ = std::fs::rename(at, at.with_file_name("Track parts (couldn't open).json"));
            Kept::default()
        })
    }

    fn write(&self, at: &Path) -> std::io::Result<()> {
        let part = at.with_extension("part");
        std::fs::write(&part, serde_json::to_string_pretty(self).unwrap_or_default())?;
        std::fs::rename(&part, at)
    }
}

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
/// Goes up with every change: what was worked out before it is worked out again.
static CHANGES: AtomicU64 = AtomicU64::new(1);

fn at() -> PathBuf {
    crate::paths::projects_dir().join("Track parts.json")
}

fn with<T>(f: impl FnOnce(&mut Kept) -> T) -> T {
    let mut k = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    f(k.get_or_insert_with(|| if cfg!(test) { Kept::default() } else { Kept::read(&at()) }))
}

/// The names of the music files that have parts put right.
pub fn files() -> Vec<String> {
    with(|k| k.tracks.iter().map(|t| t.file.clone()).collect())
}

/// A track's parts: as worked out from its file, with what its DJ has put
/// right on top. Every copy of a track shares them, so a change is seen at once.
#[derive(Debug, Default)]
pub struct Parts {
    own: OnceLock<Arc<TrackParts>>,
    file: OnceLock<String>,
    shown: Mutex<Option<(u64, Arc<TrackParts>)>>,
}

impl Parts {
    /// Which music file they are of (before they are set).
    pub fn of_file(&self, file: &Path) {
        if let Some(n) = file.file_name() {
            let _ = self.file.set(n.to_string_lossy().into_owned());
        }
    }

    pub fn set(&self, own: Arc<TrackParts>) -> Result<(), Arc<TrackParts>> {
        self.own.set(own)
    }

    /// As worked out from the file.
    pub fn own(&self) -> Option<&Arc<TrackParts>> {
        self.own.get()
    }

    pub fn get(&self) -> Option<Arc<TrackParts>> {
        let own = self.own.get()?;
        let now = CHANGES.load(Ordering::Acquire);
        let mut shown = self.shown.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, p)) = shown.as_ref().filter(|s| s.0 == now) {
            debug_assert!(*at == now);
            return Some(p.clone());
        }
        let mine = self.mine();
        let p = if mine.is_empty() { own.clone() } else { Arc::new(own.corrected(&mine)) };
        *shown = Some((now, p.clone()));
        Some(p)
    }

    /// What its DJ has said of it.
    pub fn mine(&self) -> Vec<Mine> {
        let (Some(own), Some(file)) = (self.own.get(), self.file.get()) else { return Vec::new() };
        with(|k| k.of(file, own.end_s).map(|t| t.parts.clone()).unwrap_or_default())
    }

    /// Keep what its DJ says of it now. What says no more than Kickline has is left out.
    pub fn keep(&self, title: &str, mut mine: Vec<Mine>) -> Result<(), String> {
        let (Some(own), Some(file)) = (self.own.get(), self.file.get()) else { return Err("the track isn't ready yet".into()) };
        mine.retain(|m| own.bars_in(m.from_s, m.to_s).any(|i| own.bars[i].1 != m.part));
        let said = with(|k| {
            k.put(Track { file: file.clone(), length_s: own.end_s, title: title.into(), parts: mine });
            if cfg!(test) { Ok(()) } else { k.write(&at()) }
        });
        CHANGES.fetch_add(1, Ordering::Release);
        said.map_err(|e| format!("Not saved: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumen_core::Section;

    fn parts(file: &str, end_s: f64) -> Parts {
        let p = Parts::default();
        p.of_file(Path::new(file));
        let bars = (0..(end_s / 2.0) as usize).map(|i| (i as f64 * 2.0, Section::Drop)).collect();
        p.set(Arc::new(TrackParts { bars, end_s, ..Default::default() })).unwrap();
        p
    }

    /// The same file in rekordbox's library and in Mixxx's, in another folder
    /// and with a grid that ends a little later.
    #[test]
    fn what_is_put_right_counts_for_the_track_whichever_program_plays_it() {
        let (a, b, other) = (parts("/music/Hazel test.m4a", 196.0), parts("/usb/Hazel test.m4a", 200.0), parts("/music/Hazel test.m4a", 300.0));
        assert_eq!(b.get().unwrap().at(20.0), Some(Section::Drop));
        a.keep("Hazel", vec![Mine { from_s: 16.0, to_s: 48.0, part: Section::Groove }, Mine { from_s: 60.0, to_s: 70.0, part: Section::Drop }]).unwrap();
        for p in [&a, &b] {
            assert_eq!((p.get().unwrap().at(20.0), p.get().unwrap().at(50.0)), (Some(Section::Groove), Some(Section::Drop)));
        }
        assert_eq!(a.mine().len(), 1, "what Kickline had already isn't a change");
        assert_eq!(other.get().unwrap().at(20.0), Some(Section::Drop), "another track of the same name");
        b.keep("Hazel", Vec::new()).unwrap();
        assert_eq!(a.get().unwrap().at(20.0), Some(Section::Drop));
    }

    #[test]
    fn the_file_reads_back_and_a_broken_one_is_put_aside() {
        let dir = std::env::temp_dir().join(format!("kickline-my-parts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let at = dir.join("Track parts.json");
        let mut k = Kept::default();
        k.put(Track { file: "a.mp3".into(), length_s: 100.0, title: "A".into(), parts: vec![Mine { from_s: 1.0, to_s: 9.0, part: Section::BuildUp }] });
        k.write(&at).unwrap();
        assert_eq!(Kept::read(&at).tracks, k.tracks);
        std::fs::write(&at, "{ nonsense").unwrap();
        assert!(Kept::read(&at).tracks.is_empty() && dir.join("Track parts (couldn't open).json").exists() && !at.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
