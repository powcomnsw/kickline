//! rekordbox's analysis files (ANLZ0000.DAT / .EXT): the beat grid and the
//! phrases (intro, up, down, chorus, outro...) rekordbox found in a track.
//!
//! Layout from Deep Symmetry's crate-digger (`rekordbox_anlz.ksy`) and
//! pyrekordbox: a "PMAI" header, then tagged sections; every number is
//! big-endian. The phrase tag (PSSI) can be scrambled with a known XOR
//! pattern, which is undone here.

use crate::sections::Section;

/// One beat of rekordbox's grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridBeat {
    /// 1 to 4: where the beat sits in its bar (1 is the downbeat).
    pub in_bar: u16,
    pub bpm: f32,
    /// When it plays, from the start of the track.
    pub ms: u32,
}

/// The overall feel rekordbox gave the track; it decides what the phrase numbers mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    High,
    Mid,
    Low,
}

/// The kind of a phrase, as rekordbox shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhraseKind {
    Intro,
    Up,
    Down,
    Chorus,
    Verse(u8),
    Bridge,
    Outro,
    Unknown(u16),
}

impl PhraseKind {
    fn from(mood: Mood, id: u16) -> Self {
        use PhraseKind::*;
        match (mood, id) {
            (_, 1) => Intro,
            (Mood::High, 2) => Up,
            (Mood::High, 3) => Down,
            (Mood::High, 5) => Chorus,
            (Mood::High, 6) => Outro,
            (Mood::Mid, 2..=7) => Verse((id - 1) as u8),
            (Mood::Low, 2..=4) => Verse(1),
            (Mood::Low, 5..=7) => Verse(2),
            (Mood::Mid | Mood::Low, 8) => Bridge,
            (Mood::Mid | Mood::Low, 9) => Chorus,
            (Mood::Mid | Mood::Low, 10) => Outro,
            _ => Unknown(id),
        }
    }

    pub fn name(self) -> String {
        match self {
            PhraseKind::Intro => "Intro".into(),
            PhraseKind::Up => "Up".into(),
            PhraseKind::Down => "Down".into(),
            PhraseKind::Chorus => "Chorus".into(),
            PhraseKind::Verse(n) => format!("Verse {n}"),
            PhraseKind::Bridge => "Bridge".into(),
            PhraseKind::Outro => "Outro".into(),
            PhraseKind::Unknown(n) => format!("Phrase {n}"),
        }
    }

    /// The part of the song Kickline's looks are written for.
    pub fn section(self) -> Section {
        match self {
            PhraseKind::Up => Section::BuildUp,
            PhraseKind::Chorus => Section::Drop,
            PhraseKind::Down | PhraseKind::Bridge => Section::Melodic,
            PhraseKind::Intro | PhraseKind::Outro | PhraseKind::Verse(_) | PhraseKind::Unknown(_) => Section::Groove,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phrase {
    /// The beat it starts on (rekordbox counts beats from 1).
    pub beat: u16,
    pub kind: PhraseKind,
    /// A fill (drum roll, riser) starts on this beat, before the next phrase.
    pub fill_from: Option<u16>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Phrases {
    pub mood: Mood,
    /// The beat the last phrase ends on.
    pub end_beat: u16,
    pub list: Vec<Phrase>,
}

/// Columns of rekordbox's scrolling waveform per second.
pub const WAVE_RATE: f32 = 150.0;

/// What one analysis file held.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Analysis {
    pub grid: Vec<GridBeat>,
    pub phrases: Option<Phrases>,
    /// The scrolling waveform's height (0 to 31), `WAVE_RATE` columns a second.
    pub wave: Vec<u8>,
    /// The 3-band waveform's low band (kick and bass), `WAVE_RATE` columns a second.
    pub low: Vec<u8>,
}

/// A stretch of a track whose beats aren't where its grid has them: at
/// another tempo, or coming back from one out of step (seconds from the
/// start of the file). Found in the music file itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    pub from_s: f64,
    pub to_s: f64,
    /// The first "1" of a bar in it.
    pub beat_s: f64,
    pub bpm: f64,
}

/// How far off the usual tempo four beats may be and still be at it (a grid's
/// beats are put to ten milliseconds or so: 1.25% of four), and how far they
/// may wander. (Mozart's go 6% out. RAGE's real change is of 24%, L'amour
/// Toujours' of 13%.)
const STEADY: f64 = 0.015;
const WANDERS: f64 = 0.08;
/// The most of a track that may be out for it to be a wander.
const MOST_OUT: f64 = 0.2;

/// Where a grid leaves the one tempo it has all but all the way through.
fn wandering(grid: &[GridBeat]) -> Vec<Stretch> {
    const N: usize = 4;
    if grid.len() < 64 {
        return Vec::new();
    }
    // Each beat's length, by the four it is one of.
    let long = |i: usize| {
        let a = (i / N * N).min(grid.len() - 1 - N);
        (grid[a + N].ms as f64 - grid[a].ms as f64) / N as f64
    };
    let mut all: Vec<f64> = (0..grid.len()).map(long).collect();
    let each = all.clone();
    all.sort_by(f64::total_cmp);
    let usual = all[all.len() / 2];
    if usual <= 0.0 || each.iter().any(|b| (b / usual - 1.0).abs() > WANDERS) || each.iter().all(|b| (b / usual - 1.0).abs() < STEADY) {
        return Vec::new();
    }
    // The longest stretch at that tempo, and the line its beats are on.
    let steady: Vec<bool> = each.iter().map(|b| (b / usual - 1.0).abs() < STEADY).collect();
    let (mut best, mut from) = (0..0, 0);
    for i in 0..=steady.len() {
        if i == steady.len() || !steady[i] {
            if i - from > best.len() {
                best = from..i;
            }
            from = i + 1;
        }
    }
    if best.len() < 32 {
        return Vec::new();
    }
    let (first, last) = (grid[best.start].ms as f64, grid[best.end - 1].ms as f64);
    let beat = (last - first) / (best.len() - 1) as f64;
    let Some(one) = grid[best.clone()].iter().find(|b| b.in_bar == 1).map(|b| b.ms as f64) else { return Vec::new() };
    let off_line = |i: usize| {
        let k = (grid[i].ms as f64 - first) / beat;
        (k - k.round()).abs() > 0.1
    };
    let out: Vec<bool> = (0..grid.len()).map(|i| !best.contains(&i) && (!steady[i] || off_line(i))).collect();
    if out.iter().filter(|o| **o).count() as f64 > MOST_OUT * grid.len() as f64 {
        return Vec::new();
    }
    let mut runs: Vec<Stretch> = Vec::new();
    let mut i = 0;
    while i < grid.len() {
        let end = (i..grid.len()).find(|&j| !out[j]).unwrap_or(grid.len());
        if end > i {
            let to = grid.get(end).map_or(grid[grid.len() - 1].ms as f64 + beat, |b| b.ms as f64);
            runs.push(Stretch { from_s: (grid[i].ms as f64 - beat * 0.25).max(0.0) / 1000.0, to_s: to / 1000.0, beat_s: one / 1000.0, bpm: 60_000.0 / beat });
        }
        i = end + 1;
    }
    runs
}

/// A grid that is lost in the middle of a track: how much its tempo may change
/// from one bar to the next (where RAGE and L'amour Toujours really change
/// tempo it is a leap of 13% or more), how near to a whole number of beats the
/// time it takes has to be, and how many steady beats hold it at each end.
const LOST_STEP: f64 = 0.10;
const LOST_WHOLE: f64 = 0.12;
const LOST_ENDS: usize = 8;
/// Or it leaps to one of these times the beat: another rhythm in the same
/// music, taken for the beat (Fight For Something: every 533 ms, not 400).
const OTHER_RHYTHMS: [f64; 4] = [4.0 / 3.0, 3.0 / 4.0, 3.0 / 2.0, 2.0 / 3.0];
/// How much better the straight beats have to fit the sound than rekordbox's:
/// after a leap clearly, and after a slide about as well (What Is This
/// Called's goes from 160 to 171 and back over a break with next to no sound).
const FITS_LEAP: f64 = 1.2;
const FITS_SLIDE: f64 = 0.85;

/// Where a grid leaves the track's tempo in the middle and comes back to it,
/// while the music goes straight on.
///
/// rekordbox had Fight For Something (150 BPM) at 112 for half a minute, all
/// of a drop: the lights ran slow and off the beat. `drawn` is the track's low
/// end, or its waveform, and has the last word: a track that is slowed down on
/// purpose has its hits where the grid says, not on the straight line.
fn lost(grid: &[GridBeat], drawn: &[u8]) -> Vec<Stretch> {
    const N: usize = 4;
    if grid.len() < 64 || drawn.is_empty() {
        return Vec::new();
    }
    let ms = |i: usize| grid[i].ms as f64;
    let bars: Vec<f64> = (0..(grid.len() - 1) / N).map(|b| (ms((b + 1) * N) - ms(b * N)) / N as f64).collect();
    let mut all = bars.clone();
    all.sort_by(f64::total_cmp);
    let usual = all[all.len() / 2];
    if usual <= 0.0 {
        return Vec::new();
    }
    let steady = |b: usize| (bars[b] / usual - 1.0).abs() < STEADY;
    let ends = LOST_ENDS / N;
    let held = |b: usize| b + ends <= bars.len() && (b..b + ends).all(steady);
    let mut found = Vec::new();
    let mut b = 0;
    while b < bars.len() {
        if steady(b) {
            b += 1;
            continue;
        }
        // From the last beat that is held before it to the first that is held after it.
        let Some(to) = (b + 1..bars.len()).find(|&e| held(e)) else { break };
        let from = b;
        b = to;
        let far = (from..to).map(|i| (bars[i] / usual - 1.0).abs()).fold(0.0, f64::max);
        if from < ends || !held(from - ends) || far <= WANDERS {
            continue;
        }
        let slides = (from - 1..to).all(|i| (bars[i + 1] / bars[i] - 1.0).abs() <= LOST_STEP);
        let mut there = bars[from..to].to_vec();
        there.sort_by(f64::total_cmp);
        let ratio = there[there.len() / 2] / usual;
        if !slides && !OTHER_RHYTHMS.iter().any(|r| (ratio / r - 1.0).abs() < 0.03) {
            continue;
        }
        let (first, last) = (from * N, to * N);
        let span = ms(last) - ms(first);
        let beats = (span / usual).round();
        if (span / usual - beats).abs() > LOST_WHOLE {
            continue;
        }
        let beat = span / beats;
        let straight: Vec<f64> = (0..=beats as usize).map(|k| ms(first) + k as f64 * beat).collect();
        let theirs: Vec<f64> = (first..=last).map(ms).collect();
        if on_the_hits(drawn, &straight) < on_the_hits(drawn, &theirs) * if slides { FITS_SLIDE } else { FITS_LEAP } {
            continue;
        }
        let one = ms(first) + ((5 - grid[first].in_bar.clamp(1, 4)) % 4) as f64 * beat;
        found.push(Stretch { from_s: (ms(first) - beat * 0.25) / 1000.0, to_s: ms(last) / 1000.0, beat_s: one / 1000.0, bpm: 60_000.0 / beat });
    }
    found
}

/// How much harder the sound hits on these beats than half way between them (1: no harder).
fn on_the_hits(drawn: &[u8], beats: &[f64]) -> f64 {
    // The steepest rise within 40 ms of a time.
    let rise = |ms: f64| {
        let c = (ms / 1000.0 * WAVE_RATE as f64).round() as usize;
        (c.saturating_sub(6)..=c + 6).filter(|k| *k >= 3).filter_map(|k| Some(drawn.get(k)?.saturating_sub(drawn[k - 3]) as f64)).fold(0.0, f64::max)
    };
    let on: f64 = beats[1..].iter().map(|b| rise(*b)).sum();
    let between: f64 = beats.windows(2).map(|w| rise((w[0] + w[1]) / 2.0)).sum();
    (on + 1.0) / (between + 1.0)
}

/// How well a whole grid fits the sound (for looking at a recording's tracks).
pub fn fits(drawn: &[u8], grid: &[GridBeat]) -> f64 {
    on_the_hits(drawn, &grid.iter().map(|b| b.ms as f64).collect::<Vec<_>>())
}

impl Analysis {
    /// The grid with these stretches' own beats in them. rekordbox gives a
    /// whole track one tempo, and some hardstyle has two or three. The
    /// phrases stay where they are in the music, whatever number their beat has now.
    pub fn with_stretches(mut self, stretches: &[Stretch]) -> Self {
        for s in stretches.iter().filter(|s| s.bpm > 20.0 && s.to_s > s.from_s) {
            let was = std::mem::take(&mut self.grid);
            let (from, to, beat) = (s.from_s * 1000.0, s.to_s * 1000.0, 60_000.0 / s.bpm);
            // (None close enough to a new one to be the same beat twice.)
            let mut now: Vec<GridBeat> = was.iter().filter(|b| (b.ms as f64) < from - beat * 0.5).copied().collect();
            let first = ((from - s.beat_s * 1000.0) / beat - 0.01).ceil() as i64;
            now.extend((first..).map(|k| (k, s.beat_s * 1000.0 + k as f64 * beat)).take_while(|b| b.1 < to - beat * 0.75).filter(|b| b.1 >= 0.0).map(|(k, ms)| GridBeat { in_bar: k.rem_euclid(4) as u16 + 1, bpm: s.bpm as f32, ms: ms.round() as u32 }));
            now.extend(was.iter().filter(|b| b.ms as f64 >= to - beat * 0.25));
            let beat_now = |n: u16| {
                let ms = was.get((n as usize).saturating_sub(1)).or(was.last()).map_or(0, |b| b.ms);
                let i = now.partition_point(|b| b.ms < ms);
                let nearer = if i > 0 && (i == now.len() || ms - now[i - 1].ms <= now[i].ms - ms) { i - 1 } else { i };
                nearer as u16 + 1
            };
            if let Some(p) = &mut self.phrases {
                p.end_beat = beat_now(p.end_beat);
                for ph in &mut p.list {
                    ph.beat = beat_now(ph.beat);
                    ph.fill_from = ph.fill_from.map(beat_now);
                }
            }
            self.grid = now;
        }
        self
    }

    /// The grid with one tempo right through, where it all but has one.
    ///
    /// rekordbox lets the tempo of a track wander where it hears no clear
    /// beat. Mozart's (150 BPM) goes up to 154.8 in its intro and back within
    /// 20 beats: half a beat is gained on the way, so all of the intro before
    /// it was half a beat out, and the lights sped up for eight seconds. A
    /// short stretch like that, or an end that drifts off, follows the rest.
    /// Not a track with a real change of tempo: that lasts, or is a leap.
    ///
    /// Nor does the tempo slide away in the middle and back where the music doesn't (`lost`).
    pub fn steadied(self) -> Self {
        let was_lost = lost(&self.grid, if self.low.is_empty() { &self.wave } else { &self.low });
        let now = self.with_stretches(&was_lost);
        if !was_lost.is_empty() {
            // (rekordbox's small doubts elsewhere in such a track fit the sound as well as a straight line does: left alone.)
            return now;
        }
        let wanders = wandering(&now.grid);
        now.with_stretches(&wanders)
    }

    /// Merge what another file of the same track held (.DAT has the grid, .EXT the phrases).
    pub fn merge(&mut self, other: Analysis) {
        if self.grid.is_empty() {
            self.grid = other.grid;
        }
        if self.phrases.is_none() {
            self.phrases = other.phrases;
        }
        if self.low.is_empty() {
            self.low = other.low;
        }
        if self.wave.is_empty() {
            self.wave = other.wave;
        }
    }
}

/// The pattern rekordbox scrambles phrase data with ("Kanzen-niRikaishita", each byte plus 0x80).
const XOR_MASK: [u8; 19] = [0xCB, 0xE1, 0xEE, 0xFA, 0xE5, 0xEE, 0xAD, 0xEE, 0xE9, 0xD2, 0xE9, 0xEB, 0xE1, 0xE9, 0xF3, 0xE8, 0xE9, 0xF4, 0xE1];

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?))
}

/// The audio file an analysis file belongs to, as rekordbox wrote it (its
/// PPTH tag). On a computer's library that is only "?/" and the file's name.
pub fn audio_path(data: &[u8]) -> Option<String> {
    if data.get(0..4) != Some(b"PMAI") {
        return None;
    }
    let mut i = u32_at(data, 4)? as usize;
    let len_file = (u32_at(data, 8)? as usize).min(data.len());
    while i + 16 <= len_file {
        let len_tag = u32_at(data, i + 8)? as usize;
        if len_tag < 12 || i + len_tag > len_file {
            return None;
        }
        if &data[i..i + 4] == b"PPTH" {
            let len_path = u32_at(data, i + 12)? as usize;
            let text = data.get(i + 16..(i + 16 + len_path).min(i + len_tag))?;
            let units: Vec<u16> = text.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
            return String::from_utf16(&units).ok().filter(|p| !p.is_empty());
        }
        i += len_tag;
    }
    None
}

fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

/// Read an analysis file. Anything it doesn't recognise is skipped; a file
/// that isn't one at all is an error.
pub fn parse(data: &[u8]) -> Result<Analysis, String> {
    if data.get(0..4) != Some(b"PMAI") {
        return Err("not a rekordbox analysis file".into());
    }
    let len_header = u32_at(data, 4).ok_or("file too short")? as usize;
    let len_file = (u32_at(data, 8).ok_or("file too short")? as usize).min(data.len());
    let mut out = Analysis::default();
    let mut i = len_header;
    while i + 12 <= len_file {
        let tag = &data[i..i + 4];
        let len_tag = u32_at(data, i + 8).ok_or("bad tag")? as usize;
        if len_tag < 12 || i + len_tag > len_file {
            break;
        }
        let t = &data[i..i + len_tag];
        match tag {
            b"PQTZ" => out.grid = grid(t),
            b"PSSI" => out.phrases = phrases(t),
            // The blue scrolling waveform: one byte a column, height in the low five bits.
            b"PWV3" => out.wave = wave(t, 1, |b| b[0] & 0x1f),
            // The colour one, when there's no blue: two bytes, height in bits 2 to 6.
            b"PWV5" if out.wave.is_empty() => out.wave = wave(t, 2, |b| ((u16::from_be_bytes([b[0], b[1]]) >> 2) & 0x1f) as u8),
            // The 3-band one (.2EX): low, mid, high a column; the low band.
            b"PWV7" => out.low = wave(t, 3, |b| b[0]),
            _ => {}
        }
        i += len_tag;
    }
    Ok(out)
}

fn wave(t: &[u8], size: usize, height: impl Fn(&[u8]) -> u8) -> Vec<u8> {
    let (Some(each), Some(n)) = (u32_at(t, 12), u32_at(t, 16)) else { return Vec::new() };
    if each as usize != size {
        return Vec::new();
    }
    t.get(24..).unwrap_or(&[]).chunks_exact(size).take(n as usize).map(height).collect()
}

fn grid(t: &[u8]) -> Vec<GridBeat> {
    let n = u32_at(t, 20).unwrap_or(0) as usize;
    (0..n)
        .map_while(|k| {
            let at = 24 + k * 8;
            Some(GridBeat { in_bar: u16_at(t, at)?, bpm: u16_at(t, at + 2)? as f32 / 100.0, ms: u32_at(t, at + 4)? })
        })
        .collect()
}

fn phrases(t: &[u8]) -> Option<Phrases> {
    read_phrases(t).ok()
}

/// The phrases, or in words why they couldn't be read.
fn read_phrases(t: &[u8]) -> Result<Phrases, String> {
    let short = || "the phrase section is cut short".to_string();
    let version = u16_at(t, 12).ok_or_else(short)?;
    let entry = u16_at(t, 14).ok_or_else(short)? as usize;
    let count = u16_at(t, 16).ok_or_else(short)?;
    let raw_mood = u16_at(t, 18).ok_or_else(short)?;
    let mut t = t.to_vec();
    // Scrambled: the mood isn't 1 to 3. Undo the pattern from byte 18 on.
    if !(1..=3).contains(&raw_mood) {
        let start = version as usize % XOR_MASK.len();
        for (x, b) in t[18..].iter_mut().enumerate() {
            *b ^= XOR_MASK[(x + start) % XOR_MASK.len()].wrapping_add(count as u8);
        }
    }
    let mood = match u16_at(&t, 18).ok_or_else(short)? {
        1 => Mood::High,
        2 => Mood::Mid,
        3 => Mood::Low,
        m => return Err(format!("unknown mood {m:#06x} (raw {raw_mood:#06x}, version {version}, {count} phrases of {entry} bytes): a scrambling Kickline doesn't know")),
    };
    let end_beat = u16_at(&t, 26).ok_or_else(short)?;
    let entry = if entry == 0 { 24 } else { entry };
    let list = (0..count as usize)
        .map_while(|k| {
            let e = 32 + k * entry;
            let fill = *t.get(e + 21)?;
            Some(Phrase { beat: u16_at(&t, e + 2)?, kind: PhraseKind::from(mood, u16_at(&t, e + 4)?), fill_from: (fill != 0).then(|| u16_at(&t, e + 22)).flatten() })
        })
        .collect();
    Ok(Phrases { mood, end_beat, list })
}

/// What an analysis file holds, in words, for the diagnostics report: its
/// sections (four-letter tags and sizes) and how the phrases read.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct FileSummary {
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phrases: Option<String>,
    /// The start of the phrase section in hex, when it couldn't be read (so it can be worked out).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phrase_head: Option<String>,
}

pub fn summarize(data: &[u8]) -> Result<FileSummary, String> {
    if data.get(0..4) != Some(b"PMAI") {
        return Err(format!("not a rekordbox analysis file (starts {:02x?})", &data[..data.len().min(4)]));
    }
    let len_header = u32_at(data, 4).ok_or("file too short")? as usize;
    let len_file = (u32_at(data, 8).ok_or("file too short")? as usize).min(data.len());
    let mut out = FileSummary::default();
    let mut i = len_header;
    while i + 12 <= len_file {
        let tag = String::from_utf8_lossy(&data[i..i + 4]).into_owned();
        let len_tag = u32_at(data, i + 8).unwrap_or(0) as usize;
        if len_tag < 12 || i + len_tag > len_file {
            out.tags.push(format!("{tag} (bad length {len_tag})"));
            break;
        }
        out.tags.push(format!("{tag} {len_tag}"));
        if tag == "PSSI" {
            let t = &data[i..i + len_tag];
            match read_phrases(t) {
                Ok(p) => out.phrases = Some(format!("{} phrases, {:?} mood, to beat {}", p.list.len(), p.mood, p.end_beat)),
                Err(e) => {
                    out.phrases = Some(e);
                    out.phrase_head = Some(t.iter().take(64).map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" "));
                }
            }
        }
        i += len_tag;
    }
    Ok(out)
}

impl Phrases {
    /// The phrase playing on `beat` (rekordbox's numbering, from 1), and the beat the next one starts.
    pub fn at(&self, beat: u16) -> Option<(&Phrase, u16)> {
        let i = self.list.iter().rposition(|p| p.beat <= beat)?;
        let next = self.list.get(i + 1).map_or(self.end_beat, |p| p.beat);
        (beat < next).then(|| (&self.list[i], next))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Teddy Specter's L'amour Toujours is at 150, 170 and 210, all 170 in rekordbox.
    #[test]
    fn a_stretch_at_another_tempo_has_its_own_beats_in_the_grid() {
        let grid: Vec<GridBeat> = (0..200).map(|k| GridBeat { in_bar: k % 4 + 1, bpm: 150.0, ms: k as u32 * 400 }).collect();
        let phrases = Phrases { mood: Mood::High, end_beat: 200, list: vec![Phrase { beat: 1, kind: PhraseKind::Intro, fill_from: None }, Phrase { beat: 151, kind: PhraseKind::Chorus, fill_from: Some(161) }] };
        let a = Analysis { grid: grid.clone(), phrases: Some(phrases), ..Default::default() };
        assert_eq!(a.clone().with_stretches(&[]), a);
        // 20 s to 40 s at 200 BPM: 300 ms a beat, with a "1" at 20.6.
        let b = a.with_stretches(&[Stretch { from_s: 20.0, to_s: 40.0, beat_s: 20.6, bpm: 200.0 }]);
        assert!(b.grid.windows(2).all(|w| w[1].ms - w[0].ms >= 250), "no two beats on top of each other");
        let at = |ms: u32| b.grid.iter().find(|b| b.ms == ms).copied();
        assert_eq!(at(19_600), Some(grid[49]), "before it nothing has changed");
        assert_eq!(at(20_600), Some(GridBeat { in_bar: 1, bpm: 200.0, ms: 20_600 }));
        assert_eq!(at(20_000), Some(GridBeat { in_bar: 3, bpm: 200.0, ms: 20_000 }));
        assert_eq!(at(20_400), None);
        assert_eq!(at(48_000), Some(grid[120]), "nor after it");
        // The phrase that began at 60.0 s still does.
        let p = b.phrases.as_ref().unwrap();
        assert_eq!(b.grid[p.list[1].beat as usize - 1].ms, 60_000);
        assert_eq!(b.grid[p.list[1].fill_from.unwrap() as usize - 1].ms, 64_000);
        assert_eq!((p.list[0].beat, p.end_beat as usize), (1, b.grid.len()));
    }


    /// rekordbox writes the track's audio file into each analysis file
    /// (the PPTH tag, UTF-16, ending in a NUL): how Kickline finds the music
    /// to measure for itself.
    #[test]
    fn the_analysis_file_names_the_audio_file() {
        let path = "/Users/andrea/Music/Hard/Ätlantis_320k.mp3";
        let mut text: Vec<u8> = path.encode_utf16().chain([0]).flat_map(|c| c.to_be_bytes()).collect();
        let mut tag = b"PPTH".to_vec();
        tag.extend(16u32.to_be_bytes());
        tag.extend(((16 + text.len()) as u32).to_be_bytes());
        tag.extend((text.len() as u32).to_be_bytes());
        tag.append(&mut text);
        let mut f = b"PMAI".to_vec();
        f.extend(28u32.to_be_bytes());
        f.extend(((28 + tag.len()) as u32).to_be_bytes());
        f.extend([0; 16]);
        f.extend(&tag);
        assert_eq!(audio_path(&f).as_deref(), Some(path));
        assert_eq!(audio_path(&f[..40]), None, "cut short");
        assert_eq!(audio_path(b"nothing like it"), None);
        // No path tag at all.
        assert_eq!(audio_path(&file(&[(1, 12000, 0)], 1, &[], 1, None)), None);
    }

    /// Write an analysis file the way rekordbox lays it out.
    pub fn file(grid: &[(u16, u16, u32)], mood: u16, phrases: &[(u16, u16, Option<u16>)], end: u16, masked_version: Option<u16>) -> Vec<u8> {
        let mut tags = Vec::new();
        // PQTZ
        let mut q = b"PQTZ".to_vec();
        q.extend(24u32.to_be_bytes());
        q.extend(((24 + grid.len() * 8) as u32).to_be_bytes());
        q.extend(0u32.to_be_bytes());
        q.extend(0x80000u32.to_be_bytes());
        q.extend((grid.len() as u32).to_be_bytes());
        for &(b, bpm, ms) in grid {
            q.extend(b.to_be_bytes());
            q.extend(bpm.to_be_bytes());
            q.extend(ms.to_be_bytes());
        }
        tags.extend(q);
        // PSSI
        let mut s = b"PSSI".to_vec();
        s.extend(32u32.to_be_bytes());
        s.extend(((32 + phrases.len() * 24) as u32).to_be_bytes());
        s.extend(masked_version.unwrap_or(0).to_be_bytes());
        s.extend(24u16.to_be_bytes());
        s.extend((phrases.len() as u16).to_be_bytes());
        s.extend(mood.to_be_bytes());
        s.extend([0; 6]);
        s.extend(end.to_be_bytes());
        s.extend([0; 2]);
        s.extend([7, 0]);
        for (k, &(beat, kind, fill)) in phrases.iter().enumerate() {
            let mut e = Vec::new();
            e.extend((k as u16 + 1).to_be_bytes());
            e.extend(beat.to_be_bytes());
            e.extend(kind.to_be_bytes());
            e.extend([0; 6]);
            e.extend([0; 6]);
            e.extend([0, 0, 0, fill.is_some() as u8]);
            e.extend(fill.unwrap_or(0).to_be_bytes());
            assert_eq!(e.len(), 24);
            s.extend(e);
        }
        if let Some(v) = masked_version {
            let start = v as usize % XOR_MASK.len();
            let n = phrases.len() as u8;
            for (x, b) in s[18..].iter_mut().enumerate() {
                *b ^= XOR_MASK[(x + start) % XOR_MASK.len()].wrapping_add(n);
            }
        }
        tags.extend(s);
        let mut f = b"PMAI".to_vec();
        f.extend(28u32.to_be_bytes());
        f.extend(((28 + tags.len()) as u32).to_be_bytes());
        f.extend([0; 16]);
        f.extend(tags);
        f
    }

    fn sample(masked: Option<u16>) -> Vec<u8> {
        let grid: Vec<(u16, u16, u32)> = (0..8).map(|k| ((k % 4 + 1) as u16, 17400, 120 + k as u32 * 345)).collect();
        file(&grid, 1, &[(1, 1, None), (33, 2, Some(57)), (65, 5, None), (129, 3, None), (161, 6, None)], 193, masked)
    }

    #[test]
    fn reads_the_beat_grid_and_the_phrases() {
        let a = parse(&sample(None)).unwrap();
        assert_eq!(a.grid.len(), 8);
        assert_eq!(a.grid[0], GridBeat { in_bar: 1, bpm: 174.0, ms: 120 });
        assert_eq!(a.grid[5].in_bar, 2);
        let p = a.phrases.unwrap();
        assert_eq!(p.mood, Mood::High);
        let kinds: Vec<PhraseKind> = p.list.iter().map(|x| x.kind).collect();
        assert_eq!(kinds, [PhraseKind::Intro, PhraseKind::Up, PhraseKind::Chorus, PhraseKind::Down, PhraseKind::Outro]);
        assert_eq!(p.list[1].fill_from, Some(57));
        assert_eq!(p.end_beat, 193);
    }

    #[test]
    fn scrambled_phrases_read_the_same() {
        for v in [0u16, 1, 5, 40] {
            assert_eq!(parse(&sample(Some(v))).unwrap(), parse(&sample(None)).unwrap(), "version {v}");
        }
    }

    #[test]
    fn finds_the_phrase_on_a_beat_and_maps_it_to_a_section() {
        let p = parse(&sample(None)).unwrap().phrases.unwrap();
        assert_eq!(p.at(1).map(|(x, n)| (x.kind, n)), Some((PhraseKind::Intro, 33)));
        assert_eq!(p.at(64).map(|(x, _)| x.kind.section()), Some(Section::BuildUp));
        assert_eq!(p.at(65).map(|(x, _)| x.kind.section()), Some(Section::Drop));
        assert_eq!(p.at(192).map(|(x, _)| x.kind), Some(PhraseKind::Outro));
        assert!(p.at(193).is_none() && p.at(0).is_none());
    }

    #[test]
    fn the_report_lists_the_sections_and_how_the_phrases_read() {
        let s = summarize(&sample(None)).unwrap();
        assert_eq!(s.tags.len(), 2);
        assert!(s.tags[0].starts_with("PQTZ") && s.tags[1].starts_with("PSSI"));
        assert_eq!(s.phrases.as_deref(), Some("5 phrases, High mood, to beat 193"));
        assert!(s.phrase_head.is_none());
        // Scrambled some other way: said in words, with the bytes to work it out from.
        let mut f = sample(None);
        let at = f.windows(4).position(|w| w == b"PSSI").unwrap();
        f[at + 18] = 0x5a;
        f[at + 19] = 0x11;
        let s = summarize(&f).unwrap();
        assert!(s.phrases.as_deref().unwrap().contains("unknown mood"), "{:?}", s.phrases);
        assert!(s.phrase_head.as_deref().unwrap().starts_with("50 53 53 49"));
        assert!(summarize(b"nope").is_err());
    }

    /// rekordbox's 3-band waveform (PWV7, in the .2EX file): three bytes a
    /// column, low then mid then high (checked on a frequency sweep). The low
    /// band is the kick and bass, which is what the track lock compares.
    #[test]
    fn reads_the_low_band_of_the_three_band_waveform() {
        let cols: Vec<[u8; 3]> = vec![[80, 2, 0], [0, 19, 68], [54, 76, 0]];
        let mut t = b"PWV7".to_vec();
        t.extend(24u32.to_be_bytes());
        t.extend(((24 + cols.len() * 3) as u32).to_be_bytes());
        t.extend(3u32.to_be_bytes());
        t.extend((cols.len() as u32).to_be_bytes());
        t.extend(0x0096_0000u32.to_be_bytes());
        for c in &cols {
            t.extend(c);
        }
        let mut f = b"PMAI".to_vec();
        f.extend(28u32.to_be_bytes());
        f.extend(((28 + t.len()) as u32).to_be_bytes());
        f.extend([0; 16]);
        f.extend(t);
        let a = parse(&f).unwrap();
        assert_eq!(a.low, vec![80, 0, 54]);
        // Merged from the .2EX into what the .DAT and .EXT gave.
        let mut dat = parse(&sample(None)).unwrap();
        dat.merge(a);
        assert_eq!(dat.low.len(), 3);
    }

    #[test]
    fn rubbish_is_an_error_not_a_crash() {
        assert!(parse(b"nope").is_err());
        let mut f = sample(None);
        f.truncate(60);
        assert!(parse(&f).is_ok());
    }
}

#[cfg(test)]
mod real_files {
    use super::*;

    /// Real rekordbox files, when a folder of them is given in KICKLINE_ANLZ_DIR.
    #[test]
    fn real_rekordbox_files_read_sensibly() {
        let Ok(dir) = std::env::var("KICKLINE_ANLZ_DIR") else { return };
        let mut seen = 0;
        for entry in walk(std::path::Path::new(&dir)) {
            let name = entry.file_name().unwrap().to_string_lossy().to_string();
            if !name.starts_with("ANLZ") {
                continue;
            }
            let sum = summarize(&std::fs::read(&entry).unwrap()).unwrap();
            eprintln!("{name}: {:?} {:?}", sum.tags, sum.phrases);
            assert!(sum.phrase_head.is_none(), "real phrases didn't read: {sum:?}");
            if !(name.ends_with(".DAT") || name.ends_with(".EXT")) {
                continue;
            }
            let a = parse(&std::fs::read(&entry).unwrap()).unwrap();
            if !a.wave.is_empty() {
                assert!(a.wave.iter().all(|h| *h < 32));
                assert!(a.wave.iter().any(|h| *h > 4), "a waveform with no sound");
            }
            eprintln!("{}: {} beats, wave {} s{}", entry.display(), a.grid.len(), a.wave.len() as f32 / WAVE_RATE, a.phrases.as_ref().map_or(String::new(), |p| format!(", {:?} mood, {} phrases {:?}, end {}", p.mood, p.list.len(), p.list.iter().map(|x| (x.beat, x.kind.name())).collect::<Vec<_>>(), p.end_beat)));
            if !a.grid.is_empty() {
                assert!(a.grid.windows(2).all(|w| w[1].ms > w[0].ms), "times go up");
                assert!(a.grid.iter().all(|b| (1..=4).contains(&b.in_bar) && (40.0..300.0).contains(&b.bpm)), "{:?}", &a.grid[..4.min(a.grid.len())]);
                assert!(a.grid.windows(2).all(|w| w[1].in_bar == w[0].in_bar % 4 + 1), "beats count 1 to 4");
            }
            if let Some(p) = &a.phrases {
                assert!(!p.list.is_empty() && p.list.windows(2).all(|w| w[1].beat > w[0].beat));
                assert!(p.list.iter().all(|x| !matches!(x.kind, PhraseKind::Unknown(_))));
                assert!(p.end_beat >= p.list.last().unwrap().beat);
            }
            seen += 1;
        }
        assert!(seen > 0);
    }

    fn walk(d: &std::path::Path) -> Vec<std::path::PathBuf> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() { out.extend(walk(&p)) } else { out.push(p) }
        }
        out
    }

    /// Mozart's grid as rekordbox has it: from 9.4 to 17.2 s it runs ahead by
    /// half a beat, and the 23 beats before are out of step with all the rest.
    #[test]
    fn a_grid_that_wanders_in_the_intro_follows_the_rest_of_the_track() {
        let beat = |n: usize, ms: u32| GridBeat { in_bar: ((n + 1) % 4 + 1) as u16, bpm: 150.0, ms };
        let mut grid: Vec<GridBeat> = (0..23).map(|i| beat(i, 230 + i as u32 * 400)).collect();
        grid.extend((0..20).map(|i| beat(23 + i, 9430 + i as u32 * 390)));
        grid.extend((0..380).map(|i| beat(43 + i, 17230 + i as u32 * 400)));
        let track = |grid: Vec<GridBeat>| Analysis { grid, phrases: None, wave: Vec::new(), low: Vec::new() };
        let now = track(grid.clone()).steadied();
        assert!(now.grid.windows(2).all(|w| (399..=401).contains(&(w[1].ms - w[0].ms)) && w[1].in_bar == w[0].in_bar % 4 + 1), "one beat after another, all the way");
        assert!(now.grid.iter().all(|b| (b.ms % 400).abs_diff(30) < 3), "all on the beat of the rest");
        // A real change of tempo, one that is most of a track, and a steady grid stay as they are.
        let faster: Vec<GridBeat> = (0..200).map(|i| beat(i, i as u32 * 400)).chain((0..120).map(|i| beat(200 + i, 80_000 + i as u32 * 322))).collect();
        let two: Vec<GridBeat> = (0..200).map(|i| beat(i, i as u32 * 400)).chain((0..200).map(|i| beat(200 + i, 80_000 + i as u32 * 390))).collect();
        for g in [faster, two, grid[43..].to_vec()] {
            assert_eq!(track(g.clone()).steadied().grid, g);
        }
    }

    /// Fight For Something's grid as rekordbox has it: 150 BPM, then for 32
    /// seconds a beat every 533 ms, while the kick goes on at 150. And What Is
    /// This Called's, which slides up and back over a break without a sound.
    #[test]
    fn a_grid_that_is_lost_in_the_middle_goes_straight_on_with_the_music() {
        let made = |middle: &[f64]| {
            let long = std::iter::repeat_n(400.0, 100).chain(middle.iter().copied()).chain(std::iter::repeat_n(400.0, 200));
            let mut at = 200.0;
            long.enumerate().map(|(n, long)| {
                let b = GridBeat { in_bar: (n % 4 + 1) as u16, bpm: (60_000.0 / long) as f32, ms: at as u32 };
                at += long;
                b
            }).collect::<Vec<_>>()
        };
        let drawn = |hits: Vec<f64>| {
            let mut w = vec![4u8; (hits[hits.len() - 1] / 1000.0 * WAVE_RATE as f64) as usize + 200];
            for ms in hits {
                let c = (ms / 1000.0 * WAVE_RATE as f64) as usize;
                (0..20).for_each(|k| w[c + k] = 100 - 4 * k as u8);
            }
            w
        };
        let track = |grid: &[GridBeat], low: Vec<u8>| Analysis { grid: grid.to_vec(), phrases: None, wave: Vec::new(), low };
        let straight = |a: &Analysis| a.grid.windows(2).all(|w| (396..=404).contains(&(w[1].ms - w[0].ms)));
        let end = |g: &[GridBeat]| ((g[g.len() - 1].ms - 200) / 400) as usize;
        let kicks = |g: &[GridBeat]| (0..end(g)).map(|k| 200.0 + k as f64 * 400.0).collect::<Vec<_>>();
        let leaps = made(&[1600.0 / 3.0; 60]);
        assert!(straight(&track(&leaps, drawn(kicks(&leaps))).steadied()), "one tempo right through");
        // (4 x 2900 ms: 29 beats.)
        let slide: Vec<f64> = [388.0, 368.0, 350.0, 344.0, 344.0, 350.0, 368.0, 388.0].iter().flat_map(|b| [*b; 4]).collect();
        let slides = made(&slide);
        assert!(straight(&track(&slides, drawn(kicks(&slides).into_iter().filter(|t| !(40_100.0..51_900.0).contains(t)).collect())).steadied()));
        // A track that really changes its speed has its kicks where the grid says, and keeps them.
        for g in [&leaps, &slides] {
            assert_eq!(&track(g, drawn(g.iter().map(|b| b.ms as f64).collect())).steadied().grid, g);
            // With nothing to go by, rekordbox is right.
            assert_eq!(&track(g, Vec::new()).steadied().grid, g);
        }
    }
}
