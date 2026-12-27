//! Notices when the DJ turns the bass down, and when it slams back in.
//!
//! Mixxx's add-on says where its knobs are. rekordbox doesn't, but Kickline
//! knows how full the low end of a recognised track is at every beat: when
//! that is due and isn't heard, while the rest of the sound plays on, it was
//! the DJ. Over two and a half hours of recorded sets, away from the mixes,
//! the low end heard stayed within 0.67 of what was due 99.5% of the time.
//! What did look like a cut was the end of a track: nearly every automatic
//! mix takes the bass out over its last bars (33 mixes in 395 minutes).

use std::collections::VecDeque;

/// What is heard now, and what is known of it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Heard {
    /// The low end and everything above it, in any unit (not levelled out).
    pub low: f64,
    pub rest: f64,
    /// Which track it is and how full its low end is there (0 to 1), when
    /// both are known.
    pub due: Option<(u64, f32)>,
    /// The track is about to end: what goes then is the mix's doing.
    pub ending: bool,
    /// How far up the bass is by the mixer's own word (1: all of it).
    pub knob: Option<f32>,
}

/// How long the sound is looked at: about a beat.
pub const LOOK_S: f64 = 0.4;
/// A track's low end is full enough there to be missed.
const LOUD: f32 = 0.6;
/// The share of the bass due that is still all of it, and that is none: by
/// ear (it wobbles down to 0.67 by itself), and by the knob.
const BY_EAR: (f32, f32) = (0.55, 0.2);
const BY_KNOB: (f32, f32) = (0.8, 0.25);
/// By ear it has to be at least this far out for so long before anything is
/// done: tracks have beats with less bass that their waveform doesn't show.
const SURE: f32 = 0.5;
const SURE_S: f64 = 0.12;
/// How long a cut is taken to go on through a quiet part of the track.
const HOLD_S: f64 = 16.0;
/// What is usual is learnt from this much loud music, and needs at least so much.
const LEARN_S: f64 = 20.0;
const LEARN_LEAST_S: f64 = 5.0;
/// The rest of the sound has to go on at this much of its usual: else it is
/// the whole track that is faded or stopped.
const REST: f64 = 0.5;
/// A knob is turned down in this time; a mix takes the bass out over bars.
const QUICK_S: f64 = 1.2;
/// It is back when a kick this strong, of the usual, is heard.
const BACK: f64 = 0.5;
/// Out for this long, it is how the DJ wants the track to sound.
const GIVE_UP_S: f64 = 60.0;
/// It was out far enough for its return to be a hit.
const HIT_FROM: f32 = 0.6;
/// A track is about to end for this long.
pub const ENDING_S: f64 = 16.0;
/// How fast the lights follow it down.
const DOWN_S: f64 = 0.12;

#[derive(Clone, Copy, Debug)]
struct Usual {
    /// The low end heard for each part of it due, its peak in a beat, and the rest.
    ratio: f64,
    peak: f64,
    rest: f64,
}

#[derive(Clone, Debug, Default)]
pub struct BassCut {
    t: f64,
    /// The last `LOOK_S`: time, low, rest.
    recent: VecDeque<(f64, f64, f64)>,
    /// One reading every `LOOK_S` of loud music.
    learnt: VecDeque<Usual>,
    next_learn: f64,
    usual: Option<Usual>,
    track: Option<u64>,
    missing_for: f64,
    loud_for: f64,
    /// Seconds of loud music since the bass was last nearly all there.
    short_for: f64,
    just_loud: bool,
    rest_share: f64,
    held_for: f64,
    out_for: f64,
    out: f32,
    /// The furthest out it has been since it was last all there.
    deepest: f32,
    /// The knob was left down so long that the lights have gone on without it.
    /// (By ear, what is heard then is the usual from there on.)
    given_up: bool,
}

fn middle(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// How far out a share of the bass is: 0 all there, 1 gone.
fn out_at(share: f32, (all, none): (f32, f32)) -> f32 {
    ((all - share) / (all - none)).clamp(0.0, 1.0)
}

impl BassCut {
    /// How far out the bass is (0: all there, 1: gone).
    pub fn out(&self) -> f32 {
        self.out
    }

    /// It knows what is usual: a cut would be noticed.
    pub fn knows(&self) -> bool {
        self.usual.is_some()
    }

    /// For looking at recordings: the seconds since the bass was last nearly
    /// all there, and the rest of the sound against its usual.
    pub fn how(&self) -> (f64, f64) {
        (self.short_for, self.rest_share)
    }

    /// One tick. True at the moment it slams back in.
    pub fn tick(&mut self, dt: f64, h: Heard) -> bool {
        let dt = dt.clamp(0.0, 0.5);
        self.t += dt;
        self.recent.push_back((self.t, h.low, h.rest));
        while self.recent.front().is_some_and(|r| r.0 < self.t - LOOK_S) {
            self.recent.pop_front();
        }
        let n = self.recent.len() as f64;
        let low = self.recent.iter().map(|r| r.1).sum::<f64>() / n;
        let rest = self.recent.iter().map(|r| r.2).sum::<f64>() / n;
        let peak = self.recent.iter().map(|r| r.1).fold(0.0, f64::max);

        let track = h.due.map(|d| d.0);
        if track.is_some() && track != self.track {
            // (Another track: what was usual isn't any more. A cut goes on until the new one's bass is heard.)
            self.track = track;
            self.learnt.clear();
            self.missing_for = 0.0;
            if self.out == 0.0 {
                self.usual = None;
            }
        }
        let due = h.due.map(|d| d.1).filter(|f| *f > LOUD);
        // (Loud for as long as is looked at: else it is held against the quiet part before it.)
        self.loud_for = if due.is_some() { self.loud_for + dt } else { 0.0 };
        let due = due.filter(|_| self.loud_for > LOOK_S + dt);

        let (target, back) = match h.knob {
            Some(k) => (out_at(k, BY_KNOB), out_at(k, BY_KNOB) == 0.0),
            None => self.by_ear(dt, h, low, rest, due),
        };
        if self.given_up {
            self.given_up = !back;
            if !back {
                return false;
            }
        }
        if target > 0.0 && self.out_for > GIVE_UP_S {
            (self.given_up, self.out, self.deepest, self.out_for) = (h.knob.is_some(), 0.0, 0.0, 0.0);
            self.learnt.clear();
            self.usual = None;
            return false;
        }
        if back {
            // (Slammed in over a quiet part of the track there is nothing to hit with.)
            let hit = self.deepest >= HIT_FROM && h.due.is_none_or(|d| d.1 > LOUD);
            (self.out, self.deepest, self.out_for) = (0.0, 0.0, 0.0);
            return hit;
        }
        self.out += (target - self.out) * (1.0 - (-dt / DOWN_S).exp()) as f32;
        if self.out < 0.01 && target == 0.0 {
            self.out = 0.0;
        }
        self.deepest = self.deepest.max(self.out);
        self.out_for = if self.out > 0.0 { self.out_for + dt } else { 0.0 };

        if self.t >= self.next_learn && self.out == 0.0 && self.missing_for == 0.0 {
            if let Some(d) = due {
                self.next_learn = self.t + LOOK_S;
                self.learnt.push_back(Usual { ratio: low / d as f64, peak, rest });
                while self.learnt.len() as f64 * LOOK_S > LEARN_S {
                    self.learnt.pop_front();
                }
                if self.learnt.len() as f64 * LOOK_S >= LEARN_LEAST_S {
                    let of = |f: fn(&Usual) -> f64| middle(self.learnt.iter().map(f).collect());
                    self.usual = Some(Usual { ratio: of(|u| u.ratio), peak: of(|u| u.peak), rest: of(|u| u.rest) });
                }
            }
        }
        false
    }

    /// How far out it sounds, and whether it has just come back.
    fn by_ear(&mut self, dt: f64, h: Heard, low: f64, rest: f64, due: Option<f32>) -> (f32, bool) {
        let Some(u) = self.usual.filter(|u| u.ratio > 1e-9) else {
            self.missing_for = 0.0;
            return (0.0, self.out > 0.0);
        };
        if self.out > 0.0 && h.low >= u.peak * BACK {
            self.missing_for = 0.0;
            return (0.0, true);
        }
        // Between two loud parts of the track there is no telling: as it was.
        let Some(due) = due else {
            self.held_for += dt;
            self.just_loud = true;
            return (if self.out > 0.0 && self.held_for < HOLD_S { self.deepest } else { 0.0 }, false);
        };
        self.held_for = 0.0;
        if rest < u.rest * REST {
            self.missing_for = 0.0;
            // (The track is faded or stopped: no cut, and no hit when it goes on.)
            self.deepest = 0.0;
            return (0.0, false);
        }
        let share = low / due as f64 / u.ratio;
        self.short_for = if share > 0.8 || self.just_loud { 0.0 } else { self.short_for + dt };
        self.just_loud = false;
        self.rest_share = rest / u.rest;
        let out = out_at(share as f32, BY_EAR);
        let new = !h.ending && self.short_for < QUICK_S;
        self.missing_for = if out >= SURE && (self.missing_for > 0.0 || new) { self.missing_for + dt } else { 0.0 };
        (if self.out > 0.0 || self.missing_for >= SURE_S { out } else { 0.0 }, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 1.0 / 44.0;

    struct Set {
        b: BassCut,
        t: f64,
        /// The mixer: bass, everything, and whether Mixxx says where the knob is.
        bass: f64,
        volume: f64,
        says: bool,
        due: f32,
        track: u64,
        ending: bool,
    }

    impl Set {
        fn new(says: bool) -> Self {
            Set { b: BassCut::default(), t: 0.0, bass: 1.0, volume: 1.0, says, due: 1.0, track: 1, ending: false }
        }

        /// Plays on at 150 BPM. Returns the hits and the furthest out it was.
        fn play(&mut self, s: f64) -> (Vec<f64>, f32) {
            let (mut hits, mut most) = (Vec::new(), 0.0f32);
            let from = self.t;
            while self.t < from + s {
                self.t += DT;
                let beat = (self.t / 0.4).fract();
                let low = self.due as f64 * (0.3 + 0.7 * (-beat * 4.0).exp()) * (1.0 + 0.1 * (self.t * 3.0).sin());
                let h = Heard { low: 0.05 * low * self.bass * self.volume, rest: 0.03 * self.volume, due: Some((self.track, self.due)), ending: self.ending, knob: self.says.then_some(self.bass as f32) };
                if self.b.tick(DT, h) {
                    hits.push(self.t - from);
                }
                most = most.max(self.b.out());
            }
            (hits, most)
        }
    }

    #[test]
    fn a_cut_takes_the_lights_down_and_the_slam_back_is_a_hit() {
        for says in [false, true] {
            let mut s = Set::new(says);
            assert_eq!(s.play(20.0), (vec![], 0.0), "nothing touched");
            s.bass = 0.0;
            assert!(s.play(0.8).1 > 0.8, "down within two beats");
            let (hits, _) = s.play(12.0);
            assert!(hits.is_empty() && s.b.out() > 0.95, "low for as long as it is out");
            s.bass = 1.0;
            let (hits, _) = s.play(1.0);
            assert!(hits.len() == 1 && hits[0] < 0.45, "one hit, within a beat: {hits:?}");
            assert_eq!(s.play(10.0), (vec![], 0.0), "and back to the look");
        }
    }

    /// The lights follow the knob: half way out is half way down, and a
    /// little less bass is only how the DJ likes the track.
    #[test]
    fn they_follow_the_knob() {
        let mut s = Set::new(true);
        s.bass = 0.85;
        assert_eq!(s.play(5.0).1, 0.0);
        s.bass = 0.5;
        s.play(2.0);
        assert!((0.4..0.7).contains(&s.b.out()), "{}", s.b.out());
        s.bass = 1.0;
        assert!(s.play(2.0).0.is_empty(), "it was never out: no hit");
    }

    /// A break of the track's own, the track faded out, and the sound stopped are none of them a cut.
    #[test]
    fn only_the_djs_own_doing_counts() {
        let mut s = Set::new(false);
        s.play(20.0);
        s.due = 0.1;
        assert_eq!(s.play(20.0), (vec![], 0.0), "the track's own break");
        s.due = 1.0;
        assert_eq!(s.play(10.0), (vec![], 0.0), "and its own drop");
        for volume in [0.6, 0.3, 0.1, 0.0] {
            s.volume = volume;
            assert!(s.play(0.6).1 < 0.75, "at {volume}");
        }
        assert!(s.play(5.0).0.is_empty() && s.b.out() < 0.05, "stopped: {}", s.b.out());
        s.volume = 1.0;
        assert!(s.play(5.0).0.is_empty());
    }

    /// Taken out before a break and slammed in on the drop after it.
    #[test]
    fn a_cut_lasts_through_a_quiet_part() {
        let mut s = Set::new(false);
        s.play(20.0);
        s.bass = 0.0;
        s.play(3.0);
        s.due = 0.1;
        assert!(s.play(8.0).0.is_empty() && s.b.out() > 0.9);
        (s.bass, s.due) = (1.0, 1.0);
        assert_eq!(s.play(2.0).0.len(), 1);
    }

    /// An automatic mix takes the bass out of the track that ends, over a few seconds: the lights stay up.
    #[test]
    fn the_end_of_a_track_is_no_cut() {
        let mut s = Set::new(false);
        s.play(20.0);
        for k in 0..40 {
            s.bass = 1.0 - k as f64 / 40.0;
            assert_eq!(s.play(0.1).1, 0.0, "slowly out");
        }
        s.bass = 1.0;
        s.play(10.0);
        (s.bass, s.ending) = (0.0, true);
        assert_eq!(s.play(5.0).1, 0.0, "in its last bars");
    }

    /// Left out for good (a thin master, a track played without its bass),
    /// the lights don't stay down for the night.
    #[test]
    fn it_gives_up_after_a_minute() {
        for says in [false, true] {
            let mut s = Set::new(says);
            s.play(20.0);
            s.bass = 0.0;
            s.play(50.0);
            assert!(s.b.out() > 0.9);
            s.play(15.0);
            assert_eq!(s.b.out(), 0.0);
            assert_eq!(s.play(30.0).1, 0.0, "says {says}");
            // And is there for the next one.
            s.bass = 1.0;
            s.play(20.0);
            s.bass = 0.0;
            assert!(s.play(2.0).1 > 0.9, "says {says}");
        }
    }
}
