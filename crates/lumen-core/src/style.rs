//! Working out the style of music (Auto-detect in the style menu), so the
//! song's parts are judged and the looks paced the way that music moves.
//!
//! Three clues, best first: the genre tag rekordbox has for the track; the
//! tempo it's playing at; and how often the kick lands (on every beat for
//! house, techno, trance and hard dance; about every other beat for drum &
//! bass and hip-hop). The kick is counted only in grooves and drops, so a
//! long breakdown doesn't make a four-to-the-floor track look sparse.

use crate::director::Genre;

/// What's been heard of a track so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Evidence {
    /// The tempo it's playing at.
    pub tempo: f64,
    /// Beats heard in grooves and drops, and kicks in them.
    pub beats: f32,
    pub kicks: f32,
    /// rekordbox's genre tag for the track, if it has one.
    pub tag: Option<String>,
}

/// Beats of groove or drop to hear before deciding from the sound.
pub const ENOUGH_BEATS: f32 = 64.0;

impl Evidence {
    pub fn kicks_per_beat(&self) -> f32 {
        if self.beats > 0.0 { self.kicks / self.beats } else { 0.0 }
    }
}

/// A style from a genre tag, when the tag says.
pub fn from_tag(tag: &str) -> Option<Genre> {
    let t = tag.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
    if has(&["hardstyle", "hard dance", "harddance", "hardcore", "hard techno", "frenchcore", "gabber", "rawstyle", "rave", "jumpstyle", "hard trance"]) {
        Some(Genre::HardDance)
    } else if has(&["drum", "dnb", "d&b", "jungle", "neurofunk", "liquid funk"]) {
        Some(Genre::DrumAndBass)
    } else if has(&["hip hop", "hip-hop", "hiphop", "rap", "trap", "r&b", "rnb", "grime"]) {
        Some(Genre::HipHop)
    } else if has(&["trance", "psytrance", "psy"]) {
        Some(Genre::Trance)
    } else if has(&["techno"]) {
        Some(Genre::Techno)
    } else if has(&["house", "garage", "disco"]) {
        Some(Genre::House)
    } else if has(&["edm", "big room", "electro", "dubstep", "festival", "bass", "future"]) {
        Some(Genre::Edm)
    } else {
        None
    }
}

/// The style, and the reason in words. None until there's enough to go by.
pub fn guess(e: &Evidence) -> Option<(Genre, String)> {
    if let Some(g) = e.tag.as_deref().and_then(from_tag) {
        return Some((g, format!("rekordbox's genre tag \"{}\"", e.tag.as_deref().unwrap_or(""))));
    }
    if e.beats < ENOUGH_BEATS || e.tempo <= 0.0 {
        return None;
    }
    let (t, k) = (e.tempo, e.kicks_per_beat());
    let steady = k >= 0.7;
    let g = if t < 105.0 {
        Genre::HipHop
    } else if t >= 160.0 && !steady {
        Genre::DrumAndBass
    } else if t >= 140.0 && steady {
        Genre::HardDance
    } else if t >= 132.0 && steady {
        Genre::Trance
    } else if t >= 126.0 {
        Genre::Edm
    } else if t >= 110.0 {
        Genre::House
    } else {
        Genre::Edm
    };
    Some((g, format!("{t:.0} BPM, {k:.1} kicks a beat")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(tempo: f64, kicks_per_beat: f32) -> Evidence {
        Evidence { tempo, beats: 80.0, kicks: 80.0 * kicks_per_beat, tag: None }
    }

    #[test]
    fn the_tag_decides_when_there_is_one() {
        assert_eq!(from_tag("Hardstyle"), Some(Genre::HardDance));
        assert_eq!(from_tag("Drum & Bass"), Some(Genre::DrumAndBass));
        assert_eq!(from_tag("Tech House"), Some(Genre::House));
        assert_eq!(from_tag("Hard Techno"), Some(Genre::HardDance));
        assert_eq!(from_tag("Melodic Techno"), Some(Genre::Techno));
        assert_eq!(from_tag("Psytrance"), Some(Genre::Trance));
        assert_eq!(from_tag("Italian pop"), None);
        let e = Evidence { tag: Some("Hardstyle".into()), ..Default::default() };
        assert_eq!(guess(&e).map(|g| g.0), Some(Genre::HardDance), "the tag needs no listening");
    }

    #[test]
    fn tempo_and_kicks_decide_otherwise() {
        // The user's sets: hardstyle and rave played at 150 to 160, a kick on every beat.
        assert_eq!(guess(&heard(156.6, 0.95)).unwrap().0, Genre::HardDance);
        assert_eq!(guess(&heard(174.0, 0.5)).unwrap().0, Genre::DrumAndBass);
        // Fast but four to the floor is hard dance, not drum & bass.
        assert_eq!(guess(&heard(170.0, 0.9)).unwrap().0, Genre::HardDance);
        assert_eq!(guess(&heard(138.0, 0.9)).unwrap().0, Genre::Trance);
        assert_eq!(guess(&heard(128.0, 0.95)).unwrap().0, Genre::Edm);
        assert_eq!(guess(&heard(122.0, 0.95)).unwrap().0, Genre::House);
        assert_eq!(guess(&heard(92.0, 0.4)).unwrap().0, Genre::HipHop);
        assert!(guess(&heard(156.6, 0.95)).unwrap().1.contains("157 BPM"));
    }

    #[test]
    fn it_waits_for_enough_music() {
        assert_eq!(guess(&Evidence { tempo: 156.0, beats: 20.0, kicks: 20.0, tag: None }), None);
        assert_eq!(guess(&Evidence { tempo: 0.0, beats: 100.0, kicks: 100.0, tag: None }), None);
    }
}
