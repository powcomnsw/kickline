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
        std::fs::read_to_string(dir.join("library.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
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

/// Read every effect file and make them the ones Kickline has.
pub fn load(dir: &Path) -> Loaded {
    let mut rec = Record::read(dir);
    let before = rec.clone();
    let mut out = Loaded::default();
    let mut found: BTreeMap<String, (String, bool, EffectFile)> = BTreeMap::new();
    for p in effect_files(dir) {
        let file = p.file_name().unwrap_or_default().to_string_lossy().to_string();
        let (text, mut e) = match read_file(&p) {
            Ok(x) => x,
            Err(why) => {
                out.errors.push((file, why));
                continue;
            }
        };
        let sha = sha256(text.as_bytes());
        // Changed since it was got? Then it's the user's own now.
        let ours = rec.got.get(&e.id).is_some_and(|g| g.sha256 == sha);
        if !ours && !e.tags.strobe {
            // Nobody has checked this one, so its word isn't enough: flash-safe has to hold.
            e.tags.strobe = *rec.flashes.entry(sha).or_insert_with(|| check::flashes(&Arc::new(e.clone())));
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

/// Copy a dropped file in. Says what it is called, or why it can't be used
/// (and then nothing changes).
pub fn import(dir: &Path, file: &Path) -> Result<String, String> {
    let (text, e) = read_file(file)?;
    if file.parent() == Some(dir) {
        return Ok(e.name);
    }
    let same = |p: &Path| std::fs::read(p).is_ok_and(|b| b == text.as_bytes());
    for p in effect_files(dir) {
        if same(&p) {
            return Ok(e.name); // already there
        }
        if let Ok((_, other)) = read_file(&p) {
            if other.id == e.id && Record::read(dir).got.contains_key(&e.id) {
                return Err(format!("You already have {} from the library. Remove that one first.", other.name));
            }
            if other.id == e.id {
                put(&p, text.as_bytes())?; // a newer copy of the user's own
                return Ok(e.name);
            }
        }
    }
    put(&free_name(dir, &e.id), text.as_bytes())?;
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
        let l = load(&d.0);
        assert_eq!(l.count, 2);
        assert_eq!(l.errors.iter().map(|e| e.0.as_str()).collect::<Vec<_>>(), ["broken.kickfx", "huge.kickfx"]);
        assert!(registry::ready("fire").is_some() && l.from_library.is_empty());
        assert_eq!(load(&d.0.join("nowhere")).count, 0);
    }

    #[test]
    fn a_bad_import_changes_nothing() {
        let (d, other) = (scratch(), std::env::temp_dir().join(format!("kickline-fx-in-{}", std::process::id())));
        std::fs::create_dir_all(&other).unwrap();
        let bad = save(&other, "bad.kickfx", "{}");
        assert!(import(&d.0, &bad).is_err());
        assert!(signature(&d.0).is_empty());
        let good = save(&other, "whatever.kickfx", RIPPLES);
        assert_eq!(import(&d.0, &good), Ok("Ripples".into()));
        assert_eq!(import(&d.0, &good), Ok("Ripples".into())); // twice is once
        // The user's own, changed: replaces the one there.
        let newer = save(&other, "newer.kickfx", &RIPPLES.replace("\"Ripples\"", "\"Rings\""));
        assert_eq!(import(&d.0, &newer), Ok("Rings".into()));
        assert_eq!(signature(&d.0).len(), 1);
        // One from the library isn't written over.
        got(&d.0, RIPPLES);
        assert!(import(&d.0, &newer).unwrap_err().contains("from the library"));
        std::fs::remove_dir_all(other).unwrap();
    }

    #[test]
    fn the_library_copy_wins() {
        let d = scratch();
        save(&d.0, "copy.kickfx", &RIPPLES.replace("\"Ripples\"", "\"My ripples\""));
        got(&d.0, RIPPLES);
        let l = load(&d.0);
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
        for _ in 0..2 {
            load(&d.0); // the second time from what was remembered
            assert!(registry::ready("ripples").unwrap().tags.strobe);
            assert!(!registry::ready("fire").unwrap().tags.strobe);
        }
        assert_eq!(Record::read(&d.0).flashes.len(), 2);
    }
}
