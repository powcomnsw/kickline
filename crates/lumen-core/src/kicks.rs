//! Kicks in a drop that the ear misses. In loud hardstyle the bass is as loud
//! as the kick on it, and few of the kicks stand out: 4 of 60 beats in one of
//! the DJ's drops, while the face's eyes and brows move on the kick. In the drop of
//! a track that is known, with its beat, every beat with a full low end under
//! it has a kick, so the beat stands in for those not heard.

use crate::audio::{AudioBand, AudioBands};

/// A kick heard so near a beat, in beats, is that beat's.
const NEAR: f64 = 0.35;
/// The low end is full from here, and what is left of it a beat after its last peak.
const FULL: f32 = 0.5;
const LEFT: f32 = 0.6;
/// Seconds in which a kick stood in for fades.
const FADE_S: f64 = 0.12;

#[derive(Clone, Copy, Debug)]
pub struct Kicks {
    beat: f64,
    /// The last kick heard, and the last stood in for (in beats).
    heard: f64,
    stood_in: f64,
    /// Kicks heard so far, and how many more were given on.
    count: u64,
    more: i64,
    low: f32,
}

impl Default for Kicks {
    fn default() -> Self {
        Kicks { beat: 0.0, heard: f64::MIN, stood_in: f64::MIN, count: 0, more: 0, low: 0.0 }
    }
}

impl Kicks {
    /// `on`: a drop of a known track, its beat sure.
    pub fn step(&mut self, a: &mut AudioBands, beat: f64, bpm: f64, on: bool) {
        let went = beat - self.beat;
        if !(0.0..1.0).contains(&went) {
            // Another clock: nothing before it counts.
            (self.heard, self.stood_in, self.low) = (f64::MIN, f64::MIN, 0.0);
        }
        self.low = a.get(AudioBand::Bass).max(a.get(AudioBand::Sub)).max(self.low * LEFT.powf(went.clamp(0.0, 1.0) as f32));
        if a.hits[0] > self.count {
            if beat - self.stood_in < NEAR {
                self.more -= (a.hits[0] - self.count) as i64; // it had one already
            } else {
                self.heard = beat;
            }
        }
        self.count = a.hits[0];
        let new_beat = (0.0..1.0).contains(&went) && beat.floor() > self.beat.floor();
        if on && new_beat && self.low >= FULL && beat - self.heard > NEAR {
            self.more += 1;
            self.stood_in = beat.floor();
        }
        self.beat = beat;
        let since = beat - self.stood_in;
        if since < 1.0 {
            a.set(AudioBand::Kick, a.get(AudioBand::Kick).max((-since * 60.0 / bpm.max(1.0) / FADE_S).exp() as f32));
        }
        a.hits[0] = self.count.saturating_add_signed(self.more);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 32 beats at 150: the bass this full, and a kick heard on the beats that `heard` says, this far after each.
    fn play(on: bool, bass: f32, late: f64, heard: impl Fn(u32) -> bool) -> (u64, usize) {
        let (mut k, mut own, mut last) = (Kicks::default(), 0u64, 0u64);
        let (mut bright, mut most) = (0, 0.0f32);
        for i in 1..32 * 18 {
            let beat = i as f64 / 18.0;
            let n = (beat - late).floor();
            if n >= 1.0 && n > ((i - 1) as f64 / 18.0 - late).floor() && heard(n as u32) {
                own += 1;
            }
            let mut a = AudioBands::default();
            a.set(AudioBand::Bass, bass);
            a.hits[0] = own;
            k.step(&mut a, beat, 150.0, on);
            assert!(a.hits[0] >= last, "the count never goes back");
            last = a.hits[0];
            if beat.floor() > ((i - 1) as f64 / 18.0).floor() {
                bright += (most > 0.5) as usize;
                most = 0.0;
            }
            most = most.max(a.get(AudioBand::Kick));
        }
        (last, bright)
    }

    /// Her Voice, 27 December: 4 of 60 beats had a kick, and the eyes stood still.
    #[test]
    fn in_a_known_drop_every_beat_has_its_kick() {
        assert_eq!(play(true, 0.9, 0.1, |_| false), (31, 30));
        // Those heard as well are not counted twice, a little after the beat or before it.
        assert_eq!(play(true, 0.9, 0.1, |n| n % 3 == 0).0, 31);
        assert_eq!(play(true, 0.9, 0.1, |_| true).0, 31);
        assert!((31..=32).contains(&play(true, 0.9, -0.1, |_| true).0));
    }

    #[test]
    fn elsewhere_and_with_no_bass_only_what_is_heard_counts() {
        assert_eq!(play(false, 0.9, 0.1, |_| false), (0, 0));
        assert_eq!(play(true, 0.2, 0.1, |_| false), (0, 0));
        assert_eq!(play(false, 0.9, 0.1, |n| n % 2 == 0).0, 15);
    }

    /// An extra kick between two beats is a kick of its own.
    #[test]
    fn a_kick_between_the_beats_is_kept() {
        assert_eq!(play(true, 0.9, 0.5, |n| n % 4 == 0).0, 31 + 7);
    }
}
