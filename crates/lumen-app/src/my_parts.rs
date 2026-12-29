//! The parts of tracks as their DJ has put them right, kept for good.
//!
//! One small file beside the shows (`Track parts.json`), so that it can be
//! copied to another computer with them. A track is known by the name of its
//! music file, how long it is and its sound (`Mark`): the same in rekordbox's
//! library and in Mixxx's, wherever the file is kept, and whatever is written
//! in its tags. Two recordings of one name each have their own.

use lumen_audio::mark::Mark;
use lumen_core::trackparts::{Mine, TrackParts};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Two files of one name whose grids end this far apart (seconds) are two tracks, whatever they sound like.
/// (Mixxx's grid goes on to the end of the file, rekordbox's to its last beat.)
const APART_S: f64 = 10.0;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct Track {
    file: String,
    length_s: f64,
    /// Only for whoever reads the file.
    #[serde(default)]
    title: String,
    /// Its sound (`Sound::to_text`). None: kept before tracks had a mark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mark: Option<String>,
    parts: Vec<Mine>,
}

/// What tells a recording from the others of its name.
#[derive(Clone, Debug, PartialEq)]
enum Sound {
    /// Not known: it was kept before there were marks, or in the moment before its mark was there.
    /// It belongs to the first of its name to be played.
    Unknown,
    /// It can't have a mark (it is too short): there is its name to go by, and that it has none.
    None,
    Mark(Mark),
}

const NO_MARK: &str = "none";

impl Sound {
    fn to_text(&self) -> Option<String> {
        match self {
            Sound::Unknown => None,
            Sound::None => Some(NO_MARK.into()),
            Sound::Mark(m) => Some(m.to_text()),
        }
    }
}

impl Track {
    fn sound(&self) -> Sound {
        match self.mark.as_deref() {
            Some(NO_MARK) => Sound::None,
            m => m.and_then(Mark::from_text).map_or(Sound::Unknown, Sound::Mark),
        }
    }

    /// Whether this is kept for that recording.
    fn is(&self, file: &str, length_s: f64, sound: &Sound) -> bool {
        self.file == file
            && (self.length_s - length_s).abs() < APART_S
            && match (self.sound(), sound) {
                (Sound::Mark(a), Sound::Mark(b)) => a.same(b),
                (Sound::None, Sound::None) | (Sound::Unknown, _) => true,
                // (Never one with a mark for one without: it would show its
                // parts, and be thrown away when that one keeps its own.)
                _ => false,
            }
    }
}

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct Kept {
    #[serde(default)]
    tracks: Vec<Track>,
}

impl Kept {
    /// (Its own first, and then what belongs to the first that comes.)
    fn of(&self, file: &str, length_s: f64, sound: &Sound) -> Option<&Track> {
        let known = |t: &&Track| t.sound() != Sound::Unknown;
        let all = || self.tracks.iter().filter(|t| t.is(file, length_s, sound));
        all().find(known).or_else(|| all().next())
    }

    fn put(&mut self, new: Track) {
        self.tracks.retain(|t| !t.is(&new.file, new.length_s, &new.sound()));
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
    /// Its mark, once it is worked out; none, if it can't have one.
    mark: OnceLock<Option<Mark>>,
    shown: Mutex<Option<(u64, Arc<TrackParts>)>>,
}

impl Parts {
    /// Which music file they are of (before they are set).
    pub fn of_file(&self, file: &Path) {
        if let Some(n) = file.file_name() {
            let _ = self.file.set(n.to_string_lossy().into_owned());
        }
    }

    /// Something is kept for a file of this name: its sound has to be known
    /// (`of_sound`) before its parts are, to tell whether it is this one's.
    pub fn needs_mark(&self) -> bool {
        self.file.get().is_some_and(|f| with(|k| k.tracks.iter().any(|t| t.file == *f)))
    }

    /// What it sounds like, or that there is no telling.
    pub fn of_sound(&self, mark: Option<Mark>) {
        let _ = self.mark.set(mark);
        // (What was shown until now went by less.)
        *self.shown.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    fn sound(&self) -> Sound {
        match self.mark.get() {
            None => Sound::Unknown,
            Some(None) => Sound::None,
            Some(Some(m)) => Sound::Mark(m.clone()),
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
        with(|k| {
            let sound = self.sound();
            let Some(t) = k.of(file, own.end_s, &sound).cloned() else { return Vec::new() };
            // Not known whose it is: from now on it is this one's, and no other's.
            if t.sound() == Sound::Unknown && sound != Sound::Unknown {
                k.put(Track { mark: sound.to_text(), ..t.clone() });
                CHANGES.fetch_add(1, Ordering::Release);
                if !cfg!(test) {
                    if let Err(e) = k.write(&at()) {
                        crate::log::warn("parts", format!("not saved: {e}"));
                    }
                }
            }
            t.parts
        })
    }

    /// Keep what its DJ says of it now. What says no more than Kickline has is left out.
    pub fn keep(&self, title: &str, mut mine: Vec<Mine>) -> Result<(), String> {
        let (Some(own), Some(file)) = (self.own.get(), self.file.get()) else { return Err("the track isn't ready yet".into()) };
        mine.retain(|m| own.bars_in(m.from_s, m.to_s).any(|i| own.bars[i].1 != m.part));
        let said = with(|k| {
            k.put(Track { file: file.clone(), length_s: own.end_s, title: title.into(), mark: self.sound().to_text(), parts: mine });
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

    /// A mark as another recording would have it (`n`), and a copy of that one: a few digits differ.
    fn mark(n: u32, copy: bool) -> Option<Mark> {
        let mut x = n * 2 + 1;
        Mark::from_text(&(0..700).map(|i| {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            char::from_digit(if copy && i % 9 == 0 { 0 } else { (x >> 16) % 16 }, 16).unwrap()
        }).collect::<String>())
    }

    /// Two recordings of one file name, six seconds apart in length: what was
    /// put right in the one was put on the other, with its drop at the wrong time.
    #[test]
    fn two_recordings_of_one_name_keep_their_own_parts() {
        let (a, copy, other) = (parts("/original/identical.mp3", 196.0), parts("/usb/identical.mp3", 199.0), parts("/other/identical.mp3", 202.0));
        a.of_sound(mark(1, false));
        copy.of_sound(mark(1, true));
        other.of_sound(mark(2, false));
        let at = |p: &Parts, t: f64| p.get().unwrap().at(t).unwrap();
        let groove = |from_s: f64, to_s: f64| vec![Mine { from_s, to_s, part: Section::Groove }];
        a.keep("The one", groove(16.0, 48.0)).unwrap();
        assert_eq!((at(&a, 30.0), at(&copy, 30.0), at(&other, 30.0)), (Section::Groove, Section::Groove, Section::Drop));
        // Each has its own, and one is taken back without the other.
        other.keep("The other", groove(60.0, 80.0)).unwrap();
        assert_eq!((at(&a, 30.0), at(&a, 70.0), at(&other, 30.0), at(&other, 70.0)), (Section::Groove, Section::Drop, Section::Drop, Section::Groove));
        copy.keep("The one", Vec::new()).unwrap();
        assert_eq!((at(&a, 30.0), at(&other, 70.0)), (Section::Drop, Section::Groove));
    }

    /// One without a mark (too short for it) was taken for every recording of
    /// its name: it showed the parts of one of them, and keeping its own threw
    /// away what was put right in all the others.
    #[test]
    fn a_recording_without_a_mark_leaves_those_with_one_alone() {
        let groove = |from_s: f64, to_s: f64| vec![Mine { from_s, to_s, part: Section::Groove }];
        let of = |folder: &str, m: Option<Mark>| {
            let p = parts(&format!("/{folder}/No mark.mp3"), 100.0);
            p.of_sound(m);
            p
        };
        let (a, b, short, copy) = (of("a", mark(11, false)), of("b", mark(12, false)), of("short", None), of("usb", None));
        a.keep("A", groove(10.0, 20.0)).unwrap();
        b.keep("B", groove(30.0, 40.0)).unwrap();
        assert_eq!(short.mine(), [], "none of them is its own");
        short.keep("Short", groove(50.0, 60.0)).unwrap();
        let all = || [&a, &b, &short, &copy].map(|p| p.mine().first().map_or(0.0, |m| m.from_s));
        assert_eq!(all(), [10.0, 30.0, 50.0, 50.0], "each has what was put right in it, and two without a mark go by their name");
        short.keep("Short", Vec::new()).unwrap();
        assert_eq!(all(), [10.0, 30.0, 0.0, 0.0], "taken back");
        // And the other way round: one with a mark leaves those without alone.
        copy.keep("Copy", groove(70.0, 80.0)).unwrap();
        a.keep("A", Vec::new()).unwrap();
        assert_eq!(all(), [0.0, 30.0, 70.0, 70.0]);
        assert_eq!(of("another", mark(13, false)).mine(), [], "nor does one with a mark of its own get theirs");
    }

    /// Its mark takes a moment. What is kept, or shown, before it is there is
    /// looked at again when it is.
    #[test]
    fn a_mark_that_comes_later_still_counts() {
        let groove = vec![Mine { from_s: 10.0, to_s: 20.0, part: Section::Groove }];
        let (a, b) = (parts("/a/Later.mp3", 100.0), parts("/b/Later.mp3", 100.0));
        a.of_sound(mark(21, false));
        a.keep("A", groove.clone()).unwrap();
        assert_eq!(b.get().unwrap().at(15.0), Some(Section::Drop), "it isn't known to be the same one yet");
        b.of_sound(mark(21, true));
        assert_eq!(b.get().unwrap().at(15.0), Some(Section::Groove));
        let (c, d) = (parts("/c/Quick.mp3", 100.0), parts("/d/Quick.mp3", 100.0));
        c.keep("C", groove).unwrap();
        c.of_sound(mark(22, false));
        d.of_sound(mark(23, false));
        assert_eq!((c.mine().len(), d.mine().len()), (1, 0), "put right in the first half second, and still its own");
    }

    /// The whole way: music files of one name in three folders, two of them one
    /// recording, read as those of a library are.
    #[test]
    fn files_of_one_name_are_told_apart_by_their_sound() {
        use lumen_core::anlz::{Analysis, GridBeat};
        let dir = std::env::temp_dir().join(format!("kickline-one-name-{}", std::process::id()));
        let file = |folder: &str| dir.join(folder).join("Track 01.wav");
        let write = |folder: &str, seed: u32| {
            let (mut x, mut tone, rate) = (seed, 0.0, 22_050u32);
            let sound: Vec<i16> = (0..40 * rate).map(|i| {
                if i % (rate / 2) == 0 {
                    x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                    tone = 200.0 + ((x >> 16) % 3000) as f32;
                }
                let into = (i % (rate / 2)) as f32 / rate as f32;
                let kick = 0.7 * (-into / 0.05).exp() * (std::f32::consts::TAU * 55.0 * into).sin();
                ((kick + 0.25 * (std::f32::consts::TAU * tone * into).sin()) * 32_000.0) as i16
            }).collect();
            let (bytes, size) = (sound.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>(), sound.len() as u32 * 2);
            let mut f = b"RIFF".to_vec();
            f.extend((36 + size).to_le_bytes());
            f.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
            f.extend([rate, rate * 2].iter().flat_map(|v| v.to_le_bytes()));
            f.extend(b"\x02\0\x10\0data");
            f.extend(size.to_le_bytes());
            f.extend(bytes);
            std::fs::create_dir_all(dir.join(folder)).unwrap();
            std::fs::write(file(folder), f).unwrap();
        };
        write("set", 1);
        write("usb", 1);
        write("other", 2);
        let read = |folder: &str| {
            let grid = (0..80).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 120.0, ms: b * 500 }).collect();
            let t = crate::rekordbox::Loaded::new(folder.into(), folder.into(), Analysis { grid, phrases: None, wave: vec![12; 150 * 40], low: vec![] }).measuring(Ok(file(folder)), None);
            let start = std::time::Instant::now();
            while t.parts.mark.get().is_none() || t.parts.own().is_none() {
                assert!(start.elapsed().as_secs() < 30, "{}", t.map_status());
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            t.parts.clone()
        };
        let first = read("set");
        let part = if first.get().unwrap().at(20.0) == Some(Section::Melodic) { Section::Groove } else { Section::Melodic };
        first.keep("Track 01", vec![Mine { from_s: 16.0, to_s: 24.0, part }]).unwrap();
        for (folder, theirs) in [("set", true), ("usb", true), ("other", false)] {
            let p = read(folder);
            assert_eq!((p.mine().len(), p.get().unwrap().at(20.0) == Some(part)), (theirs as usize, theirs), "{folder}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Kept before recordings had marks: it goes on working, and belongs to
    /// the first recording of that name to be played.
    #[test]
    fn what_was_kept_without_a_mark_goes_to_the_first_of_its_name() {
        let old = parts("/music/From before.mp3", 180.0);
        old.keep("From before", vec![Mine { from_s: 10.0, to_s: 40.0, part: Section::BuildUp }]).unwrap();
        let (played, another) = (parts("/music/From before.mp3", 180.0), parts("/other/From before.mp3", 184.0));
        assert!(played.needs_mark(), "it has to be told from another before its parts are shown");
        played.of_sound(mark(5, false));
        another.of_sound(mark(6, false));
        assert_eq!((played.mine().len(), another.mine().len()), (1, 0));
        assert_eq!(played.mine().len(), 1, "and it stays with that one");
        assert!(!parts("/music/Never put right.mp3", 180.0).needs_mark());
    }

    #[test]
    fn the_file_reads_back_and_a_broken_one_is_put_aside() {
        let dir = std::env::temp_dir().join(format!("kickline-my-parts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let at = dir.join("Track parts.json");
        let mut k = Kept::default();
        k.put(Track { file: "a.mp3".into(), length_s: 100.0, title: "A".into(), mark: mark(3, false).map(|m| m.to_text()), parts: vec![Mine { from_s: 1.0, to_s: 9.0, part: Section::BuildUp }] });
        k.write(&at).unwrap();
        assert_eq!(Kept::read(&at).tracks, k.tracks);
        std::fs::write(&at, "{ nonsense").unwrap();
        assert!(Kept::read(&at).tracks.is_empty() && dir.join("Track parts (couldn't open).json").exists() && !at.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
