//! Every track in rekordbox's library, known by its sound before it is played.
//!
//! rekordbox writes a track into its history about half a minute after it
//! starts, so going by the history the first half minute of every track is
//! played by ear. Here each music file in the library is read once, in the
//! background, and its sound print (`lumen_audio::soundprint`) kept on disk.
//! What is heard is then looked for in all of them: a quick search of rough
//! prints picks the likeliest few, and the full search checks those. A
//! track that stands out in one window (six seconds) is the one playing,
//! logged or not, provisionally until two more windows fit; one that doesn't
//! stand out so is when it is found three windows running (fourteen
//! seconds). While a track plays, the next one is listened for under it (`under`).

use crate::rekordbox::{Heard, Loaded, Played};
use lumen_audio::blend::{Picture, Rough};
use lumen_audio::soundprint::{self, find, find_fresh, rough_window, Found, Offered, Print, Recognised, Recogniser, Shapes};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Tracks the full search checks after the rough one, for each window.
pub const SHORTLIST: usize = 10;
/// Windows in a row a track rekordbox hasn't logged must be found in: the
/// same as a logged one (14 s of it). It was four; over five recorded sets
/// against 22 files three recognised the same tracks, each 2 s sooner, and
/// no wrong one.
pub const UNLOGGED_IN_A_ROW: usize = 3;
/// The fewest tracks ready for one window to name one of them: its lead over
/// the others means little when there are hardly any others.
pub(crate) const FEWEST_TRACKS: usize = 8;
/// Hundredths of playing speed tried either side of the one the tempo heard gives.
const TEMPO_SLACK: i32 = 3;
/// A look that takes longer than this (ms) is not worth taking every second.
const SLOW_LOOK_MS: f32 = 500.0;
/// The most tracks kept ready (the newest in the library): each costs
/// memory and a little of every search.
pub const MOST_TRACKS: usize = 1500;

/// The library's tracks and how far reading them has got.
#[derive(Default)]
pub struct Library {
    /// Recognise tracks from the whole library (the DJ's switch).
    pub on: bool,
    /// The tracks, by rekordbox's id for them.
    pub tracks: HashMap<String, Played>,
    /// Tracks in rekordbox's library, before `MOST_TRACKS` cut it down.
    pub in_rekordbox: usize,
    /// The rough print of each track read so far, as saved, and its rough shapes.
    rough: HashMap<String, Arc<Vec<u8>>>,
    shapes: HashMap<String, Arc<Vec<u8>>>,
    /// Where each track's full print is kept.
    files: HashMap<String, PathBuf>,
    /// Each track's picture, for finding it under another (`under`): its
    /// rough one, and where the full one is kept.
    pub(crate) pictures: HashMap<String, Pictured>,
    /// Tracks whose music file couldn't be read.
    pub unread: usize,
    /// Why rekordbox's library couldn't be read, the last time it was tried.
    pub problem: Option<String>,
}

/// A track's picture: the rough one, and the file the full one is kept in.
#[derive(Clone)]
pub(crate) struct Pictured {
    pub rough: Arc<Rough>,
    pub file: PathBuf,
}

impl std::fmt::Debug for Library {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Library({})", self.status())
    }
}

impl Library {
    /// Tracks ready to be recognised.
    pub fn ready(&self) -> usize {
        self.rough.len()
    }

    /// A track's print is ready, and kept at `full`: only what the quick
    /// searches need is held here.
    pub fn add(&mut self, id: &str, print: &Print, full: PathBuf) {
        self.rough.insert(id.to_string(), Arc::new(print.rough().to_bytes()));
        self.shapes.insert(id.to_string(), Arc::new(print.shapes().rough().to_bytes()));
        self.files.insert(id.to_string(), full);
    }

    /// A track's picture is ready, and kept at `file`.
    pub fn add_picture(&mut self, id: &str, picture: &Picture, file: PathBuf) {
        self.pictures.insert(id.to_string(), Pictured { rough: Arc::new(picture.rough()), file });
    }

    /// Without the rough shapes one window names nothing: three in a row only (for the studies).
    #[cfg(test)]
    pub fn forget_shapes(&mut self) {
        self.shapes.clear();
    }

    /// How far reading the library has got, for the window.
    pub fn status(&self) -> String {
        let (ready, total) = (self.ready(), self.tracks.len());
        if total == 0 {
            return match &self.problem {
                Some(why) => format!("no tracks yet ({why})"),
                None => "no tracks yet".into(),
            };
        }
        let mut s = if ready >= total { format!("all {total} tracks ready") } else { format!("{ready} of {total} tracks ready") };
        if self.unread > 0 {
            s += &format!(", {} couldn't be read", self.unread);
        }
        if self.in_rekordbox > total {
            s += &format!(" (the newest {total} of {})", self.in_rekordbox);
        }
        s
    }

    /// Whether a track's print is ready.
    pub fn has(&self, id: &str) -> bool {
        self.rough.contains_key(id)
    }
}

/// A line for the Play screen while the library is still being read (None
/// once it is all ready, or with the switch off, or with no library found).
pub fn reading_note(lib: &Library) -> Option<String> {
    let waiting = lib.tracks.len().saturating_sub(lib.ready() + lib.unread);
    (lib.on && waiting > 0).then(|| format!("Reading your rekordbox library: {}", lib.status()))
}

/// The playing speeds worth trying for a track of `bpm`, going by the tempo
/// heard: the one that would make the track sound at that tempo and a few
/// hundredths either side, or every speed when no clear beat is heard.
/// None at all when the track would have to be played more than 8% off.
pub fn speeds_for(heard_tempo: f64, beat_clear: bool, bpm: f32) -> Vec<f32> {
    if !beat_clear || heard_tempo <= 20.0 || bpm <= 20.0 {
        return soundprint::speeds();
    }
    let near = speed_for(heard_tempo, bpm);
    (near - TEMPO_SLACK..=near + TEMPO_SLACK).filter(|v| (92..=108).contains(v)).map(|v| v as f32 / 100.0).collect()
}

/// The playing speed (in hundredths) that makes a track of `bpm` sound at `tempo`.
pub(crate) fn speed_for(tempo: f64, bpm: f32) -> i32 {
    // (A grid at half or double time is the same beat.)
    let mut speed = tempo / bpm as f64;
    while speed > 1.4 {
        speed /= 2.0;
    }
    while speed < 0.7 {
        speed *= 2.0;
    }
    (speed * 100.0).round() as i32
}

/// What is kept of a music file, and where: its sound print and its picture.
pub struct Kept {
    pub print: (Print, PathBuf),
    pub picture: (Picture, PathBuf),
}

/// Where a music file's print is kept in `dir` (its picture is beside it, as
/// `.kpi`). The name says which file it is of: the track, the file's size
/// and when it last changed.
fn kept_at(music: &Path, id: &str, dir: &Path) -> Result<PathBuf, String> {
    let meta = std::fs::metadata(music).map_err(|e| format!("{}: {e}", music.display()))?;
    let changed = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    let track: String = id.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    Ok(dir.join(format!("{track}-{}-{changed}.kpr", meta.len())))
}

/// A music file's sound print, if this very file's is kept in `dir`.
fn print_kept(at: &Path) -> Option<Print> {
    std::fs::read(at).ok().and_then(|b| Print::from_bytes(&b))
}

/// A music file's sound print and picture: read from `dir` if this very
/// file's are kept there, else made from the file and kept.
pub fn kept_of(music: &Path, id: &str, dir: &Path) -> Result<Kept, String> {
    let at = kept_at(music, id, dir)?;
    let beside = at.with_extension("kpi");
    if let (Some(p), Some(i)) = (print_kept(&at), std::fs::read(&beside).ok().and_then(|b| Picture::from_bytes(&b))) {
        return Ok(Kept { print: (p, at), picture: (i, beside) });
    }
    let sound = lumen_audio::trackfile::decode_mono(music, soundprint::FILE_RATE)?;
    let (pictures, first_s) = soundprint::pictures_of(&sound, soundprint::FILE_RATE as f32);
    let (print, picture) = (Print::from_pictures(&pictures, first_s), Picture::from_pictures(&pictures, first_s));
    if print.len() <= soundprint::window_rows() {
        return Err(format!("{}: too short to recognise", music.display()));
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    // Prints of the file as it was before are no use now.
    let track = at.file_name().unwrap_or_default().to_string_lossy().split('-').next().unwrap_or_default().to_string();
    for old in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if old.file_name().to_string_lossy().starts_with(&format!("{track}-")) {
            let _ = std::fs::remove_file(old.path());
        }
    }
    let bytes = print.to_bytes();
    for (at, bytes) in [(&at, &bytes), (&beside, &picture.to_bytes())] {
        let part = at.with_extension("part");
        std::fs::write(&part, bytes).and_then(|_| std::fs::rename(&part, at)).map_err(|e| format!("{}: {e}", at.display()))?;
    }
    // (As it reads back, so the first time is no different from the next.)
    Ok(Kept { print: (Print::from_bytes(&bytes).unwrap_or(print), at), picture: (picture, beside) })
}

/// The likeliest tracks for a window of what was heard, by their rough
/// prints: each track's name, saved rough print and speeds to try. Best first.
pub fn shortlist(window: &[f32], tracks: &[(String, Arc<Vec<u8>>, Vec<f32>)], keep: usize) -> Vec<(String, Found)> {
    likeliest(tracks, keep, |(id, rough, speeds)| Some((id.clone(), find(window, &Print::from_bytes(rough)?, speeds, None)?)))
}

/// What `search` finds in each of `tracks`, the `keep` best scores first.
pub(crate) fn likeliest<T: Sync>(tracks: &[T], keep: usize, search: impl Fn(&T) -> Option<(String, Found)> + Sync) -> Vec<(String, Found)> {
    // A few threads: with hundreds of tracks this is most of a look's work.
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 4);
    let each = tracks.len().div_ceil(threads).max(1);
    let search = &search;
    let mut found: Vec<(String, Found)> = std::thread::scope(|sc| {
        let jobs: Vec<_> = tracks.chunks(each).map(|part| sc.spawn(move || part.iter().filter_map(search).collect::<Vec<_>>())).collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect()
    });
    found.sort_by(|a, b| b.1.score.total_cmp(&a.1.score).then_with(|| a.0.cmp(&b.0)));
    found.truncate(keep);
    found
}

/// One pass over rekordbox's library (`tracks`, of `in_rekordbox` in all):
/// each track not read yet has its print read from `dir` or made and kept
/// there. `failed`: the tracks whose files couldn't be read, not tried again.
pub fn scan_once(lib: &Mutex<Library>, tracks: Vec<Played>, in_rekordbox: usize, dir: &Path, failed: &mut std::collections::HashSet<String>) {
    let on = |lib: &Mutex<Library>| lib.lock().is_ok_and(|l| l.on);
    if !on(lib) {
        return;
    }
    if let Ok(mut l) = lib.lock() {
        // What rekordbox has now: tracks gone from it are forgotten.
        l.tracks = tracks.iter().map(|t| (t.content_id.clone(), t.clone())).collect();
        l.in_rekordbox = in_rekordbox;
        let l = &mut *l;
        l.rough.retain(|id, _| l.tracks.contains_key(id));
        l.shapes.retain(|id, _| l.tracks.contains_key(id));
        l.files.retain(|id, _| l.tracks.contains_key(id));
        l.pictures.retain(|id, _| l.tracks.contains_key(id));
        failed.retain(|id| l.tracks.contains_key(id));
        l.unread = failed.len();
    }
    // First the prints kept from before, so that every track can be
    // recognised within seconds; then the files whose print or picture is
    // still to be made. (Prints from before December 2026 have no picture beside them.)
    for t in &tracks {
        if !on(lib) {
            return;
        }
        if lib.lock().is_ok_and(|l| l.has(&t.content_id)) {
            continue;
        }
        let Some((print, at)) = crate::rekordbox::music_file(&t.path, None).and_then(|file| kept_at(&file, &t.content_id, dir)).ok().and_then(|at| Some((print_kept(&at)?, at))) else { continue };
        let Ok(mut l) = lib.lock() else { return };
        l.add(&t.content_id, &print, at);
    }
    for t in &tracks {
        if !on(lib) {
            return;
        }
        if failed.contains(&t.content_id) || lib.lock().is_ok_and(|l| l.pictures.contains_key(&t.content_id)) {
            continue;
        }
        let made = crate::rekordbox::music_file(&t.path, None).and_then(|file| kept_of(&file, &t.content_id, dir));
        let Ok(mut l) = lib.lock() else { return };
        match made {
            Ok(Kept { print: (print, at), picture: (picture, beside) }) => {
                if !l.has(&t.content_id) {
                    l.add(&t.content_id, &print, at);
                }
                l.add_picture(&t.content_id, &picture, beside);
            }
            Err(_) => {
                failed.insert(t.content_id.clone());
                l.unread = failed.len();
            }
        }
        drop(l);
        // (A breath between tracks: this is background work.)
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// Read rekordbox's library in the background, now and again every minute
/// (for tracks added since), while the switch is on.
pub fn start_scanning(lib: Arc<Mutex<Library>>) {
    let work = move || {
        let dir = crate::paths::data_dir().join("prints");
        let mut failed = std::collections::HashSet::new();
        loop {
            let on = lib.lock().is_ok_and(|l| l.on);
            if on {
                let read = crate::rekordbox::find_db().ok_or_else(|| "rekordbox's library isn't on this computer".to_string()).and_then(|db| crate::rekordbox::read_library(&db, MOST_TRACKS));
                if let Ok(mut l) = lib.lock() {
                    l.problem = read.as_ref().err().cloned();
                }
                if let Ok((tracks, total)) = read {
                    scan_once(&lib, tracks, total, &dir, &mut failed);
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(if on { 60 } else { 3 }));
        }
    };
    let _ = std::thread::Builder::new().name("library-scan".into()).spawn(work);
}

/// A track to look through: its name, rough shapes as saved, and the speeds to try.
type Candidate = (String, Arc<Vec<u8>>, Vec<f32>);

/// Says which track is playing, of the logged ones and the whole library.
#[derive(Default)]
pub struct Finder {
    pub(crate) recogniser: Recogniser,
    /// The shortlist made for each of the newest windows: track and the speed it was found at.
    lists: VecDeque<(u64, Vec<(String, f32)>)>,
    /// Full prints read from disk, kept while their tracks are in the running.
    prints: HashMap<String, Arc<Print>>,
    /// How long the last look took (ms), for the report.
    pub look_ms: f32,
    /// The newest picture one window was last looked for at.
    one_at: u64,
    /// The track coming in under the held one, or the one before going out (`under`).
    pub(crate) under: crate::under::Under,
    /// Full pictures read from disk, kept while their tracks are in the running.
    pub(crate) pictures: HashMap<String, Arc<Picture>>,
    /// Look for no track under the held one (for the studies).
    #[cfg(test)]
    pub never_under: bool,
}

impl Finder {
    /// The track found under the one playing, before it takes over.
    pub fn next(&self) -> Option<&Recognised> {
        self.under.next()
    }

    /// Pictures from one look to the next that are worth it: a second's while
    /// another track may be coming in, else two seconds'. (Two as well when
    /// looks are slow, as in a big library: the search under the held track
    /// takes 1.5 ms a track and speed on one core, over a second for 500
    /// tracks. Two looks that agree may be two seconds apart.)
    pub fn every(&self) -> u64 {
        (if self.under.busy() && self.look_ms < SLOW_LOOK_MS { 1.0 } else { soundprint::STEP_S } * soundprint::RATE) as u64
    }

    /// Look again: `logged` are the tracks rekordbox logged last (found by
    /// the rule for a logged track), `lib` everything else.
    pub fn step(&mut self, h: &Heard, logged: &[Loaded], lib: &Mutex<Library>) -> Option<Recognised> {
        let started = std::time::Instant::now();
        let was = self.recogniser.held().cloned();
        let mut got = self.look(h, logged, lib);
        #[cfg(test)]
        let under = !self.never_under;
        #[cfg(not(test))]
        let under = true;
        if under {
            got = self.look_under(h, was.as_ref(), got.as_ref(), lib).or(got);
        }
        // A track just let go of: what plays now is looked for at once, not a look later.
        if was.is_some() && got.is_none() {
            got = self.look(h, logged, lib);
        }
        self.look_ms = started.elapsed().as_secs_f32() * 1000.0;
        got
    }

    /// The one window: the newest six seconds looked for in every track of
    /// the library, at every playing speed (the beat tracker can still be on
    /// the tempo of the track before: for up to 18 s after a cut, in the
    /// recorded sets). None unless one track fits and no other comes near.
    fn one_window(&mut self, h: &Heard, newest: u64, lib: &Mutex<Library>) -> Option<Recognised> {
        if self.one_at == newest {
            return None;
        }
        self.one_at = newest;
        let w = h.sound.shapes(newest, (soundprint::ONE_WINDOW_S * soundprint::RATE) as usize)?;
        let all: Vec<f32> = (-4..=4).map(|i| 1.0 + i as f32 * 0.02).collect();
        let tracks: Vec<Candidate> = lib.lock().ok().filter(|l| l.on)?.shapes.iter().map(|(id, s)| (id.clone(), s.clone(), all.clone())).collect();
        if tracks.len() < FEWEST_TRACKS {
            return None;
        }
        self.best_of(&w, tracks, lib, |found| soundprint::one_window(found, newest))
    }

    /// The track in `tracks` that `names` picks for a window of shapes: the
    /// rough search, the likeliest near where it found them, then the one
    /// picked all through, for the best place in it and how well the rest of it fits.
    fn best_of(&mut self, w: &[f32], tracks: Vec<Candidate>, lib: &Mutex<Library>, names: impl Fn(&[(String, Found)]) -> Option<Recognised>) -> Option<Recognised> {
        let rough = rough_window(w);
        let picked = likeliest(&tracks, SHORTLIST, |(id, s, speeds)| Some((id.clone(), find_fresh(&rough, &Shapes::from_bytes(s)?, speeds, None)?)));
        let around = |f: &Found| [f.speed - 0.01, f.speed, f.speed + 0.01];
        let mut found: Vec<(String, Found)> = Vec::new();
        for (id, f) in picked {
            let Some(print) = self.print(&id, lib) else { continue };
            found.extend(find_fresh(w, &print.shapes(), &around(&f), Some((f.end_s, 0.5))).map(|f| (id, f)));
        }
        // (Only the prints in the running are kept: a set is hours, a library hundreds of tracks.)
        let running = self.recogniser.held().map(|r| r.id.clone());
        self.prints.retain(|id, _| running.as_ref() == Some(id) || found.iter().any(|(f, _)| f == id));
        let r = names(&found)?;
        let best = find_fresh(w, &self.print(&r.id, lib)?.shapes(), &around(&r.found), None)?;
        found.iter_mut().filter(|(id, _)| *id == r.id).for_each(|(_, f)| *f = best);
        names(&found)
    }

    /// The held track followed; or, with none held, the playing one looked
    /// for: by one window, else by three in a row.
    fn look(&mut self, h: &Heard, logged: &[Loaded], lib: &Mutex<Library>) -> Option<Recognised> {
        let step = (soundprint::STEP_S * soundprint::RATE) as u64;
        let newest = h.sound.total() / step * step;
        let all = soundprint::speeds();
        // Who may be found: the track, its print, the speeds to try and the windows it needs.
        let mut offered: Vec<(String, Arc<Print>, Vec<f32>, usize)> = logged.iter().filter_map(|l| Some((l.content_id.clone(), l.print.get()?.clone(), all.clone(), soundprint::IN_A_ROW))).collect();
        let held = self.recogniser.held().map(|r| r.id.clone());
        let (on, ready) = match lib.lock() {
            Ok(l) if l.on && held.is_none() => (true, l.rough.iter().map(|(id, r)| (id.clone(), r.clone(), l.tracks.get(id).map_or(0.0, |t| t.bpm))).collect::<Vec<_>>()),
            Ok(l) => (l.on, Vec::new()),
            Err(_) => (false, Vec::new()),
        };
        if !on {
            self.lists.clear();
            self.prints.clear();
        } else if let Some(id) = &held {
            // Followed where it leads: no need to look through the library.
            if !offered.iter().any(|o| &o.0 == id) {
                if let Some(p) = self.print(id, lib) {
                    offered.push((id.clone(), p, all.clone(), UNLOGGED_IN_A_ROW));
                }
            }
        } else {
            if let Some(r) = self.one_window(h, newest, lib) {
                self.recogniser.take(r.clone());
                self.lists.clear();
                return Some(r);
            }
            // The rough search, once for each of the newest windows.
            let marks: Vec<u64> = (0..UNLOGGED_IN_A_ROW as u64).rev().filter_map(|k| newest.checked_sub(k * step)).collect();
            self.lists.retain(|(m, _)| marks.contains(m));
            let tempo = crate::rekordbox::search_tempo(h);
            let tracks: Vec<(String, Arc<Vec<u8>>, Vec<f32>)> = ready.into_iter().filter(|(id, ..)| !offered.iter().any(|o| o.0 == *id)).map(|(id, r, bpm)| (id, r, speeds_for(tempo, h.beat_clear, bpm))).collect();
            for &m in &marks {
                if self.lists.iter().any(|(lm, _)| *lm == m) {
                    continue;
                }
                if let Some(w) = h.sound.window(m) {
                    let picked = shortlist(&rough_window(&w), &tracks, SHORTLIST);
                    self.lists.push_back((m, picked.into_iter().map(|(id, f)| (id, f.speed)).collect()));
                }
            }
            // Every track picked for any of them gets the full search, near the speeds it was picked at.
            let mut picked: HashMap<String, Vec<f32>> = HashMap::new();
            for (id, speed) in self.lists.iter().flat_map(|(_, l)| l) {
                let speeds = picked.entry(id.clone()).or_default();
                for d in -2..=2 {
                    let v = ((speed * 100.0).round() as i32 + d) as f32 / 100.0;
                    if (0.915..=1.085).contains(&v) && !speeds.iter().any(|x| (x - v).abs() < 0.001) {
                        speeds.push(v);
                    }
                }
            }
            self.prints.retain(|id, _| picked.contains_key(id));
            let mut picked: Vec<(String, Vec<f32>)> = picked.into_iter().collect();
            picked.sort_by(|a, b| a.0.cmp(&b.0));
            for (id, speeds) in picked {
                if let Some(p) = self.print(&id, lib) {
                    offered.push((id, p, speeds, UNLOGGED_IN_A_ROW));
                }
            }
        }
        let refs: Vec<Offered> = offered.iter().map(|(id, print, speeds, in_a_row)| Offered { id, print, speeds, in_a_row: *in_a_row }).collect();
        self.recogniser.step_offered(&h.sound, &refs).cloned()
    }

    /// A full print of a track in the library, read from where it is kept.
    pub fn print(&mut self, id: &str, lib: &Mutex<Library>) -> Option<Arc<Print>> {
        if let Some(p) = self.prints.get(id) {
            return Some(p.clone());
        }
        let file = lib.lock().ok()?.files.get(id)?.clone();
        let p = Arc::new(Print::from_bytes(&std::fs::read(file).ok()?)?);
        self.prints.insert(id.to_string(), p.clone());
        Some(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumen_audio::soundprint::{How, Listening};
    use lumen_audio::SPECTRUM_BANDS;
    use std::time::Instant;

    /// Pictures of made-up music: every band wanders, and things come in at odd moments.
    fn music(seed: u64, n: usize) -> Vec<[u8; SPECTRUM_BANDS]> {
        let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = move || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 40) as f32 / (1u64 << 24) as f32
        };
        let mut level = [120.0f32; SPECTRUM_BANDS];
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            for l in level.iter_mut() {
                *l = (*l * 0.9 + 12.0 + if next() < 0.08 { 60.0 * next() } else { 0.0 }).clamp(0.0, 255.0);
            }
            let mut p = [0u8; SPECTRUM_BANDS];
            for (o, l) in p.iter_mut().zip(&level) {
                *o = *l as u8;
            }
            out.push(p);
        }
        out
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kickline-library-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A library of `n` made-up tracks at 150 BPM, their prints kept in `dir`.
    fn library(n: u64, dir: &Path) -> (Mutex<Library>, Vec<Vec<[u8; SPECTRUM_BANDS]>>) {
        let mut lib = Library { on: true, ..Default::default() };
        let mut all = Vec::new();
        for k in 0..n {
            let pictures = music(100 + k, 1500);
            let print = Print::from_pictures(&pictures, 0.0);
            let file = dir.join(format!("t{k}.kpr"));
            std::fs::write(&file, print.to_bytes()).unwrap();
            lib.tracks.insert(format!("t{k}"), Played { content_id: format!("t{k}"), title: format!("Track {k}"), bpm: 150.0, ..Default::default() });
            lib.add(&format!("t{k}"), &print, file.clone());
            let picture = Picture::from_pictures(&pictures, 0.0);
            std::fs::write(file.with_extension("kpi"), picture.to_bytes()).unwrap();
            lib.add_picture(&format!("t{k}"), &picture, file.with_extension("kpi"));
            all.push(pictures);
        }
        (Mutex::new(lib), all)
    }

    fn heard(sound: &Listening, tempo: f64) -> Heard {
        Heard { curve: Vec::new(), bass: Vec::new(), level_env: Vec::new(), bass_env: Vec::new(), at: Instant::now(), tracker_tempo: tempo, beat_clear: true, tempo, sound: sound.clone(), sound_age_s: 0.0 }
    }

    #[test]
    fn the_tempo_heard_says_which_speeds_are_worth_trying() {
        let near = |v: &[f32], want: f32| v.iter().any(|s| (s - want).abs() < 0.001);
        // A 150 BPM track heard at 153: 2% fast, give or take three hundredths.
        let s = speeds_for(153.0, true, 150.0);
        assert!(near(&s, 1.02) && near(&s, 0.99) && near(&s, 1.05), "{s:?}");
        assert!(s.len() <= 7 && !near(&s, 0.95), "{s:?}");
        // Near the edge, only speeds a DJ would use.
        let s = speeds_for(160.5, true, 150.0);
        assert!(near(&s, 1.07) && near(&s, 1.08) && s.iter().all(|v| *v <= 1.081), "{s:?}");
        // It would have to be played 20% fast: not this track.
        assert!(speeds_for(180.0, true, 150.0).is_empty());
        // A half-time grid is the same beat.
        assert!(near(&speeds_for(153.0, true, 75.0), 1.02));
        // No clear beat, or a track with no tempo: every speed.
        assert_eq!(speeds_for(153.0, false, 150.0).len(), soundprint::speeds().len());
        assert_eq!(speeds_for(153.0, true, 0.0).len(), soundprint::speeds().len());
    }

    #[test]
    fn the_likeliest_tracks_are_picked_by_their_rough_prints() {
        let dir = temp("shortlist");
        let (lib, pictures) = library(12, &dir);
        let mut l = Listening::default();
        for p in &pictures[7][400..700] {
            l.push(p);
        }
        let w = rough_window(&l.window(l.total()).unwrap());
        let all = soundprint::speeds();
        let tracks: Vec<(String, Arc<Vec<u8>>, Vec<f32>)> = lib.lock().unwrap().rough.iter().map(|(id, r)| (id.clone(), r.clone(), all.clone())).collect();
        let picked = shortlist(&w, &tracks, 3);
        assert_eq!(picked.len(), 3);
        assert_eq!(picked[0].0, "t7");
        assert!((picked[0].1.end_s - 699.0 / soundprint::RATE).abs() < 0.2, "{:?}", picked[0]);
        assert!(picked[0].1.score > picked[1].1.score && picked[1].1.score >= picked[2].1.score);
        // A track with no speed worth trying isn't searched.
        let none: Vec<_> = tracks.iter().map(|(id, r, _)| (id.clone(), r.clone(), Vec::new())).collect();
        assert!(shortlist(&w, &none, 3).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Hear `pictures`, looking every two seconds; what was held after each look.
    fn hear(f: &mut Finder, l: &mut Listening, pictures: &[[u8; SPECTRUM_BANDS]], tempo: f64, lib: &Mutex<Library>) -> Vec<Option<Recognised>> {
        let mut got = Vec::new();
        for p in pictures {
            l.push(p);
            if l.total() % 50 == 0 {
                got.push(f.step(&heard(l, tempo), &[], lib));
            }
        }
        got
    }

    /// A track rekordbox hasn't logged is recognised from the library after
    /// six seconds of it, provisionally, and is sure four seconds later;
    /// nothing is, with the library switched off.
    #[test]
    fn a_track_is_recognised_from_the_library_before_rekordbox_logs_it() {
        let dir = temp("finder");
        let (lib, pictures) = library(9, &dir);
        let run = |upto: usize| hear(&mut Finder::default(), &mut Listening::default(), &pictures[5][100..upto], 150.0, &lib).pop().flatten();
        assert_eq!(run(100 + 100), None, "four seconds");
        let r = run(100 + 150).expect("six seconds");
        assert_eq!((r.id.as_str(), r.how, r.sure()), ("t5", How::OneWindow, false));
        assert!((r.found.end_s - 249.0 / soundprint::RATE).abs() < 0.05, "{r:?}");
        assert!(run(100 + 250).expect("ten seconds").sure());
        let r = run(100 + 1000).expect("followed on");
        assert!((r.found.end_s - 1099.0 / soundprint::RATE).abs() < 0.05, "{r:?}");
        lib.lock().unwrap().on = false;
        assert_eq!(run(100 + 600), None, "switched off");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// With only a few tracks read, one window has nothing to stand out
    /// from: a track then takes three windows running, fourteen seconds, as before.
    #[test]
    fn a_library_of_a_few_tracks_recognises_by_three_windows_in_a_row() {
        let dir = temp("few");
        let (lib, pictures) = library(5, &dir);
        let got = hear(&mut Finder::default(), &mut Listening::default(), &pictures[3][100..450], 150.0, &lib);
        assert_eq!(got[5], None, "twelve seconds: two windows");
        let r = got[6].clone().expect("fourteen seconds: three");
        assert_eq!((r.id.as_str(), r.how, r.sure()), ("t3", How::InARow, true));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// From the DJ's own sets: he cuts from one track to the next, and the
    /// beat tracker stays on the old tempo for up to 18 s after. The new
    /// track is known at the look four seconds after the cut (it was six,
    /// before the old one was taken out of what is heard), from wherever in
    /// it he starts, whatever tempo is heard; the old one is let go and
    /// nothing else is named in between.
    #[test]
    fn after_a_cut_the_new_track_is_known_four_seconds_in_whatever_tempo_is_heard() {
        let dir = temp("cut");
        let (lib, pictures) = library(9, &dir);
        let (mut f, mut l) = (Finder::default(), Listening::default());
        assert_eq!(hear(&mut f, &mut l, &pictures[2][0..500], 150.0, &lib).pop().flatten().unwrap().id, "t2");
        // (150 BPM tracks, 180 heard: at that tempo none of them would be tried at all.)
        let got = hear(&mut f, &mut l, &pictures[7][800..1100], 180.0, &lib);
        let ids: Vec<_> = got.iter().map(|g| g.as_ref().map_or("-", |r| r.id.as_str())).collect();
        assert_eq!(ids, ["t2", "t7", "t7", "t7", "t7", "t7"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A blend: the next track comes in under the one playing, then the old
    /// one goes. The next one is found while both play, the lights stay with
    /// the old one until it goes, and go straight over to the next: no gap
    /// with no track, where after a cut there is one of six seconds or more.
    #[test]
    fn a_track_blended_in_is_known_before_it_takes_over() {
        let dir = temp("blend");
        let (lib, pictures) = library(10, &dir);
        let (old, new) = (&pictures[1], &pictures[8]);
        // Twenty seconds of the old one, twenty of both (the louder in each band is heard), twenty of the new one.
        let sound: Vec<[u8; SPECTRUM_BANDS]> = (0..1500)
            .map(|i| {
                let mut p = [0u8; SPECTRUM_BANDS];
                for (k, v) in p.iter_mut().enumerate() {
                    let (o, n) = (if i < 1000 { old[i][k] } else { 0 }, if i >= 1000 { new[i - 500][k] } else if i >= 500 { new[i - 500][k].saturating_sub(25) } else { 0 });
                    *v = o.max(n);
                }
                p
            })
            .collect();
        let got = hear(&mut Finder::default(), &mut Listening::default(), &sound, 150.0, &lib);
        let ids: Vec<&str> = got[3..].iter().map(|g| g.as_ref().map_or("-", |r| r.id.as_str())).collect();
        let over = ids.iter().position(|id| *id == "t8").expect("the next track");
        assert!(ids[..over].iter().all(|id| *id == "t1") && ids[over..].iter().all(|id| *id == "t8"), "{ids:?}");
        // The old one stops at 40 s, the 20th look.
        assert!((20..=22).contains(&(over + 4)), "handed over at look {}", over + 4);
        let r = got[over + 3].clone().unwrap();
        assert_eq!((r.how, r.sure()), (How::Blend, true));
        let last = got.last().unwrap().as_ref().unwrap();
        assert!((last.found.end_s - 999.0 / soundprint::RATE).abs() < 0.05, "{last:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Two tracks at once as they add up in the air: each one's picture (dB)
    /// at the levels given for each moment and band, their power summed.
    fn both(n: usize, a: impl Fn(usize, usize) -> f32, b: impl Fn(usize, usize) -> f32) -> Vec<[u8; SPECTRUM_BANDS]> {
        let step = lumen_audio::SPECTRUM_DB_STEP;
        let power = |v: f32| 10f32.powf(v * step / 10.0);
        (0..n).map(|i| std::array::from_fn(|k| (10.0 * (power(a(i, k)) + power(b(i, k))).log10() / step).clamp(0.0, 255.0) as u8)).collect()
    }

    /// Hear `pictures`, looking every second as the app does while two tracks
    /// play: the track held and the next one known after each look.
    fn hear_both(pictures: &[[u8; SPECTRUM_BANDS]], lib: &Mutex<Library>) -> Vec<(String, String)> {
        let (mut f, mut l, mut got) = (Finder::default(), Listening::default(), Vec::new());
        for p in pictures {
            l.push(p);
            if l.total() % 25 == 0 {
                let held = f.step(&heard(&l, 150.0), &[], lib).map_or("-".into(), |r| r.id);
                got.push((held, f.next().map_or("-".into(), |n| n.id.clone())));
            }
        }
        got
    }

    /// From three recorded sets of 24 December 2026: every change was a
    /// crossfade of 4 to 10 s with both tracks at their own tempo, and the
    /// new one was named 9 to 18 s in. It was looked for only at the speed
    /// that would have matched the old one's tempo (the right speed in 6
    /// changes of 46), and only in ten-second windows, which don't fit in a
    /// track that has played for less.
    #[test]
    fn a_track_crossfaded_in_at_its_own_tempo_is_held_by_the_end_of_the_fade() {
        let dir = temp("crossfade");
        let (lib, pictures) = library(10, &dir);
        lib.lock().unwrap().tracks.get_mut("t8").unwrap().bpm = 163.0;
        let (old, new) = (&pictures[1], &pictures[8]);
        // Twenty seconds of the old one, then over eight seconds the one goes down as the other comes up.
        let fade = |i: usize| ((i as f32 - 500.0) / 200.0).clamp(0.0, 1.0);
        let down = |x: f32| 53.0 * (x.max(0.01)).log10();
        let sound = both(1000, |i, k| old[i][k] as f32 + down(1.0 - fade(i)), |i, k| if i < 500 { 0.0 } else { new[i - 500][k] as f32 + down(fade(i)) });
        let got = hear_both(&sound, &lib);
        let held: Vec<&str> = got[7..].iter().map(|g| g.0.as_str()).collect();
        let over = held.iter().position(|id| *id == "t8").expect("the next track") + 8;
        assert!((23..=28).contains(&over), "held {over} s in: the fade is from 20 to 28 s; {got:?}");
        assert!(held[over - 7..].iter().all(|id| *id == "t8"), "and not lost again: {held:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The blend a DJ makes with the equaliser: the next track comes in
    /// without its bass, and on a phrase line the basses change places while
    /// both play on. The lights belong to the track with the bass, from that moment.
    #[test]
    fn the_lights_go_over_when_the_basses_are_swapped() {
        let dir = temp("swap");
        let (lib, pictures) = library(10, &dir);
        let (old, new) = (&pictures[2], &pictures[6]);
        // Both from 20 s to 60 s; the basses (the lowest third) are swapped at 40 s.
        let bass = |k: usize| if k < 20 { -80.0 } else { 0.0 };
        let sound = both(1500, |i, k| old[i][k] as f32 + if i < 1000 { 0.0 } else { bass(k) - 8.0 }, |i, k| if i < 500 { 0.0 } else { new[i - 500][k] as f32 - 8.0 + if i < 1000 { bass(k) } else { 0.0 } });
        let got = hear_both(&sound, &lib);
        assert!(got[7..40].iter().all(|g| g.0 == "t2"), "the old one has the bass: {got:?}");
        assert!(got[38].1 == "t6", "the next one is known before it takes over: {got:?}");
        assert!(got[42..].iter().all(|g| g.0 == "t6"), "the new one has it: {got:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The next track isn't in the library: nothing else is taken for it.
    #[test]
    fn an_unknown_track_blended_in_is_not_taken_for_another() {
        let dir = temp("under-unknown");
        let (lib, pictures) = library(10, &dir);
        let (old, new) = (&pictures[1], music(998, 1500));
        let sound = both(1500, |i, k| if i < 1000 { old[i][k] as f32 } else { 0.0 }, |i, k| if i < 500 { 0.0 } else { new[i - 500][k] as f32 - 10.0 });
        let got = hear_both(&sound, &lib);
        assert!(got.iter().all(|g| (g.0 == "t1" || g.0 == "-") && g.1 == "-"), "{got:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A track that isn't in the library names nothing, however long it plays.
    #[test]
    fn a_track_not_in_the_library_is_not_taken_for_another() {
        let dir = temp("unknown");
        let (lib, _) = library(9, &dir);
        let got = hear(&mut Finder::default(), &mut Listening::default(), &music(999, 1500), 150.0, &lib);
        assert!(got.iter().all(|g| g.is_none()), "{got:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The tracks rekordbox logged keep their own, quicker rule (three
    /// windows), and need no library.
    #[test]
    fn a_logged_track_is_recognised_as_before() {
        use lumen_core::anlz::{Analysis, GridBeat};
        let pictures = music(77, 1500);
        let grid: Vec<GridBeat> = (0..400).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 150.0, ms: b * 400 }).collect();
        let t = Loaded::new("77".into(), "Logged".into(), Analysis { grid, phrases: None, wave: vec![10; 150 * 160], low: Vec::new() });
        let _ = t.print.set(Arc::new(Print::from_pictures(&pictures, 0.0)));
        let lib = Mutex::new(Library::default());
        let (mut f, mut l) = (Finder::default(), Listening::default());
        let mut got = None;
        for p in &pictures[100..450] {
            l.push(p);
            if l.total() % 50 == 0 {
                got = f.step(&heard(&l, 150.0), std::slice::from_ref(&t), &lib);
            }
        }
        assert_eq!(got.map(|r| r.id), Some("77".to_string()));
    }

    /// A print is made from the music file once, and read back after that;
    /// a changed file gets a new print and the old one is cleared away.
    #[test]
    fn a_tracks_print_is_made_once_and_kept() {
        let dir = temp("prints");
        let song = dir.join("song.wav");
        crate::set_recording::tests::write_song(&song);
        let kept = dir.join("kept");
        let print_of = |song: &Path, id: &str, dir: &Path| kept_of(song, id, dir).map(|k| k.print);
        let (made, at) = print_of(&song, "c7", &kept).unwrap();
        assert!(made.len() > 400, "{} rows of a 20 s song", made.len());
        assert!(at.starts_with(&kept) && at.is_file());
        // The second time it comes from the kept file: the same rows, the music file not needed.
        let stamp = std::fs::metadata(&at).unwrap().modified().unwrap();
        let (again, at2) = print_of(&song, "c7", &kept).unwrap();
        assert_eq!((again.len(), &at2), (made.len(), &at));
        assert_eq!(std::fs::metadata(&at).unwrap().modified().unwrap(), stamp, "written again");
        // The file changes (another length): a new print, and only that one kept for the track.
        let mut bytes = std::fs::read(&song).unwrap();
        bytes.truncate(bytes.len() - 48_000);
        std::fs::write(&song, bytes).unwrap();
        let (_, at3) = print_of(&song, "c7", &kept).unwrap();
        assert_ne!(at3, at);
        let names: Vec<_> = std::fs::read_dir(&kept).unwrap().map(|f| f.unwrap().path()).collect();
        assert!(names.len() == 2 && names.contains(&at3) && names.contains(&at3.with_extension("kpi")), "the print and its picture: {names:?}");
        // A file that isn't there says so.
        assert!(print_of(&dir.join("gone.mp3"), "c8", &kept).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// One pass over the library: each track's file is read, or counted as
    /// one that couldn't be; a second pass reads nothing again; a track gone
    /// from rekordbox is forgotten.
    #[test]
    fn a_pass_over_the_library_reads_each_tracks_file() {
        let dir = temp("scan");
        let song = dir.join("song.wav");
        crate::set_recording::tests::write_song(&song);
        let track = |id: &str, path: &Path| Played { content_id: id.into(), title: id.into(), bpm: 120.0, path: path.to_string_lossy().into_owned(), ..Default::default() };
        let lib = Mutex::new(Library { on: true, ..Default::default() });
        let mut failed = std::collections::HashSet::new();
        let tracks = vec![track("1", &song), track("2", &dir.join("moved-away.mp3")), track("3", Path::new(""))];
        scan_once(&lib, tracks.clone(), 3, &dir.join("kept"), &mut failed);
        {
            let l = lib.lock().unwrap();
            assert!(l.has("1") && !l.has("2") && !l.has("3"));
            assert_eq!(l.status(), "1 of 3 tracks ready, 2 couldn't be read");
        }
        scan_once(&lib, tracks, 3, &dir.join("kept"), &mut failed);
        assert_eq!(lib.lock().unwrap().status(), "1 of 3 tracks ready, 2 couldn't be read", "counted twice");
        // Switched off: nothing is read. And track 1 has left rekordbox's library.
        let other = dir.join("other.wav");
        crate::set_recording::tests::write_song(&other);
        lib.lock().unwrap().on = false;
        scan_once(&lib, vec![track("4", &other)], 1, &dir.join("kept"), &mut failed);
        assert!(!lib.lock().unwrap().has("4"));
        lib.lock().unwrap().on = true;
        scan_once(&lib, vec![track("4", &other)], 1, &dir.join("kept"), &mut failed);
        let l = lib.lock().unwrap();
        assert!(l.has("4") && !l.has("1"));
        assert_eq!(l.status(), "all 1 tracks ready");
        drop(l);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// How long the rough search of a big library takes (run with --release --ignored --nocapture).
    #[test]
    #[ignore]
    fn time_a_look_through_500_tracks() {
        let six_minutes = Print::from_pictures(&music(1, 9000), 0.0).rough().to_bytes();
        let all = soundprint::speeds();
        let by_tempo = speeds_for(152.0, true, 150.0);
        let mut l = Listening::default();
        for p in &music(2, 300) {
            l.push(p);
        }
        let w = rough_window(&l.window(l.total()).unwrap());
        for (what, speeds) in [("the tempo's speeds", &by_tempo), ("every speed", &all)] {
            let tracks: Vec<(String, Arc<Vec<u8>>, Vec<f32>)> = (0..500).map(|k| (format!("t{k}"), Arc::new(six_minutes.clone()), speeds.clone())).collect();
            let t = Instant::now();
            let picked = shortlist(&w, &tracks, SHORTLIST);
            println!("500 tracks at {what} ({}): {:?}, {} picked; a rough print is {} KB", speeds.len(), t.elapsed(), picked.len(), six_minutes.len() / 1024);
        }
        // The same for one window (six seconds, every speed two hundredths apart).
        let shapes = Print::from_pictures(&music(1, 9000), 0.0).shapes().rough().to_bytes();
        for (what, seconds, speeds) in [("one window", soundprint::ONE_WINDOW_S, (-4..=4).map(|i| 1.0 + i as f32 * 0.02).collect::<Vec<f32>>())] {
            let w = rough_window(&l.shapes(l.total(), (seconds * soundprint::RATE) as usize).unwrap());
            let tracks: Vec<Candidate> = (0..500).map(|k| (format!("t{k}"), Arc::new(shapes.clone()), speeds.clone())).collect();
            let t = Instant::now();
            let picked = likeliest(&tracks, SHORTLIST, |(id, s, speeds)| Some((id.clone(), find_fresh(&w, &Shapes::from_bytes(s)?, speeds, None)?)));
            println!("500 tracks for {what} ({}): {:?}, {} picked", speeds.len(), t.elapsed(), picked.len());
        }
    }

    #[test]
    fn the_window_is_told_how_far_reading_the_library_has_got() {
        let dir = temp("status");
        let (lib, _) = library(3, &dir);
        let mut lib = lib.into_inner().unwrap();
        assert_eq!(lib.status(), "all 3 tracks ready");
        lib.tracks.insert("x".into(), Played::default());
        lib.tracks.insert("y".into(), Played::default());
        assert_eq!(lib.status(), "3 of 5 tracks ready");
        lib.unread = 2;
        assert_eq!(lib.status(), "3 of 5 tracks ready, 2 couldn't be read");
        lib.in_rekordbox = 4000;
        assert_eq!(lib.status(), "3 of 5 tracks ready, 2 couldn't be read (the newest 5 of 4000)");
        assert_eq!(Library::default().status(), "no tracks yet");
        // Why, when rekordbox's library couldn't be read at all.
        let unread = Library { problem: Some("couldn't unlock the library".into()), ..Default::default() };
        assert_eq!(unread.status(), "no tracks yet (couldn't unlock the library)");
        // The Play screen says so only while there is reading left to do.
        assert_eq!(reading_note(&lib), None, "three read and two that can't be: nothing left to read");
        lib.unread = 1;
        assert_eq!(reading_note(&lib).as_deref(), Some("Reading your rekordbox library: 3 of 5 tracks ready, 1 couldn't be read (the newest 5 of 4000)"));
        lib.on = false;
        assert_eq!(reading_note(&lib), None, "switched off");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
