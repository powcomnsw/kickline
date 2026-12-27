//! What each deck of Mixxx plays, as the add-on in Mixxx says it
//! (`packaging/mixxx`): which track, where in it, how fast, and the faders.
//!
//! Listening tells which track plays some 12 to 25 s into a mix, and has had
//! the place in one half a second out for over a minute (26 December). Mixxx
//! knows both all along. It sends them over a virtual MIDI port, some twelve
//! times a second; while it does, the lights go by that. The moment it stops
//! they go by listening again, which has never left off (`rekordbox::poll`).

use crate::rekordbox::{Heard, Kicks, Loaded, Lock, Played, Status};
use lumen_core::tracklock::{self, Fit};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const DECKS: usize = 4;

/// What the add-on sends begins with this: for anyone's own use, "KL", version 1.
const HEAD: [u8; 5] = [0xF0, 0x7D, 0x4B, 0x4C, 0x01];
/// Its clock goes round at this many milliseconds.
const CLOCK_ROUND: u64 = 1 << 28;

/// One message of the add-on's.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    /// Where a deck is: `at` of the whole track, at `speed` times its own, at `clock` ms.
    Place { deck: usize, playing: bool, at: f64, speed: f64, clock: u64 },
    /// What is on it, by its length (0: nothing) and tempo.
    Track { deck: usize, long_s: f64, bpm: f64 },
    /// The crossfader (-1 to 1), then each deck's side of it (0 left, 1 neither, 2 right) and volume.
    Mixer { fader: f64, decks: [(u8, f64); DECKS] },
    /// How far up each deck's bass is (1: as it is on the record).
    Bass([f64; DECKS]),
}

/// A number sent seven bits a byte, the biggest first.
fn number(b: &[u8]) -> f64 {
    b.iter().fold(0.0, |v, x| v * 128.0 + (*x & 0x7F) as f64)
}

/// Read one MIDI message (None: not one of the add-on's).
pub fn read(bytes: &[u8]) -> Option<Said> {
    let body = bytes.strip_prefix(&HEAD)?;
    let (kind, body) = body.strip_suffix(&[0xF7])?.split_first()?;
    let deck = |n: u8| (1..=DECKS as u8).contains(&n).then(|| n as usize - 1);
    match (kind, body.len()) {
        (1, 16) => Some(Said::Place {
            deck: deck(body[0])?,
            playing: body[1] & 1 == 1,
            at: number(&body[2..7]) / 4_294_967_296.0,
            speed: number(&body[9..12]) / 262_144.0,
            clock: number(&body[12..16]) as u64,
        }),
        (2, 13) => {
            let (samples, rate) = (number(&body[1..7]), number(&body[7..10]));
            // (Its samples are counted for left and right.)
            let long_s = if rate > 0.0 { samples / 2.0 / rate } else { 0.0 };
            Some(Said::Track { deck: deck(body[0])?, long_s, bpm: number(&body[10..13]) / 100.0 })
        }
        (3, 23) => {
            let decks = std::array::from_fn(|d| (body[3 + d * 5], number(&body[4 + d * 5..6 + d * 5]) / 8192.0));
            Some(Said::Mixer { fader: number(&body[0..2]) / 16383.0 * 2.0 - 1.0, decks })
        }
        (4, 8) => Some(Said::Bass(std::array::from_fn(|d| number(&body[d * 2..d * 2 + 2]) / 4096.0))),
        _ => None,
    }
}

/// How far a place said may be from where the last ones lead before the deck
/// has jumped. (Said to within 23 ms in the trial, 90% to within 15.)
const JUMPED_S: f64 = 0.06;
/// How much of what is left over each place said takes away.
const EASE: f64 = 0.1;
/// A deck that plays and hasn't said where it is for this long has gone.
const GONE: Duration = Duration::from_millis(1000);
/// Decks that stand still say so every two seconds.
const CLOSED: Duration = Duration::from_secs(5);

/// One deck, as last heard of.
#[derive(Clone, Debug, Default)]
struct Deck {
    long_s: f64,
    bpm: f64,
    /// The library's track that is, once it is found.
    id: Option<String>,
    playing: bool,
    /// Seconds into the track at a moment.
    place: Option<(f64, Instant)>,
    speed: f64,
    /// When it last said where it is, and when it last leapt, started or changed speed.
    said: Option<Instant>,
    moved: Option<Instant>,
    side: u8,
    volume: f64,
    bass: f64,
    /// It has had the lights and lost them, and has not been started again since.
    done: bool,
}

impl Deck {
    /// Where it is at `t`.
    fn pos_s(&self, t: Instant) -> Option<f64> {
        let (at, when) = self.place?;
        let since = t.saturating_duration_since(when).as_secs_f64() - when.saturating_duration_since(t).as_secs_f64();
        Some(at + if self.playing { since * self.speed } else { 0.0 })
    }

    fn runs(&self, now: Instant) -> bool {
        self.playing && self.said.is_some_and(|s| now.saturating_duration_since(s) < GONE)
    }
}

/// How loud a deck must be, of its full, to be heard in the room.
const HEARD: f64 = 0.03;
/// How much louder than the deck that has the lights another must be to take
/// them: with both as loud (the middle of the crossfader) they stay.
const LOUDER: f64 = 1.1;
/// How far Kickline's place in a track can be from Mixxx's: the delay of the
/// sound coming in, and how each reads the start of a music file. (From -16
/// to +30 ms, track by track, in the trial. Well under half a beat.)
const MOST_OFF_S: f64 = 0.15;
/// How often the kicks heard are asked for it, how alike they must be to the
/// track's, how many answers count (the middle one of the newest), and how
/// much of the way it then goes. (One answer in twenty was up to 82 ms out
/// over the trial, on bass notes between the kicks. Of those this alike, all
/// but that were within 9 ms of the middle in RAGE.)
const KICKS_EVERY: Duration = Duration::from_millis(450);
const KICKS_ALIKE: f32 = 0.6;
const KICKS_ASKED: usize = 21;
const KICKS_TAKE: f64 = 0.2;
/// Seconds after a leap or a change of speed before they are (what is held
/// against the track is the last four).
const SETTLED: Duration = Duration::from_millis(4500);
/// How long the sound may be another track's before Mixxx isn't what is
/// playing. (After a quick mix the track before is still named for some seconds.)
const ANOTHER_FOR: Duration = Duration::from_secs(8);

/// Follows Mixxx's decks.
#[derive(Clone, Debug)]
pub struct Follower {
    decks: [Deck; DECKS],
    fader: f64,
    /// When anything was last heard from the add-on.
    heard: Option<Instant>,
    lead: Option<usize>,
    /// What is heard is this much further on in the track than Mixxx says.
    pub off_s: f64,
    kicks_at: Option<Instant>,
    /// What the kicks lately said of that, in the track that leads.
    kicks: Vec<f64>,
    /// How long the messages take to come (ms).
    pub delay_ms: f64,
    another_since: Option<Instant>,
}

impl Default for Follower {
    fn default() -> Self {
        let deck = Deck { volume: 1.0, bass: 1.0, side: 1, speed: 1.0, ..Default::default() };
        Follower { decks: std::array::from_fn(|_| deck.clone()), fader: 0.0, heard: None, lead: None, off_s: 0.0, kicks_at: None, kicks: Vec::new(), delay_ms: 0.0, another_since: None }
    }
}

/// What comes of it, for the lights and the window.
#[derive(Clone, Debug, Default)]
pub struct Say {
    /// The add-on is there.
    pub there: bool,
    /// The lights go by Mixxx's decks.
    pub led: bool,
    /// What is heard isn't what Mixxx plays.
    pub another: bool,
    /// The track on the next deck, while it can't be heard yet.
    pub waiting: Option<String>,
    /// Each deck: its track's name (once known), whether it plays, how loud it is.
    pub decks: Vec<(Option<String>, bool, f32)>,
    /// How much of the bass is up in what is heard of all the decks (1: all of it).
    pub bass: f32,
    pub lead: Option<usize>,
    pub off_ms: f32,
    pub delay_ms: f32,
    /// A virtual port is there for the add-on to send to.
    pub port: Option<String>,
    pub problem: Option<String>,
}

/// The locks that go with it: on the track playing, on the one that can be
/// heard coming in, and on the other one heard, whichever way it is going.
pub type Locks = (Option<Lock>, Option<Lock>, Option<Other>);

/// The other track in a mix, for its look to blend with the playing one's.
#[derive(Clone, Debug)]
pub struct Other {
    pub lock: Lock,
    /// It had the lights before.
    pub leaving: bool,
    /// How much of the two it is, by how loud the decks are.
    pub share: f32,
}

impl Follower {
    /// A message that came in at `now`, `unix_ms` by the clock of the computer.
    pub fn take(&mut self, said: Said, now: Instant, unix_ms: u64) {
        self.heard = Some(now);
        match said {
            Said::Place { deck, playing, at, speed, clock } => {
                // (Mixxx and Kickline go by the same clock, on one computer.)
                let took = (unix_ms % CLOCK_ROUND + CLOCK_ROUND - clock % CLOCK_ROUND) % CLOCK_ROUND;
                let took = if took < 400 { took as f64 } else { 0.0 };
                self.delay_ms += (took - self.delay_ms) * 0.05;
                self.place(deck, playing, at, speed, now.checked_sub(Duration::from_secs_f64(took / 1000.0)).unwrap_or(now), now);
            }
            Said::Track { deck, long_s, bpm } => {
                let d = &mut self.decks[deck];
                if (d.long_s - long_s).abs() > 0.001 {
                    *d = Deck { side: d.side, volume: d.volume, bass: d.bass, speed: d.speed, ..Default::default() };
                    if self.lead == Some(deck) {
                        self.lead = None;
                    }
                }
                (d.long_s, d.bpm) = (long_s, bpm);
            }
            Said::Mixer { fader, decks } => {
                self.fader = fader;
                for (d, (side, volume)) in self.decks.iter_mut().zip(decks) {
                    (d.side, d.volume) = (side, volume);
                }
            }
            Said::Bass(bass) => self.decks.iter_mut().zip(bass).for_each(|(d, b)| d.bass = b),
        }
    }

    fn place(&mut self, deck: usize, playing: bool, at: f64, speed: f64, when: Instant, now: Instant) {
        let d = &mut self.decks[deck];
        if d.long_s <= 0.0 {
            return;
        }
        let at = at * d.long_s;
        let led_to = d.pos_s(when);
        let steady = playing && d.playing && (speed - d.speed).abs() < 0.0005;
        let at = match led_to {
            Some(l) if steady && (at - l).abs() < JUMPED_S => l + (at - l) * EASE,
            _ => {
                d.moved = Some(now);
                at
            }
        };
        if playing && !d.playing {
            d.done = false;
        }
        (d.playing, d.speed, d.place, d.said) = (playing, speed, Some((at, when)), Some(now));
    }

    /// How loud a deck is in the room, of its full: its fader, its side of the
    /// crossfader, and its bass, which is half of how loud this music sounds.
    fn loud(&self, d: &Deck) -> f64 {
        self.up(d) * (0.5 + 0.5 * d.bass.clamp(0.0, 1.0))
    }

    /// The same by its faders alone.
    fn up(&self, d: &Deck) -> f64 {
        // (Whichever curve is set, both are as loud in the middle.)
        let side = match d.side {
            0 => 1.0 - self.fader.max(0.0),
            2 => 1.0 + self.fader.min(0.0),
            _ => 1.0,
        };
        d.volume * side.clamp(0.0, 1.0)
    }

    /// How much of the bass is up. (In a mix one deck's is enough: taking it
    /// out of the track coming in, or swapping the two, isn't a cut.)
    fn bass_heard(&self, now: Instant) -> f32 {
        let (mut most, mut bass) = (0.0f64, 0.0f64);
        for d in self.decks.iter().filter(|d| d.runs(now)) {
            most = most.max(self.up(d));
            bass += self.up(d) * d.bass.clamp(0.0, 1.0);
        }
        if most > HEARD { (bass / most).min(1.0) as f32 } else { 1.0 }
    }

    /// The decks with a track on them that hasn't been found in the library: deck, length and tempo.
    fn unknown(&self) -> Vec<(usize, f64, f64)> {
        self.decks.iter().enumerate().filter(|(_, d)| d.id.is_none() && d.long_s > 0.0).map(|(i, d)| (i, d.long_s, d.bpm)).collect()
    }

    /// The track on a deck, if that is still as long as it was when it was looked for.
    pub fn known(&mut self, deck: usize, long_s: f64, id: &str) {
        let d = &mut self.decks[deck];
        if (d.long_s - long_s).abs() < 0.001 {
            d.id = Some(id.to_string());
        }
    }

    fn ids(&self) -> Vec<String> {
        self.decks.iter().filter_map(|d| d.id.clone()).collect()
    }

    /// Which deck has the lights: the loudest that plays, once it is clearly so.
    fn choose(&mut self, now: Instant) {
        let loud: Vec<f64> = self.decks.iter().map(|d| if d.runs(now) { self.loud(d) } else { 0.0 }).collect();
        let has = self.lead.map_or(0.0, |l| loud[l]);
        let best = (0..DECKS).max_by(|a, b| loud[*a].total_cmp(&loud[*b])).filter(|&b| loud[b] > HEARD);
        let lead = match best {
            Some(b) if self.lead != Some(b) && loud[b] <= has * LOUDER => self.lead,
            b => b,
        };
        if let Some(was) = self.lead.filter(|_| lead != self.lead) {
            self.decks[was].done = true;
            self.kicks.clear();
        }
        self.lead = lead;
    }

    /// The kicks heard say how far on the track is of where Mixxx has it.
    fn by_its_kicks(&mut self, h: &Heard, t: &Loaded, lead: usize) {
        let d = &self.decks[lead];
        let Some(said) = d.pos_s(h.at) else { return };
        let (heard, track) = match &t.bass {
            Some(b) if h.bass.len() == h.curve.len() => (&h.bass, b.as_ref()),
            _ => (&h.curve, t.curve.as_ref()),
        };
        let bpm = t.bpm_at(said as f32);
        if bpm <= 20.0 {
            return;
        }
        let found = tracklock::by_kicks(heard, track, said as f32, d.speed as f32, 60.0 / bpm, tracklock::KICKS_YOUNG, true);
        let Some(off) = found.filter(|f| f.2 >= KICKS_ALIKE).map(|f| f.0 as f64 - said).filter(|o| o.abs() < MOST_OFF_S) else { return };
        if self.kicks.len() == KICKS_ASKED {
            self.kicks.remove(0);
        }
        self.kicks.push(off);
        if self.kicks.len() >= KICKS_ASKED / 4 {
            let mut all = self.kicks.clone();
            all.sort_by(f64::total_cmp);
            self.off_s += (all[all.len() / 2] - self.off_s) * KICKS_TAKE;
        }
    }

    /// Where the lights go now. `sound`: the track the sound is surely of, if
    /// any; `tracks`: those on the decks, as far as they are loaded.
    pub fn step(&mut self, now: Instant, h: Option<&Heard>, sound: Option<&str>, tracks: &[Loaded]) -> (Say, Locks) {
        let there = self.heard.is_some_and(|t| now.saturating_duration_since(t) < CLOSED);
        if !there {
            *self = Follower { off_s: self.off_s, ..Default::default() };
            return (Say::default(), (None, None, None));
        }
        self.choose(now);
        let runs = self.lead.is_some_and(|l| self.decks[l].runs(now));
        // Something else plays: rekordbox, with Mixxx open beside it.
        let ids = self.ids();
        let foreign = runs && sound.is_some_and(|s| !ids.iter().any(|i| i == s));
        self.another_since = if foreign { self.another_since.or(Some(now)) } else if sound.is_some() || !runs { None } else { self.another_since };
        let another = self.another_since.is_some_and(|t| now.saturating_duration_since(t) >= ANOTHER_FOR);
        let of = |d: &Deck| d.id.as_ref().and_then(|id| tracks.iter().find(|t| &t.content_id == id));
        let loud: Vec<f64> = self.decks.iter().map(|d| self.loud(d)).collect();
        // The other deck: one that can be heard, else one that has a track waiting.
        let others = |heard: bool| {
            let lead = self.lead;
            let loud = &loud;
            self.decks.iter().enumerate().filter(move |(i, d)| Some(*i) != lead && !d.done && d.id.is_some() && (d.runs(now) && loud[*i] > HEARD) == heard).max_by(|a, b| (a.1.playing, a.1.moved).cmp(&(b.1.playing, b.1.moved)))
        };
        let (coming, waiting) = (others(true), others(false));
        let alone = !self.decks.iter().enumerate().any(|(i, d)| Some(i) != self.lead && d.runs(now) && loud[i] > HEARD);
        let next = coming.and_then(|(_, d)| Some((d.clone(), of(d)?.clone())));
        // (Two decks may be fading out at once: the louder.)
        let leaving = self.decks.iter().enumerate().filter(|(i, d)| Some(*i) != self.lead && d.done && d.runs(now) && loud[*i] > HEARD).max_by(|a, b| loud[a.0].total_cmp(&loud[b.0]));
        let other = coming.map(|c| (c, false)).or(leaving.map(|l| (l, true))).and_then(|((i, d), leaving)| {
            let share = loud[i] / (loud[i] + self.lead.map_or(0.0, |l| loud[l])).max(1e-6);
            Some((d.clone(), of(d)?.clone(), leaving, share as f32))
        });
        let waits = waiting.filter(|_| coming.is_none()).and_then(|(_, d)| of(d)).map(|t| t.label.clone());
        let playing = self.lead.filter(|_| runs && !another).and_then(|l| Some((l, of(&self.decks[l])?.clone())));
        if let (Some((lead, t)), Some(h)) = (&playing, h) {
            let settled = self.decks[*lead].moved.is_none_or(|m| h.at.saturating_duration_since(m) > SETTLED);
            let new = self.kicks_at.is_none_or(|k| h.at.saturating_duration_since(k) >= KICKS_EVERY);
            if alone && settled && new && now.saturating_duration_since(h.at) < Duration::from_secs(1) {
                self.kicks_at = Some(h.at);
                self.by_its_kicks(h, t, *lead);
            }
        }
        let off = self.off_s;
        let lock_on = |d: &Deck, t: &Loaded| {
            let end_s = (d.pos_s(now)? + off) as f32;
            let fit = Fit { end_s, score: 1.0, rival_beat: 0.0, rival_bar: 0.0, rival_place: 0.0 };
            // (`stood`: the finder is told this place, so that it is right there when it has to take over.)
            let kicks = Kicks { times: tracklock::KICKS_YOUNG, mixed: !alone, stood: true, ..Default::default() };
            Some(Lock { track: t.clone(), end_s, at: now, pitch: d.speed as f32, fit, bar_known: true, place_known: true, confirmed: now, by_sound: true, from_deck: true, kicks })
        };
        let lock = playing.as_ref().and_then(|(l, t)| lock_on(&self.decks[*l], t));
        let next = next.filter(|_| lock.is_some()).and_then(|(d, t)| lock_on(&d, &t));
        let other = other.filter(|_| lock.is_some()).and_then(|(d, t, leaving, share)| Some(Other { lock: lock_on(&d, &t)?, leaving, share }));
        let decks = self.decks.iter().zip(&loud).map(|(d, w)| (of(d).map(|t| t.label.clone()), d.runs(now), *w as f32)).collect();
        let say = Say { there, led: lock.is_some(), another, waiting: waits.filter(|_| lock.is_some()), decks, bass: self.bass_heard(now), lead: self.lead, off_ms: off as f32 * 1000.0, delay_ms: self.delay_ms as f32, port: None, problem: None };
        (say, (lock, next, other))
    }
}

/// Whether a MIDI port may be one the add-on sends to. Only made-up ports are
/// opened: on Windows a controller belongs to the first program that opens it,
/// and that has to be the DJ's.
fn made_up(port: &str) -> bool {
    let p = port.to_lowercase();
    ["loopmidi", "loopbe", "iac", "kickline", "virtual"].iter().any(|n| p.contains(n))
}

type Came = (Said, Instant, u64);

fn unix_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn open(name: &str, tx: Sender<Came>) -> Result<midir::MidiInputConnection<()>, String> {
    let input = midir::MidiInput::new("Kickline decks").map_err(|e| e.to_string())?;
    let port = input.ports().into_iter().find(|p| input.port_name(p).as_deref() == Ok(name)).ok_or_else(|| format!("{name} has gone"))?;
    let came = move |_: u64, bytes: &[u8], _: &mut ()| {
        if let Some(said) = read(bytes) {
            let _ = tx.send((said, Instant::now(), unix_ms()));
        }
    };
    input.connect(&port, "kickline-decks", came, ()).map_err(|e| format!("couldn't open {name}: {e}"))
}

/// The made-up ports, opened as they come and let go of as they leave.
struct Ports {
    open: Vec<(String, midir::MidiInputConnection<()>)>,
    problem: Option<String>,
}

impl Ports {
    fn keep(&mut self, tx: &Sender<Came>) {
        let there: Vec<String> = crate::control::list_ports().into_iter().filter(|p| made_up(p)).collect();
        self.open.retain(|(n, _)| there.contains(n));
        self.problem = None;
        for name in there {
            if self.open.iter().any(|(n, _)| *n == name) {
                continue;
            }
            match open(&name, tx.clone()) {
                Ok(c) => self.open.push((name, c)),
                Err(e) => self.problem = Some(e),
            }
        }
    }
}

/// Which of the library's tracks is on a deck, of those that long in
/// Mixxx's: the one, or the one of them the sound is of.
fn which(of_that_length: Vec<Played>, bpm: f64, sound: Option<&str>) -> Option<Played> {
    let mut all = of_that_length;
    if all.len() > 1 && bpm > 20.0 {
        let near: Vec<Played> = all.iter().filter(|p| (p.bpm as f64 - bpm).abs() < 0.1).cloned().collect();
        if !near.is_empty() {
            all = near;
        }
    }
    let one = all.windows(2).all(|w| w[0].label() == w[1].label());
    if one { all.into_iter().next() } else { all.into_iter().find(|p| sound == Some(p.content_id.as_str())) }
}

/// The way in for messages kept in a file, to try it all without Mixxx (`--decks=`).
static KEPT: std::sync::OnceLock<Sender<Came>> = std::sync::OnceLock::new();

/// Messages kept as lines of seconds and the bytes in hex, handed on as the
/// music beside them gets there.
pub struct FromFile(std::collections::VecDeque<(f64, Said)>);

impl FromFile {
    pub fn open(path: &str) -> FromFile {
        let bytes = |s: &str| (0..s.len() / 2).filter_map(|i| u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()).collect::<Vec<u8>>();
        FromFile(std::fs::read_to_string(path).unwrap_or_default().lines().filter_map(|l| l.split_once('\t')).filter_map(|(t, hex)| Some((t.parse().ok()?, read(&bytes(hex))?))).collect())
    }

    pub fn play(&mut self, to_s: f64) {
        while self.0.front().is_some_and(|m| m.0 <= to_s) {
            if let (Some((_, said)), Some(tx)) = (self.0.pop_front(), KEPT.get()) {
                let _ = tx.send((said, Instant::now(), unix_ms()));
            }
        }
    }
}

/// Listen for the add-on in the background, for as long as Kickline runs.
pub fn start(status: Arc<Mutex<Status>>) {
    let (tx, rx) = channel();
    let _ = KEPT.set(tx.clone());
    let ports = Arc::new(Mutex::new((None, None)));
    let seen = ports.clone();
    // (Asking the system for its ports can take as long as it likes: on a thread of its own.)
    let _ = std::thread::Builder::new().name("deck-ports".into()).spawn(move || {
        let mut p = Ports { open: Vec::new(), problem: None };
        loop {
            p.keep(&tx);
            if let Ok(mut s) = seen.lock() {
                *s = (p.open.first().map(|o| o.0.clone()), p.problem.clone());
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
    let _ = std::thread::Builder::new().name("decks".into()).spawn(move || run(status, rx, ports));
}

#[allow(clippy::type_complexity)]
fn run(status: Arc<Mutex<Status>>, rx: Receiver<Came>, ports: Arc<Mutex<(Option<String>, Option<String>)>>) {
    let mut f = Follower::default();
    let (tx_loaded, loaded) = channel::<(String, Option<Loaded>)>();
    let mut loading: Vec<(String, Instant)> = Vec::new();
    let mut looked: Option<Instant> = None;
    let mut was_led = false;
    let mut last = Instant::now();
    loop {
        // (Messages are taken as they come; the lights are told twenty times a second.)
        let until = last + Duration::from_millis(50);
        loop {
            match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok((said, at, unix)) => f.take(said, at, unix),
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if Instant::now() >= until {
                break;
            }
        }
        last = Instant::now();
        let now = last;
        let (port, problem) = ports.lock().map(|p| p.clone()).unwrap_or_default();
        if f.heard.is_none() && !was_led {
            if let Ok(mut s) = status.lock() {
                s.decks = Say { port, problem, ..Default::default() };
            }
            continue;
        }
        let Ok((heard, sound, library)) = status.lock().map(|s| {
            // (What was heard is a lot to copy: only when it is asked for.)
            let due = f.kicks_at.is_none_or(|k| s.heard.as_ref().is_some_and(|h| h.at.saturating_duration_since(k) >= KICKS_EVERY));
            (s.heard.clone().filter(|_| due), s.sound.as_ref().filter(|r| r.sure()).map(|r| r.id.clone()), s.library.clone())
        }) else {
            return;
        };
        // Which tracks they are.
        let unknown = f.unknown();
        if !unknown.is_empty() && looked.is_none_or(|t| now.saturating_duration_since(t) > Duration::from_secs(2)) {
            looked = Some(now);
            if let Some(db) = crate::mixxx::find_db() {
                for (deck, long_s, bpm) in unknown {
                    let found = crate::mixxx::that_long(&db, long_s).unwrap_or_default();
                    // (A track that is in rekordbox's library too is rekordbox's: it has the better analysis.)
                    let found = library.lock().map(|l| found.into_iter().map(|p| l.same.get(&p.content_id).and_then(|id| l.tracks.get(id)).cloned().unwrap_or(p)).collect()).unwrap_or_default();
                    if let Some(p) = which(found, bpm, sound.as_deref()) {
                        f.known(deck, long_s, &p.content_id);
                        let have = status.lock().is_ok_and(|s| s.deck_tracks.iter().any(|t| t.content_id == p.content_id));
                        if !have && !loading.iter().any(|l| l.0 == p.content_id) {
                            loading.push((p.content_id.clone(), now));
                            let (tx, status, library) = (tx_loaded.clone(), status.clone(), library.clone());
                            // (Making a track of Mixxx's ready takes seconds, the first time.)
                            let _ = std::thread::Builder::new().name("deck-track".into()).spawn(move || {
                                let _ = tx.send((p.content_id.clone(), crate::rekordbox::made_ready(&status, &p, &library)));
                            });
                        }
                    }
                }
            }
        }
        while let Ok((id, t)) = loaded.try_recv() {
            loading.retain(|l| l.0 != id);
            match t {
                Some(t) => {
                    if let Ok(mut s) = status.lock() {
                        s.deck_tracks.push(t);
                    }
                }
                // (Not analysed yet, or its file can't be read: looked for again a little later.)
                None => f.decks.iter_mut().filter(|d| d.id.as_ref() == Some(&id)).for_each(|d| d.id = None),
            }
        }
        let ids = f.ids();
        let tracks = status.lock().map(|s| s.deck_tracks.clone()).unwrap_or_default();
        let (mut say, (lock, next, other)) = f.step(now, heard.as_ref(), sound.as_deref(), &tracks);
        (say.port, say.problem) = (port, problem);
        was_led = say.led;
        if let Ok(mut s) = status.lock() {
            s.deck_other = other;
            if say.led {
                (s.lock, s.next_lock) = (lock, next);
            } else if let Some(l) = s.lock.as_mut() {
                // (Listening goes on from there.)
                l.from_deck = false;
            }
            let playing = s.lock.as_ref().map(|l| l.track.content_id.clone());
            s.deck_tracks.retain(|t| ids.contains(&t.content_id) || playing.as_ref() == Some(&t.content_id));
            s.decks = say;
        };
    }
}

const FILES: [(&str, &str); 2] = [("Kickline.midi.xml", include_str!("../../../packaging/mixxx/Kickline.midi.xml")), ("Kickline-scripts.js", include_str!("../../../packaging/mixxx/Kickline-scripts.js"))];

/// Where Mixxx on this computer looks for add-ons of the DJ's own.
pub fn folder() -> Option<PathBuf> {
    Some(crate::mixxx::find_db()?.parent()?.join("controllers"))
}

/// How the add-on is in Mixxx's folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Installed {
    No,
    Older,
    Yes,
}

pub fn installed(folder: &Path) -> Installed {
    let there: Vec<Option<String>> = FILES.iter().map(|(n, _)| std::fs::read_to_string(folder.join(n)).ok()).collect();
    if there.iter().any(|t| t.is_none()) {
        Installed::No
    } else if there.iter().zip(FILES).all(|(t, (_, want))| t.as_deref() == Some(want)) {
        Installed::Yes
    } else {
        Installed::Older
    }
}

/// Put the add-on's two files in Mixxx's folder.
pub fn install(folder: &Path) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("Couldn't write to {}: {e}", folder.display());
    std::fs::create_dir_all(folder).map_err(failed)?;
    FILES.iter().try_for_each(|(name, text)| std::fs::write(folder.join(name), text).map_err(failed))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The very bytes the add-on makes (its script run by itself): deck 1 a
    /// quarter into RAGE, slowed by hand; deck 2's fader down and its bass off.
    #[test]
    fn what_the_add_on_sends_is_read_as_it_was_meant() {
        let place = [0xF0, 0x7D, 0x4B, 0x4C, 0x01, 0x01, 0x01, 0x01, 0x04, 0x00, 0x00, 0x00, 0x00, 0x40, 0x00, 0x0F, 0x3E, 0x3B, 0x0A, 0x10, 0x63, 0x33, 0xF7];
        let Some(Said::Place { deck: 0, playing: true, at, speed, clock }) = read(&place) else { panic!("{:?}", read(&place)) };
        assert!((at - 0.25).abs() < 1e-9 && (speed - 0.968).abs() < 1e-5, "{at} {speed}");
        assert_eq!(clock, 1_798_270_366_131 % CLOCK_ROUND);
        let track = [0xF0, 0x7D, 0x4B, 0x4C, 0x01, 0x02, 0x01, 0x00, 0x00, 0x14, 0x4C, 0x4F, 0x26, 0x02, 0x58, 0x44, 0x00, 0x75, 0x13, 0xF7];
        let Some(Said::Track { deck: 0, long_s, bpm }) = read(&track) else { panic!() };
        assert!((long_s - 489.7775).abs() < 0.001 && (bpm - 149.95).abs() < 0.01, "{long_s} {bpm}");
        let mixer = [0xF0, 0x7D, 0x4B, 0x4C, 0x01, 0x03, 0x20, 0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x00, 0x02, 0x19, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xF7];
        let Some(Said::Mixer { fader, decks }) = read(&mixer) else { panic!() };
        assert!((fader + 0.5).abs() < 0.001 && decks[0] == (0, 1.0) && decks[1].0 == 2 && (decks[1].1 - 0.391).abs() < 0.001, "{fader} {decks:?}");
        let bass = [0xF0, 0x7D, 0x4B, 0x4C, 0x01, 0x04, 0x20, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xF7];
        assert_eq!(read(&bass), Some(Said::Bass([1.0, 0.0, 0.0, 0.0])));
        // A controller's knob, another maker's message and half of one are not for it.
        for other in [&[0xB0, 1, 64][..], &[0xF0, 0x43, 0x10, 0xF7], &place[..12], &[]] {
            assert_eq!(read(other), None);
        }
    }

    fn track(id: &str) -> Loaded {
        let grid = (0..600).map(|b| lumen_core::anlz::GridBeat { in_bar: (b % 4 + 1) as u16, bpm: 150.0, ms: b * 400 }).collect();
        Loaded::new(id.into(), format!("Track {id}"), lumen_core::anlz::Analysis { grid, phrases: None, wave: Vec::new(), low: Vec::new() })
    }

    /// A set in Mixxx: two decks at the two ends of the crossfader, some twelve messages a second.
    struct Set {
        f: Follower,
        from: Instant,
        t: f64,
        tracks: Vec<Loaded>,
        /// Each deck's place (seconds, None: it stands still), its speed, and the crossfader.
        plays: [Option<f64>; 2],
        speed: f64,
        fader: f64,
        silent: bool,
        sound: Option<&'static str>,
    }

    const LONG_S: f64 = 240.0;

    impl Set {
        fn new() -> Set {
            Set { f: Follower::default(), from: Instant::now(), t: 0.0, tracks: vec![track("a"), track("b"), track("c")], plays: [None; 2], speed: 1.0, fader: -1.0, silent: false, sound: None }
        }

        fn now(&self) -> Instant {
            self.from + Duration::from_secs_f64(self.t)
        }

        fn load(&mut self, deck: usize, id: &str) {
            let long_s = LONG_S + id.as_bytes()[0] as f64;
            let now = self.now();
            self.f.take(Said::Track { deck, long_s, bpm: 150.0 }, now, 0);
            self.f.known(deck, long_s, id);
        }

        /// `s` seconds go by: what is said at the end of them.
        fn run(&mut self, s: f64) -> (Say, Locks) {
            let mut last = Default::default();
            for _ in 0..(s / 0.08).round() as usize {
                self.t += 0.08;
                let now = self.now();
                if !self.silent {
                    for d in 0..2 {
                        let long_s = self.f.decks[d].long_s;
                        let playing = self.plays[d].is_some();
                        if let Some(p) = &mut self.plays[d] {
                            *p += 0.08 * self.speed;
                        }
                        if long_s > 0.0 {
                            let at = self.plays[d].unwrap_or(0.0) / long_s;
                            self.f.take(Said::Place { deck: d, playing, at, speed: self.speed, clock: 0 }, now, 0);
                        }
                    }
                    self.f.take(Said::Mixer { fader: self.fader, decks: [(0, 1.0), (2, 1.0), (1, 0.0), (1, 0.0)] }, now, 0);
                }
                last = self.f.step(now, None, self.sound, &self.tracks);
            }
            last
        }
    }

    fn on(l: &Option<Lock>) -> Option<(&str, f32)> {
        l.as_ref().map(|l| (l.track.content_id.as_str(), l.end_s))
    }

    /// The bass knob, for the lights: out is out, but in a mix the bass of either track is enough.
    #[test]
    fn swapping_the_bass_of_two_tracks_is_no_cut() {
        let mut s = Set::new();
        s.load(0, "a");
        s.load(1, "b");
        s.plays = [Some(100.0), None];
        assert_eq!(s.run(1.0).0.bass, 1.0);
        s.f.take(Said::Bass([0.0, 1.0, 1.0, 1.0]), s.now(), 0);
        assert_eq!(s.run(0.5).0.bass, 0.0);
        (s.plays[1], s.fader) = (Some(0.0), 0.0);
        assert_eq!(s.run(0.5).0.bass, 1.0, "the track coming in has its bass");
        s.f.take(Said::Bass([1.0, 0.0, 1.0, 1.0]), s.now(), 0);
        assert_eq!(s.run(0.5).0.bass, 1.0, "swapped");
        s.f.take(Said::Bass([0.0, 0.0, 1.0, 1.0]), s.now(), 0);
        assert_eq!(s.run(0.5).0.bass, 0.0, "both out");
    }

    /// By ear the next track was known 12 to 25 s into a mix, and once not at
    /// all (26 December, 18:18). Mixxx had it on the other deck minutes before.
    #[test]
    fn the_next_track_is_known_as_soon_as_it_is_loaded() {
        let mut s = Set::new();
        s.load(0, "a");
        s.plays[0] = Some(10.0);
        let (say, (lock, next, _)) = s.run(1.0);
        assert!(say.led && say.waiting.is_none() && next.is_none());
        let (id, at) = on(&lock).unwrap();
        assert!(id == "a" && (at - 11.0).abs() < 0.05, "{id} {at}");
        s.load(1, "b");
        let (say, (_, next, _)) = s.run(0.5);
        assert_eq!(say.waiting.as_deref(), Some("Track b"));
        assert!(next.is_none(), "but nothing is being mixed yet");
        // Started with the crossfader still over: only in the headphones.
        s.plays[1] = Some(0.0);
        let (say, (_, next, _)) = s.run(1.0);
        assert!(say.waiting.is_some() && next.is_none());
        s.fader = -0.7;
        let (say, (lock, next, _)) = s.run(0.5);
        assert!(say.waiting.is_none(), "now it can be heard");
        assert_eq!((on(&lock).unwrap().0, on(&next).unwrap().0), ("a", "b"));
    }

    /// The lights go over as the faders do, once, and the track before is not
    /// "next" while it plays out, nor afterwards.
    #[test]
    fn the_lights_go_over_with_the_crossfader_and_only_once() {
        let mut s = Set::new();
        s.load(0, "a");
        s.load(1, "b");
        s.plays = [Some(200.0), Some(0.0)];
        let mut went = Vec::new();
        for k in 0..=100 {
            s.fader = -1.0 + k as f64 / 50.0;
            let (_, (lock, next, _)) = s.run(0.16);
            let id = on(&lock).unwrap().0.to_string();
            if went.last().is_none_or(|(l, _): &(String, f64)| *l != id) {
                went.push((id.clone(), s.fader));
            }
            assert!(id == "a" || next.is_none(), "the old one is not next");
        }
        assert_eq!(went.len(), 2, "{went:?}");
        assert!((0.0..0.2).contains(&went[1].1), "a little past the middle: {went:?}");
        s.plays[0] = None;
        let (say, _) = s.run(1.0);
        assert_eq!(say.waiting, None, "played already");
        s.load(0, "c");
        assert_eq!(s.run(0.5).0.waiting.as_deref(), Some("Track c"));
    }

    /// Basses swapped with both faders up: the sound goes over, and the lights with it.
    #[test]
    fn swapping_the_basses_takes_the_lights_over() {
        let mut s = Set::new();
        s.load(0, "a");
        s.load(1, "b");
        (s.plays, s.fader) = ([Some(200.0), None], 0.0);
        s.run(1.0);
        s.plays[1] = Some(0.0);
        s.f.take(Said::Bass([1.0, 0.0, 1.0, 1.0]), s.now(), 0);
        assert_eq!(on(&s.run(2.0).1 .0).unwrap().0, "a");
        s.f.take(Said::Bass([0.0, 1.0, 1.0, 1.0]), s.now(), 0);
        assert_eq!(on(&s.run(0.5).1 .0).unwrap().0, "b");
    }

    /// By ear the place was up to half a second out for 83 s, and in the wrong
    /// one of two like stretches for 22 s. A jump, a loop and a new speed are
    /// followed at the next message.
    #[test]
    fn a_jump_and_a_new_speed_are_followed_at_once() {
        let mut s = Set::new();
        s.load(0, "a");
        s.plays[0] = Some(100.0);
        s.run(2.0);
        s.plays[0] = Some(40.0);
        let (_, (lock, _, _)) = s.run(0.08);
        assert!((on(&lock).unwrap().1 - 40.08).abs() < 0.01, "{:?}", on(&lock));
        s.speed = 0.968;
        let (_, (lock, _, _)) = s.run(0.16);
        assert!((lock.unwrap().pitch - 0.968).abs() < 1e-4);
        let (_, (lock, _, _)) = s.run(10.0);
        assert!((on(&lock).unwrap().1 as f64 - s.plays[0].unwrap()).abs() < 0.01);
    }

    /// Mixxx closed in the middle of a set, or the port gone: listening has it
    /// again after a second.
    #[test]
    fn when_mixxx_goes_quiet_listening_takes_over() {
        let mut s = Set::new();
        s.load(0, "a");
        s.plays[0] = Some(100.0);
        assert!(s.run(2.0).0.led);
        s.silent = true;
        let (say, (lock, _, _)) = s.run(1.2);
        assert!(!say.led && lock.is_none());
        assert!(!s.run(5.0).0.there);
        s.silent = false;
        s.load(0, "a");
        assert!(s.run(1.0).0.led, "and back when it comes back");
    }

    /// Mixxx left playing to nobody while the set is played from rekordbox:
    /// what is heard is none of its tracks.
    #[test]
    fn mixxx_is_not_believed_while_another_track_is_heard() {
        let mut s = Set::new();
        s.load(0, "a");
        s.plays[0] = Some(10.0);
        s.sound = Some("elsewhere");
        assert!(s.run(6.0).0.led, "for some seconds it may be the track before");
        let (say, (lock, _, _)) = s.run(4.0);
        assert!(say.another && !say.led && lock.is_none());
        s.sound = None;
        assert!(s.run(3.0).0.another, "nothing named says nothing");
        s.sound = Some("a");
        assert!(s.run(0.2).0.led);
    }

    /// A deck with a track that isn't in the library: listening does what it can.
    #[test]
    fn a_track_that_is_not_known_is_left_to_listening() {
        let mut s = Set::new();
        let now = s.now();
        s.f.take(Said::Track { deck: 0, long_s: 300.0, bpm: 174.0 }, now, 0);
        s.plays[0] = Some(10.0);
        let (say, (lock, _, _)) = s.run(2.0);
        assert!(say.there && !say.led && lock.is_none());
    }

    #[test]
    fn tracks_of_one_length_are_told_apart_by_tempo_then_by_sound() {
        let p = |id: &str, title: &str, bpm| Played { content_id: id.into(), title: title.into(), bpm, ..Default::default() };
        let all = || vec![p("a", "A", 150.0), p("b", "B", 155.0), p("c", "C", 155.0)];
        assert_eq!(which(all(), 150.0, None).unwrap().content_id, "a");
        assert!(which(all(), 155.0, None).is_none());
        assert_eq!(which(all(), 155.0, Some("c")).unwrap().content_id, "c");
        assert_eq!(which(vec![p("a", "A", 150.0)], 0.0, None).unwrap().content_id, "a", "no tempo said yet");
    }

    /// On Windows the first program to open a controller has it: Kickline may
    /// only open the made-up ports.
    #[test]
    fn the_djs_controller_is_left_alone() {
        assert!(made_up("loopMIDI Port") && made_up("IAC Driver Bus 1"));
        assert!(!made_up("DDJ-FLX10") && !made_up("Launchpad Mini") && !made_up("Traktor Kontrol S4"));
    }

    #[test]
    fn the_add_on_is_put_in_mixxxs_folder_and_an_old_one_noticed() {
        let dir = std::env::temp_dir().join(format!("kickline-addon-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let folder = dir.join("controllers");
        assert_eq!(installed(&folder), Installed::No);
        install(&folder).unwrap();
        assert_eq!(installed(&folder), Installed::Yes);
        std::fs::write(folder.join("Kickline-scripts.js"), "// the trial").unwrap();
        assert_eq!(installed(&folder), Installed::Older);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The trial of 26 December over again: what Mixxx's log says the add-on
    /// sent, with the recording Kickline made of the same set. KICKLINE_SET,
    /// KICKLINE_FILES, KICKLINE_DECKS (lines of: seconds, then `P deck playing
    /// at speed`, `T deck title long_s` or `M fader volume volume`).
    #[test]
    #[ignore]
    fn replay_the_decks() {
        crate::set_recording::tests::with_what_was_heard(|loaded, heard| {
            let base = Instant::now();
            let lines: Vec<(f64, Vec<String>)> = std::fs::read_to_string(std::env::var("KICKLINE_DECKS").unwrap()).unwrap().lines().map(|l| l.split('\t').map(String::from).collect::<Vec<_>>()).map(|v| (v[0].parse().unwrap(), v)).collect();
            let (mut f, mut k, mut t) = (Follower::default(), 0, 1.0);
            let n = |s: &str| s.parse::<f64>().unwrap();
            let when = |t: f64| base + Duration::from_secs_f64(t + 100.0);
            while let Some(mut h) = heard(t) {
                while k < lines.len() && lines[k].0 <= t {
                    let v = &lines[k].1;
                    let deck = v.get(2).map_or(0, |d| d.parse::<usize>().unwrap_or(1) - 1);
                    let said = match v[1].as_str() {
                        "P" => Said::Place { deck, playing: v[3] == "1", at: n(&v[4]), speed: n(&v[5]), clock: 0 },
                        "T" => Said::Track { deck, long_s: n(&v[4]), bpm: 0.0 },
                        _ => Said::Mixer { fader: n(&v[2]), decks: [(0, n(&v[3])), (2, n(&v[4])), (1, 0.0), (1, 0.0)] },
                    };
                    f.take(said, when(lines[k].0), 0);
                    if v[1] == "T" {
                        if let Some(l) = loaded.iter().find(|l| l.label.contains(&v[3])) {
                            f.known(deck, n(&v[4]), &l.content_id);
                        }
                    }
                    k += 1;
                }
                h.at = when(t);
                let (say, (lock, next, _)) = f.step(when(t), Some(&h), None, loaded);
                let fits: Vec<String> = loaded.iter().map(|l| format!("{:.2}", lock.as_ref().map_or(0.0, |k| crate::rekordbox::fits_at(l, &h, k.end_s, k.pitch)))).collect();
                println!("AT\t{t:.2}\t{}\t{}\t{:.1}\t{}\t{}", say.led as u8, lock.as_ref().map_or("-", |l| &l.track.label), say.off_ms, next.as_ref().map_or("-", |l| &l.track.label), fits.join(" "));
                t += 0.25;
            }
        });
    }
}
