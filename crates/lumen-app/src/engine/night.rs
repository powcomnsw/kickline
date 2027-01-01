//! What is kept of a night, to look back on: each look and why it came, what
//! was pressed, which track played, where the beat came from. The history of
//! the set is made of it, and the log on disk.

use super::*;
use lumen_core::{ClockSource, Section};

/// One change in what Auto was showing, kept so a night can be reviewed.
#[derive(Clone, Debug)]
pub struct SetEvent {
    /// Seconds since Kickline started.
    pub t: f64,
    pub section: Section,
    pub look: String,
    pub palette: String,
    /// The section just became a drop.
    pub drop: bool,
    /// Why it came on, in words.
    pub why: &'static str,
}

const SET_LOG_MAX: usize = 1500;

/// What was noted last, so that only changes are.
#[derive(Default)]
pub(super) struct Noted {
    part: Option<Section>,
    look: String,
    palette: String,
    /// How often the look was changed without another taking its place, and
    /// how many looks have been put on.
    turn: u8,
    picked: u32,
    track: String,
    /// The track recognised, how sure, and by what.
    lock: Option<(String, &'static str, bool, bool)>,
    beat: ClockSource,
}

impl Engine {
    /// With every step: what is another than it was goes into the history of the set, and the log.
    pub(super) fn note_the_night(&mut self) {
        if self.rehearses {
            return;
        }
        self.note_the_look();
        self.note_the_music();
    }

    fn note_the_look(&mut self) {
        let rt = &self.comp.director_rt;
        if !self.comp.director.on || rt.look_name.is_empty() {
            return;
        }
        let (part, n) = (self.comp.sections.current(), &self.noted);
        let to_log = n.part != Some(part) || n.look != rt.look_name || n.palette != rt.palette_name || n.turn != rt.turn();
        // (The history can be cleared: then it starts with what is on.)
        let before = self.set_log.last();
        let to_history = before.is_none_or(|l| l.section != part || l.look != rt.look_name);
        if !to_log && !to_history {
            return;
        }
        // (One that stays on into the next part, or only gets other colours, wasn't picked for it.)
        let why = match () {
            _ if !to_log || n.picked != rt.picked => rt.why(),
            _ if n.part != Some(part) => "it goes on",
            _ => "colours",
        };
        if to_log {
            let name = crate::names::named(&self.comp, &rt.look_name).unwrap_or_else(|| rt.look_name.clone());
            // ("Drop · Chase" says the part it is for.)
            let of_part = if name.starts_with(part.name()) { String::new() } else { format!("{}: ", part.name()) };
            // (No colours of Auto's while they are locked.)
            let colours = if rt.palette_name.is_empty() { String::new() } else { format!(", {}", rt.palette_name) };
            log::note("look", format!("{of_part}{name}{colours} ({why})"));
        }
        if to_history {
            let drop = part == Section::Drop && before.is_none_or(|l| l.section != part);
            self.set_log.push(SetEvent { t: self.time_s, section: part, look: rt.look_name.clone(), palette: rt.palette_name.clone(), drop, why });
            if self.set_log.len() > SET_LOG_MAX {
                self.set_log.remove(0);
            }
        }
        let n = &mut self.noted;
        (n.part, n.look, n.palette, n.turn, n.picked) = (Some(part), rt.look_name.clone(), rt.palette_name.clone(), rt.turn(), rt.picked);
    }

    fn note_the_music(&mut self) {
        let n = &mut self.noted;
        if n.track != self.track.name {
            n.track = self.track.name.clone();
            log::note("track", format!("{} shows {}", self.track.shown_by, if n.track.is_empty() { "none" } else { &n.track }));
        }
        let lock = self.track.lock.as_ref();
        let of = |l: &crate::rekordbox::Lock| (l.level(), l.by_sound, l.from_deck);
        if n.lock.as_ref().map(|k| (k.0.as_str(), (k.1, k.2, k.3))) != lock.map(|l| (l.track.content_id.as_str(), of(l))) {
            n.lock = lock.map(|l| (l.track.content_id.clone(), l.level(), l.by_sound, l.from_deck));
            log::note("track", lock.map_or("none recognised any more".into(), |l| format!("recognised {} ({})", l.track.label, l.words())));
        }
        let c = &self.clock_out;
        if n.beat != c.source {
            n.beat = c.source;
            let from = match c.source {
                ClockSource::Audio => "the sound",
                ClockSource::Link => "Link",
                ClockSource::Track => "the track",
                ClockSource::Manual => "the typed tempo",
            };
            log::note("beat", format!("from {from}, {:.1} BPM", c.tempo));
        }
    }

    /// Something the user pressed: what it was, what it was on (a scene, a
    /// look) if anything, and what was showing. Without it a burst of looks
    /// can't be told from the engine's own doing afterwards.
    pub fn pressed(&mut self, what: &str, on: &str) {
        let name = crate::names::named(&self.comp, on.strip_prefix("look:").unwrap_or(on)).unwrap_or_else(|| on.to_string());
        log::note("pressed", if on.is_empty() { what.to_string() } else { format!("{what}: {name}") });
        let (section, look) = (self.comp.sections.current().name(), &self.comp.director_rt.look_name);
        if let Some(r) = &mut self.set_rec {
            r.event("press", "", serde_json::json!({ "what": what, "on": (!on.is_empty()).then_some(on), "section": section, "look": look }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Night {
        e: Engine,
        t0: Instant,
        /// What was on after each step, whenever it wasn't what was on before.
        seen: Vec<(Section, String, String, u8)>,
    }

    impl Night {
        /// The demo song on the example stage.
        fn new() -> Night {
            let p = crate::stage::example_show();
            let mut e = Engine::new(p.composition, p.output);
            e.start_demo_audio();
            Night { e, t0: Instant::now(), seen: Vec::new() }
        }

        fn play(&mut self, seconds: f64) {
            for _ in 0..(seconds * 44.0) as u32 {
                self.e.step(1.0 / 44.0, false, self.t0);
                let r = &self.e.comp.director_rt;
                let now = (self.e.comp.sections.current(), r.look_name.clone(), r.palette_name.clone(), r.turn());
                if self.e.comp.director.on && self.seen.last() != Some(&now) {
                    self.seen.push(now);
                }
            }
        }
    }

    fn of(said: &[(&'static str, String)], source: &str) -> Vec<String> {
        said.iter().filter(|s| s.0 == source).map(|s| s.1.clone()).collect()
    }

    /// "Why did it change there?" could only be said of a set that was being
    /// recorded, and not at all once Kickline had closed.
    #[test]
    fn the_log_says_each_look_and_why_it_came() {
        let mut n = Night::new();
        let _ = log::on_disk::said_here();
        n.play(2.0);
        assert_eq!(of(&log::on_disk::said_here(), "look"), [""; 0], "Auto is off");
        n.e.set_auto(true);
        n.play(50.0);
        let said = log::on_disk::said_here();
        let looks = of(&said, "look");
        assert_eq!(looks.len(), n.seen.len(), "one line for each change: {looks:#?} for {:#?}", n.seen);
        assert!(looks.len() >= 3 && looks.iter().any(|l| l.ends_with("(part change)")), "{looks:#?}");
        for (l, s) in looks.iter().zip(&n.seen) {
            // The names as the pages have them, and why.
            let name = crate::names::named(&n.e.comp, &s.1).unwrap();
            let part = if name.starts_with(s.0.name()) { String::new() } else { format!("{}: ", s.0.name()) };
            assert!(l.starts_with(&format!("{part}{name}, {} (", s.2)) && l.ends_with(')') && !l.ends_with("()"), "{l} for {s:?}");
        }
        assert!(n.e.set_log.iter().all(|x| !x.why.is_empty()), "the history has it too");

        // Skip: the press, and what came of it.
        n.e.skip_look();
        n.play(6.0);
        let said = log::on_disk::said_here();
        assert_eq!(of(&said, "pressed"), ["skip"]);
        assert!(of(&said, "look")[0].ends_with("(skip)"), "{said:?}");
        assert_eq!(n.e.set_log.iter().rev().find(|x| x.why == "skip").map(|x| x.why), Some("skip"));
    }

    /// Held, a look stays on into the next parts: it wasn't picked for them, and the log doesn't say so.
    #[test]
    fn a_look_that_is_held_goes_on_into_the_next_part() {
        let mut n = Night::new();
        n.e.set_auto(true);
        n.play(5.0);
        n.e.set_hold(true);
        let _ = log::on_disk::said_here();
        n.play(40.0);
        let held = of(&log::on_disk::said_here(), "look");
        assert!(!held.is_empty() && held.iter().all(|l| l.ends_with("(it goes on)")), "{held:#?}");
        n.e.set_hold(false);
        n.play(1.0);
        assert!(of(&log::on_disk::said_here(), "look")[0].ends_with("(hold released)"));
    }

    /// The history can be cleared: what is on now starts it again, and isn't said twice.
    #[test]
    fn a_history_that_is_cleared_starts_with_what_is_on() {
        let mut n = Night::new();
        n.e.set_auto(true);
        n.play(5.0);
        let _ = log::on_disk::said_here();
        n.e.set_log.clear();
        n.play(0.1);
        assert_eq!(n.e.set_log.len(), 1);
        assert_eq!(of(&log::on_disk::said_here(), "look"), [""; 0]);
    }

    /// The track is how a moment of the night is found again.
    #[test]
    fn it_says_the_track_and_where_the_beat_comes_from() {
        let mut n = Night::new();
        let _ = log::on_disk::said_here();
        n.play(20.0);
        let said = log::on_disk::said_here();
        assert!(of(&said, "beat").iter().any(|l| l.starts_with("from the sound, ")), "{said:?}");
        assert_eq!(of(&said, "track"), [""; 0]);
        (n.e.track.name, n.e.track.shown_by) = ("Some track".into(), "Mixxx");
        n.play(1.0);
        n.e.track.name.clear();
        n.play(1.0);
        assert_eq!(of(&log::on_disk::said_here(), "track"), ["Mixxx shows Some track", "Mixxx shows none"]);
    }

    /// The player on the parts page has lights of its own, to show what they
    /// would do. They wrote "source: the player" and "first look" into the log
    /// of the set that was playing.
    #[test]
    fn a_try_beside_the_set_writes_nothing() {
        let mut n = Night::new();
        n.e.rehearses = true;
        n.e.set_auto(true);
        let _ = log::on_disk::said_here();
        n.e.start_demo_audio();
        n.play(20.0);
        n.e.hand.set_blackout(true);
        n.play(0.1);
        let said = log::on_disk::said_here();
        assert!(n.seen.len() > 1 && said.is_empty(), "{said:?}");
    }

    #[test]
    fn locked_colours_are_in_the_log_and_not_an_empty_name() {
        let mut n = Night::new();
        let _ = log::on_disk::said_here();
        n.e.lock_colours(true);
        n.e.set_auto(true);
        n.play(3.0);
        let said = log::on_disk::said_here();
        assert_eq!(of(&said, "pressed"), ["lock colours: on", "auto on"]);
        assert!(of(&said, "look").iter().all(|l| !l.contains(",  (") && !l.contains(", (")), "{said:?}");
        n.e.lock_colours(false);
        assert!(n.e.comp.director.palettes);
    }

    /// Blackout, a light test: who had the lights is in it, and what was pressed in full.
    #[test]
    fn it_says_who_has_the_lights_and_what_was_pressed() {
        let mut n = Night::new();
        n.e.set_auto(true);
        n.play(1.0);
        let _ = log::on_disk::said_here();
        n.e.hand.set_blackout(true);
        n.play(0.1);
        n.e.hand.set_blackout(false);
        n.play(0.1);
        n.e.play_scene("drop-chase");
        n.e.set_hold(true);
        let said = log::on_disk::said_here();
        assert_eq!(of(&said, "lights"), ["now with the blackout", "now with the show"]);
        let name = crate::names::named(&n.e.comp, "drop-chase").unwrap();
        assert_eq!(of(&said, "pressed"), [format!("scene: {name}"), "hold".to_string()]);
    }
}
