//! What was heard lately: how loud it was, its bass, and a picture of its
//! sound, for telling which track plays and where in it.

use lumen_audio::soundprint::Listening;
use lumen_core::{tracklock, AudioBand};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Seconds of loudness kept.
const KEPT_S: f32 = 20.0;
/// Seconds of it a track can be looked for with.
const ENOUGH_S: f32 = 12.0;
/// Seconds of it that show whether it is what the player plays.
const LATELY_S: f32 = 6.0;
/// The most pictures of the sound made up for after a freeze: as many as are
/// looked at (half a minute).
const MOST_CAUGHT_UP: usize = 30 * lumen_audio::soundprint::RATE as usize;

#[derive(Default)]
pub(super) struct Lately {
    /// Loudness at `tracklock::RATE`, and the bass alongside (sub + bass bands), slot for slot.
    level: VecDeque<f32>,
    bass: VecDeque<f32>,
    filling: Slot,
    /// When the newest was heard.
    at: Option<Instant>,
    /// Slots ever filled.
    pub total: usize,
    /// The sound as rows of a sound print.
    pub sound: Listening,
    /// Seconds since the newest of those rows.
    sound_age: f64,
}

/// The slot that is still filling.
#[derive(Default)]
struct Slot {
    s: f64,
    level: f32,
    bass: f32,
    ticks: u32,
}

impl Lately {
    /// Keep the loudness of this tick.
    pub fn loudness(&mut self, raw: &[f32; 6], dt: f64, now: Instant) {
        let level = raw[AudioBand::Level.index()];
        let bass = raw[AudioBand::Sub.index()] + raw[AudioBand::Bass.index()];
        let step = 1.0 / tracklock::RATE as f64;
        let f = &mut self.filling;
        // (Asleep for an hour, it need not be made up for.)
        f.s += dt.min(30.0);
        f.level += level;
        f.bass += bass;
        f.ticks += 1;
        while f.s >= step {
            // No tick landed in this slot (ticks are 44 a second, slots 50):
            // repeat the last, since a silent slot reads as a fake kick.
            let (l, b) = if f.ticks > 0 {
                (f.level / f.ticks as f32, f.bass / f.ticks as f32)
            } else {
                (self.level.back().copied().unwrap_or(level), self.bass.back().copied().unwrap_or(bass))
            };
            self.level.push_back(l);
            self.bass.push_back(b);
            self.total += 1;
            *f = Slot { s: f.s - step, ..Default::default() };
        }
        let keep = (KEPT_S * tracklock::RATE) as usize;
        for v in [&mut self.level, &mut self.bass] {
            v.drain(..v.len().saturating_sub(keep));
        }
        self.at = Some(now);
    }

    /// Keep the sound itself for recognising the track by it: a picture of
    /// the spectrum at the sound print's pace. `since`: the sound from so many
    /// seconds back, and its rate. Called once the tick's output has gone, and
    /// worked out without holding up the audio thread, so a kick reaches the
    /// lights no later for it (measured: half a millisecond later when this
    /// was done before sending).
    pub fn sound(&mut self, dt: f64, since: impl FnOnce(f32) -> Option<(Vec<f32>, f32)>) {
        let every = 1.0 / lumen_audio::soundprint::RATE as f64;
        self.sound_age += dt;
        if self.sound_age < every {
            return;
        }
        // One picture as a rule. After a freeze, all those of the time that
        // went by: the place in the track is counted in them.
        let due = (self.sound_age / every) as usize;
        self.sound_age -= due as f64 * every;
        let due = due.min(MOST_CAUGHT_UP);
        let Some((samples, fs)) = since(((due - 1) as f64 * every) as f32) else { return };
        let one = lumen_audio::SPECTRUM_WINDOW;
        let mut last = (usize::MAX, [0; lumen_audio::SPECTRUM_BANDS]);
        for k in (0..due).rev() {
            // (Longer ago than is kept: the oldest there is stands in.)
            let end = samples.len().saturating_sub((k as f64 * every * fs as f64) as usize).max(one);
            if end != last.0 {
                last = (end, lumen_audio::spectrum::spectrum_of(&samples[end - one..end], fs));
            }
            self.sound.push(&last.1);
        }
    }

    /// As the matcher wants it (None until there's enough). `tempo`: the
    /// clock's; `tracker`: the beat tracker's, and whether it hears a clear beat.
    pub fn for_the_matcher(&self, tempo: f64, tracker: (f64, bool)) -> Option<crate::rekordbox::Heard> {
        if self.level.len() < (ENOUGH_S * tracklock::RATE) as usize {
            return None;
        }
        let [level, bass] = [&self.level, &self.bass].map(|v| v.iter().copied().collect::<Vec<f32>>());
        // (The newest slot is still filling: what is handed over ends where the last full one did.)
        let filling = self.filling.s.clamp(0.0, 0.1);
        Some(crate::rekordbox::Heard {
            curve: tracklock::onsets(&level),
            bass: tracklock::onsets(&bass),
            level_env: level,
            bass_env: bass,
            at: self.at?.checked_sub(Duration::from_secs_f64(filling))?,
            tempo,
            tracker_tempo: tracker.0,
            beat_clear: tracker.1,
            sound: self.sound.clone(),
            sound_age_s: (self.sound_age - filling) as f32,
            mixed: false,
        })
    }

    /// How loud it was lately, `tracklock::RATE` a second, and up to when.
    pub fn level_lately(&self) -> Option<(Vec<f32>, Instant)> {
        let n = self.level.len().min((LATELY_S * tracklock::RATE) as usize);
        Some((self.level.iter().skip(self.level.len() - n).copied().collect(), self.at?))
    }

    #[cfg(test)]
    pub fn levels_for_test(&self) -> Vec<f32> {
        self.level.iter().copied().collect()
    }
}
