//! Working out the style of music (Auto-detect in the style menu), so the
//! song's parts are judged and the looks paced the way that music moves.
//!
//! The clues, best first: the genre tag rekordbox has for the track; the
//! tempo it's playing at; and how often the kick lands (on every beat for
//! house, techno, trance and hard dance; about every other beat for drum &
//! bass and hip-hop). A word in the title helps where the tempo could be that
//! style's, and never against it. The kick is counted only in grooves and
//! drops, so a long breakdown doesn't make a four-to-the-floor track look
//! sparse. And a style changes only once the clues have agreed on another for
//! sixteen bars (see `Settled`).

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
    /// The track's title (it often says the style when the tag is empty).
    pub title: Option<String>,
    /// Kicks heard on a beat, and between beats (on the "and").
    pub on_beat: f32,
    pub off_beat: f32,
}

/// Beats of groove or drop to hear before deciding from the sound.
pub const ENOUGH_BEATS: f32 = 64.0;

/// Beats the same other style has to be the guess before the style changes:
/// sixteen bars. (A hardstyle track that slows down for a stretch had a house
/// track's tempo for 47 beats.)
pub const AGREED_BEATS: f32 = 64.0;

/// How far a deck may have sped a track up or slowed it down, and still be
/// heard as that track's own tempo (a deck's usual reach is 8%).
const PITCHED: f64 = 0.12;

/// Whether the tempo heard can be the logged track's own (its tempo may be
/// written down at half or double). With no track logged there is nothing to
/// hold it against.
pub fn own_tempo(heard: f64, logged: Option<f64>) -> bool {
    logged.is_none_or(|own| [0.5, 1.0, 2.0].iter().any(|m| (heard * m / own - 1.0).abs() <= PITCHED))
}

/// The tempos at which a word in a title may name this style. Wider than the
/// style is usually played at (a deck pitches), and up to where another begins.
fn could_be(g: Genre, tempo: f64) -> bool {
    let (from, to) = match g {
        Genre::House => (105.0, 135.0),
        Genre::Techno => (115.0, 145.0),
        Genre::Edm => (105.0, 145.0),
        Genre::Trance => (120.0, 145.0),
        Genre::HardDance => (135.0, 260.0),
        Genre::DrumAndBass => (155.0, 190.0),
        Genre::HipHop => (50.0, 110.0),
    };
    (from..to).contains(&tempo)
}

/// Whether to go over to another style: only when the guess has been that one
/// for `AGREED_BEATS`. In the set of 24 December one word put the style wrong
/// at once and for four minutes; in the one before it a slow stretch did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settled {
    /// The other style the guess is leaning to, and the beats it has been.
    leaning: Option<(Genre, f32)>,
}

impl Settled {
    /// The guess now, `beats` on from the last, and the style that is on.
    /// True once it is settled: it is the one that is on already, or another
    /// that has been the guess for long enough. (While there is no guess the
    /// lean stays as it is: no opinion is neither agreement nor disagreement.)
    pub fn hear(&mut self, now: Genre, guess: Genre, beats: f32) -> bool {
        if guess == now {
            self.leaning = None;
            return true;
        }
        let so_far = self.leaning.filter(|l| l.0 == guess).map_or(0.0, |l| l.1) + beats;
        self.leaning = Some((guess, so_far));
        so_far >= AGREED_BEATS
    }
}

impl Evidence {
    pub fn kicks_per_beat(&self) -> f32 {
        if self.beats > 0.0 { self.kicks / self.beats } else { 0.0 }
    }
}

/// A style from a genre tag, when the tag says.
pub fn from_tag(tag: &str) -> Option<Genre> {
    let t = tag.to_lowercase();
    from_words(|w| t.contains(w))
}

/// A style from a track's title: the same words, but whole words only
/// ("Brave" isn't rave). Underscores and brackets count as spaces.
pub fn from_title(title: &str) -> Option<Genre> {
    let words: String = title.to_lowercase().chars().map(|c| if c.is_alphanumeric() || c == '&' { c } else { ' ' }).collect();
    let padded = format!(" {} ", words.split_whitespace().collect::<Vec<_>>().join(" "));
    from_words(|w| padded.contains(&format!(" {w} ")))
}

fn from_words(found: impl Fn(&str) -> bool) -> Option<Genre> {
    let has = |words: &[&str]| words.iter().any(|w| found(w));
    if has(&["hardstyle", "uptempo", "hard dance", "harddance", "hardcore", "hard techno", "hardtechno", "hypertechno", "hyper techno", "hardtek", "hard tek", "tekno", "frenchcore", "gabber", "rawstyle", "rave", "jumpstyle", "hard trance"]) {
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

/// The style the clues point to, and the reason in words. None until there's enough to go by.
pub fn guess(e: &Evidence) -> Option<(Genre, String)> {
    if let Some(g) = e.tag.as_deref().and_then(from_tag) {
        return Some((g, format!("rekordbox's genre tag \"{}\"", e.tag.as_deref().unwrap_or(""))));
    }
    let title = e.title.as_deref().and_then(from_title);
    match title {
        // "Techno" in a title at hard dance speeds is hard techno.
        Some(Genre::Techno) if e.tempo >= 145.0 => return Some((Genre::HardDance, format!("the title, at {:.0} BPM", e.tempo))),
        // (Drum & bass shares its tempos with hard dance: there the kick has a say first, below.)
        // (Hardcore is often written down at half its tempo.)
        Some(Genre::HardDance) if could_be(Genre::HardDance, e.tempo * 2.0) && e.tempo < 110.0 => return Some((Genre::HardDance, "the title".to_string())),
        Some(g) if g != Genre::DrumAndBass && could_be(g, e.tempo) => return Some((g, "the title".to_string())),
        _ => {}
    }
    if e.beats < ENOUGH_BEATS || e.tempo <= 0.0 {
        return None;
    }
    // (A tempo is followed to a few tenths: 144.7 is a track at 145.)
    let (t, k) = (e.tempo.round(), e.kicks_per_beat());
    // Four to the floor: a kick on most beats, or (when some kicks are
    // missed, as on loud fast tracks) the kicks that are heard all land on
    // a beat. Drum & bass puts kicks between the beats.
    let placed = e.on_beat + e.off_beat;
    let off_share = if placed >= 16.0 { e.off_beat / placed } else { f32::NAN };
    let on_the_beat = off_share < 0.15;
    let steady = k >= 0.7 || on_the_beat;
    // Drum & bass needs clear proof, since fast hard dance loses kicks too:
    // kicks plainly between the beats. Few kicks heard is no proof at any
    // speed (hard dance was heard at 0.2 a beat at 163 and at 180 BPM).
    let drum_and_bass_shown = off_share >= 0.3;
    if title == Some(Genre::DrumAndBass) && could_be(Genre::DrumAndBass, t) && !steady {
        return Some((Genre::DrumAndBass, format!("the title, and {k:.1} kicks a beat")));
    }
    let why = if on_the_beat && k < 0.7 {
        format!("{t:.0} BPM, kicks on the beat ({k:.1} heard a beat)")
    } else {
        format!("{t:.0} BPM, {k:.1} kicks a beat")
    };
    let g = if t < 105.0 {
        Genre::HipHop
    } else if t >= 160.0 && !steady && drum_and_bass_shown {
        Genre::DrumAndBass
    } else if t >= 145.0 || (t >= 140.0 && steady) {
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
    Some((g, why))
}

/// The slowest a track without a word on its style is still a slow one in a hard dance set.
const SLOW_IN_A_HARD_SET: f64 = 132.0;

/// The style the clues point to while `now` is on. On Hard dance a track at
/// 132 to 144 BPM is a slower one in the same set, unless its tag or its title
/// says what it is: the tempo and a steady kick alone also fit trance.
pub fn guess_from(now: Genre, e: &Evidence) -> Option<(Genre, String)> {
    let (g, why) = guess(e)?;
    let said = e.tag.as_deref().and_then(from_tag) == Some(g) || e.title.as_deref().and_then(from_title) == Some(g);
    if now == Genre::HardDance && matches!(g, Genre::Trance | Genre::Edm) && e.tempo.round() >= SLOW_IN_A_HARD_SET && !said {
        return Some((now, why));
    }
    Some((g, why))
}

/// The style for a track that has just started, when the one that is on is
/// never played at its tempo: no need to hear it out first. (`e`: its title,
/// its tag and its tempo.) None when the style that is on could be right.
pub fn at_once(now: Genre, e: &Evidence) -> Option<(Genre, String)> {
    // (Nor when it could at twice the tempo: that may be written down at half.)
    if e.tempo <= 20.0 || could_be(now, e.tempo) || e.tempo < 110.0 && could_be(now, e.tempo * 2.0) && now == Genre::HardDance {
        return None;
    }
    // (As if heard with a kick on every beat, which most of it has. What it
    // really has is still listened for, and has the last word.)
    let (g, _) = guess_from(now, &Evidence { beats: ENOUGH_BEATS, kicks: ENOUGH_BEATS, on_beat: ENOUGH_BEATS, off_beat: 0.0, ..e.clone() })?;
    (g != now).then(|| (g, format!("a track at {:.0} BPM", e.tempo)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(tempo: f64, kicks_per_beat: f32) -> Evidence {
        Evidence { tempo, beats: 80.0, kicks: 80.0 * kicks_per_beat, ..Default::default() }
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
        // At 170 and up, few kicks heard isn't proof of drum & bass: loud hard
        // dance measured 0.2-0.6 a beat there in the recorded sets. Kicks
        // between the beats are (see the test below).
        assert_eq!(guess(&heard(174.0, 0.4)).unwrap().0, Genre::HardDance);
        assert_eq!(guess(&heard(174.0, 0.55)).unwrap().0, Genre::HardDance);
        // Nor below it: a fifth recorded set was called drum & bass twice, at
        // 163 and 160 BPM with 0.2 and 0.4 kicks a beat heard.
        assert_eq!(guess(&heard(163.0, 0.2)).unwrap().0, Genre::HardDance);
        assert_eq!(guess(&heard(160.4, 0.4)).unwrap().0, Genre::HardDance);
        // Fast but four to the floor is hard dance, not drum & bass.
        assert_eq!(guess(&heard(170.0, 0.9)).unwrap().0, Genre::HardDance);
        assert_eq!(guess(&heard(138.0, 0.9)).unwrap().0, Genre::Trance);
        assert_eq!(guess(&heard(128.0, 0.95)).unwrap().0, Genre::Edm);
        assert_eq!(guess(&heard(122.0, 0.95)).unwrap().0, Genre::House);
        assert_eq!(guess(&heard(92.0, 0.4)).unwrap().0, Genre::HipHop);
        assert!(guess(&heard(156.6, 0.95)).unwrap().1.contains("157 BPM"));
    }

    /// From a live report: hard techno at 175 with half its kicks missed was
    /// called drum & bass. Missed kicks still land on the beat; drum & bass
    /// has kicks between the beats.
    #[test]
    fn missed_kicks_on_the_beat_are_not_drum_and_bass() {
        let e = |on: f32, off: f32| Evidence { tempo: 175.0, beats: 80.0, kicks: on + off, on_beat: on, off_beat: off, ..Default::default() };
        assert_eq!(guess(&e(40.0, 2.0)).unwrap().0, Genre::HardDance, "half the kicks, all on the beat");
        assert_eq!(guess(&e(24.0, 16.0)).unwrap().0, Genre::DrumAndBass, "kicks between the beats");
        assert!(guess(&e(40.0, 2.0)).unwrap().1.contains("on the beat"));
    }

    /// From a live report: hard techno at 177 with 0.6 kicks a beat heard was
    /// called drum & bass. Above 160 BPM, drum & bass needs clear proof:
    /// kicks plainly between the beats, or very few kicks.
    #[test]
    fn fast_hard_techno_with_some_kicks_off_is_not_drum_and_bass() {
        let e = |k: f32, on: f32, off: f32| Evidence { tempo: 177.0, beats: 80.0, kicks: 80.0 * k, on_beat: on, off_beat: off, ..Default::default() };
        assert_eq!(guess(&e(0.6, 30.0, 8.0)).unwrap().0, Genre::HardDance, "a few kicks timed late");
        assert_eq!(guess(&e(0.6, 0.0, 0.0)).unwrap().0, Genre::HardDance, "placement unknown");
        assert_eq!(guess(&e(0.5, 24.0, 16.0)).unwrap().0, Genre::DrumAndBass, "plainly between the beats");
        // From a third recording: at 180 BPM only 0.2 kicks a beat were heard
        // in a hard dance track. Few kicks alone isn't proof any more.
        assert_eq!(guess(&e(0.2, 0.0, 0.0)).unwrap().0, Genre::HardDance, "very few kicks heard");
        let title = Evidence { title: Some("this_is_the_life_(Hypertechno)_320k".into()), tempo: 190.0, ..Default::default() };
        assert_eq!(guess(&title).unwrap().0, Genre::HardDance);
        assert_eq!(from_title("Hyper Techno Anthem"), Some(Genre::HardDance));
    }

    /// From a second recorded set: at 157-158 BPM with half the kicks heard
    /// it chose EDM / Festival, and "Techno Remix" titles mean hard techno at
    /// those speeds. From 145 BPM it's hard dance unless drum & bass is shown.
    #[test]
    fn from_145_bpm_its_hard_dance_unless_drum_and_bass_is_shown() {
        let e = |t: f64, k: f32| Evidence { tempo: t, beats: 80.0, kicks: 80.0 * k, ..Default::default() };
        assert_eq!(guess(&e(157.0, 0.5)).unwrap().0, Genre::HardDance);
        assert_eq!(guess(&e(146.0, 0.55)).unwrap().0, Genre::HardDance);
        assert_eq!(guess(&e(138.0, 0.9)).unwrap().0, Genre::Trance, "below 145 as before");
        let remix = Evidence { title: Some("Sara_perche_ti_amo_(Techno_Remix)_320k".into()), tempo: 157.0, ..Default::default() };
        assert_eq!(guess(&remix).unwrap().0, Genre::HardDance);
        let slow = Evidence { title: Some("Night (Techno Mix)".into()), tempo: 128.0, ..Default::default() };
        assert_eq!(guess(&slow).unwrap().0, Genre::Techno);
    }

    /// From three sets: "Hip-hop" for Not For Me (Uptempo), hardcore at 200
    /// BPM that rekordbox has written down at 100. Half a hard dance tempo is
    /// no reason to leave hard dance, and the title says what it is.
    #[test]
    fn uptempo_written_down_at_half_its_tempo_is_not_hip_hop() {
        let e = |title: &str, beats: f32| Evidence { title: Some(title.into()), tempo: 100.0, beats, kicks: beats * 0.9, ..Default::default() };
        let track = "Unicorn On Ketamine - Not For Me (Uptempo)";
        assert_eq!(guess(&e(track, 80.0)).unwrap().0, Genre::HardDance);
        assert_eq!(at_once(Genre::HardDance, &e(track, 0.0)), None, "it stays");
        assert_eq!(at_once(Genre::House, &e(track, 0.0)).unwrap().0, Genre::HardDance);
        assert_eq!(at_once(Genre::HardDance, &e("No Name", 0.0)), None, "nothing says it isn't at 200: hear it out");
        assert_eq!(guess(&e("No Name", 80.0)).unwrap().0, Genre::HipHop, "as it is heard");
    }

    /// From two sets: Just Fine and Eravamo 3 Ragazzi, both at 145 BPM, came
    /// out as hard dance or festival EDM by a tenth of a beat a minute.
    #[test]
    fn a_hair_under_145_is_145() {
        let e = |tempo: f64| Evidence { tempo, beats: 80.0, kicks: 80.0 * 0.6, ..Default::default() };
        assert_eq!(guess(&e(144.7)).unwrap().0, Genre::HardDance);
        assert_eq!(guess(&e(145.1)).unwrap().0, Genre::HardDance);
        assert_eq!(guess(&e(143.0)).unwrap().0, Genre::Edm);
    }

    /// From the set of 25 December: TNT - 2005, hardstyle at 160 BPM, came in
    /// after a track at 136 and still had the lights on Trance 50 seconds
    /// later. No trance is played at 160: that needs no listening to.
    #[test]
    fn a_track_too_fast_for_the_style_that_is_on_changes_it_at_once() {
        let t = |title: &str, tempo: f64| Evidence { title: Some(title.into()), tempo, ..Default::default() };
        let (g, why) = at_once(Genre::Trance, &t("TNT - 2005 (Official Hardstyle Video)", 160.0)).unwrap();
        assert_eq!(g, Genre::HardDance);
        assert!(why.contains("160 BPM"), "{why}");
        assert_eq!(at_once(Genre::Edm, &t("Awake Me (Intents Festival Anthem)", 160.0)).unwrap().0, Genre::HardDance);
        // Down again just as soon.
        assert_eq!(at_once(Genre::HardDance, &t("Rap Das Armas", 128.0)).unwrap().0, Genre::Edm);
        // Where the style that is on could be right, it is left to be heard out.
        assert_eq!(at_once(Genre::HardDance, &t("Just Fine", 145.0)), None);
        assert_eq!(at_once(Genre::HardDance, &t("The Funkiness of You", 136.0)), None);
        assert_eq!(at_once(Genre::DrumAndBass, &t("Any", 174.0)), None);
        assert_eq!(at_once(Genre::Trance, &t("Any", 0.0)), None, "no tempo yet");
    }

    /// From two sets of 26 December: The Funkiness of You, at 136 BPM between
    /// hardstyle tracks, came in at 134.6 for a second and had the lights on
    /// Trance, until he put them back on Hard dance by hand.
    #[test]
    fn a_slower_track_in_a_hard_dance_set_stays_hard_dance() {
        let e = |title: &str, tempo: f64, beats: f32| Evidence { title: Some(title.into()), tempo, beats, kicks: beats * 0.8, ..Default::default() };
        let track = "Chaah - The Funkiness of You (Groove Gangsters Mix Edit)";
        assert_eq!(at_once(Genre::HardDance, &e(track, 134.6, 0.0)), None);
        assert_eq!(guess_from(Genre::HardDance, &e(track, 136.0, 80.0)).unwrap().0, Genre::HardDance, "nor later on, once it is heard");
        assert_eq!(guess_from(Genre::HardDance, &Evidence { kicks: 40.0, ..e(track, 136.0, 80.0) }).unwrap().0, Genre::HardDance, "with half its kicks heard");
        // With any other style on, or a word that says so, it is trance.
        assert_eq!(guess_from(Genre::House, &e(track, 136.0, 80.0)).unwrap().0, Genre::Trance);
        assert_eq!(guess_from(Genre::HardDance, &e("Sunrise (Trance Mix)", 136.0, 80.0)).unwrap().0, Genre::Trance);
        // Well below, it isn't a hard dance track any more.
        assert_eq!(guess_from(Genre::HardDance, &e(track, 128.0, 80.0)).unwrap().0, Genre::Edm);
    }

    /// The user's titles say the style when the genre tag is empty.
    #[test]
    fn the_title_decides_when_there_is_no_tag() {
        let e = |title: &str| Evidence { title: Some(title.into()), tempo: 140.0, ..Default::default() };
        assert_eq!(guess(&e("Te_Voy_A_Hacer_Bailar_Toda_La_Noche_(Hardtechno,_Hardtek)_320k")).unwrap().0, Genre::HardDance);
        assert_eq!(guess(&e("A.S.H_-_Morgen_kommt_Nie!_(Techno)_320k")).unwrap().0, Genre::Techno);
        assert!(guess(&e("Gybz - Something (Techno Remix)")).unwrap().1.contains("title"));
        // Whole words only in titles: "Brave" isn't rave, "Trapped" isn't trap.
        assert_eq!(guess(&e("Brave New World")), None);
        assert_eq!(guess(&e("Trapped_in_the_Grave_320k")), None);
        // A tag beats the title.
        let both = Evidence { tag: Some("Drum & Bass".into()), title: Some("Night (Techno Mix)".into()), ..Default::default() };
        assert_eq!(guess(&both).unwrap().0, Genre::DrumAndBass);
        assert_eq!(from_tag("Hardtechno"), Some(Genre::HardDance));
        assert_eq!(from_tag("Hardtek"), Some(Genre::HardDance));
    }

    /// From the set of 24 December: "EDM / Festival", from the title, for a
    /// hardstyle track at 160 BPM that is the anthem of a festival. It was
    /// held for four minutes. A title's word counts only where the tempo
    /// could be that style's.
    #[test]
    fn the_intents_festival_anthem_at_160_bpm_is_not_festival_edm() {
        let title = "Vertile & The Saints - Awake Me (Official Intents Festival 2026 Anthem)";
        let e = |tempo: f64, beats: f32| Evidence { title: Some(title.into()), tempo, beats, kicks: beats * 0.6, ..Default::default() };
        assert_eq!(guess(&e(160.0, 0.0)), None, "nothing heard yet: the title alone says nothing here");
        assert_eq!(guess(&e(160.0, 80.0)).unwrap().0, Genre::HardDance);
        assert_eq!(guess(&e(150.0, 80.0)).unwrap().0, Genre::HardDance);
        // The same word at a tempo such music has is worth having.
        assert_eq!(guess(&e(128.0, 0.0)).unwrap().0, Genre::Edm);
        assert_eq!(guess(&e(0.0, 0.0)), None, "no tempo yet: nothing to hold the word against");
    }

    /// From two sets: "Hip-hop" for Rap Das Armas, a club track at 128 BPM.
    #[test]
    fn rap_das_armas_at_128_bpm_is_not_hip_hop() {
        let title = "Cidinho & Doca - Rap Das Armas (Parapapapa) Official Video HD";
        let e = |tempo: f64, beats: f32| Evidence { title: Some(title.into()), tempo, beats, kicks: beats * 0.6, ..Default::default() };
        assert_eq!(guess(&e(128.0, 0.0)), None);
        assert_eq!(guess(&e(128.0, 80.0)).unwrap().0, Genre::Edm, "by what is heard");
        assert_eq!(guess(&e(155.0, 80.0)).unwrap().0, Genre::HardDance, "and a hard edit of it is hard dance");
        assert_eq!(guess(&e(90.0, 0.0)).unwrap().0, Genre::HipHop, "at 90 BPM the word is right");
    }

    /// Two fast styles share their tempos: at 160 BPM and up, "Drum" in a
    /// title waits for what is heard, and a kick on every beat speaks against it.
    #[test]
    fn a_drum_in_the_title_of_a_four_to_the_floor_track_is_not_drum_and_bass() {
        let e = |beats: f32, k: f32| Evidence { title: Some("The Drum (Extended Mix)".into()), tempo: 165.0, beats, kicks: beats * k, ..Default::default() };
        assert_eq!(guess(&e(0.0, 0.0)), None);
        assert_eq!(guess(&e(80.0, 0.9)).unwrap().0, Genre::HardDance);
        assert_eq!(guess(&e(80.0, 0.45)).unwrap().0, Genre::DrumAndBass);
    }

    /// From the set before it: Fight For Something, a hardstyle track at 150
    /// BPM, slows to 111 for its second half-minute, and was "House" from
    /// there to the end of the next track. The tempo was a house track's for
    /// 47 beats.
    #[test]
    fn a_style_changes_only_when_the_guess_holds_for_sixteen_bars() {
        let mut s = Settled::default();
        let mut play = |guess: Genre, beats: u32| (0..beats * 20).filter(|_| s.hear(Genre::HardDance, guess, 0.05)).count() > 0;
        assert!(!play(Genre::House, 47), "a slow stretch of 47 beats");
        assert!(play(Genre::HardDance, 4), "back at its own tempo: the style that is on, at once");
        assert!(!play(Genre::House, 47), "the second time starts from nothing");
        assert!(!play(Genre::Trance, 47), "and so does another style");
        assert!(play(Genre::Trance, 20), "sixteen bars of agreement in all");
    }

    /// The tempo heard has to be the logged track's, sped up or slowed down
    /// within a deck's reach: Fight For Something is logged at 148.5, and at
    /// 111 something else is being heard (its slow stretch, or a track that
    /// rekordbox hasn't logged yet). Neither is evidence of its style.
    #[test]
    fn a_tempo_that_is_not_the_logged_tracks_says_nothing_of_its_style() {
        assert!(!own_tempo(111.0, Some(148.51)) && !own_tempo(128.0, Some(159.15)));
        assert!(own_tempo(150.3, Some(148.51)) && own_tempo(160.0, Some(148.51)), "pitched up by eight percent");
        assert!(own_tempo(150.0, Some(75.0)) && own_tempo(87.5, Some(175.0)), "logged at half or double");
        assert!(own_tempo(111.0, None), "nothing logged: the sound is all there is");
    }

    #[test]
    fn it_waits_for_enough_music() {
        assert_eq!(guess(&Evidence { tempo: 156.0, beats: 20.0, kicks: 20.0, ..Default::default() }), None);
        assert_eq!(guess(&Evidence { tempo: 0.0, beats: 100.0, kicks: 100.0, ..Default::default() }), None);
    }
}
