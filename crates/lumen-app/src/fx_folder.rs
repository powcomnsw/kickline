//! The Effects folder: `.kickfx` files got from the library and the user's
//! own. `library.json` beside them says which came from the library.

use lumen_core::fx::{check, registry, EffectFile};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// A file got from the library.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Got {
    pub version: u32,
    pub sha256: String,
}

/// `library.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    pub got: BTreeMap<String, Got>,
    /// The user's own files that have been watched for flashing (by
    /// fingerprint), so that is only done once for each.
    pub flashes: BTreeMap<String, bool>,
}

impl Record {
    pub fn read(dir: &Path) -> Record {
        let file = dir.join("library.json");
        let Ok(text) = std::fs::read_to_string(&file) else { return Record::default() };
        serde_json::from_str(&text).unwrap_or_else(|e| {
            // Never write over what can't be read.
            crate::log::warn("effects", format!("library.json is damaged ({e}); it was put aside"));
            let _ = std::fs::rename(&file, free(dir, "library.json.damaged"));
            Record::default()
        })
    }

    /// Is this exactly the file that was got from the library?
    fn is_ours(&self, id: &str, sha: &str) -> bool {
        self.got.get(id).is_some_and(|g| g.sha256 == sha)
    }

    pub fn write(&self, dir: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        put(&dir.join("library.json"), text.as_bytes())
    }
}

/// Write a file whole or not at all.
pub fn put(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, bytes).and_then(|_| std::fs::rename(&tmp, path)).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Couldn't save {}: {e}", path.file_name().unwrap_or_default().to_string_lossy())
    })
}

/// What reading the folder found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Loaded {
    pub count: usize,
    /// (file, why it wasn't loaded)
    pub errors: Vec<(String, String)>,
    /// Ids that came from the library; the others are the user's own.
    pub from_library: Vec<String>,
    /// Some of the user's own haven't been watched for flashing yet.
    pub unwatched: bool,
    /// Which effect each file held.
    pub files: BTreeMap<String, String>,
}

/// When to watch the user's own files for flashing: it can take seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Watch {
    /// Now, on a thread of its own.
    Now,
    /// Later: until then a new one counts as a strobe.
    Later,
}

fn read_file(p: &Path) -> Result<(String, EffectFile), String> {
    // The size first: anything could be given this ending.
    let size = std::fs::metadata(p).map_err(|e| e.to_string())?.len();
    if size > lumen_core::fx::file::MAX_BYTES as u64 {
        return Err("The file is too big (64 KB at most)".into());
    }
    let text = std::fs::read_to_string(p).map_err(|e| format!("Couldn't read it: {e}"))?;
    let e = EffectFile::read(&text)?;
    Ok((text, e))
}

fn effect_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|f| Some(f.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("kickfx")) && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')))
        .collect();
    v.sort();
    v
}

/// Names, sizes and times of the folder's effect files: changes when any of them does.
pub fn signature(dir: &Path) -> Vec<(PathBuf, u64, Option<std::time::SystemTime>)> {
    effect_files(dir).into_iter().map(|p| std::fs::metadata(&p).map_or((p.clone(), 0, None), |m| (p, m.len(), m.modified().ok()))).collect()
}

/// Read every effect file and make them the ones Kickline has. A file that
/// can't be read any more (half saved, say) leaves the effect it held in
/// `last` as it was, so nothing goes dark over a typing mistake.
pub fn load(dir: &Path, last: &Loaded, watch: Watch) -> Loaded {
    let mut rec = Record::read(dir);
    let before = rec.clone();
    let mut out = Loaded::default();
    let mut found: BTreeMap<String, (String, bool, EffectFile)> = BTreeMap::new();
    for p in effect_files(dir) {
        let file = p.file_name().unwrap_or_default().to_string_lossy().to_string();
        let (text, mut e) = match read_file(&p) {
            Ok(x) => x,
            Err(why) => {
                match last.files.get(&file).and_then(|id| registry::all().into_iter().find(|e| e.id == *id)) {
                    Some(e) => {
                        out.errors.push((file.clone(), format!("{why}. The one before is still in use.")));
                        out.files.insert(file.clone(), e.id.clone());
                        let ours = last.from_library.contains(&e.id);
                        found.entry(e.id.clone()).or_insert((file, ours, (*e).clone()));
                    }
                    None => out.errors.push((file, why)),
                }
                continue;
            }
        };
        out.files.insert(file.clone(), e.id.clone());
        let sha = sha256(text.as_bytes());
        // Changed since it was got? Then it's the user's own now.
        let ours = rec.is_ours(&e.id, &sha);
        if !ours && !e.tags.strobe {
            // Nobody has checked this one, so its word isn't enough: flash-safe has to hold.
            e.tags.strobe = match (rec.flashes.get(&sha), watch) {
                (Some(f), _) => *f,
                (None, Watch::Now) => {
                    let f = check::flashes(&Arc::new(e.clone()));
                    rec.flashes.insert(sha, f);
                    f
                }
                (None, Watch::Later) => {
                    out.unwatched = true;
                    true
                }
            };
        }
        let twice = |loser: &str, winner: &str| (loser.to_string(), format!("Not used: it has the same id as {winner}"));
        match found.get(&e.id) {
            Some((first, first_ours, _)) if *first_ours || !ours => out.errors.push(twice(&file, first)),
            other => {
                if let Some((first, ..)) = other {
                    out.errors.push(twice(first, &file));
                }
                found.insert(e.id.clone(), (file, ours, e));
            }
        }
    }
    if rec != before {
        let _ = rec.write(dir);
    }
    out.count = found.len();
    out.from_library = found.iter().filter(|(_, f)| f.1).map(|(id, _)| id.clone()).collect();
    registry::replace_all(found.into_values().map(|f| f.2).collect());
    out
}

/// Copy a dropped file in. Says what came of it, or why it can't be used (and
/// then nothing changes). An older file of the user's own with the same id is
/// kept, under a name that isn't loaded.
pub fn import(dir: &Path, file: &Path) -> Result<String, String> {
    let (text, e) = read_file(file)?;
    let added = format!("Added {}. It's in the effect browser now.", e.name);
    if file.parent() == Some(dir) {
        return Ok(added);
    }
    let same = |p: &Path| std::fs::read(p).is_ok_and(|b| b == text.as_bytes());
    for p in effect_files(dir) {
        if same(&p) {
            return Ok(added); // already there
        }
        if let Ok((_, other)) = read_file(&p) {
            if other.id != e.id {
                continue;
            }
            let there = std::fs::read(&p).map_err(|e| e.to_string())?;
            if Record::read(dir).is_ours(&e.id, &sha256(&there)) {
                return Err(format!("You already have {} from the library. Remove that one first.", other.name));
            }
            let kept = set_aside(&p)?;
            put(&p, text.as_bytes())?;
            return Ok(format!("Added {}. The one it replaces is kept in the Effects folder as {kept}.", e.name));
        }
    }
    put(&free_name(dir, &e.id), text.as_bytes())?;
    Ok(added)
}

/// Save an effect made in the maker. `strobes` says what its flash check
/// found, so it needn't be done again.
pub fn save_made(dir: &Path, loaded: &Loaded, text: &str, strobes: bool) -> Result<String, String> {
    let e = EffectFile::read(text)?;
    if loaded.from_library.contains(&e.id) {
        return Err(format!("{} came from the library, so it can't be changed. Make a copy.", e.name));
    }
    let to = loaded.files.iter().find(|(_, id)| **id == e.id).map_or_else(|| free_name(dir, &e.id), |(f, _)| dir.join(f));
    // Formulas changed by hand can't be made again from the choices: keep them.
    if let Some(old) = std::fs::read_to_string(&to).ok().and_then(|t| EffectFile::read(&t).ok()) {
        if !old.recipe().and_then(|r| r.effect().ok()).is_some_and(|r| r.program == old.program && r.settings == old.settings) {
            set_aside(&to)?;
        }
    }
    put(&to, text.as_bytes())?;
    let mut rec = Record::read(dir);
    rec.flashes.insert(sha256(text.as_bytes()), strobes);
    let _ = rec.write(dir);
    Ok(e.name)
}

/// `<id>.kickfx`, or `<id>-2.kickfx`... if there's already a file called that.
pub fn free_name(dir: &Path, id: &str) -> PathBuf {
    let p = dir.join(format!("{id}.kickfx"));
    if !p.exists() {
        return p;
    }
    (2..).map(|n| dir.join(format!("{id}-{n}.kickfx"))).find(|p| !p.exists()).unwrap_or(p)
}

/// `name`, or `name.2`, `name.3`... if that's taken.
fn free(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    if !p.exists() {
        return p;
    }
    (2..).map(|n| dir.join(format!("{name}.{n}"))).find(|p| !p.exists()).unwrap_or(p)
}

/// Rename a user's file to `<file>.old`, which isn't loaded. Says its new name.
pub fn set_aside(p: &Path) -> Result<String, String> {
    let name = format!("{}.old", p.file_name().unwrap_or_default().to_string_lossy());
    let to = free(p.parent().unwrap_or(Path::new(".")), &name);
    std::fs::rename(p, &to).map_err(|e| format!("Couldn't keep the one that's there: {e}"))?;
    Ok(to.file_name().unwrap_or_default().to_string_lossy().to_string())
}

/// The registry and a scratch folder for tests, one test at a time.
#[cfg(test)]
pub mod testing {
    use super::*;
    pub const RIPPLES: &str = include_str!("../../../effects/ripples.kickfx");
    pub const FIRE: &str = include_str!("../../../effects/fire.kickfx");

    pub struct Scratch(pub PathBuf, #[allow(dead_code)] std::sync::MutexGuard<'static, ()>);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
            registry::replace_all(vec![]);
        }
    }
    pub fn scratch() -> Scratch {
        static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let g = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let d = std::env::temp_dir().join(format!("kickline-fx-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        registry::replace_all(vec![]);
        Scratch(d, g)
    }
    pub fn save(dir: &Path, name: &str, text: &str) -> PathBuf {
        std::fs::write(dir.join(name), text).unwrap();
        dir.join(name)
    }
    pub fn load_now(dir: &Path) -> Loaded {
        load(dir, &Loaded::default(), Watch::Now)
    }
    /// As if it had been got from the library.
    pub fn got(dir: &Path, text: &str) {
        let e = EffectFile::read(text).unwrap();
        save(dir, &format!("{}.kickfx", e.id), text);
        let mut r = Record::read(dir);
        r.got.insert(e.id, Got { version: e.version, sha256: sha256(text.as_bytes()) });
        r.write(dir).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;

    #[test]
    fn good_files_load_and_bad_ones_are_named() {
        let d = scratch();
        save(&d.0, "a.kickfx", RIPPLES);
        save(&d.0, "b.kickfx", FIRE);
        save(&d.0, "broken.kickfx", "{");
        save(&d.0, "huge.kickfx", &" ".repeat(70_000));
        save(&d.0, "notes.txt", "hello");
        let l = load_now(&d.0);
        assert_eq!(l.count, 2);
        assert_eq!(l.errors.iter().map(|e| e.0.as_str()).collect::<Vec<_>>(), ["broken.kickfx", "huge.kickfx"]);
        assert!(registry::ready("fire").is_some() && l.from_library.is_empty());
        assert_eq!(load_now(&d.0.join("nowhere")).count, 0);
    }

    #[test]
    fn a_bad_import_changes_nothing() {
        let (d, other) = (scratch(), std::env::temp_dir().join(format!("kickline-fx-in-{}", std::process::id())));
        std::fs::create_dir_all(&other).unwrap();
        let bad = save(&other, "bad.kickfx", "{}");
        assert!(import(&d.0, &bad).is_err());
        assert!(signature(&d.0).is_empty());
        let good = save(&other, "whatever.kickfx", RIPPLES);
        assert!(import(&d.0, &good).unwrap().contains("Added Ripples"));
        import(&d.0, &good).unwrap(); // twice is once
        // Another with the same id takes its place, and the user's older one is kept.
        let newer = save(&other, "newer.kickfx", &RIPPLES.replace("\"Ripples\"", "\"Rings\""));
        assert!(import(&d.0, &newer).unwrap().contains("ripples.kickfx.old"));
        assert_eq!(signature(&d.0).len(), 1);
        assert_eq!(std::fs::read_to_string(d.0.join("ripples.kickfx.old")).unwrap(), RIPPLES);
        import(&d.0, &good).unwrap();
        assert!(std::fs::read_to_string(d.0.join("ripples.kickfx.old.2")).unwrap().contains("Rings"));
        // One from the library isn't replaced...
        got(&d.0, RIPPLES);
        assert!(import(&d.0, &newer).unwrap_err().contains("from the library"));
        // ...unless it was changed by hand since: then it's the user's own, and kept.
        save(&d.0, "ripples.kickfx", &RIPPLES.replace("\"Ripples\"", "\"Edited\""));
        import(&d.0, &newer).unwrap();
        assert!(std::fs::read_to_string(d.0.join("ripples.kickfx.old.3")).unwrap().contains("Edited"));
        std::fs::remove_dir_all(other).unwrap();
    }

    #[test]
    fn a_half_saved_file_leaves_the_effect_playing() {
        let d = scratch();
        save(&d.0, "x.kickfx", RIPPLES);
        let first = load_now(&d.0);
        save(&d.0, "x.kickfx", &RIPPLES[..200]);
        let second = load(&d.0, &first, Watch::Now);
        assert!(registry::ready("ripples").is_some());
        assert!(second.errors[0].1.contains("still in use"));
        let third = load(&d.0, &second, Watch::Now);
        assert!(registry::ready("ripples").is_some() && third.errors.len() == 1);
        // Taken away on purpose is another matter.
        std::fs::remove_file(d.0.join("x.kickfx")).unwrap();
        load(&d.0, &third, Watch::Now);
        assert!(registry::ready("ripples").is_none());
    }

    #[test]
    fn saving_makes_a_file_and_saving_again_changes_that_one() {
        let d = scratch();
        got(&d.0, FIRE);
        let l = load_now(&d.0);
        assert_eq!(save_made(&d.0, &l, RIPPLES, false), Ok("Ripples".into()));
        // It was called something else since: still that file.
        std::fs::rename(d.0.join("ripples.kickfx"), d.0.join("mine.kickfx")).unwrap();
        let l = load_now(&d.0);
        save_made(&d.0, &l, &RIPPLES.replace("\"Ripples\"", "\"Again\""), false).unwrap();
        assert_eq!(signature(&d.0).len(), 2);
        // Those formulas were written by hand, so they are kept.
        assert_eq!(std::fs::read_to_string(d.0.join("mine.kickfx.old")).unwrap(), RIPPLES);
        load_now(&d.0);
        assert_eq!(registry::ready("ripples").unwrap().name, "Again");
        // Never over one from the library, and never a broken one.
        assert!(save_made(&d.0, &l, FIRE, false).unwrap_err().contains("Make a copy"));
        assert!(save_made(&d.0, &l, "{}", false).is_err());
    }

    #[test]
    fn a_damaged_record_is_kept_aside() {
        let d = scratch();
        save(&d.0, "library.json", "{ oh no");
        assert_eq!(Record::read(&d.0), Record::default());
        assert!(d.0.join("library.json.damaged").exists());
    }

    #[test]
    fn the_library_copy_wins() {
        let d = scratch();
        save(&d.0, "copy.kickfx", &RIPPLES.replace("\"Ripples\"", "\"My ripples\""));
        got(&d.0, RIPPLES);
        let l = load_now(&d.0);
        assert_eq!(registry::ready("ripples").unwrap().name, "Ripples");
        assert_eq!(l.errors[0].0, "copy.kickfx");
        assert!(l.errors[0].1.contains("ripples.kickfx"));
        assert_eq!(l.from_library, ["ripples"]);
    }

    #[test]
    fn a_dropped_file_that_flashes_counts_as_a_strobe() {
        let d = scratch();
        let draw = "smooth(0.2, 1, sin((d * rings - beat) * 2 * pi)) * (1 - d)";
        assert!(RIPPLES.contains(draw));
        save(&d.0, "x.kickfx", &RIPPLES.replace(draw, "fract(beat * 4) < 0.5"));
        save(&d.0, "fire.kickfx", FIRE);
        // Not watched yet: both count as strobes, to be safe.
        assert!(load(&d.0, &Loaded::default(), Watch::Later).unwatched);
        assert!(registry::ready("fire").unwrap().tags.strobe);
        for w in [Watch::Now, Watch::Later] {
            // (the second time from what was remembered)
            assert!(!load(&d.0, &Loaded::default(), w).unwatched);
            assert!(registry::ready("ripples").unwrap().tags.strobe);
            assert!(!registry::ready("fire").unwrap().tags.strobe);
        }
        assert_eq!(Record::read(&d.0).flashes.len(), 2);
    }
}
