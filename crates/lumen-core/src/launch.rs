//! When a clip you click starts: at once, or on the next beat or bar. Until
//! then it waits, and what was playing plays on, so a click a little early
//! lands with the music.

use crate::composition::Composition;
use serde::{Deserialize, Serialize};

/// When a clip that is clicked starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Launch {
    #[default]
    AtOnce,
    Beat,
    Bar,
}

impl Launch {
    pub const ALL: [Launch; 3] = [Launch::AtOnce, Launch::Beat, Launch::Bar];

    pub fn name(self) -> &'static str {
        match self {
            Launch::AtOnce => "At once",
            Launch::Beat => "On beat",
            Launch::Bar => "On bar",
        }
    }
}

/// What a layer has been told to do next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Next {
    /// The clip to play, by its column. None: stop.
    pub clip: Option<usize>,
    /// The level it comes with (a look has its own for each layer).
    pub level: Option<f32>,
}

/// The same, waiting: since this beat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Waiting {
    pub next: Next,
    asked: f64,
}

/// Beats after a line in which a click still counts for it. (By hand on the
/// "1", it is a moment late as often as early.)
const LATE: f64 = 0.2;

/// Where the beat was, a frame ago.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Line {
    beat: f64,
    past: f64,
}

impl Composition {
    /// Beats from one line to the next.
    fn line_apart(&self) -> f64 {
        match self.launch {
            Launch::Bar => self.sections.profile.beats_per_bar.clamp(2, 12) as f64,
            _ => 1.0,
        }
    }

    /// Beats since the last line, as the lights are drawn. (The "1" is known
    /// for the beat that is heard; the lights are drawn a little ahead of it.)
    fn past_the_line(&self) -> f64 {
        let apart = self.line_apart();
        match self.bar_pos.filter(|_| self.launch == Launch::Bar) {
            Some(p) => (p + self.beat - self.analysis_beat).rem_euclid(apart),
            None => self.beat.rem_euclid(apart),
        }
    }

    /// How much of the wait for the next line is over, 0 to 1.
    pub fn into_the_wait(&self) -> f32 {
        (self.past_the_line() / self.line_apart()) as f32
    }

    /// Play a clip by hand: when `launch` says.
    pub fn launch_clip(&mut self, layer: usize, column: usize) {
        if self.clip_at((layer, column)).is_some() {
            self.play_next(layer, Next { clip: Some(column), level: None });
        }
    }

    /// A whole column by hand; layers with an empty slot there are left alone.
    pub fn launch_column(&mut self, column: usize) {
        for i in 0..self.layers.len() {
            self.launch_clip(i, column);
        }
    }

    /// Tell a layer what to do next: when `launch` says, or at once when
    /// nothing is heard, as there is no beat to wait for.
    pub fn play_next(&mut self, layer: usize, next: Next) {
        match self.starts_now() {
            Some(late) => self.do_next(layer, next, late),
            None => {
                let asked = self.beat;
                if let Some(l) = self.layers.get_mut(layer) {
                    l.waiting = Some(Waiting { next, asked });
                }
            }
        }
    }

    /// Whether what is asked for now starts now: how many beats late it is
    /// for its line. None: it waits for the next.
    pub(crate) fn starts_now(&self) -> Option<f64> {
        let past = self.past_the_line();
        if self.launch == Launch::AtOnce || self.quiet { Some(0.0) } else { Some(past).filter(|p| *p <= LATE) }
    }

    pub(crate) fn do_next(&mut self, layer: usize, next: Next, late: f64) {
        match next.clip {
            Some(c) => {
                self.trigger(layer, c);
                if let Some(l) = self.layers.get_mut(layer).filter(|l| l.active == Some(c)) {
                    l.trigger_beat -= late;
                }
            }
            None => self.stop(layer),
        }
        if let (Some(l), Some(level)) = (self.layers.get_mut(layer), next.level) {
            l.opacity = level;
        }
    }

    /// Every frame, once the clock is known: what waits starts on its line.
    /// The beat is put right by a little now and then, so only its going round counts as one, or a jump.
    pub(crate) fn start_what_waits(&mut self) {
        let (apart, past) = (self.line_apart(), self.past_the_line());
        let was = std::mem::replace(&mut self.line, Line { beat: self.beat, past });
        let crossed = past < was.past - apart / 2.0 || (self.beat - was.beat).abs() >= apart;
        // (The "1" may move while it waits: a bar after the click, the next beat will do.)
        let on_a_beat = self.beat.floor() != was.beat.floor();
        let now = self.launch == Launch::AtOnce || self.quiet;
        let beat = self.beat;
        let due = |asked: f64| crossed || now || on_a_beat && beat - asked >= apart;
        let late = (if crossed { past } else if now { 0.0 } else { beat.fract() }).min(LATE);
        // (The cue first: a clip clicked while it waited goes on top of it.)
        let clips: Vec<Option<Waiting>> = self.layers.iter_mut().map(|l| l.waiting.take()).collect();
        if let Some(w) = self.cue_waits.filter(|w| due(w.asked)) {
            self.do_cue(w.cue, late);
        }
        for (i, w) in clips.into_iter().enumerate() {
            match w {
                Some(w) if due(w.asked) => self.do_next(i, w.next, late),
                w => self.layers[i].waiting = w,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::ClockOut;
    use crate::composition::{Clip, Layer};
    use crate::{Generator, Paint};

    /// Two layers with three clips each, the first playing on the top one, at 120 BPM.
    fn show(launch: Launch) -> Composition {
        let mut c = Composition::new(4, 4, 3);
        for name in ["a", "b"] {
            let mut l = Layer::new(name, 3);
            for i in 0..3 {
                l.clips[i] = Some(Clip::new(format!("{name}{i}"), Generator::Solid { color: Paint::Slot(0) }));
            }
            c.layers.push(l);
        }
        at(&mut c, 100.0, None);
        c.trigger(0, 0);
        c.launch = launch;
        c
    }

    /// The clock at this beat, with the lights a tenth of a beat ahead of what
    /// is heard, as they are drawn. `bar`: beats since the "1", as heard.
    fn at(c: &mut Composition, beat: f64, bar: Option<f64>) {
        c.set_clock_out(&ClockOut { render_beat: beat, analysis_beat: beat - 0.1, tempo: 120.0, steady: true, bar_pos: bar.map(|b| (b - 0.1).rem_euclid(4.0)), ..Default::default() });
    }

    fn run(c: &mut Composition, from: f64, to: f64, bar: Option<f64>) {
        let mut b = from;
        while b < to {
            at(c, b, bar.map(|k| (k + b - from).rem_euclid(4.0)));
            b += 0.045;
        }
    }

    #[test]
    fn a_click_waits_for_the_line_and_what_plays_plays_on() {
        let mut c = show(Launch::Beat);
        run(&mut c, 100.0, 100.5, None);
        c.launch_clip(0, 1);
        assert_eq!((c.layers[0].active, c.layers[0].waiting.map(|w| w.next)), (Some(0), Some(Next { clip: Some(1), level: None })));
        run(&mut c, 100.5, 100.99, None);
        assert_eq!(c.layers[0].active, Some(0));
        run(&mut c, 100.99, 101.1, None);
        assert_eq!((c.layers[0].active, c.layers[0].waiting), (Some(1), None));
        assert!((c.layers[0].trigger_beat - 101.0).abs() < 1e-6, "it starts on the line, whichever frame it was noticed on: {}", c.layers[0].trigger_beat);
    }

    /// The "1" is where the music has it, not where the count of beats does.
    #[test]
    fn the_bar_is_the_musics() {
        let mut c = show(Launch::Bar);
        run(&mut c, 100.0, 100.5, Some(1.0));
        c.launch_clip(0, 2);
        run(&mut c, 100.5, 102.95, Some(1.5));
        assert_eq!(c.layers[0].active, Some(0), "the count's own bar line would be at 104");
        run(&mut c, 102.95, 103.1, Some(3.95));
        assert_eq!(c.layers[0].active, Some(2));
        assert!((c.layers[0].trigger_beat - 103.0).abs() < 1e-6);
        // With no "1" known, it goes by the count.
        let mut c = show(Launch::Bar);
        run(&mut c, 100.0, 101.5, None);
        c.launch_clip(0, 2);
        run(&mut c, 101.5, 103.98, None);
        assert_eq!(c.layers[0].active, Some(0));
        run(&mut c, 103.98, 104.1, None);
        assert_eq!(c.layers[0].active, Some(2));
    }

    /// Hit by hand on the "1", a clip was a moment late for it: it would have
    /// waited a whole bar.
    #[test]
    fn a_click_just_after_the_line_counts_for_it() {
        let mut c = show(Launch::Bar);
        run(&mut c, 99.0, 100.1, Some(3.0));
        at(&mut c, 100.12, Some(0.12));
        c.launch_clip(0, 1);
        assert_eq!((c.layers[0].active, c.layers[0].waiting), (Some(1), None));
        assert!((c.layers[0].trigger_beat - 100.0).abs() < 1e-6);
        at(&mut c, 100.5, Some(0.5));
        c.launch_clip(0, 2);
        assert_eq!(c.layers[0].active, Some(1), "half a beat after it is for the next");
    }

    #[test]
    fn at_once_is_at_once_and_so_it_is_with_no_music() {
        let mut c = show(Launch::AtOnce);
        at(&mut c, 100.5, None);
        c.launch_clip(0, 1);
        assert_eq!(c.layers[0].active, Some(1));
        let mut c = show(Launch::Bar);
        at(&mut c, 100.5, None);
        c.quiet = true;
        c.launch_clip(0, 1);
        assert_eq!(c.layers[0].active, Some(1), "there is no bar to wait for");
    }

    #[test]
    fn a_column_goes_over_together_and_another_click_changes_its_mind() {
        let mut c = show(Launch::Bar);
        run(&mut c, 100.0, 100.6, None);
        c.launch_column(1);
        c.launch_clip(1, 2);
        run(&mut c, 100.6, 103.9, None);
        assert_eq!((c.layers[0].active, c.layers[1].active), (Some(0), None));
        run(&mut c, 103.9, 104.1, None);
        assert_eq!((c.layers[0].active, c.layers[1].active), (Some(1), Some(2)));
        assert_eq!(c.layers[0].trigger_beat, c.layers[1].trigger_beat);
        // An empty slot is nothing to wait for.
        c.layers[0].clips[2] = None;
        c.launch_clip(0, 2);
        assert_eq!(c.layers[0].waiting, None);
    }

    /// A look's level and the layers it stops wait with its clips.
    #[test]
    fn a_level_and_a_stop_wait_as_well() {
        let mut c = show(Launch::Bar);
        c.trigger(1, 0);
        run(&mut c, 100.0, 101.0, None);
        c.play_next(0, Next { clip: Some(1), level: Some(0.4) });
        c.play_next(1, Next::default());
        assert_eq!((c.layers[0].opacity, c.layers[1].active), (1.0, Some(0)));
        run(&mut c, 101.0, 104.1, None);
        assert_eq!((c.layers[0].opacity, c.layers[1].active), (0.4, None));
    }

    /// The clock is put right now and then, by a little, either way: that is not a line.
    #[test]
    fn a_step_back_in_the_beat_is_not_a_line() {
        let mut c = show(Launch::Beat);
        run(&mut c, 100.0, 100.6, None);
        c.launch_clip(0, 1);
        at(&mut c, 100.55, None);
        at(&mut c, 100.50, None);
        assert_eq!(c.layers[0].active, Some(0));
        // A jump to somewhere else altogether is: it doesn't wait for ever.
        at(&mut c, 300.3, None);
        assert_eq!(c.layers[0].active, Some(1));
    }

    /// Kickline may find out while a clip waits that the "1" is two beats from
    /// where it had it. The clip waited for the new one, and then for another:
    /// it never waits longer than a bar.
    #[test]
    fn no_wait_is_longer_than_a_bar_when_the_one_moves() {
        let mut c = show(Launch::Bar);
        run(&mut c, 100.0, 100.5, Some(0.0));
        c.launch_clip(0, 1);
        run(&mut c, 100.5, 103.9, Some(0.5));
        run(&mut c, 103.9, 104.9, Some(1.95));
        assert_eq!(c.layers[0].active, Some(0));
        run(&mut c, 104.9, 105.1, Some(2.95));
        assert_eq!(c.layers[0].active, Some(1), "on the beat after a bar's wait at the latest");
        assert!((c.layers[0].trigger_beat - 105.0).abs() < 1e-6);
    }

    #[test]
    fn how_long_there_is_to_wait_is_known_for_the_picture() {
        let mut c = show(Launch::Bar);
        at(&mut c, 101.0, None);
        assert!((c.into_the_wait() - 0.25).abs() < 1e-6);
        c.launch = Launch::Beat;
        at(&mut c, 101.75, None);
        assert!((c.into_the_wait() - 0.75).abs() < 1e-6);
    }
}
