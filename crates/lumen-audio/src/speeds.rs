//! The stretches of a track that run at another tempo than the rest.
//!
//! rekordbox's beat grid has one tempo for a whole track as a rule. Some
//! hardstyle doesn't: Teddy Specter's L'amour Toujours goes 150, 170, 210,
//! and RAGE has two stretches at 186 in a track at 150. The lights were off
//! the beat for all of those. Here a music file is gone through with the same
//! ear as the live sound (`pulse`), for stretches that clearly run at a tempo
//! of their own, and for where their beats lie.

use crate::analyzer::Analyzer;
use lumen_core::anlz::Stretch;

/// How often the tempo is looked at, and the newest seconds each look goes by.
const LOOK_S: f64 = 0.5;
const WINDOW_S: f64 = 12.0;
/// A look counts when the sound is this much like itself a beat later.
const CLEAR: f64 = 0.25;
/// Looks at one tempo in a row that make a stretch: ten seconds of them.
const LOOKS: usize = 20;
/// A tempo further than this from the track's own is another.
const OTHER: f64 = 0.03;
/// How far (of a beat) the beat may be from the track's own grid, at its own tempo, and be the grid's.
const OFF_THE_GRID: f64 = 0.15;
/// The tempos looked for, as for live sound with the style on auto.
const USUAL: (f64, f64) = (120.0, 205.0);
/// Triplets and half beats can pass for a tempo: 170 is heard in Rap Das
/// Armas (128) for most of it. A stretch at one of these times the track's own isn't one.
const SAME_BEAT: [f64; 8] = [0.5, 2.0 / 3.0, 0.75, 1.0, 4.0 / 3.0, 1.5, 2.0, 3.0];

fn another(bpm: f64, own: f64) -> bool {
    own > 20.0 && SAME_BEAT.iter().all(|k| (bpm / (own * k) - 1.0).abs() > OTHER)
}

/// Steps of the sound kept to find edges and bars by.
const STEP_S: f64 = 0.01;

/// A look at the tempo: when, what it was if clear, and the beat's place.
struct Look {
    t: f64,
    bpm: Option<f64>,
    pulse: crate::pulse::Pulse,
}

/// The tempo near `about`, and one of its beats, that best suit what was heard at these looks.
fn beats_of(looks: &[Look], about: f64, exactly: bool) -> Option<(f64, f64)> {
    let beats: Vec<(f64, f64)> = looks.iter().filter_map(|l| l.pulse.beat(about).map(|b| (l.t - b.ago_s, b.like.max(0.0)))).collect();
    let middle = (looks.first()?.t + looks.last()?.t) / 2.0;
    let fit = |bpm: f64| {
        let (x, y) = beats.iter().fold((0.0, 0.0), |(x, y), (t, w)| {
            let turn = std::f64::consts::TAU * (t - middle) * bpm / 60.0;
            (x + w * turn.cos(), y + w * turn.sin())
        });
        (x.hypot(y), y.atan2(x))
    };
    let bpm = if exactly { about } else { (-150..=150).map(|k| about + k as f64 * 0.01).max_by(|a, b| fit(*a).0.total_cmp(&fit(*b).0))? };
    Some((bpm, middle + fit(bpm).1 / std::f64::consts::TAU * 60.0 / bpm))
}

/// The stretches of a track (its sound at `rate`, mono) where the beat isn't
/// where its grid says. `grid`: when each beat of it plays (seconds), at one tempo.
/// Empty for a track that keeps to its grid, as nearly all do, and for one
/// whose grid changes tempo itself: that has been seen to by hand.
pub fn stretches(sound: &[f32], rate: f32, grid: &[f64]) -> Vec<Stretch> {
    let Some(own) = grid.len().checked_sub(33).map(|n| 60.0 * (n + 32) as f64 / (grid[n + 32] - grid[0])).filter(|b| b.is_finite() && *b > 20.0) else { return Vec::new() };
    if grid.windows(9).step_by(8).any(|w| (480.0 / (w[8] - w[0]) / own - 1.0).abs() > 0.01) {
        return Vec::new();
    }
    let mut a = Analyzer::new(rate);
    let (mut looks, mut levels) = (Vec::new(), Vec::new());
    let per_look = (LOOK_S / STEP_S).round() as usize;
    for (i, c) in sound.chunks((STEP_S * rate as f64) as usize).enumerate() {
        a.process(c);
        let raw = a.bands().raw;
        levels.push([raw[1] + raw[2], raw[0]]);
        if (i + 1) % per_look == 0 {
            let (pulse, _) = a.pulse();
            let bpm = pulse.tempo(USUAL).filter(|t| t.alike > CLEAR).map(|t| t.bpm);
            looks.push(Look { t: (i + 1) as f64 * STEP_S, bpm, pulse });
        }
    }
    // Looks in a row at one tempo: the track's own (0), or another.
    let mut runs: Vec<(usize, usize, f64)> = Vec::new();
    for (i, l) in looks.iter().enumerate() {
        let Some(bpm) = l.bpm else { continue };
        let own_too = !another(bpm, own);
        match runs.last_mut() {
            // (A break, or a look or two that went wrong, don't end it.)
            Some(r) if own_too && r.2 == 0.0 || !own_too && r.2 > 0.0 && (bpm / r.2 - 1.0).abs() < 0.012 && i - r.1 <= 40 => r.1 = i,
            _ => runs.push((i, i, if own_too { 0.0 } else { bpm })),
        }
    }
    runs.retain(|r| r.1 - r.0 >= LOOKS);
    if runs.iter().all(|r| r.2 == 0.0) {
        return Vec::new();
    }
    // (With the short ones gone, two of the same may be side by side.)
    runs.dedup_by(|b, a| {
        let same = a.2 == b.2 || a.2 > 0.0 && b.2 > 0.0 && (a.2 / b.2 - 1.0).abs() < 0.012 && b.0 - a.1 <= 40;
        if same {
            a.1 = b.1;
        }
        same
    });
    let own_beat = |t: f64| grid[grid.partition_point(|b| *b <= t).clamp(1, grid.len()) - 1];
    let mut parts: Vec<Stretch> = runs
        .iter()
        .filter_map(|&(first, last, about)| {
            // (The first looks still had the old tempo in their window.)
            let settled = &looks[(first + 8).min(last)..=last];
            let (bpm, beat_s) = beats_of(settled, if about > 0.0 { about } else { own }, about == 0.0)?;
            Some(Stretch { from_s: looks[first].t, to_s: looks[last].t, beat_s, bpm })
        })
        .collect();
    // Where one goes over into the next: with the beats of the one before it
    // and of the other after it, the most of the low end's rises are on a beat.
    let rises: Vec<f64> = (0..levels.len()).map(|i| (levels[i][0] - levels[i.saturating_sub(3)][0]).max(0.0) as f64).collect();
    let on_beat = |s: &Stretch, from: f64, to: f64| -> f64 {
        let beat = 60.0 / s.bpm;
        let (a, b) = ((from / STEP_S) as usize, ((to / STEP_S) as usize).min(rises.len()));
        (a..b.max(a)).map(|i| rises[i] * if ((i as f64 * STEP_S - s.beat_s) / beat + 0.15).rem_euclid(1.0) < 0.3 { 0.7 } else { -0.3 }).sum()
    };
    if let Some(p) = parts.first_mut() {
        p.from_s = 0.0;
    }
    // (The last clear look at the old tempo had half its window in the new one, or in a break.)
    let between: Vec<(f64, f64)> = parts.windows(2).map(|w| ((w[0].to_s - WINDOW_S * 0.5).max(w[0].from_s), w[1].from_s)).collect();
    let edge = |a: &Stretch, b: &Stretch, (lo, hi): (f64, f64), step: f64| {
        let first = b.beat_s + ((lo - b.beat_s) / step).ceil() * step;
        let of = |e: f64| on_beat(a, lo, e) + on_beat(b, e, hi.max(e));
        (0..=((hi - first) / step).max(0.0) as i32).map(|j| first + j as f64 * step).max_by(|x, y| of(*x).total_cmp(&of(*y))).unwrap_or(hi)
    };
    for (k, &b) in between.iter().enumerate() {
        let e = edge(&parts[k], &parts[k + 1], b, 60.0 / parts[k + 1].bpm);
        (parts[k].to_s, parts[k + 1].from_s) = (e, e);
    }
    if let Some(l) = parts.last_mut() {
        l.to_s = levels.len() as f64 * STEP_S;
    }
    // Its bars: from the beat where the sound changes the most, bar after bar.
    for p in &mut parts {
        let beat = 60.0 / p.bpm;
        let first = p.beat_s + ((p.from_s - p.beat_s) / beat - 0.01).ceil() * beat;
        let level = |k: i64| -> [f64; 2] {
            let (a, b) = (((first + k as f64 * beat) / STEP_S).max(0.0) as usize, ((first + (k + 1) as f64 * beat) / STEP_S).max(0.0) as usize);
            let part = &levels[a.min(levels.len())..b.min(levels.len())];
            std::array::from_fn(|i| (part.iter().map(|l| l[i] as f64).sum::<f64>() / part.len().max(1) as f64 + 1e-4).ln())
        };
        let beats = ((p.to_s - first) / beat) as i64;
        let mut change = [0.0f64; 4];
        for k in 4..beats - 4 {
            // (Four beats before it against four after: a part of the song starts on a bar.)
            let mean = |from: i64| (from..from + 4).map(level).fold([0.0; 2], |a, l| [a[0] + l[0], a[1] + l[1]]);
            let (x, y) = (mean(k - 4), mean(k));
            change[k as usize % 4] += ((x[0] - y[0]).powi(2) + (x[1] - y[1]).powi(2)) / 16.0;
        }
        let one = (0..4).max_by(|a, b| change[*a].total_cmp(&change[*b])).unwrap_or(0);
        p.beat_s = first + one as f64 * beat;
    }
    // And it starts on the "1" of a bar.
    for (k, &b) in between.iter().enumerate() {
        let e = edge(&parts[k], &parts[k + 1], b, 240.0 / parts[k + 1].bpm);
        (parts[k].to_s, parts[k + 1].from_s, parts[k + 1].beat_s) = (e, e, e);
    }
    // At its own tempo and where the grid has the beat: the grid is right there.
    parts.retain(|p| {
        let off = ((p.beat_s - own_beat(p.beat_s)) * p.bpm / 60.0).rem_euclid(1.0);
        another(p.bpm, own) || off.min(1.0 - off) > OFF_THE_GRID
    });
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 24_000.0;

    /// A kick on every beat, a hi-hat between, louder on the "1": `parts` of (seconds, tempo), one after another.
    fn track(parts: &[(f64, f64)]) -> Vec<f32> {
        let mut out = Vec::new();
        let mut noise = 1u32;
        for &(long, bpm) in parts {
            let beat = 60.0 / bpm;
            for i in 0..(long * RATE as f64) as usize {
                let t = i as f64 / RATE as f64;
                let (k, at) = ((t / beat) as usize, t % beat);
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let hiss = (noise >> 16) as f64 / 32768.0 - 1.0;
                let kick = (-at * 18.0).exp() * (std::f64::consts::TAU * (52.0 * at + 6.0 * (1.0 - (-at * 40.0).exp()))).sin();
                let hat = if at > beat / 2.0 { (-(at - beat / 2.0) * 60.0).exp() * hiss * 0.2 } else { 0.0 };
                // (A bass note for each bar, and a new part every eight.)
                let bass = 0.12 * (std::f64::consts::TAU * [55.0, 65.4, 49.0, 73.4][k / 4 % 4] * t).sin() * if k / 32 % 2 == 0 { 1.0 } else { 0.3 };
                out.push(((if k % 4 == 0 { 0.8 } else { 0.65 }) * kick + hat + bass) as f32);
            }
        }
        out
    }

    fn grid(bpm: f64, long: f64) -> Vec<f64> {
        (0..(long * bpm / 60.0) as usize).map(|k| k as f64 * 60.0 / bpm).collect()
    }

    /// RAGE is at 150 with two stretches at 186, and rekordbox has all of it
    /// at 150: the lights were off the beat in them, and after the first one too.
    #[test]
    fn a_stretch_at_another_tempo_is_found_and_so_is_the_beat_after_it() {
        // (51.2 s is 32 bars at 150.)
        let sound = track(&[(51.2, 150.0), (40.1, 186.0), (40.0, 150.0)]);
        let found = stretches(&sound, RATE, &grid(150.0, 131.0));
        assert_eq!(found.len(), 2, "{found:?}");
        let (fast, back) = (found[0], found[1]);
        assert!((fast.bpm - 186.0).abs() < 0.1 && (back.bpm - 150.0).abs() < 0.1, "{found:?}");
        assert!((fast.from_s - 51.2).abs() < 1.5 && (fast.to_s - 91.3).abs() < 1.5, "{found:?}");
        // On the beat: within a twentieth of a second of a kick.
        for (s, from) in [(fast, 51.2), (back, 91.3)] {
            let off = ((s.beat_s - from) * s.bpm / 60.0).rem_euclid(1.0);
            assert!(off.min(1.0 - off) * 60.0 / s.bpm < 0.05, "{off:.2} of a beat off: {s:?}");
        }
    }

    /// 32 of the DJ's 35 tracks keep to one tempo, breaks and all: nothing is to change for them.
    #[test]
    fn a_track_at_one_tempo_keeps_its_grid() {
        for bpm in [128.0, 150.0, 175.0] {
            assert_eq!(stretches(&track(&[(70.0, bpm)]), RATE, &grid(bpm, 70.0)), [], "{bpm}");
        }
    }

    /// Fight For Something slows down in the middle, and rekordbox's grid does too: that is left as it is.
    #[test]
    fn a_grid_that_changes_tempo_itself_is_left_alone() {
        let sound = track(&[(40.0, 150.0), (40.0, 186.0)]);
        let mut g = grid(150.0, 40.0);
        g.extend(grid(186.0, 40.0).iter().map(|t| t + 40.0));
        assert_eq!(stretches(&sound, RATE, &g), []);
    }
}
