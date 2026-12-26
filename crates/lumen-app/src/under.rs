//! While a track plays, the next one: looked for in what is left of the
//! sound once the held track is taken out of it (`lumen_audio::blend`),
//! followed there, and handed over to when it has the bass.
//!
//! After a handover the track before is still heard for a while, so it is
//! still taken out: the new track is followed by what is left when the whole
//! sound no longer looks enough like it.

use crate::library::{likeliest, Finder, Library, FEWEST_TRACKS};
use crate::rekordbox::Heard;
use lumen_audio::blend::{self, Left, Picture, Rough};
use lumen_audio::soundprint::{Found, How, Recognised, RATE};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// Pictures between two looks: a second.
const EVERY: u64 = RATE as u64;
/// Pictures a look takes the held track out of: the longest window there is, 10 s.
const ROWS: usize = (blend::WINDOWS_S[1] * RATE) as usize;
/// Pictures a track is still taken out for once it can't be made out any
/// more: twelve seconds, longer than the crossfades in the recorded sets.
const AFTER: u64 = 12 * RATE as u64;
/// Tracks that get the closer looks: all three ways of the rough search,
/// then the full pictures near where that found them. (The right track was
/// among the first five of 21 by the one way whenever it was by all three,
/// but for one time in ten.)
const CLOSER: usize = 24;
const CLOSEST: usize = 8;
/// Looks running the sound must belong to what isn't the held track for the
/// lights to leave that, while it can still be made out.
const OVER_FOR: u32 = 2;
/// Pictures before a track may come in again under the one it was left for: a
/// minute. It plays on under that one for as long as the mix takes, and the
/// lights went back to it and over again in three mixes of thirteen. (When
/// the DJ does go back, the one held goes, and then the whole library is searched as ever.)
const BACK_AFTER: u64 = 60 * RATE as u64;
/// Pictures back to a look that bears out where a track is found now: ten
/// seconds. (Its level goes up and down under the one playing: Mozart was
/// third at one look, far ahead at the next.)
const IN_LINE_FOR: u64 = 10 * RATE as u64;
/// The held track is not taken out at all when this much of the sound is
/// left, though the whole of it fits that track as well as `WHOLE_SOUND`: its
/// level is wrong. (Mozart's was learned while it was still faded down, at -32 dB: it
/// plays at -11. Nothing could be found under it from then on, nor under the
/// next one: three mixes running showed no next track in the set of 26 December.)
const NOTHING_OUT: f32 = 0.6;
const WHOLE_SOUND: f32 = 0.8;

/// How far into its file a track coming in can be: as long as something has
/// been heard with the held track, and this much more (a quiet start is
/// missed: Part of Me's first ten seconds are), but no further than that.
const QUIET_START_S: f32 = 12.0;
const OPENING_S: f32 = 60.0;
/// The lead over every other track's opening, on average over the looks that
/// have it in step, that names the next track, however many places in its
/// own opening fit as well: hardstyle repeats itself there. (Part of Me had
/// 0.66 and no other over 0.35, and wasn't named, for another place in it had
/// 0.65. Wrong ones in fourteen recorded mixes had 0.16 at most.)
const CLEAR_LEAD: f32 = 0.19;
/// Looks that have it in step. (By two, Scrap Attack was named for 24 s in the
/// middle of RAGE: what was left fitted its opening best, now here, now there.)
const CLEAR_LOOKS: usize = 3;
/// How long ago those looks can be.
const CLEAR_WITHIN: u64 = 4 * RATE as u64;

/// Looks running the next track may be missing where it leads before it is forgotten.
const MISSES: u32 = 4;

/// The likeliest opening at a look: at which picture, whose, where, and its lead over every other track's.
type Opening = (u64, String, Found, f32);

/// The track being taken out of the sound.
#[derive(Clone, Debug)]
struct Out {
    id: String,
    /// Its place at a picture, its speed, and the first picture and place it was measured at.
    at: Found,
    mark: u64,
    first: (u64, f32),
    /// Its level (dB against its file) when it last played alone.
    alone: Option<f32>,
    /// The loudest it was made out at, whatever else played: it is being faded when well under this.
    up: f32,
    /// The newest picture it was the held track at, by the ordinary way of following.
    held_at: u64,
}

impl Out {
    fn new(r: &Recognised) -> Out {
        Out { id: r.id.clone(), at: r.found, mark: r.mark, first: (r.mark, r.found.end_s), alone: None, up: f32::NEG_INFINITY, held_at: r.mark }
    }

    /// Where it is at picture `mark`.
    fn by(&self, mark: u64) -> Found {
        Found { end_s: self.at.end_s + (mark as f32 - self.mark as f32) / RATE * self.at.speed, ..self.at }
    }
}

/// What is known of the track coming in, and of the one going out.
#[derive(Debug, Default)]
pub(crate) struct Under {
    out: Option<Out>,
    /// The track going out was handed over from at this picture, or has last been needed to follow the new one.
    handed: Option<u64>,
    /// The tracks looked at closely in the newest looks, each at its likeliest place.
    lately: VecDeque<Looked>,
    /// The likeliest track by each window at the newest looks, and its lead over every other one.
    likeliest: VecDeque<(u64, Vec<(String, Found, f32)>)>,
    /// The track whose opening fitted best at the newest looks, by each window, and its lead over every other one's.
    openings: VecDeque<Opening>,
    /// The newest look at which nothing but the held track was heard.
    alone_at: Option<u64>,
    /// The next track, known from two looks that agree, and looks it was missing at since.
    next: Option<Recognised>,
    missed: u32,
    looked_at: u64,
    /// More than the held track was heard at the last look.
    busy: bool,
    /// The track handed over from last, and when: it isn't the next one again so soon (`BACK_AFTER`).
    left_behind: Option<(String, u64)>,
    /// Looks running at which the sound belonged to what isn't the held track.
    over: u32,
    /// Looks running at which the held track was down from its own level, with the next one known.
    fading: u32,
}

impl Under {
    pub fn next(&self) -> Option<&Recognised> {
        self.next.as_ref()
    }

    /// Whether another track may be coming in: then a look a second is worth it.
    pub fn busy(&self) -> bool {
        self.busy
    }

    /// Whether `id` was left for the held track only a moment ago.
    fn left_just_now(&self, id: &str, mark: u64) -> bool {
        self.left_behind.as_ref().is_some_and(|(i, at)| i == id && mark < at + BACK_AFTER)
    }

    #[cfg(test)]
    pub(crate) fn name_next(&mut self, r: Recognised) {
        self.next = Some(r);
    }

    /// The level the track being taken out was learned to play at.
    #[cfg(test)]
    pub(crate) fn level_alone(&mut self) -> Option<&mut f32> {
        self.out.as_mut()?.alone.as_mut()
    }

    /// Take `r` as the track being taken out, or say where that is by picture `mark`.
    #[cfg(test)]
    pub(crate) fn taken_out(&mut self, r: Option<&Recognised>, mark: u64) -> Option<Found> {
        if let Some(r) = r {
            self.out = Some(Out::new(r));
        }
        self.out.as_ref().map(|o| o.by(mark))
    }

    fn forget_next(&mut self) {
        self.next = None;
        self.missed = 0;
        self.fading = 0;
        self.lately.clear();
        self.likeliest.clear();
        self.openings.clear();
    }
}

/// The speeds a track of `bpm` is looked for at while one sounds at `tempo`:
/// its own, and the one that puts it at that tempo. (In 46 changes of the
/// recorded sets every track played at its own; a blend by the book has them
/// matched. Four seconds are found as well a hundredth of speed off.) With
/// either tempo not known, every other hundredth.
fn speeds(tempo: f64, bpm: f32) -> Vec<f32> {
    if tempo <= 20.0 || bpm <= 20.0 {
        return lumen_audio::soundprint::speeds().into_iter().step_by(2).collect();
    }
    let matched = crate::library::speed_for(tempo, bpm);
    let mut v = vec![1.0];
    if (92..=108).contains(&matched) && (matched - 100).abs() > 1 {
        v.push(matched as f32 / 100.0);
    }
    v
}

/// A track looked at closely: at picture `mark` it was likeliest at `found`, and `stood` out of all the others there or not.
#[derive(Clone, Debug)]
struct Looked {
    mark: u64,
    id: String,
    found: Found,
    stood: bool,
}

/// Whether the track `id`, found at `f` at picture `mark`, was already where
/// that leads back to at one of the looks `lately`. One far from its own
/// speed must have stood out there too, at the look before: some place or
/// other of a track of loops is always in line with a look a while ago.
fn in_line(lately: &VecDeque<Looked>, id: &str, f: &Found, mark: u64) -> bool {
    let near = near_its_own_speed(f.speed);
    lately.iter().any(|l| {
        let ago = mark.saturating_sub(l.mark);
        l.id == id && ago > 0 && if near { ago <= IN_LINE_FOR } else { ago <= 2 * EVERY && l.stood } && (f.end_s - l.found.end_s - ago as f32 / RATE * f.speed).abs() <= blend::IN_STEP_S
    })
}

/// How well the whole sound may fit the held track where it leads, at most,
/// for another to have taken over (`Finder::fits_the_whole`).
const FITS_NO_MORE: f32 = 0.78;

/// Whether the lights go over to the next track: `over` looks running the
/// sound belonged to it, `still_there`: the held one can still be made out,
/// `fits`: how well the whole sound fits that.
fn goes_over(over: u32, still_there: bool, fits: f32) -> bool {
    // (Once is a blip while the held track can still be made out.)
    over >= if still_there { OVER_FOR } else { 1 } && fits < FITS_NO_MORE
}

/// A deck beat-matched further than this from the track's own speed is rare,
/// and at some speed any two tracks of four kicks to the bar are alike.
fn near_its_own_speed(speed: f32) -> bool {
    (speed - 1.0).abs() <= 0.045
}

impl Finder {
    /// The fine pictures there are now, of the tracks loaded; the one being
    /// taken out keeps its own, loaded or not.
    pub(crate) fn finer(&mut self, ready: std::collections::HashMap<String, Arc<Picture>>) {
        let out = self.under.out.as_ref().and_then(|o| self.fine.remove_entry(&o.id));
        self.fine = ready;
        self.fine.extend(out);
    }

    /// How well the newest four seconds, all of the sound as it is, fit the
    /// track `id` where it is at picture `mark`.
    fn fits_the_whole(&mut self, h: &Heard, id: &str, at: Found, mark: u64, lib: &Mutex<Library>) -> f32 {
        let around = [at.speed - 0.01, at.speed, at.speed + 0.01];
        let Some(w) = h.sound.shapes(mark, (blend::WINDOWS_S[0] * RATE) as usize) else { return 0.0 };
        self.print(id, lib).and_then(|p| lumen_audio::soundprint::find_fresh(&w, &p.shapes(), &around, Some((at.end_s, blend::IN_STEP_S)))).map_or(0.0, |f| f.score)
    }

    /// Whether the track being taken out can still be heard where it leads.
    fn plays_on(&mut self, h: &Heard, mark: u64, lib: &Mutex<Library>) -> bool {
        let Some(out) = self.under.out.clone() else { return false };
        let Some(file) = self.fine.get(&out.id).cloned().or_else(|| self.picture(&out.id, lib)) else { return false };
        h.sound.pictures(mark, ROWS).and_then(|w| Left::of(&w, &file, out.by(mark), out.alone)).is_some_and(|left| !left.is_drowned())
    }

    /// The held track `was`, if the whole sound no longer looks like it but it
    /// can still be made out there, as loud as when it played alone, and has not lost the bass.
    fn still_there(&mut self, h: &Heard, was: &Recognised, lib: &Mutex<Library>) -> Option<Recognised> {
        let mark = h.sound.total() / EVERY * EVERY;
        let out = self.under.out.clone().filter(|o| o.id == was.id && self.under.handed.is_none() && mark < o.held_at + AFTER)?;
        let alone = out.alone?;
        let file = self.fine.get(&out.id).cloned().or_else(|| self.picture(&out.id, lib))?;
        let left = Left::of(&h.sound.pictures(mark, ROWS)?, &file, out.by(mark), Some(alone))?;
        let over = left.has_taken_over() as u32 * (self.under.over + 1);
        if over >= OVER_FOR || !left.still_there(alone) {
            return None;
        }
        let r = Recognised { found: Found { score: was.found.score, rival: was.found.rival, end_s: left.at.0, speed: out.at.speed }, mark, ..was.clone() };
        self.recogniser.take(r.clone());
        Some(r)
    }

    /// The look at what is under the held track, `was` before this look and
    /// `now` after it. Returns the track to hold instead of `now`, if that changes.
    pub(crate) fn look_under(&mut self, h: &Heard, was: Option<&Recognised>, now: Option<&Recognised>, lib: &Mutex<Library>) -> Option<Recognised> {
        let kept = was.filter(|w| now.is_none_or(|n| n.id != w.id)).and_then(|w| self.still_there(h, w, lib));
        if let (Some(_), Some(n)) = (&kept, now) {
            // (The whole sound fits another track already: that is the next one.)
            if self.under.next.is_none() && !self.under.left_just_now(&n.id, n.mark) {
                self.under.next = Some(Recognised { how: How::Blend, borne_out: 1, ..n.clone() });
                self.under.missed = 0;
            }
        }
        self.look_under_the_held(h, was, kept.as_ref().or(now), lib).or(kept)
    }

    /// The look at what is under the held track. `was` and `now`: the held
    /// track before this look and after it. Returns the track to hold
    /// instead of `now`, if that changes.
    fn look_under_the_held(&mut self, h: &Heard, was: Option<&Recognised>, now: Option<&Recognised>, lib: &Mutex<Library>) -> Option<Recognised> {
        let mark = h.sound.total() / EVERY * EVERY;
        if mark == self.under.looked_at {
            return None;
        }
        self.under.looked_at = mark;
        self.under.busy = false;
        if !lib.lock().is_ok_and(|l| l.on) {
            self.under = Under { looked_at: mark, ..Default::default() };
            return None;
        }
        // (The track before can play on for as long as the mix takes: then it is still to be taken out.)
        if let (Some(at), Some((_, since))) = (self.under.handed, self.under.left_behind.clone()) {
            if now.is_some_and(|n| n.how == How::Blend) && mark >= at + AFTER && mark < since + BACK_AFTER && self.plays_on(h, mark, lib) {
                self.under.handed = Some(mark);
            }
        }
        match now {
            // Just handed over: the track before stays the one taken out, until the new one has done without for a while.
            Some(n) if self.under.handed.is_some_and(|at| mark < at + AFTER) && n.how == How::Blend => return None,
            // (Named a moment ago and not sure yet: wait.)
            Some(n) if !n.sure() => return None,
            Some(n) => {
                self.under.handed = None;
                match self.under.out.as_mut().filter(|o| o.id == n.id && (o.by(n.mark).end_s - n.found.end_s).abs() < 0.5) {
                    Some(o) => o.held_at = mark,
                    None => {
                        // (Another place in the same track: just as loud.)
                        let (alone, up) = self.under.out.as_ref().filter(|o| o.id == n.id).map_or((None, f32::NEG_INFINITY), |o| (o.alone, o.up));
                        self.under.out = Some(Out { held_at: mark, alone, up, ..Out::new(n) });
                        self.under.forget_next();
                    }
                }
            }
            None => {}
        }
        let mut out = self.under.out.clone().filter(|o| mark < o.held_at.max(self.under.handed.unwrap_or(0)) + AFTER)?;
        let file = self.fine.get(&out.id).cloned().or_else(|| self.picture(&out.id, lib))?;
        let heard = h.sound.pictures(mark, ROWS)?;
        let mut left = Left::of(&heard, &file, out.by(mark), out.alone)?;
        let mut share = left.share(2 * RATE as usize);
        // Followed since from where it was first found, it can have slid out of
        // line, and then never comes out clean again: by where it was found lately, too.
        if let Some(lately) = now.filter(|n| share >= blend::SOMETHING && n.id == out.id).map(|n| Out::new(n).by(mark)) {
            if let Some(better) = Left::of(&heard, &file, lately, out.alone).filter(|l| l.share(2 * RATE as usize) < share) {
                share = better.share(2 * RATE as usize);
                out.at = Found { end_s: better.at.0, speed: better.at.1, ..lately };
                (out.mark, out.first) = (mark, (mark, better.at.0));
                left = better;
            }
        }
        // Its level was learned wrong, and holds what is taken out down to that ever after.
        if let Some(n) = now.filter(|n| share >= NOTHING_OUT && n.id == out.id && n.found.score >= WHOLE_SOUND) {
            let again = Out::new(n).by(mark);
            if let Some(better) = Left::of(&heard, &file, again, None).filter(|l| l.share(2 * RATE as usize) < share / 2.0) {
                share = better.share(2 * RATE as usize);
                out.at = Found { end_s: better.at.0, speed: better.at.1, ..again };
                (out.mark, out.first) = (mark, (mark, better.at.0));
                (out.alone, out.up) = (None, f32::NEG_INFINITY);
                left = better;
            }
        }
        self.under.over = left.has_taken_over() as u32 * (self.under.over + 1);
        let still_there = out.alone.is_some_and(|a| left.still_there(a));
        if share < blend::SOMETHING && now.is_some() {
            self.under.alone_at = Some(mark);
            // It plays alone: a good moment to learn its level, its place and its true speed.
            let mut levels = left.level.to_vec();
            levels.sort_by(f32::total_cmp);
            out.alone = Some(levels[levels.len() / 2]);
            out.at.end_s = left.at.0;
            let since = (mark - out.first.0) as f32 / RATE;
            out.at.speed = if since >= 10.0 { (left.at.0 - out.first.1) / since } else { left.at.1 };
            out.mark = mark;
        }
        if let Some(level) = left.level_heard().filter(|_| now.is_some()) {
            // (Some files never come out as clean as that. How loud they play shows all the same.)
            out.alone = out.alone.or(Some(level));
            out.up = out.up.max(level);
        }
        self.under.out = Some(out.clone());
        self.under.busy = share >= blend::SOMETHING || self.under.next.is_some();
        // The new track, no longer made out in the whole sound: is it still in what is left?
        if self.under.handed.is_some() {
            let new = was.filter(|w| now.is_none() && w.how == How::Blend)?;
            let r = self.where_it_leads(&left, new, mark, lib)?;
            self.under.handed = Some(mark);
            self.recogniser.take(r.clone());
            return Some(r);
        }
        // (Lost and found again under something else, a track is named as if it were to come.)
        if self.under.next.as_ref().is_some_and(|next| now.is_some_and(|n| n.id == next.id)) {
            self.under.forget_next();
        }
        if let Some(n) = self.under.next.clone() {
            match self.where_it_leads(&left, &n, mark, lib) {
                Some(r) => {
                    self.under.missed = 0;
                    self.under.next = Some(r);
                }
                None => {
                    self.under.missed += 1;
                    if self.under.missed >= MISSES {
                        self.under.forget_next();
                    }
                    return None;
                }
            }
        } else if share >= blend::SOMETHING {
            self.look_for_the_next(&left, &out, mark, now.is_some(), lib);
        } else {
            self.under.lately.clear();
            self.under.likeliest.clear();
            self.under.openings.clear();
        }
        let next = self.under.next.clone()?;
        self.under.fading = left.is_fading(out.up) as u32 * (self.under.fading + 1);
        let (by_sound, fades) = (goes_over(self.under.over, still_there, 0.0), self.under.fading >= OVER_FOR);
        let fits = if by_sound || fades { self.fits_the_whole(h, &out.id, out.by(mark), mark, lib) } else { 0.0 };
        let taken_over = by_sound || fades && fits < FITS_NO_MORE;
        if taken_over && fits >= FITS_NO_MORE {
            // What is left was never another track: it is not the next one.
            self.under.forget_next();
            return None;
        }
        if !taken_over {
            // The held track isn't made out in the whole sound any more, but
            // only for what is known to lie over it: it is still the one to follow.
            let old = was.filter(|w| now.is_none() && w.id == out.id)?;
            let r = Recognised { found: Found { score: old.found.score, rival: old.found.rival, ..out.by(mark) }, mark, ..old.clone() };
            self.recogniser.take(r.clone());
            return Some(r);
        }
        let from = mark - (blend::WINDOWS_S[0] * RATE) as u64;
        let r = Recognised { how: How::Blend, from, mark, borne_out: 0, ..next };
        self.recogniser.take(r.clone());
        self.under.forget_next();
        self.under.left_behind = Some((out.id, mark));
        self.under.handed = Some(mark);
        Some(r)
    }

    /// The track `r` where it leads at picture `mark`, if what is left still fits it there.
    fn where_it_leads(&mut self, left: &Left, r: &Recognised, mark: u64, lib: &Mutex<Library>) -> Option<Recognised> {
        let file = self.picture(&r.id, lib)?;
        let leads = r.found.end_s + (mark - r.mark) as f32 / RATE * r.found.speed;
        let around = [r.found.speed - 0.01, r.found.speed, r.found.speed + 0.01];
        // (The newest four seconds, or ten where those hold too little of it.)
        let best = blend::WINDOWS_S.iter().filter_map(|s| left.find((s * RATE) as usize, &file, &around, Some((leads, blend::IN_STEP_S)))).max_by(|a, b| a.score.total_cmp(&b.score))?;
        (best.score >= blend::FOLLOW).then(|| Recognised { found: best, mark, ..r.clone() })
    }

    /// Look for the next track in what is left, and take it as known when
    /// the look before found it where this one does.
    fn look_for_the_next(&mut self, left: &Left, out: &Out, mark: u64, held: bool, lib: &Mutex<Library>) {
        let tracks: Vec<(String, Arc<Rough>, Vec<f32>)> = {
            let Ok(l) = lib.lock() else { return };
            let bpm = |id: &str| l.tracks.get(id).map_or(0.0, |t| t.bpm);
            let tempo = (bpm(&out.id) * out.at.speed) as f64;
            // (Let go of, the track itself may be playing on from another place.)
            l.pictures.iter().filter(|(id, _)| !held || **id != out.id && !self.under.left_just_now(id, mark)).map(|(id, p)| (id.clone(), p.rough.clone(), speeds(tempo, bpm(id)))).collect()
        };
        if tracks.len() < FEWEST_TRACKS {
            return;
        }
        if let Some((id, f)) = self.a_clear_opening(left, &tracks, mark, lib) {
            self.under.next = Some(Recognised { id, found: f, mark, how: How::Blend, from: mark, borne_out: 1 });
            self.under.missed = 0;
            return;
        }
        let mut stood_out = Vec::new();
        let mut likeliest_now = Vec::new();
        let mut looked_at = Vec::new();
        for seconds in blend::WINDOWS_S {
            let n = (seconds * RATE) as usize;
            let Some(search) = left.search(n) else { continue };
            let first = likeliest(&tracks, CLOSER, |(id, p, v)| Some((id.clone(), search.rough(p, v, false)?)));
            let closer: Vec<_> = tracks.iter().filter(|t| first.iter().any(|f| f.0 == t.0)).collect();
            let closer = likeliest(&closer, CLOSEST, |(id, p, v)| Some((id.clone(), search.rough(p, v, true)?)));
            let mut found: Vec<(String, Found)> = Vec::new();
            for (id, f) in closer {
                let Some(file) = self.picture(&id, lib) else { continue };
                found.extend(left.find(n, &file, &[f.speed - 0.01, f.speed, f.speed + 0.01], Some((f.end_s, 0.3))).map(|f| (id, f)));
            }
            // The best of them, looked for all through its track: is it only a loop that fits anywhere?
            let Some((id, f)) = found.iter().filter(|(_, f)| f.score >= blend::SCORE).max_by(|a, b| a.1.score.total_cmp(&b.1.score)).cloned() else { continue };
            let Some(all) = self.picture(&id, lib).and_then(|p| left.find(n, &p, &[f.speed], None)) else { continue };
            found.iter_mut().filter(|(i, _)| *i == id).for_each(|(_, f)| *f = all);
            let next = found.iter().filter(|(i, _)| *i != id).map(|(_, f)| f.score).fold(0.0, f32::max);
            stood_out.extend(blend::stands_out(&found).or_else(|| blend::is_coming_in(&found)).cloned());
            likeliest_now.push((id, all, all.score - next));
            looked_at.extend(found.into_iter().filter(|(_, f)| f.score >= blend::FOLLOW).map(|(id, found)| Looked { mark, id, found, stood: false }));
        }
        while self.under.lately.front().is_some_and(|l| l.mark + IN_LINE_FOR < mark) {
            self.under.lately.pop_front();
        }
        let again = stood_out.iter().find(|(id, f)| in_line(&self.under.lately, id, f, mark));
        // Or likeliest for long enough, by either window at each look.
        self.under.likeliest.push_back((mark, likeliest_now));
        while self.under.likeliest.len() > blend::LIKELIEST_FOR || self.under.likeliest.front().is_some_and(|l| l.0 + 2 * EVERY * (blend::LIKELIEST_FOR as u64 - 1) < mark) {
            self.under.likeliest.pop_front();
        }
        let long = self.under.likeliest.back().and_then(|(_, now)| {
            now.iter().filter(|n| near_its_own_speed(n.1.speed)).find(|(id, f, _)| {
                let leads: Vec<(f32, f32)> = self.under.likeliest.iter().filter_map(|(m, then)| {
                    let there = |x: &&(String, Found, f32)| x.0 == *id && (f.end_s - x.1.end_s - (mark - m) as f32 / RATE * f.speed).abs() <= blend::IN_STEP_S;
                    then.iter().filter(there).max_by(|a, b| a.2.total_cmp(&b.2)).map(|x| (x.2, x.1.score - x.1.rival))
                }).collect();
                blend::likeliest_long_enough(&leads)
            })
        }).map(|(id, f, _)| (id.clone(), *f));
        if let Some((id, f)) = again.cloned().or(long) {
            self.under.next = Some(Recognised { id, found: f, mark, how: How::Blend, from: mark, borne_out: 1 });
            self.under.missed = 0;
        }
        looked_at.extend(stood_out.into_iter().map(|(id, found)| Looked { mark, id, found, stood: true }));
        self.under.lately.extend(looked_at);
        // (Only the pictures in the running are kept.)
        let running: Vec<String> = [Some(out.id.clone()), self.under.next.as_ref().map(|n| n.id.clone())].into_iter().flatten().chain(self.under.lately.iter().filter(|l| l.mark == mark).map(|l| l.id.clone())).collect();
        self.pictures.retain(|id, _| running.contains(id));
    }

    /// The track whose opening is clearly what is left of the sound: far
    /// ahead of every other track's at this look and the ones just before, at
    /// places that follow on from each other (`CLEAR_LEAD`).
    fn a_clear_opening(&mut self, left: &Left, tracks: &[(String, Arc<Rough>, Vec<f32>)], mark: u64, lib: &Mutex<Library>) -> Option<(String, Found)> {
        let to_s = (self.under.alone_at.map_or(OPENING_S, |at| (mark.saturating_sub(at)) as f32 / RATE + QUIET_START_S)).min(OPENING_S);
        while self.under.openings.front().is_some_and(|o| o.0 + CLEAR_WITHIN < mark) {
            self.under.openings.pop_front();
        }
        let mut now = Vec::new();
        for seconds in blend::WINDOWS_S.into_iter().filter(|s| *s < to_s) {
            let n = (seconds * RATE) as usize;
            let Some(search) = left.search(n) else { continue };
            // (At about its own speed: at some other any two tracks are alike.)
            let closer = likeliest(tracks, CLOSEST, |(id, p, v)| Some((id.clone(), search.rough_to(p, &v.iter().copied().filter(|v| near_its_own_speed(*v)).collect::<Vec<_>>(), true, to_s)?)));
            let mut found: Vec<(String, Found)> = Vec::new();
            for (id, f) in closer {
                let Some(file) = self.picture(&id, lib) else { continue };
                // (All of its opening: the likeliest place there is not always the rough search's.)
                let all = Some(((seconds + to_s) / 2.0, (to_s - seconds) / 2.0));
                found.extend(left.find(n, &file, &[f.speed], all).map(|f| (id, f)));
            }
            found.sort_by(|a, b| b.1.score.total_cmp(&a.1.score));
            let Some((id, f)) = found.first().filter(|(_, f)| f.score >= blend::SCORE).cloned() else { continue };
            let lead = f.score - found.get(1).map_or(0.0, |x| x.1.score);
            now.push((mark, id, f, lead));
        }
        let clear = now.iter().find(|look| clearly_leads(look, &self.under.openings));
        let clear = clear.map(|(_, id, f, _)| (id.clone(), *f));
        self.under.openings.extend(now);
        clear
    }

    /// A track's full picture, read from where it is kept.
    fn picture(&mut self, id: &str, lib: &Mutex<Library>) -> Option<Arc<Picture>> {
        if let Some(p) = self.pictures.get(id) {
            return Some(p.clone());
        }
        let file = lib.lock().ok()?.pictures.get(id)?.file.clone();
        let p = Arc::new(Picture::from_bytes(&std::fs::read(file).ok()?)?);
        self.pictures.insert(id.to_string(), p.clone());
        Some(p)
    }
}

/// Whether an opening is the next track's by its lead alone: the same track
/// ahead of all others in [`CLEAR_LOOKS`] looks, its place moving on with the
/// clock from each to the last.
fn clearly_leads((mark, id, f, lead): &Opening, before: &VecDeque<Opening>) -> bool {
    let mut looks = vec![*mark];
    let mut leads = *lead;
    for (m, i, then, led) in before.iter().rev() {
        let on = mark.saturating_sub(*m) as f32 / RATE * f.speed;
        if i == id && !looks.contains(m) && (f.end_s - then.end_s - on).abs() <= blend::IN_STEP_S {
            looks.push(*m);
            leads += led;
        }
    }
    looks.len() >= CLEAR_LOOKS && leads / looks.len() as f32 >= CLEAR_LEAD
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opening(at_s: f32, id: &str, end_s: f32, lead: f32) -> Opening {
        ((at_s * RATE).round() as u64, id.into(), Found { score: 0.6, rival: 0.55, end_s, speed: 1.0 }, lead)
    }

    /// Hard Beat into Part of Me, 26 December: an intro that repeats itself fits
    /// in several places at once (0.56 and 0.55), so the next track was never
    /// shown, though no other track came near it.
    #[test]
    fn a_repeating_intro_is_named_once_its_place_moves_on_with_the_clock() {
        let before = VecDeque::from([opening(50.0, "part", 10.0, 0.19), opening(51.0, "part", 11.0, 0.26)]);
        assert!(clearly_leads(&opening(52.0, "part", 12.0, 0.2), &before));
        assert!(!clearly_leads(&opening(51.0, "part", 11.0, 0.26), &VecDeque::from([opening(50.0, "part", 10.0, 0.19)])), "two looks are not enough");
        assert!(!clearly_leads(&opening(52.0, "part", 12.0, 0.02), &VecDeque::from([opening(50.0, "part", 10.0, 0.05), opening(51.0, "part", 11.0, 0.05)])), "another track is as likely");
    }

    /// RAGE, 25 December, in the middle of the track and nothing else playing:
    /// what was left of its kicks fitted the opening of Scrap Attack ahead of
    /// every other track four looks running, but all over that opening.
    #[test]
    fn an_opening_whose_place_jumps_about_is_not_the_next_track() {
        let before = VecDeque::from([opening(78.0, "scrap", 10.2, 0.18), opening(79.0, "scrap", 10.4, 0.17), opening(80.0, "scrap", 10.2, 0.22)]);
        assert!(!clearly_leads(&opening(81.0, "scrap", 11.2, 0.21), &before));
    }

    /// From a set on 25 December: The Funkiness of You played alone, and for 42
    /// seconds the lights went by Behind These Hazel Eyes, at 0.92 of its speed.
    /// The sound as it was fitted the first one at 0.93, and no track does
    /// that once another has taken over (0.74 at most in 19 real mixes).
    #[test]
    fn a_track_that_the_whole_sound_still_fits_has_not_been_taken_over() {
        for fits in [0.93, 0.83, 0.86] {
            assert!(!goes_over(1, false, fits), "Funkiness, alone: {fits}");
            assert!(!goes_over(5, true, fits));
        }
        for fits in [0.74, 0.68, 0.02] {
            assert!(goes_over(1, false, fits), "a real mix: {fits}");
        }
        assert!(!goes_over(1, true, 0.3), "still made out: twice running");
        assert!(goes_over(2, true, 0.3) && !goes_over(0, false, 0.0));
    }

    /// And it was only named because it stayed likeliest, by a hair over the
    /// other places in itself. That is enough for a track near its own speed.
    #[test]
    fn staying_likeliest_does_not_name_a_track_far_from_its_own_speed() {
        assert!(near_its_own_speed(1.0) && near_its_own_speed(0.983) && near_its_own_speed(1.04));
        assert!(!near_its_own_speed(0.92) && !near_its_own_speed(1.07));
    }

    /// From a set on 26 December: the next track, ten decibels under the one
    /// playing, was the likeliest and in the right place at a look, not at the
    /// one after, and again at a third, and went without a name for 14 s.
    /// Being where an earlier look leads bears it out. But a track of loops
    /// far off its own speed is in line with some look or other at any time:
    /// that takes the look before, and standing out at it.
    #[test]
    fn a_track_is_borne_out_by_a_look_some_seconds_ago() {
        let at = |end_s: f32, speed: f32| Found { end_s, speed, score: 0.5, rival: 0.3 };
        let looks = |mark: u64, end_s: f32, speed: f32, stood: bool| VecDeque::from([Looked { mark, id: "t".into(), found: at(end_s, speed), stood }]);
        let now = 1000;
        assert!(in_line(&looks(900, 14.0, 1.0, false), "t", &at(18.0, 1.0), now), "four seconds ago");
        assert!(!in_line(&looks(900, 14.0, 1.0, false), "u", &at(18.0, 1.0), now), "another track");
        assert!(!in_line(&looks(900, 14.5, 1.0, false), "t", &at(18.0, 1.0), now), "another place");
        assert!(!in_line(&looks(1000, 18.0, 1.0, true), "t", &at(18.0, 1.0), now), "this very look");
        assert!(!in_line(&looks(700, 6.0, 1.0, false), "t", &at(18.0, 1.0), now), "too long ago");
        let (then, f) = (18.0 - 3.0 * 0.92, at(18.0, 0.92));
        assert!(!in_line(&looks(925, then, 0.92, true), "t", &f, now), "Hazel Eyes at 0.92, three seconds ago");
        assert!(in_line(&looks(950, 18.0 - 2.0 * 0.92, 0.92, true), "t", &f, now) && !in_line(&looks(950, 18.0 - 2.0 * 0.92, 0.92, false), "t", &f, now));
    }

    /// Seen in the app and not in the studies: once the next track had taken
    /// over, the one before was no longer among the tracks loaded, its fine
    /// picture went, and with the ordinary one too much of it was left over: both were lost.
    #[test]
    fn the_track_going_out_keeps_its_fine_picture() {
        let mut f = Finder::default();
        let p = Arc::new(Picture::default());
        let r = Recognised { id: "old".into(), found: Found { end_s: 60.0, speed: 1.0, score: 0.8, rival: 0.2 }, mark: 500, how: How::OneWindow, from: 350, borne_out: 3 };
        f.under.out = Some(Out::new(&r));
        f.finer([("old".to_string(), p.clone()), ("other".to_string(), p.clone())].into());
        f.finer([("new".to_string(), p.clone())].into());
        assert!(f.fine.contains_key("old") && f.fine.contains_key("new") && !f.fine.contains_key("other"));
        f.under.out = None;
        f.finer([("new".to_string(), p)].into());
        assert_eq!(f.fine.len(), 1);
    }

    /// From the recorded sets: tracks at 160 and 150 BPM faded into each
    /// other, each played at its own tempo. A track is looked for at its own
    /// speed as well as at the one that matches the tempo of the track it comes in under.
    #[test]
    fn the_next_track_is_looked_for_at_its_own_speed_and_at_the_matched_one() {
        assert_eq!(speeds(153.0, 150.0), [1.0, 1.02]);
        assert_eq!(speeds(160.0, 128.0), [1.0], "no deck plays it at that tempo");
        assert_eq!(speeds(150.5, 150.0), [1.0], "as good as its own");
        assert_eq!(speeds(0.0, 150.0).len(), 9, "not known: every other hundredth");
    }
}
