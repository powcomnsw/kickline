//! What is known of the music still to come: the playing track's own
//! waveform from here on, and its next parts with the bars until each. Only
//! while the lights follow the track; by ear nothing is known ahead.

use lumen_audio::blend::Picture;
use lumen_audio::soundprint::RATE;
use lumen_audio::spectrum::{spectrum_edges, SPECTRUM_DB_STEP, SPECTRUM_WINDOW};
use lumen_core::anlz::GridBeat;
use lumen_core::trackparts::TrackParts;
use lumen_core::Section;
use std::sync::Arc;

/// A track's own waveform for the strip: how high its bass, mids and highs
/// stand, `RATE` times a second, as the music heard live would be drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outline {
    rows: Vec<[u8; 3]>,
    /// The same against the loudest of the whole track, for a picture of all
    /// of it: there a breakdown is to look small beside a drop.
    whole: Vec<[u8; 3]>,
    /// The place in the track of the first one's middle.
    first_s: f64,
}

/// Where bass ends and mids do (Hz), and how each one's height goes with its
/// level: straight, or bent down so that only the loud stands tall.
/// (Tried on the sets recorded on 25 December 2026, 60,000 looks: the heights
/// come out within 0.12 to 0.17 of the live ones on average, from 0 to 1.)
const SPLIT_HZ: (f32, f32) = (255.0, 4000.0);
const BEND: [f32; 3] = [1.0, 1.5, 2.0];
/// This far under the loudest (dB) nothing is drawn.
const DEPTH_DB: f32 = 40.0;
/// Looks either side that say what loud is (half a minute each way), as the
/// live levels follow the music. The live levels never turn silence up to full
/// either: loud is at least this close (dB) to the track's loudest.
const AROUND: usize = 30 * RATE as usize;
const QUIET_DB: f32 = 24.0;
/// The least height that counts as sound (of 255): what is left of a last echo doesn't.
const HEARD: u8 = 25;
/// The level only a fiftieth of the looks are louder than.
const LOUD_SHARE: f32 = 0.98;

impl Outline {
    pub fn new(picture: &Picture) -> Outline {
        let (rows, first_s) = picture.rows();
        let edges = spectrum_edges();
        let per = edges.len() / lumen_audio::blend::BANDS;
        // Bass, mids and highs: which one each band belongs to, by its middle.
        let of: Vec<usize> = (0..lumen_audio::blend::BANDS).map(|b| edges[b * per + per / 2]).map(|hz| (hz >= SPLIT_HZ.0) as usize + (hz >= SPLIT_HZ.1) as usize).collect();
        let levels: Vec<[f32; 3]> = rows
            .iter()
            .map(|r| {
                let mut power = [1.0f32; 3];
                for (v, &k) in r.iter().zip(&of) {
                    power[k] += 10f32.powf(*v as f32 * SPECTRUM_DB_STEP / 10.0);
                }
                power.map(|p| 10.0 * p.log10())
            })
            .collect();
        let loud = |of: &[[f32; 3]], k: usize| {
            let mut all: Vec<f32> = of.iter().map(|l| l[k]).collect();
            all.sort_by(f32::total_cmp);
            all.get(((all.len() as f32 * LOUD_SHARE) as usize).min(all.len().saturating_sub(1))).copied().unwrap_or(0.0)
        };
        let loudest: [f32; 3] = std::array::from_fn(|k| loud(&levels, k));
        let mut out = Vec::with_capacity(levels.len());
        for (i, some) in levels.chunks(RATE as usize * 5).enumerate() {
            // (What counts as loud moves slowly: worked out once for every five seconds.)
            let middle = i * RATE as usize * 5 + some.len() / 2;
            let near = &levels[middle.saturating_sub(AROUND)..(middle + AROUND).min(levels.len())];
            let full: [f32; 3] = std::array::from_fn(|k| loud(near, k).max(loudest[k] - QUIET_DB));
            out.extend(some.iter().map(|l| -> [u8; 3] { std::array::from_fn(|k| (((l[k] - full[k]) / DEPTH_DB + 1.0).clamp(0.0, 1.0).powf(BEND[k]) * 255.0).round() as u8) }));
        }
        // (By power, not by dB: twice as loud stands twice as tall.)
        let whole = levels.iter().map(|l| -> [u8; 3] { std::array::from_fn(|k| (10f32.powf((l[k] - loudest[k]) / 20.0).clamp(0.0, 1.0) * 255.0).round() as u8) }).collect();
        let half = SPECTRUM_WINDOW as f64 / lumen_audio::soundprint::FILE_RATE as f64 / 2.0;
        Outline { rows: out, whole, first_s: first_s as f64 - half }
    }

    /// The place in the track its sound stops: files can go on in silence.
    pub fn sound_ends_s(&self) -> f64 {
        let last = self.rows.iter().rposition(|r| r.iter().any(|v| *v >= HEARD)).map_or(0, |i| i + 1);
        self.first_s + last as f64 / RATE as f64
    }

    /// The looks from one place in the track to another: each one's place
    /// (seconds) and the heights of its bass, mids and highs, 0 to 1.
    pub fn between(&self, from_s: f64, to_s: f64) -> impl Iterator<Item = (f64, [f32; 3])> + '_ {
        self.of(&self.rows, from_s, to_s)
    }

    /// All of the track, one height for each of `across` steps up to `long_s`: the middling one of its looks.
    pub fn all(&self, long_s: f64, across: usize) -> Vec<[f32; 3]> {
        let mut out = vec![([0.0f32; 3], 0.0f32); across];
        for (s, h) in self.of(&self.whole, 0.0, long_s) {
            if let Some(c) = out.get_mut((s / long_s * across as f64).max(0.0) as usize) {
                (0..3).for_each(|k| c.0[k] += h[k]);
                c.1 += 1.0;
            }
        }
        out.into_iter().map(|(h, n)| h.map(|v| v / n.max(1.0))).collect()
    }

    fn of<'a>(&self, rows: &'a [[u8; 3]], from_s: f64, to_s: f64) -> impl Iterator<Item = (f64, [f32; 3])> + use<'a> {
        let first_s = self.first_s;
        let row = |s: f64| (((s - self.first_s) * RATE as f64).ceil().max(0.0) as usize).min(rows.len());
        let (from, to) = (row(from_s), row(to_s));
        rows[from..to.max(from)].iter().enumerate().map(move |(i, r)| (first_s + (from + i) as f64 / RATE as f64, r.map(|v| v as f32 / 255.0)))
    }
}

/// A part still to come, or the end of the track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coming {
    /// None: the track ends.
    pub part: Option<Section>,
    /// The place in the track it starts.
    pub at_s: f64,
    /// Bars until then, the one playing now included.
    pub bars: u32,
}

impl Coming {
    /// What comes, and when: "Drop", "in 4 bars".
    pub fn words(&self) -> (&'static str, String) {
        (self.part.map_or("Track ends", |p| p.name()), format!("in {} bar{}", self.bars, if self.bars == 1 { "" } else { "s" }))
    }
}

/// How far ahead the next part is named in place of the next look (bars).
pub const SOON_BARS: u32 = 8;

/// The playing track from here on.
#[derive(Clone, Debug)]
pub struct Ahead {
    /// The place in the track now, and how fast it plays (1: its own speed).
    pub pos_s: f64,
    pub pitch: f64,
    pub parts: Arc<TrackParts>,
    /// None until its waveform is ready.
    pub outline: Option<Arc<Outline>>,
    pub grid: Arc<lumen_core::anlz::Analysis>,
}

impl Ahead {
    /// The place in the track it ends: with its sound, if that stops before its file does.
    pub fn end_s(&self) -> f64 {
        let end_s = if self.parts.bars.is_empty() { f64::INFINITY } else { self.parts.end_s };
        self.outline.as_ref().map_or(self.parts.end_s, |o| o.sound_ends_s().min(end_s))
    }
}

/// What can be said of the music still to come.
#[derive(Clone, Debug)]
pub enum Sight {
    /// No track is followed: nothing is known.
    ByEar,
    /// There is a track, but the place in it isn't sure yet.
    Checking,
    Track(Ahead),
}

/// The parts after the place `pos_s`, in order, and the end of the track last, at `end_s`.
pub fn coming(parts: &TrackParts, pos_s: f64, end_s: f64) -> Vec<Coming> {
    if pos_s >= end_s || parts.bars.is_empty() {
        return Vec::new();
    }
    // The bar playing now (one past it: the first that is still to come).
    let next = parts.bars.partition_point(|b| b.0 <= pos_s);
    let mut now = next.checked_sub(1).map(|i| parts.bars[i].1);
    let mut out = Vec::new();
    // (The bars the sound reaches into.)
    let bars = parts.bars.partition_point(|b| b.0 < end_s);
    for (i, &(at_s, part)) in parts.bars[..bars].iter().enumerate().skip(next) {
        if now != Some(part) {
            out.push(Coming { part: Some(part), at_s, bars: (i - next + 1) as u32 });
            now = Some(part);
        }
    }
    out.push(Coming { part: None, at_s: end_s, bars: (bars + 1 - next) as u32 });
    out
}

/// The beats between two places in the track: each one's place, and whether it starts a bar.
pub fn beats(grid: &[GridBeat], from_s: f64, to_s: f64) -> impl Iterator<Item = (f64, bool)> + '_ {
    let at = |b: &GridBeat| b.ms as f64 / 1000.0;
    let (from, to) = (grid.partition_point(|b| at(b) < from_s), grid.partition_point(|b| at(b) < to_s));
    grid[from..to.max(from)].iter().map(move |b| (at(b), b.in_bar == 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumen_audio::spectrum::SPECTRUM_BANDS;

    /// Bella Ciao's first parts, as Kickline works them out from its file (158 BPM).
    fn bella() -> TrackParts {
        let bar = 240.0 / 158.0;
        let mut bars = Vec::new();
        for (part, n) in [(Section::Melodic, 9), (Section::Groove, 8), (Section::BuildUp, 8), (Section::Drop, 16)] {
            for _ in 0..n {
                bars.push((bars.len() as f64 * bar, part));
            }
        }
        let end_s = bars.len() as f64 * bar;
        TrackParts { bars, end_s, ..Default::default() }
    }

    /// The next track is drawn as soon as it is heard: its waveform is ready
    /// at once, its parts some seconds later, when its file has been measured.
    #[test]
    fn a_track_whose_parts_are_not_ready_ends_with_its_sound() {
        let outline = Arc::new(Outline { rows: vec![[200; 3]; 100 * RATE as usize], first_s: 0.0, ..Default::default() });
        let grid = Arc::new(lumen_core::anlz::Analysis { grid: Vec::new(), phrases: None, wave: Vec::new(), low: Vec::new() });
        let mut a = Ahead { pos_s: 5.0, pitch: 1.0, parts: Default::default(), outline: Some(outline), grid };
        assert_eq!(a.end_s(), 100.0);
        assert!(coming(&a.parts, a.pos_s, a.end_s()).is_empty(), "nothing is counted down that isn't known");
        a.parts = Arc::new(bella());
        assert!((a.end_s() - bella().end_s).abs() < 0.01);
        a.outline = None;
        assert!((a.end_s() - bella().end_s).abs() < 0.01);
    }

    /// The bars are counted as a DJ does: with the first beat of the fourth
    /// bar before the drop it is "in 4 bars", and "in 1 bar" through the last.
    #[test]
    fn the_next_parts_are_counted_down_in_whole_bars() {
        let (p, bar) = (bella(), 240.0 / 158.0);
        let next = |bars_in: f64| coming(&p, bars_in * bar, p.end_s).iter().map(|c| (c.part, c.bars)).collect::<Vec<_>>();
        let drop = Some(Section::Drop);
        assert_eq!(next(9.0), [(Some(Section::BuildUp), 8), (drop, 16), (None, 32)]);
        assert_eq!(next(21.01)[0], (drop, 4));
        assert_eq!(next(21.99)[0], (drop, 4), "the same through the whole bar");
        assert_eq!(next(24.5)[0], (drop, 1));
        assert_eq!(next(25.01), [(None, 16)], "in the drop only the end is left");
        assert_eq!(next(-0.5)[0], (Some(Section::Melodic), 1), "before the first bar");
        assert!(next(50.0).is_empty(), "past the end there is nothing");
    }

    /// Wildstylez - Timeless has six silent bars at its end, and "Track ends
    /// in 6 bars" stood there with the music gone already.
    #[test]
    fn the_track_ends_where_its_sound_does() {
        let row = |v: u8| [v; SPECTRUM_BANDS];
        let mut all = vec![row(200); 25 * 40];
        all.extend(vec![row(0); 25 * 10]);
        let o = Outline::new(&Picture::from_pictures(&all, 0.0853));
        assert!((o.sound_ends_s() - 40.0).abs() < 0.1, "{}", o.sound_ends_s());
        // 25 bars of two seconds: the sound stops with the twentieth.
        let parts = TrackParts { bars: (0..25).map(|b| (b as f64 * 2.0, if b < 21 { Section::Drop } else { Section::Melodic })).collect(), end_s: 50.0, ..Default::default() };
        assert_eq!(coming(&parts, 30.1, 40.0), [Coming { part: None, at_s: 40.0, bars: 5 }], "and no part starts after it");
        assert!(coming(&parts, 41.0, 40.0).is_empty());
    }

    #[test]
    fn what_comes_is_said_in_a_few_words() {
        let c = |part, bars| {
            let (what, when) = Coming { part, at_s: 0.0, bars }.words();
            format!("{what} {when}")
        };
        assert_eq!(c(Some(Section::Drop), 4), "Drop in 4 bars");
        assert_eq!(c(Some(Section::BuildUp), 1), "Build-up in 1 bar");
        assert_eq!(c(None, 9), "Track ends in 9 bars");
    }

    /// Four parts of ten seconds: all bass, all mids, all highs, nothing.
    fn tones() -> Outline {
        let row = |band: std::ops::Range<usize>| -> [u8; SPECTRUM_BANDS] { std::array::from_fn(|b| if band.contains(&b) { 200 } else { 0 }) };
        let mut all = Vec::new();
        for r in [row(4..12), row(30..40), row(56..62), row(0..0)] {
            all.extend(std::iter::repeat_n(r, 250));
        }
        Outline::new(&Picture::from_pictures(&all, 0.0853))
    }

    #[test]
    fn the_outline_stands_as_high_as_the_music_will_be_loud() {
        let o = tones();
        for (at, low, mid, high) in [(5.0, 1.0, 0.0, 0.0), (15.0, 0.0, 1.0, 0.0), (25.0, 0.0, 0.0, 1.0), (35.0, 0.0, 0.0, 0.0)] {
            let (_, h) = o.between(at, at + 1.0).next().expect("a look there");
            for (got, want) in h.into_iter().zip([low, mid, high]) {
                assert!((got - want).abs() < 0.02, "{at} s: {h:?}");
            }
        }
    }

    /// The looks are where they belong in the track: a look is of the 85 ms
    /// up to its end, so its middle is where it is drawn.
    #[test]
    fn a_look_is_drawn_where_its_sound_is() {
        let o = tones();
        let turn = o.between(0.0, 40.0).find(|(_, h)| h[1] > 0.5).unwrap().0;
        assert!((turn - 10.043).abs() < 0.03, "mids start at {turn:.3} s");
        let some: Vec<f64> = o.between(12.0, 13.0).map(|l| l.0).collect();
        assert_eq!(some.len(), 25, "a second's looks");
        assert!(some[0] >= 12.0 && *some.last().unwrap() < 13.0);
        assert_eq!(o.between(-5.0, -1.0).count() + o.between(100.0, 120.0).count(), 0, "outside the track there are none");
    }

    /// A quiet intro stands lower than the drop, and near silence stays near nothing.
    #[test]
    fn near_silence_is_not_turned_up_to_full() {
        let row = |v: u8| [v; SPECTRUM_BANDS];
        let mut all = vec![row(90); 3000];
        all.extend(vec![row(230); 3000]);
        let o = Outline::new(&Picture::from_pictures(&all, 0.0853));
        let at = |s: f64| o.between(s, s + 1.0).next().unwrap().1;
        assert!(at(20.0)[0] < 0.35, "{:?}", at(20.0));
        assert!(at(200.0)[0] > 0.95, "{:?}", at(200.0));
    }

    #[test]
    fn the_beats_ahead_know_where_the_bars_are() {
        let grid: Vec<GridBeat> = (0..64).map(|b| GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 150.0, ms: b * 400 }).collect();
        let got: Vec<(f64, bool)> = beats(&grid, 1.0, 3.3).collect();
        assert_eq!(got, [(1.2, false), (1.6, true), (2.0, false), (2.4, false), (2.8, false), (3.2, true)]);
    }
}
