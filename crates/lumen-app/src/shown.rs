//! What the player on the parts page (`listen`) plays and would light, for the
//! window and the lights' engine.

use lumen_core::tracklock::{onsets, RATE};
use lumen_core::Section;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// What the window and the lights' engine see of it.
#[derive(Default)]
pub struct Shown {
    pub(crate) now: Mutex<Now>,
    /// The real lights do as the preview does.
    pub follow: AtomicBool,
    /// It plays where Kickline itself listens.
    pub heard_by_kickline: AtomicBool,
    /// The same, and only that: what is heard can be compared with what is played.
    pub comparable: AtomicBool,
    /// A set began, and this played on its speakers: stop.
    pub stop: AtomicBool,
    pub(crate) master: AtomicU32,
}

#[derive(Clone, Default)]
pub struct Now {
    /// Where in the track (seconds by its beat grid).
    pub place_s: f64,
    pub playing: bool,
    pub section: Option<Section>,
    pub lights: Vec<Vec<[u8; 3]>>,
    pub dmx: BTreeMap<(usize, u16), [u8; lumen_fixtures::UNIVERSE_SIZE]>,
    /// When the lights were worked out.
    pub at: Option<Instant>,
    pub problem: Option<String>,
    /// How loud it was lately (`tracklock::RATE` a second), up to when.
    pub level: Option<(Vec<f32>, Instant)>,
    /// How long one picture of the lights takes (ms).
    pub ms: f32,
}

impl Shown {
    pub fn now(&self) -> Now {
        self.now.lock().map(|n| n.clone()).unwrap_or_default()
    }

    pub fn playing(&self) -> bool {
        self.now.lock().is_ok_and(|n| n.playing)
    }

    pub fn level(&self) -> Option<(Vec<f32>, Instant)> {
        self.now.lock().ok()?.level.clone()
    }

    /// What the lights get while they follow it: nothing when the preview has stopped coming.
    pub fn for_the_lights(&self, now: Instant) -> Option<Now> {
        self.follow.load(Ordering::Relaxed).then(|| self.now()).filter(|n| n.at.is_some_and(|t| now.saturating_duration_since(t) < Duration::from_secs(1)) || !n.playing && n.at.is_some())
    }

    #[cfg(test)]
    pub fn set_for_test(&self, playing: bool, level: Option<(Vec<f32>, Instant)>) {
        let mut n = self.now.lock().unwrap();
        (n.playing, n.level) = (playing, level);
    }

    #[cfg(test)]
    pub fn lights_for_test(&self, now: Now) {
        *self.now.lock().unwrap() = now;
    }
}

/// `alike` at least this much: only the player is heard.
pub const SAME: f32 = 0.93;

/// Whether two levels over time (`tracklock::RATE` a second, each up to a
/// moment) are the same sound, one heard a little after the other: 1 it is, 0
/// nothing alike. None while there is too little to tell by.
pub fn alike(heard: &(Vec<f32>, Instant), played: &(Vec<f32>, Instant)) -> Option<f32> {
    const OVER: usize = (3.0 * RATE) as usize;
    const LATE: i64 = (0.4 * RATE) as i64;
    let (h, p) = (onsets(&heard.0), onsets(&played.0));
    let apart = if heard.1 > played.1 { (heard.1 - played.1).as_secs_f32() } else { -(played.1 - heard.1).as_secs_f32() };
    let apart = (apart * RATE).round() as i64;
    if h.len() < OVER || p.len() < OVER + 2 * LATE as usize {
        return None;
    }
    let h = &h[h.len() - OVER..];
    let around = |v: &[f32]| {
        let m = v.iter().sum::<f32>() / v.len() as f32;
        v.iter().map(|x| x - m).collect::<Vec<f32>>()
    };
    let size = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    let h = around(h);
    // (Nothing moves in either: nothing to go by.)
    if size(&h) < 1e-3 {
        return None;
    }
    let mut best = None;
    for late in -LATE..=LATE {
        // How far back in what was played the end of what was heard lies.
        let back = late - apart;
        let Some(end) = (p.len() as i64).checked_sub(back).filter(|e| *e <= p.len() as i64 && *e >= OVER as i64) else { continue };
        let q = around(&p[end as usize - OVER..end as usize]);
        let s = size(&q);
        if s > 1e-3 {
            let c = h.iter().zip(&q).map(|(a, b)| a * b).sum::<f32>() / (size(&h) * s);
            best = Some(best.map_or(c, |b: f32| b.max(c)));
        }
    }
    best
}
