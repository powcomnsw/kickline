//! The effects this Kickline has loaded. The app fills it from the Effects
//! folder; the engine looks effects up here by id every time it draws, so one
//! can be added, updated or taken away while the lights run.

use super::file::EffectFile;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, RwLock};

/// An effect that takes longer than this to draw...
pub const SLOW_MS: f32 = 2.0;
/// ...this many times in a row (a second) is switched off.
pub const SLOW_IN_A_ROW: u32 = 44;

struct Entry {
    effect: Arc<EffectFile>,
    off: Option<String>,
    slow: AtomicU32,
}

static LOADED: RwLock<BTreeMap<String, Entry>> = RwLock::new(BTreeMap::new());

fn read() -> std::sync::RwLockReadGuard<'static, BTreeMap<String, Entry>> {
    LOADED.read().unwrap_or_else(|e| e.into_inner())
}

fn write() -> std::sync::RwLockWriteGuard<'static, BTreeMap<String, Entry>> {
    LOADED.write().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Debug)]
pub enum State {
    Ready(Arc<EffectFile>),
    Off { effect: Arc<EffectFile>, why: String },
    Missing,
}

pub fn get(id: &str) -> State {
    match read().get(id) {
        None => State::Missing,
        Some(Entry { effect, off: Some(why), .. }) => State::Off { effect: effect.clone(), why: why.clone() },
        Some(e) => State::Ready(e.effect.clone()),
    }
}

/// The effect, if it's here and switched on.
pub fn ready(id: &str) -> Option<Arc<EffectFile>> {
    match get(id) {
        State::Ready(e) => Some(e),
        _ => None,
    }
}

/// Every loaded effect, by name.
pub fn all() -> Vec<Arc<EffectFile>> {
    let mut v: Vec<_> = read().values().map(|e| e.effect.clone()).collect();
    v.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    v
}

/// Effects switched off, with why.
pub fn switched_off() -> Vec<(Arc<EffectFile>, String)> {
    read().values().filter_map(|e| e.off.clone().map(|why| (e.effect.clone(), why))).collect()
}

/// Load these and only these. One that was switched off stays off, unless it
/// is another version now.
pub fn replace_all(list: Vec<EffectFile>) {
    let mut w = write();
    let mut old = std::mem::take(&mut *w);
    for e in list {
        let off = old.remove(&e.id).filter(|o| o.effect.version == e.version && o.effect.program == e.program).and_then(|o| o.off);
        w.insert(e.id.clone(), Entry { effect: Arc::new(e), off, slow: AtomicU32::new(0) });
    }
}

/// How long drawing it once took. Too slow for a second on end: switched off.
pub fn note_time(id: &str, ms: f32) {
    let r = read();
    let Some(e) = r.get(id) else { return };
    if ms <= SLOW_MS {
        e.slow.store(0, Ordering::Relaxed);
        return;
    }
    let n = e.slow.fetch_add(1, Ordering::Relaxed) + 1;
    drop(r);
    if n >= SLOW_IN_A_ROW {
        switch_off(id, "Too slow for this computer");
    }
}

pub fn switch_off(id: &str, why: &str) {
    if let Some(e) = write().get_mut(id) {
        e.off = Some(why.to_string());
    }
}

/// Switch it back on and start timing it afresh.
pub fn try_again(id: &str) {
    if let Some(e) = write().get_mut(id) {
        e.off = None;
        e.slow = AtomicU32::new(0);
    }
}

/// There is one registry for the whole program, so tests that fill it take turns.
#[cfg(test)]
pub fn test_turn() -> std::sync::MutexGuard<'static, ()> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::super::file::RIPPLES;
    use super::*;

    fn load() {
        replace_all(vec![]);
        replace_all(vec![EffectFile::read(RIPPLES).unwrap()]);
    }

    #[test]
    fn a_slow_effect_is_switched_off_until_tried_again() {
        let _t = test_turn();
        load();
        for _ in 0..SLOW_IN_A_ROW - 1 {
            note_time("ripples", 3.0);
        }
        assert!(matches!(get("ripples"), State::Ready(_)));
        note_time("ripples", 3.0);
        assert!(matches!(get("ripples"), State::Off { why, .. } if why.contains("Too slow")));
        // Loading the folder again doesn't bring the same version back.
        replace_all(vec![EffectFile::read(RIPPLES).unwrap()]);
        assert_eq!(switched_off().len(), 1);
        try_again("ripples");
        note_time("ripples", 3.0);
        assert!(matches!(get("ripples"), State::Ready(_)));
        // A new version starts afresh.
        switch_off("ripples", "x");
        replace_all(vec![EffectFile::read(&RIPPLES.replace("\"version\": 1", "\"version\": 2")).unwrap()]);
        assert!(ready("ripples").is_some());
    }

    #[test]
    fn one_slow_moment_is_forgiven() {
        let _t = test_turn();
        load();
        for ms in [3.0, 0.5, 3.0] {
            for _ in 0..if ms > 1.0 { SLOW_IN_A_ROW - 1 } else { 1 } {
                note_time("ripples", ms);
            }
        }
        assert!(matches!(get("ripples"), State::Ready(_)));
        note_time("nobody", 99.0);
        assert!(matches!(get("nobody"), State::Missing));
    }
}
