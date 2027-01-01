use crate::director::{Director, DirectorSettings, Input as DirectorInput};
use crate::sections::{LayerLook, Looks, Section, SectionDetector};
use crate::audio::{AudioBand, AudioBands, AudioLink};
use crate::blend::{composite, BlendMode};
use crate::effect::Effect;
use crate::frame::{Frame, Rgba};
use crate::generator::Generator;
use crate::modifiers::{Modifiers, Warp};
use crate::palette::{Paint, Palettes};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Clip {
    /// Its own number (see `grid::fresh_id`): it stays the same clip wherever it is dragged.
    #[serde(default = "crate::grid::fresh_id")]
    pub id: u64,
    pub name: String,
    pub generator: Generator,
    /// How fast the clip runs against the clock (0.25 to 4 is usual).
    #[serde(default = "clip_speed")]
    pub speed: f32,
    /// Loop for ever, or play once and go dark.
    #[serde(default)]
    pub transport: Transport,
    /// How long a one-shot plays, in clip beats.
    #[serde(default = "eight")]
    pub length_beats: f32,
    /// Clip beats to fade in after a trigger.
    #[serde(default)]
    pub fade_in: f32,
    /// Clip beats to fade out: at the end of a one-shot, and when the clip is stopped.
    #[serde(default)]
    pub fade_out: f32,
    /// The settings that move by themselves, by name (see `drive`).
    #[serde(default, skip_serializing_if = "crate::drive::Drives::is_empty")]
    pub drives: crate::drive::Drives,
}

fn clip_speed() -> f32 {
    1.0
}

fn centre() -> (f32, f32) {
    (0.5, 0.5)
}

fn half() -> f32 {
    0.5
}

fn eight() -> f32 {
    8.0
}

/// Which side of the crossfader a layer sits on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Deck {
    /// Not on a deck: the crossfader leaves it alone.
    #[default]
    Both,
    A,
    B,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Transport {
    #[default]
    Loop,
    OneShot,
}

impl Clip {
    pub fn new(name: impl Into<String>, generator: Generator) -> Self {
        Clip { id: crate::grid::fresh_id(), name: name.into(), generator, speed: 1.0, transport: Transport::Loop, length_beats: 8.0, fade_in: 0.0, fade_out: 0.0, drives: Default::default() }
    }
}

/// A row of clip slots. Index 0 in `Composition::layers` is the TOP layer.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Layer {
    /// Its own number (see `grid::fresh_id`).
    #[serde(default = "crate::grid::fresh_id")]
    pub id: u64,
    pub name: String,
    pub clips: Vec<Option<Clip>>,
    pub active: Option<usize>,
    pub opacity: f32,
    pub blend: BlendMode,
    pub effects: Vec<Effect>,
    pub bypass: bool,
    /// Only this one is seen, and others that are soloed with it.
    #[serde(skip)]
    pub solo: bool,
    /// Layer opacity follows an audio band.
    #[serde(default)]
    pub audio_opacity: Option<AudioLink>,
    /// Jump to the next clip in this layer on every hit of this band
    /// (Kick, Snare or HiHat).
    #[serde(default)]
    pub advance_on: Option<AudioBand>,
    /// Only light this group of fixtures (a "slice"); None = every fixture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// What this layer does in each song section's look.
    #[serde(default)]
    pub looks: [LayerLook; 5],
    /// Beat position at which the active clip was triggered.
    #[serde(skip)]
    pub trigger_beat: f64,
    /// A or B side of the crossfader (Both = not on a deck).
    #[serde(default)]
    pub deck: Deck,
    #[serde(skip)]
    seen_hits: Option<u64>,
    /// Beat at which the clip was told to stop and is fading out.
    #[serde(skip)]
    pub released_at: Option<f64>,
    /// What it has been told to play next, until the beat or the bar it waits for (see `launch`).
    #[serde(skip)]
    pub waiting: Option<crate::launch::Waiting>,
    /// Drawn mirrored, left for right (Auto turns a look round in a long drop).
    #[serde(skip)]
    pub mirrored: bool,
    /// Its settings that move by themselves: its level, and the numbers of its effects (see `drive`).
    #[serde(default, skip_serializing_if = "crate::drive::Drives::is_empty")]
    pub drives: crate::drive::Drives,
    /// How far its clip has run, while the clip's speed moves by itself.
    #[serde(skip)]
    pub ran: Option<crate::drive::Ran>,
    /// On top of whatever it plays: mirrored, repeated, larger, trails, chopped.
    #[serde(default, skip_serializing_if = "Modifiers::is_none")]
    pub modifiers: Modifiers,
    /// Chopped no faster than flash-safe allows (Auto's own).
    #[serde(skip)]
    pub flash_safe: bool,
    /// A beat and colours of its own, while it belongs to another track than the one the show goes by.
    #[serde(skip)]
    pub own: Option<Own>,
    /// What it is on groups of lights that have rules of their own (Auto's layers).
    #[serde(skip)]
    pub by_group: crate::director::ByGroup,
}

/// The beat and the colours of the other track in a mix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Own {
    pub beat: f64,
    pub colors: [crate::palette::Rgb; 4],
}

/// The other track in a mix, as the DJ's decks say (set by the engine each
/// frame): the one coming in, or the one before going out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OtherTrack {
    /// Any number that tells one track from another.
    pub id: u64,
    /// It had the lights before the one that has them now.
    pub leaving: bool,
    /// How much of what is heard it is, 0 to 1.
    pub share: f32,
    /// Where it is, by its own beats: for the lights, like `Composition::beat`.
    pub beat: f64,
    pub bar_pos: Option<f64>,
    pub section: Section,
    pub beats_in: u32,
    pub part_ahead: Option<f32>,
    /// Beats until its next drop, when that is its next part.
    pub drop_ahead: Option<f32>,
    pub drop: Option<f32>,
}

/// Auto for that other track, beside the one for the track playing: its
/// layers, colours and beat, and how much of the lights it has.
#[derive(Clone, Debug)]
pub struct Beside {
    id: u64,
    pub director: Director,
    pub auto: Vec<Layer>,
    palettes: Palettes,
    phrase: crate::set::Phrase,
    /// Its beat, counted from near the show's own; and what is added to the track's for that.
    beat: f64,
    from: Option<f64>,
    pub share: f32,
}

/// How bright a look is for its share of the sound. (Straight in proportion,
/// the lights dip by a third in the middle of a mix: two halves of two
/// different looks don't make a whole.)
fn blend(share: f32) -> f32 {
    share.clamp(0.0, 1.0).powf(0.6)
}

/// How quickly the lights follow the faders (seconds; how loud the decks are
/// is read four times a second).
const FADER_S: f64 = 0.25;

impl Layer {
    fn warp(&self, audio: &AudioBands, mid: (f32, f32)) -> Warp {
        self.modifiers.warp(audio.get(AudioBand::Kick), self.mirrored, mid)
    }

    /// How much of the layer the crossfader lets through.
    pub fn deck_gain(&self, crossfade: f32) -> f32 {
        let x = crossfade.clamp(0.0, 1.0);
        match self.deck {
            Deck::Both => 1.0,
            Deck::A => (2.0 * (1.0 - x)).min(1.0),
            Deck::B => (2.0 * x).min(1.0),
        }
    }

    /// The active clip.
    pub fn clip(&self) -> Option<&Clip> {
        self.active.and_then(|i| self.clips.get(i)).and_then(|c| c.as_ref())
    }

    /// The active clip's own beat at clock `beat`: time since the trigger, scaled by its speed.
    pub fn local_beat(&self, beat: f64) -> f64 {
        if let Some(r) = self.ran {
            return r.local;
        }
        let speed = self.clip().map_or(1.0, |c| c.speed.clamp(0.0625, 16.0)) as f64;
        (beat - self.trigger_beat).max(0.0) * speed
    }

    /// What the layer plays at clock `beat`: the clip's own beat and its fade
    /// (0 to 1), or None when nothing is playing (no clip, a finished
    /// one-shot, or a fade-out that has run out).
    pub fn playing(&self, beat: f64) -> Option<(f64, f32)> {
        let clip = self.clip()?;
        let local = self.local_beat(beat);
        let mut fade = 1.0f32;
        if clip.fade_in > 0.0 {
            fade = fade.min((local / clip.fade_in as f64) as f32);
        }
        if clip.transport == Transport::OneShot {
            if local >= clip.length_beats as f64 {
                return None;
            }
            if clip.fade_out > 0.0 {
                fade = fade.min(((clip.length_beats as f64 - local) / clip.fade_out as f64) as f32);
            }
        }
        if let Some(r) = self.released_at {
            let rel = (beat - r).max(0.0) * clip.speed.clamp(0.0625, 16.0) as f64;
            let gone = if clip.fade_out > 0.0 { (rel / clip.fade_out as f64) as f32 } else { 1.0 };
            if gone >= 1.0 {
                return None;
            }
            fade *= 1.0 - gone;
        }
        Some((local, fade.clamp(0.0, 1.0)))
    }

    pub fn new(name: impl Into<String>, columns: usize) -> Self {
        Layer {
            id: crate::grid::fresh_id(),
            name: name.into(),
            clips: vec![None; columns],
            active: None,
            opacity: 1.0,
            blend: BlendMode::Add,
            effects: Vec::new(),
            bypass: false,
            solo: false,
            audio_opacity: None,
            advance_on: None,
            target: None,
            looks: [LayerLook::Keep; 5],
            trigger_beat: 0.0,
            deck: Deck::Both,
            seen_hits: None,
            released_at: None,
            waiting: None,
            drives: Default::default(),
            ran: None,
            mirrored: false,
            modifiers: Modifiers::default(),
            flash_safe: false,
            own: None,
            by_group: Default::default(),
        }
    }

    fn next_clip(&self) -> Option<usize> {
        let n = self.clips.len();
        let start = self.active.map(|a| a + 1).unwrap_or(0);
        (0..n).map(|i| (start + i) % n).find(|&i| self.clips[i].is_some())
    }
}

fn one() -> f32 {
    1.0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Composition {
    /// An effect being tried on the real lights from the maker: it plays
    /// instead of everything else.
    #[serde(skip)]
    pub trial: Option<crate::fx::Trial>,
    pub width: usize,
    pub height: usize,
    pub columns: usize,
    pub layers: Vec<Layer>,
    /// Master brightness 0..1.
    pub master: f32,
    /// Crossfader: 0 = all deck A, 1 = all deck B, the middle = both at full.
    #[serde(default = "half")]
    pub crossfade: f32,
    /// When a clip that is clicked starts.
    #[serde(default)]
    pub launch: crate::launch::Launch,
    /// How far past its last line the beat was, in the frame before.
    #[serde(skip)]
    pub(crate) line: crate::launch::Line,
    /// What played, saved to come back to, in order (see `cues`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cues: Vec<crate::cues::Cue>,
    /// The cue last gone to, by its number, and the one that waits for its beat.
    #[serde(skip)]
    pub cue_now: Option<u64>,
    #[serde(skip)]
    pub cue_waits: Option<crate::cues::CueWaits>,
    /// What the settings that move by themselves go by, besides the beat and the sound (see `drive`).
    #[serde(skip)]
    pub knobs: crate::drive::Knobs,
    #[serde(skip)]
    pub last_hits: crate::drive::LastHits,
    /// Left, centre and right faders for the stage roles.
    #[serde(default)]
    pub gains: crate::roles::RoleGains,
    /// MIDI and OSC controls (saved with the show).
    #[serde(default)]
    pub controls: crate::controls::ControlMap,
    pub bpm: f64,
    #[serde(default)]
    pub palettes: Palettes,
    /// A look for each song section, switched automatically if `looks.auto`.
    #[serde(default)]
    pub looks: Looks,
    /// Auto mode's settings.
    #[serde(default)]
    pub director: DirectorSettings,
    /// Listens for song sections.
    #[serde(skip)]
    pub sections: SectionDetector,
    /// Auto mode's own layers (pairs, for crossfades). Under the user's layers.
    #[serde(skip)]
    pub auto: Vec<Layer>,
    /// What Auto is doing right now.
    #[serde(skip)]
    pub director_rt: Director,
    /// A drop the sound has just confirmed (see `drop_landed`), until the next frame takes it.
    #[serde(skip)]
    drop_hit: bool,
    /// Groups in the show, for Auto's per-group motion (set by the engine).
    #[serde(skip)]
    pub auto_groups: Vec<String>,
    /// What each group is for (set by the engine from the stage).
    #[serde(skip)]
    pub auto_roles: crate::roles::RoleMap,
    /// The shape each group makes (set by the engine from the stage).
    #[serde(skip)]
    pub auto_shapes: Vec<(String, crate::shape::Shape)>,
    /// The middle of the rig on the canvas (set by the engine).
    #[serde(skip, default = "centre")]
    pub stage_mid: (f32, f32),
    /// The music has stopped for good (set by the engine).
    #[serde(skip)]
    pub idle: bool,
    /// Nothing is heard just now: there is no beat to show (set by the engine).
    #[serde(skip)]
    pub quiet: bool,
    /// Brightness from the current section's look (1 when looks are off).
    #[serde(skip, default = "one")]
    pub look_level: f32,
    /// The brightness given for the part of the song that came last.
    #[serde(skip, default = "one")]
    part_level: f32,
    /// The part of the song a moment ago.
    #[serde(skip)]
    part_was: Option<Section>,
    /// The beat the lights are drawn at (the analysis beat moved earlier by the
    /// output lookahead).
    #[serde(skip)]
    pub beat: f64,
    /// The beat aligned to the audio as it arrives: sections and Auto use it.
    #[serde(skip)]
    pub analysis_beat: f64,
    /// Beats since the "1" of the bar, when the clock knows.
    #[serde(skip)]
    pub bar_pos: Option<f64>,
    /// The clock can be trusted (a locked tracker or Link).
    #[serde(skip)]
    pub steady: bool,
    /// Bars until the song's part changes, where the track's own parts say so (set by the engine).
    #[serde(skip)]
    pub part_ahead: Option<f32>,
    /// Beats until a drop, when that is the next part (set by the engine).
    #[serde(skip)]
    pub drop_ahead: Option<f32>,
    /// How big the drop playing is beside the track's others (set by the engine).
    #[serde(skip)]
    pub drop_size: Option<f32>,
    /// How far out the DJ has the bass (0: all there, 1: gone; set by the engine).
    #[serde(skip)]
    pub bass_out: f32,
    /// The track playing, while it is known, and the other one in a mix (set by the engine).
    #[serde(skip)]
    pub track_id: Option<u64>,
    #[serde(skip)]
    pub other_track: Option<OtherTrack>,
    /// What Auto plays for that other track.
    #[serde(skip)]
    pub beside: Option<Box<Beside>>,
    /// The part of a track that has just taken over, until the detector is on it too (or this beat).
    #[serde(skip)]
    taken_over: Option<(Section, u32, f64)>,
    /// In the drop of a known track, its beat sure (set by the engine): the beat stands in for kicks not heard.
    #[serde(skip)]
    pub sure_drop: bool,
    #[serde(skip)]
    kicks: crate::kicks::Kicks,
    /// The sound as it was heard, with no such kicks.
    #[serde(skip)]
    pub heard: AudioBands,
    #[serde(skip)]
    mixed_at_s: f64,
    /// Seconds since the engine started (advanced by the engine).
    #[serde(skip)]
    pub time_s: f64,
    #[serde(skip)]
    pub phrase: crate::set::Phrase,
    #[serde(skip)]
    pub memory: crate::set::SetMemory,
    #[serde(skip)]
    pub audio: AudioBands,
}

impl Composition {
    pub fn new(width: usize, height: usize, columns: usize) -> Self {
        Composition {
            trial: None,
            width,
            height,
            columns,
            layers: Vec::new(),
            master: 1.0,
            crossfade: 0.5,
            launch: Default::default(),
            line: Default::default(),
            cues: Vec::new(),
            cue_now: None,
            cue_waits: None,
            knobs: Default::default(),
            last_hits: Default::default(),
            gains: Default::default(),
            controls: Default::default(),
            bpm: 120.0,
            palettes: Palettes::default(),
            looks: Looks::default(),
            director: DirectorSettings::default(),
            sections: SectionDetector::default(),
            auto: Vec::new(),
            director_rt: Director::default(),
            drop_hit: false,
            stage_mid: centre(),
            auto_groups: Vec::new(),
            auto_roles: Default::default(),
            auto_shapes: Vec::new(),
            idle: false,
            quiet: false,
            look_level: 1.0,
            part_level: 1.0,
            part_was: None,
            beat: 0.0,
            analysis_beat: 0.0,
            bar_pos: None,
            steady: false,
            part_ahead: None,
            drop_ahead: None,
            drop_size: None,
            bass_out: 0.0,
            track_id: None,
            other_track: None,
            beside: None,
            taken_over: None,
            sure_drop: false,
            kicks: Default::default(),
            heard: AudioBands::default(),
            mixed_at_s: 0.0,
            time_s: 0.0,
            phrase: Default::default(),
            memory: Default::default(),
            audio: AudioBands::default(),
        }
    }

    /// A demo set showing how to split the music across layers:
    /// kick flashes, snare steps through chases, bass drives the background.
    /// Swap in an edited copy of the show (undo/redo) while keeping what's
    /// live: the playhead, audio, tempo, master, which clips are playing and
    /// the current palette. Nothing jumps or restarts.
    pub fn replace_show(&mut self, mut new: Composition) {
        new.beat = self.beat;
        new.audio = self.audio;
        new.bpm = self.bpm;
        new.master = self.master;
        new.play_on(self);
        for l in &mut new.layers {
            let old = self.layers.iter().find(|o| o.id == l.id);
            l.seen_hits = old.and_then(|o| o.seen_hits);
            l.solo = old.is_some_and(|o| o.solo);
        }
        new.palettes.keep_live(&self.palettes);
        new.sections = std::mem::take(&mut self.sections);
        new.auto = std::mem::take(&mut self.auto);
        new.director_rt = std::mem::take(&mut self.director_rt);
        new.auto_groups = std::mem::take(&mut self.auto_groups);
        new.auto_roles = std::mem::take(&mut self.auto_roles);
        new.auto_shapes = std::mem::take(&mut self.auto_shapes);
        new.beside = self.beside.take();
        (new.track_id, new.other_track, new.taken_over, new.mixed_at_s, new.drop_size) = (self.track_id, self.other_track, self.taken_over, self.mixed_at_s, self.drop_size);
        (new.look_level, new.part_level, new.part_was) = (self.look_level, self.part_level, self.part_was);
        (new.cue_now, new.cue_waits, new.line) = (self.cue_now, None, self.line);
        (new.knobs, new.last_hits) = (std::mem::take(&mut self.knobs), self.last_hits);
        *self = new;
    }

    pub fn demo() -> Self {
        let cols = 6;
        let mut c = Composition::new(64, 36, cols);

        let mut kick = Layer::new("Kick", cols);
        kick.clips[0] = Some(Clip::new("Kick white", Generator::AudioFlash { band: AudioBand::Kick, color: Paint::Rgb([1.0, 1.0, 1.0]) }));
        kick.clips[1] = Some(Clip::new("Kick red", Generator::AudioFlash { band: AudioBand::Kick, color: Paint::Rgb([1.0, 0.0, 0.0]) }));
        kick.clips[2] = Some(Clip::new("Hat blue", Generator::AudioFlash { band: AudioBand::HiHat, color: Paint::Rgb([0.3, 0.6, 1.0]) }));
        kick.opacity = 0.7;

        let mut fx = Layer::new("Snare chases", cols);
        fx.clips[0] = Some(Clip::new("White chase", Generator::Chase { color: Paint::Rgb([1.0, 1.0, 1.0]), width: 0.25, beats_per_cycle: 2.0 }));
        fx.clips[1] = Some(Clip::new("Strobe", Generator::Strobe { color: Paint::Rgb([1.0, 1.0, 1.0]), per_beat: 2.0, duty: 0.3 }));
        fx.clips[2] = Some(Clip::new("Palette chase", Generator::Chase { color: Paint::Slot(1), width: 0.4, beats_per_cycle: 4.0 }));
        fx.advance_on = Some(AudioBand::Snare);
        fx.audio_opacity = Some(AudioLink { band: AudioBand::HighMid, amount: 0.6 });

        let mut bg = Layer::new("Bass background", cols);
        bg.blend = BlendMode::Normal;
        bg.clips[0] = Some(Clip::new("Rainbow", Generator::Rainbow { scale: 1.0, beats_per_cycle: 8.0 }));
        bg.clips[1] = Some(Clip::new("Plasma", Generator::Plasma { scale: 1.0, speed: 1.0 }));
        bg.clips[2] = Some(Clip::new("Red", Generator::Solid { color: Paint::Rgb([1.0, 0.0, 0.1]) }));
        bg.clips[3] = Some(Clip::new("Blue", Generator::Solid { color: Paint::Rgb([0.0, 0.2, 1.0]) }));
        bg.clips[4] = Some(Clip::new("Bands", Generator::Bands));
        bg.clips[5] = Some(Clip::new("Palette wash", Generator::PaletteWash { beats_per_cycle: 16.0 }));
        bg.effects.push(Effect::AudioBrightness { band: AudioBand::Bass, amount: 0.7 });

        // Strip effects on top, none playing: click one to try it.
        let mut strips = Layer::new("Strip effects", cols);
        strips.blend = BlendMode::Add;
        let presets = crate::strip::StripClip::presets();
        for (slot, want) in ["Meteor", "Kick burst", "Hi-hat sparkle", "Bass meter", "Fill to the bar", "Wave across strips"].iter().enumerate() {
            if let Some((name, sc)) = presets.iter().find(|(n, _)| n == want) {
                strips.clips[slot] = Some(Clip::new(*name, Generator::Strip(*sc)));
            }
        }

        c.layers.push(strips);
        c.layers.push(kick);
        c.layers.push(fx);
        c.layers.push(bg);
        c.trigger(1, 0);
        c.trigger(3, 0);
        c
    }

    pub fn tick(&mut self, dt_seconds: f64) {
        self.beat += dt_seconds * self.bpm / 60.0;
        self.analysis_beat = self.beat;
        self.bar_pos = None;
        self.steady = false;
        self.start_what_waits();
    }

    /// Take the decided clock: the render beat the lights use, the analysis
    /// beat the detectors use, and the tempo.
    pub fn set_clock_out(&mut self, o: &crate::clock::ClockOut) {
        self.set_clock(o.render_beat, o.tempo);
        self.analysis_beat = o.analysis_beat;
        self.bar_pos = o.bar_pos;
        self.steady = o.steady;
        self.start_what_waits();
    }

    /// Follow an external clock (Ableton Link): jump straight to its beat and tempo.
    pub fn set_clock(&mut self, beat: f64, bpm: f64) {
        // If the session's beat jumps (a peer re-synced), keep clip-relative time sane.
        let jump = beat - self.beat;
        if jump.abs() > 8.0 {
            for l in &mut self.layers {
                l.trigger_beat += jump;
                if let Some(r) = &mut l.released_at {
                    *r += jump;
                }
            }
        }
        self.beat = beat;
        self.analysis_beat = beat;
        self.bpm = bpm;
        self.settle_releases();
    }

    /// Beat and Bar pulses from the clock: 1.0 on the beat, fading over ~150 ms.
    fn clock_pulses(&self, a: &mut AudioBands) {
        // (The clock counts on through a silence, so that the beat is there when the music is back.)
        if self.quiet {
            a.set(AudioBand::Beat, 0.0);
            a.set(AudioBand::Bar, 0.0);
            (a.hits[3], a.hits[4]) = (self.audio.hits[3], self.audio.hits[4]);
            return;
        }
        let spb = 60.0 / self.bpm.max(1.0);
        let beat = self.beat.max(0.0);
        let since_beat = beat.fract() * spb;
        let bar = self.sections.profile.beats_per_bar.clamp(2, 12) as f64;
        let since_bar = (beat / bar).fract() * bar * spb;
        a.set(AudioBand::Beat, (-(since_beat / 0.15)).exp() as f32);
        a.set(AudioBand::Bar, (-(since_bar / 0.25)).exp() as f32);
        a.hits[3] = beat.floor() as u64;
        a.hits[4] = (beat / bar).floor() as u64;
    }

    /// Feed in the latest audio analysis. Handles "advance on hit" layers.
    /// A drop has just landed, confirmed by the sound (the engine's drop
    /// watch): the impact fires on the next frame, and a build-up or pause
    /// becomes the drop.
    pub fn drop_landed(&mut self) {
        self.drop_hit = true;
    }

    /// The bass has just slammed back in: everything hits, whatever the part.
    pub fn bass_back(&mut self) {
        self.director_rt.hit();
    }

    pub fn set_audio(&mut self, mut audio: AudioBands) {
        self.clock_pulses(&mut audio);
        // (Levelled out, what little is left of the bass would soon be turned up again.)
        if self.bass_out > 0.0 {
            for b in [AudioBand::Sub, AudioBand::Bass, AudioBand::Kick] {
                audio.set(b, audio.get(b) * (1.0 - self.bass_out.min(1.0)));
            }
        }
        self.heard = audio;
        let mut shown = audio;
        self.kicks.step(&mut shown, self.beat, self.bpm, self.sure_drop && self.steady && self.bass_out < 0.5);
        self.audio = shown;
        self.palettes.update(&audio, self.beat);
        self.sections.set_profile(self.director.genre.profile());
        let bpb = self.sections.profile.beats_per_bar;
        self.last_hits.update(&self.heard, self.beat, bpb.clamp(2, 12) as f64);
        let now = self.moment();
        self.layers.iter_mut().for_each(|l| l.run_on(&now));
        self.phrase.update(self.analysis_beat, self.bar_pos, bpb);
        self.memory.tempo(self.time_s, self.bpm, self.steady);
        let mut changed = self.sections.update(&audio, self.analysis_beat);
        // The low end heard to land between beats: the hit, whatever the part.
        if self.sections.take_landed() {
            self.director_rt.hit();
        }
        if std::mem::take(&mut self.drop_hit) {
            self.director_rt.hit();
            if let Some(s) = self.sections.confirm_drop() {
                changed = Some(s);
            }
        }
        if let Some(s) = changed {
            self.memory.section(s);
            // A drop, or the groove returning after a pause, starts a phrase.
            if matches!(s, Section::Drop) || (s == Section::Groove && matches!(self.sections.past.back(), Some((Section::Pause, _)))) {
                self.phrase.anchor();
            }
        }
        // (The part that shows: one the DJ calls by hand is one too.)
        let part = self.sections.current();
        if self.part_was.replace(part).is_some_and(|was| was != part) && self.looks.auto {
            self.apply_look(part);
        }
        self.run_director();
        // (Between tracks is no pause in a song: the calm look is as bright as it is meant to be.)
        let calm = self.idle && self.director.on && !self.user_playing();
        self.look_level = if self.looks.auto && !calm { self.part_level } else { 1.0 };
        let mut advance = Vec::new();
        for (i, l) in self.layers.iter_mut().enumerate() {
            let Some(slot) = l.advance_on.and_then(AudioBand::hit_slot) else {
                l.seen_hits = None;
                continue;
            };
            let now = audio.hits[slot];
            if let Some(prev) = l.seen_hits {
                if now != prev {
                    advance.push(i);
                }
            }
            l.seen_hits = Some(now);
        }
        for i in advance {
            if let Some(next) = self.layers[i].next_clip() {
                self.trigger(i, next);
            }
        }
    }

    /// Your layers count: Auto is off, or it plays with them.
    fn mine_play(&self) -> bool {
        !self.director.on || self.director.mix == crate::director::AutoMix::Layered
    }

    /// A layer of yours is soloed: only that is seen, and Auto isn't either.
    pub fn soloed(&self) -> bool {
        self.mine_play() && self.layers.iter().any(|l| l.solo)
    }

    /// Whether what this layer of yours plays is seen: not muted, and none soloed but it.
    pub fn shows(&self, l: &Layer) -> bool {
        !l.bypass && (l.solo || !self.soloed())
    }

    /// Solo a layer, or let it go. `too`: along with those that are soloed, instead of in their place.
    pub fn solo(&mut self, layer: usize, too: bool) {
        let alone = self.layers.iter().filter(|l| l.solo).count() == 1;
        for (i, l) in self.layers.iter_mut().enumerate() {
            l.solo = match (i == layer, too) {
                (true, true) => !l.solo,
                (true, false) => !(l.solo && alone),
                (false, _) => l.solo && too,
            };
        }
    }

    /// Layers from the top: yours (unless Auto plays alone), then Auto's.
    fn stack(&self) -> impl DoubleEndedIterator<Item = &Layer> + '_ {
        let solo = self.soloed();
        let mine = if self.mine_play() { &self.layers[..] } else { &[] };
        let (auto, beside) = if solo { (&[][..], None) } else { (&self.auto[..], self.beside.as_ref()) };
        mine.iter().filter(move |l| l.solo || !solo).chain(auto).chain(beside.into_iter().flat_map(|b| b.auto.iter()))
    }

    /// One of your own layers is playing and is heard.
    pub fn user_playing(&self) -> bool {
        self.mine_play() && self.layers.iter().any(|l| !l.bypass && l.active.is_some() && l.opacity > 0.0)
    }

    /// One frame of Auto mode.
    fn run_director(&mut self) {
        let user_playing = self.user_playing();
        // A track that has just taken over has its look already: it isn't
        // asked for another because the part heard is still the old one's.
        let (mut section, mut beats_in) = (self.sections.current(), self.sections.beats_in);
        if let Some((s, since, until)) = self.taken_over {
            if section == s || self.beat >= until {
                self.taken_over = None;
            } else {
                (section, beats_in) = (s, since);
            }
        }
        let input = DirectorInput {
            audio: &self.audio,
            beat: self.beat,
            section,
            beats_in,
            groups: &self.auto_groups,
            user_playing,
            phrase: self.phrase,
            steady: self.steady,
            drops: self.memory.drops,
            roles: &self.auto_roles,
            shapes: &self.auto_shapes,
            idle: self.idle,
            part_ahead: self.part_ahead,
            drop_ahead: self.drop_ahead,
            drop: self.drop_size,
        };
        self.director_rt.bass_out = self.bass_out;
        self.director_rt.step(&self.director, &input, &mut self.auto, &mut self.palettes);
        self.run_beside(user_playing);
    }

    /// One frame of Auto for the other track in a mix. Both tracks' looks
    /// show, each as much as its track is heard, each on its own beat and in
    /// its own colours.
    fn run_beside(&mut self, user_playing: bool) {
        let dt = (self.time_s - self.mixed_at_s).clamp(0.0, 0.5);
        self.mixed_at_s = self.time_s;
        let other = self.other_track.filter(|_| self.director.on && !self.idle && !self.director_rt.held());
        if let Some(o) = other.filter(|o| !o.leaving && self.beside.as_ref().is_none_or(|b| b.id != o.id)) {
            self.beside = Some(Box::new(Beside { id: o.id, director: self.director_rt.beside(self.beat), auto: Vec::new(), palettes: self.palettes.clone(), phrase: Default::default(), beat: self.beat, from: None, share: 0.0 }));
        }
        let Some(mut b) = self.beside.take() else { return };
        let other = other.filter(|o| o.id == b.id);
        b.share += (other.map_or(0.0, |o| o.share.clamp(0.0, 1.0)) - b.share) * (1.0 - (-dt / FADER_S).exp()) as f32;
        if !self.director.on || other.is_none() && b.share < 0.01 {
            return;
        }
        if let Some(o) = other {
            // (A whole number of beats is added, so that it stays on its beat.)
            let from = *b.from.get_or_insert((b.beat - o.beat).round());
            b.beat = o.beat + from;
            b.phrase.update(b.beat, o.bar_pos, self.sections.profile.beats_per_bar);
            let input = DirectorInput {
                audio: &self.audio,
                beat: b.beat,
                section: o.section,
                beats_in: o.beats_in,
                groups: &self.auto_groups,
                user_playing,
                phrase: b.phrase,
                steady: true,
                drops: 0,
                roles: &self.auto_roles,
                shapes: &self.auto_shapes,
                idle: false,
                part_ahead: o.part_ahead,
                drop_ahead: o.drop_ahead,
                drop: o.drop,
            };
            b.director.bass_out = self.bass_out;
            b.director.step(&self.director, &input, &mut b.auto, &mut b.palettes);
        } else {
            // Not heard of any more: as it was, going out.
            b.beat += dt * self.bpm / 60.0;
            b.auto.iter_mut().for_each(|l| l.opacity *= 1.0 - (dt / FADER_S).min(1.0) as f32);
        }
        let own = Own { beat: b.beat, colors: b.palettes.current(b.beat) };
        for l in &mut b.auto {
            l.own = Some(own);
            if other.is_some() {
                l.opacity *= blend(b.share);
            }
        }
        for l in &mut self.auto {
            l.opacity *= blend(1.0 - b.share);
        }
        self.beside = Some(b);
    }

    /// The lights go over to the track `id`. When its look is showing
    /// already, beside the one before, the two change places and nothing
    /// jumps. True then; else it needs a look of its own (`Director::new_track`).
    pub fn take_over(&mut self, id: u64) -> bool {
        let Some(mut b) = self.beside.take_if(|b| b.id == id) else { return false };
        if self.director_rt.held() {
            return false;
        }
        std::mem::swap(&mut b.director, &mut self.director_rt);
        self.director_rt.takes_over_from(&b.director);
        std::mem::swap(&mut b.auto, &mut self.auto);
        let (list, was) = (self.palettes.clone(), self.beat);
        self.palettes.active = b.palettes.active;
        self.palettes.settle();
        b.palettes = list;
        std::mem::swap(&mut b.phrase, &mut self.phrase);
        // Its beats are counted by the show's clock from here on.
        let by = (self.beat - b.beat).round();
        self.director_rt.count_from(by);
        for l in &mut self.auto {
            l.trigger_beat += by;
            l.own = None;
        }
        if let Some(o) = self.other_track.filter(|o| o.id == id) {
            self.taken_over = Some((o.section, o.beats_in, self.beat + 2.0));
        }
        (b.beat, b.from) = (was, None);
        b.share = 1.0 - b.share;
        match self.track_id {
            Some(old) => {
                b.id = old;
                self.beside = Some(b);
            }
            None => self.beside = None,
        }
        true
    }

    /// Switch to a section's look: each layer's clip, the palette, brightness.
    pub fn apply_look(&mut self, s: Section) {
        let i = s.index();
        for li in 0..self.layers.len() {
            match self.layers[li].looks[i] {
                LayerLook::Keep => {}
                LayerLook::Stop => self.stop(li),
                LayerLook::Play(c) => {
                    if self.layers[li].active != Some(c) {
                        self.trigger(li, c);
                    }
                }
            }
        }
        if let Some(p) = self.looks.palette[i] {
            if p != self.palettes.active && p < self.palettes.list.len() {
                self.palettes.select(p, self.beat);
            }
        }
        self.part_level = self.looks.level[i].clamp(0.0, 1.0);
        self.look_level = self.part_level;
    }

    /// Start (or restart) the clip at (layer, column). Empty slots do nothing.
    pub fn trigger(&mut self, layer: usize, column: usize) {
        let beat = self.beat;
        if let Some(l) = self.layers.get_mut(layer) {
            if matches!(l.clips.get(column), Some(Some(_))) {
                l.active = Some(column);
                l.trigger_beat = beat;
                l.released_at = None;
                l.waiting = None;
            }
        }
    }

    /// Trigger a whole column; layers with an empty slot there are left alone.
    pub fn trigger_column(&mut self, column: usize) {
        for i in 0..self.layers.len() {
            self.trigger(i, column);
        }
    }

    /// Stop a layer's clip: at once, or by fading out if the clip has a fade-out time.
    pub fn stop(&mut self, layer: usize) {
        let beat = self.beat;
        if let Some(l) = self.layers.get_mut(layer) {
            l.waiting = None;
            if l.clip().is_some_and(|c| c.fade_out > 0.0) && l.released_at.is_none() {
                l.released_at = Some(beat);
            } else {
                l.active = None;
                l.released_at = None;
            }
        }
    }

    /// Finish stops whose fade-out has run out.
    fn settle_releases(&mut self) {
        let beat = self.beat;
        for l in &mut self.layers {
            if l.released_at.is_some() && l.playing(beat).is_none() {
                l.active = None;
                l.released_at = None;
            }
        }
    }

    /// 1, or 0 in the dark half of a layer that is chopped on the beat.
    /// (Flash-safe: all of them by the show's own clock, the other look in a mix
    /// too. By turns, two that each keep to the limit flash twice as often.)
    fn chopped(&self, l: &Layer) -> f32 {
        let safe = l.flash_safe || self.director.flash_safe;
        let beat = l.own.filter(|_| !safe).map_or(self.beat, |o| o.beat);
        if l.modifiers.lit(beat, self.bpm, safe) { 1.0 } else { 0.0 }
    }

    /// The trails on every light, and those on the lights of each group (`Modifiers::trails`).
    pub fn trails(&self) -> (f32, Vec<(&str, f32)>) {
        let (mut all, mut of) = (0.0f32, Vec::new());
        for l in self.stack().filter(|l| l.modifiers.trails > 0.0 && !l.bypass && l.active.is_some()) {
            let t = crate::modifiers::trails_at(l.modifiers.trails, l.opacity);
            match &l.target {
                None => all = all.max(t),
                Some(g) => of.push((g.as_str(), t)),
            }
        }
        (all, of)
    }

    /// Groups that active layers are aimed at, or are something else on (each once).
    pub fn targeted_groups(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for l in self.stack() {
            if l.bypass || l.active.is_none() {
                continue;
            }
            for g in l.target.iter().chain(l.by_group.iter().map(|t| &t.group)) {
                if !out.contains(g) {
                    out.push(g.clone());
                }
            }
        }
        out
    }

    /// Everything needed to lay strip clips over the mapped canvas this frame.
    pub fn strip_stage(&self) -> StripStage {
        let palette = self.palettes.current(self.beat);
        let now = self.moment();
        let mut passes = Vec::new();
        if let Some(t) = &self.trial {
            let p = t.player(self.beat, &self.audio, &palette);
            if p.effect.is_strip() {
                passes.push(StripPass { source: StripSource::Library(Box::new(p)), beat: self.beat, opacity: 1.0, blend: crate::BlendMode::Normal, effects: Vec::new(), target: None, colors: palette, warp: Warp::default(), by_group: Vec::new() });
            }
            return StripStage { passes, palette, audio: self.audio, master: self.master };
        }
        for layer in self.stack().rev() {
            if layer.bypass {
                continue;
            }
            let Some(Some(clip)) = layer.active.and_then(|i| layer.clips.get(i)) else { continue };
            if !clip.generator.is_strip() {
                continue;
            }
            let colors = layer.own.map_or(palette, |o| o.colors);
            let Some((local, fade)) = layer.playing(layer.own.map_or(self.beat, |o| o.beat)) else { continue };
            let clip = clip.now(&now);
            let source = |colors: &[crate::palette::Rgb; 4]| match &*clip {
                Generator::Strip(sc) => Some(StripSource::Built(*sc)),
                Generator::Library(c) => c.player(local, &self.audio, colors).map(|p| StripSource::Library(Box::new(p))),
                _ => None,
            };
            let own_colours = |t: &crate::director::There| t.palette.as_deref().and_then(|name| self.palettes.colours_of(name)).and_then(|c| Some((source(&c)?, c)));
            let by_group = layer.by_group.iter().map(|t| (t.group.clone(), t.level, own_colours(t))).collect();
            let Some(source) = source(&colors) else { continue };
            let mut opacity = layer.level(&now) * fade * layer.deck_gain(self.crossfade) * self.chopped(layer);
            if let Some(link) = layer.audio_opacity {
                opacity *= link.factor(&self.audio);
            }
            if opacity <= 0.0 {
                continue;
            }
            passes.push(StripPass {
                source,
                beat: local,
                opacity,
                blend: layer.blend,
                effects: layer.effects_now(&now).into_owned(),
                target: layer.target.clone(),
                colors,
                // (Each strip about its own middle: which way it runs on the stage isn't said.)
                warp: layer.warp(&self.audio, (0.5, 0.5)).along_a_strip(),
                by_group,
            });
        }
        StripStage { passes, palette, audio: self.audio, master: self.master * self.look_level }
    }

    /// The picture for fixtures outside every group (layers aimed at a group
    /// are left out).
    pub fn render(&self) -> Frame {
        self.render_with(&|_| None)
    }

    /// The picture for fixtures in some groups: `member(group)` gives the
    /// group's area on the canvas if these fixtures belong to it. Layers aimed
    /// at a group are drawn across that group's area only.
    pub fn render_with(&self, member: &dyn Fn(&str) -> Option<[f32; 4]>) -> Frame {
        self.render_drawn(member, &mut Drawn::default())
    }

    /// `render_with`, for several pictures of the same moment: what a library
    /// effect drew for one is used again in the next. (Built-in effects cost
    /// too little to be worth keeping.)
    pub fn render_drawn(&self, member: &dyn Fn(&str) -> Option<[f32; 4]>, drawn: &mut Drawn) -> Frame {
        let mut out = Frame::black(self.width, self.height);
        let mut scratch = Frame::transparent(self.width, self.height);
        let palette = self.palettes.current(self.beat);
        let now = self.moment();
        if let Some(t) = &self.trial {
            let p = t.player(self.beat, &self.audio, &palette);
            if !p.effect.is_strip() {
                p.draw(&mut scratch);
            }
            composite(&mut out, &scratch, crate::BlendMode::Normal, self.master);
            return out;
        }
        for (at, layer) in self.stack().rev().enumerate() {
            if layer.bypass {
                continue;
            }
            let Some(Some(clip)) = layer.active.and_then(|i| layer.clips.get(i)) else { continue };
            if clip.generator.is_strip() {
                continue; // drawn per pixel at output time (strip_stage)
            }
            scratch.area = match &layer.target {
                None => [0.0, 0.0, 1.0, 1.0],
                Some(g) => match member(g) {
                    Some(a) => a,
                    None => continue,
                },
            };
            let [x0, y0, x1, y1] = scratch.area;
            scratch.warp = layer.warp(&self.audio, ((self.stage_mid.0 - x0) / (x1 - x0).max(1e-4), (self.stage_mid.1 - y0) / (y1 - y0).max(1e-4)));
            let (here, of) = layer.on_groups(&|g| member(g).is_some());
            if here <= 0.0 {
                continue;
            }
            let palette = of.and_then(|name| self.palettes.colours_of(name)).unwrap_or_else(|| layer.own.map_or(palette, |o| o.colors));
            let Some((local_beat, fade)) = layer.playing(layer.own.map_or(self.beat, |o| o.beat)) else { continue };
            let before = drawn.pictures.iter().find(|d| d.0 == at && d.1 == scratch.area && d.2 == palette);
            if let Some((.., pixels)) = before {
                scratch.pixels.copy_from_slice(pixels);
            } else {
                scratch.pixels.fill(Default::default());
                let started = std::time::Instant::now();
                clip.now(&now).render(&mut scratch, local_beat, &self.audio, &palette);
                if let Generator::Library(c) = &clip.generator {
                    drawn.took(&c.id, started.elapsed().as_secs_f32() * 1000.0);
                    drawn.pictures.push((at, scratch.area, palette, scratch.pixels.clone()));
                }
            }
            for e in layer.effects_now(&now).iter() {
                e.apply(&mut scratch, local_beat, &self.audio);
            }
            let mut opacity = layer.level(&now) * here * fade * layer.deck_gain(self.crossfade) * self.chopped(layer);
            if let Some(link) = layer.audio_opacity {
                opacity *= link.factor(&self.audio);
            }
            composite(&mut out, &scratch, layer.blend, opacity);
        }
        let master = self.master * self.look_level;
        for p in &mut out.pixels {
            p.r *= master;
            p.g *= master;
            p.b *= master;
        }
        out
    }
}

/// What library effects have drawn at one moment, and how long each has taken
/// altogether: on every layer, for every group, and along the strips.
#[derive(Default)]
pub struct Drawn {
    /// (layer, area, colours, picture)
    pictures: Vec<(usize, [f32; 4], [crate::palette::Rgb; 4], Vec<Rgba>)>,
    /// (effect, ms)
    times: Vec<(String, f32)>,
}

impl Drawn {
    /// The most all library effects together may take, in ms.
    const ALL_MS: f32 = 3.5;

    pub(crate) fn took(&mut self, id: &str, ms: f32) {
        match self.times.iter_mut().find(|t| t.0 == id) {
            Some(t) => t.1 += ms,
            None => self.times.push((id.to_string(), ms)),
        }
    }

    /// The tick is done: an effect that keeps being too slow gets switched
    /// off, and so does the slowest when they are too slow together.
    pub fn judge(&self) {
        let all: f32 = self.times.iter().map(|t| t.1).sum();
        let slowest = self.times.iter().map(|t| t.1).fold(0.0, f32::max);
        for (id, ms) in &self.times {
            let ms = if all > Self::ALL_MS && *ms >= slowest { all } else { *ms };
            crate::fx::registry::note_time(id, ms);
        }
    }
}

/// What draws a strip layer.
#[derive(Clone, Debug)]
pub enum StripSource {
    Built(crate::strip::StripClip),
    Library(Box<crate::fx::Player>),
}

/// One active strip clip with its layer's settings.
#[derive(Clone, Debug)]
pub struct StripPass {
    pub source: StripSource,
    pub beat: f64,
    pub opacity: f32,
    pub blend: BlendMode,
    pub effects: Vec<crate::effect::Effect>,
    /// Only fixtures in this group.
    pub target: Option<String>,
    pub colors: [crate::palette::Rgb; 4],
    /// Where along the effect each light of a strip looks.
    pub warp: Warp,
    /// Groups it is something else on: how much of it, and what it is in colours of the group's own.
    pub by_group: Vec<(String, f32, Option<(StripSource, [crate::palette::Rgb; 4])>)>,
}

/// What one strip layer is on one fixture: how much of it there is, and the
/// group (in `StripPass::by_group`) whose colours it has there.
pub type OnFixture = (f32, Option<usize>);

/// The strip layers of one frame, ready to shade pixels.
#[derive(Clone, Debug, Default)]
pub struct StripStage {
    pub passes: Vec<StripPass>,
    pub palette: [crate::palette::Rgb; 4],
    pub audio: AudioBands,
    pub master: f32,
}

impl StripStage {
    pub fn is_empty(&self) -> bool {
        self.passes.is_empty()
    }

    /// Time the effects that came as files.
    /// `lights(group)` is how many a layer aimed at that group has, or all of them.
    pub fn time(&self, lights: &dyn Fn(Option<&str>) -> usize, drawn: &mut Drawn) {
        for p in &self.passes {
            if let StripSource::Library(player) = &p.source {
                drawn.took(&player.effect.id, player.time_ms(lights(p.target.as_deref())));
            }
        }
    }

    /// Lay the strip layers over a pixel's mapped colour (fixtures outside
    /// every group).
    pub fn shade(&self, base: Rgba, p: crate::strip::StripPixel) -> Rgba {
        self.shade_in(base, p, &[], &|_| None)
    }

    /// What each layer is on a fixture in these groups, to give to `shade_in`.
    /// Empty when no group has rules. (Worked out once for all its lights.)
    pub fn on_fixture(&self, groups: &[String]) -> Vec<OnFixture> {
        if self.passes.iter().all(|p| p.by_group.is_empty()) {
            return Vec::new();
        }
        let on = |pass: &StripPass| {
            let mut out: OnFixture = (1.0, None);
            for (i, (_, level, colours)) in pass.by_group.iter().enumerate().filter(|(_, g)| groups.contains(&g.0)) {
                out = (out.0 * level, out.1.or(colours.as_ref().map(|_| i)));
            }
            out
        };
        self.passes.iter().map(on).collect()
    }

    /// Like `shade`, for a fixture in some groups: `member(group)` gives
    /// (this fixture's place in the group, the group's size). A layer aimed
    /// at a group ripples across that group's fixtures only. `on`: what each
    /// layer is on it (`on_fixture`).
    pub fn shade_in(&self, base: Rgba, p: crate::strip::StripPixel, on: &[OnFixture], member: &dyn Fn(&str) -> Option<(usize, usize)>) -> Rgba {
        if self.passes.is_empty() {
            return base;
        }
        let mut px = Frame::new(1, 1, base);
        let mut src = Frame::transparent(1, 1);
        for (i, pass) in self.passes.iter().enumerate() {
            let (here, own) = on.get(i).copied().unwrap_or((1.0, None));
            if here <= 0.0 {
                continue;
            }
            let p = match &pass.target {
                None => p,
                Some(g) => match member(g) {
                    Some((fixture, fixtures)) => crate::strip::StripPixel { fixture, fixtures, ..p },
                    None => continue,
                },
            };
            let p = if pass.warp.is_none() { p } else { crate::strip::StripPixel { x: pass.warp.at(p.x, p.y).0.clamp(0.0, 1.0), ..p } };
            let (source, colors) = own.and_then(|i| pass.by_group[i].2.as_ref()).map_or((&pass.source, &pass.colors), |(s, c)| (s, c));
            let mut c = match source {
                StripSource::Built(clip) => clip.shade(p, pass.beat, &self.audio, colors),
                StripSource::Library(player) => player.shade(p),
            };
            c.r *= self.master;
            c.g *= self.master;
            c.b *= self.master;
            src.pixels[0] = c;
            for e in &pass.effects {
                e.apply(&mut src, pass.beat, &self.audio);
            }
            composite(&mut px, &src, pass.blend, pass.opacity * here);
        }
        px.pixels[0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is recorded and what tells the parts apart by ear is the sound as
    /// it was: only the lights get the kicks nobody heard.
    #[test]
    fn a_kick_not_heard_is_for_the_lights_only() {
        let mut c = Composition::new(4, 4, 1);
        c.sure_drop = true;
        for i in 1..200 {
            c.set_clock_out(&crate::clock::ClockOut { render_beat: i as f64 * 0.05, analysis_beat: i as f64 * 0.05, tempo: 150.0, steady: true, ..Default::default() });
            let mut a = AudioBands::default();
            a.set(AudioBand::Bass, 0.9);
            c.set_audio(a);
        }
        assert!(c.audio.hits[0] >= 8 && c.heard.hits[0] == 0, "{} {}", c.audio.hits[0], c.heard.hits[0]);
    }

    #[test]
    fn strip_layers_skip_the_canvas_and_shade_pixels() {
        use crate::strip::{StripClip, StripEffect, StripPixel};
        let mut c = Composition::new(4, 4, 1);
        let mut l = Layer::new("Strips", 1);
        l.blend = BlendMode::Normal;
        l.clips[0] = Some(Clip::new("Fill", Generator::Strip(StripClip::new(StripEffect::Fill { color: Paint::Rgb([0.0, 1.0, 0.0]), beats: 4.0 }))));
        c.layers.push(l);
        c.trigger(0, 0);
        c.beat = 2.0;
        // Nothing on the canvas…
        assert!(c.render().pixels.iter().all(|p| p.g == 0.0));
        // …but pixels along a strip get it.
        let st = c.strip_stage();
        let base = Rgba::rgb(1.0, 0.0, 0.0);
        let at = |x: f32| st.shade(base, StripPixel { fixture: 0, fixtures: 1, index: 0, count: 10, x, y: 0.0 });
        assert_eq!((at(0.1).r, at(0.1).g), (0.0, 1.0));
        assert_eq!((at(0.9).r, at(0.9).g), (1.0, 0.0));
    }

    #[test]
    fn layer_aimed_at_a_group_only_lights_that_group() {
        let mut c = Composition::new(10, 1, 1);
        let mut l = Layer::new("Left only", 1);
        l.blend = BlendMode::Normal;
        l.clips[0] = Some(Clip::new("w", Generator::Solid { color: Paint::Rgb([1.0, 1.0, 1.0]) }));
        l.target = Some("Left".into());
        c.layers.push(l);
        c.trigger(0, 0);
        assert_eq!(c.render().pixels[0].r, 0.0); // fixtures outside the group stay dark
        let left = c.render_with(&|g| (g == "Left").then_some([0.0, 0.0, 0.5, 1.0]));
        assert_eq!(left.pixels[0].r, 1.0);
        let right = c.render_with(&|g| (g == "Right").then_some([0.5, 0.0, 1.0, 1.0]));
        assert_eq!(right.pixels[0].r, 0.0);
        assert_eq!(c.targeted_groups(), vec!["Left".to_string()]);
    }

    /// Auto's rules for a group: a layer over the whole stage can be left out
    /// there, dimmer, or in the group's own colours. On the canvas and along the strips.
    #[test]
    fn a_layer_can_be_something_else_on_one_group() {
        use crate::director::There;
        let strip = Generator::Strip(crate::strip::StripClip::new(crate::strip::StripEffect::Fill { color: Paint::Slot(0), beats: 4.0 }));
        for g in [Generator::Solid { color: Paint::Slot(0) }, strip] {
            let mut c = Composition::new(8, 8, 1);
            c.palettes.list[0].colors[0] = [1.0, 0.0, 0.0];
            c.palettes.list[1].colors[0] = [0.0, 0.0, 1.0];
            c.palettes.active = 0;
            c.palettes.settle();
            let blue = c.palettes.list[1].name.clone();
            let mut l = Layer::new("Wash", 1);
            l.clips[0] = Some(Clip::new("Wash", g));
            l.active = Some(0);
            l.trigger_beat = -2.0;
            let there = |group: &str, level, palette| There { group: group.into(), level, palette };
            l.by_group = std::sync::Arc::new(vec![there("Dark", 0.0, None), there("Low", 0.5, None), there("Blue", 1.0, Some(blue))]);
            c.layers = vec![l];
            assert_eq!(c.targeted_groups(), ["Dark", "Low", "Blue"], "each of them gets a picture of its own");
            let stage = c.strip_stage();
            // The brightest of its lights: along a strip not all of them are lit.
            let light = |groups: &[&str]| {
                let of: Vec<String> = groups.iter().map(|g| g.to_string()).collect();
                let on = stage.on_fixture(&of);
                let frame = c.render_with(&|g| of.iter().any(|x| x == g).then_some([0.0, 0.0, 1.0, 1.0]));
                (0..10).map(|i| {
                    let p = crate::strip::StripPixel { fixture: 0, fixtures: 1, index: i, count: 10, x: i as f32 / 9.0, y: 0.0 };
                    let px = stage.shade_in(frame.pixels[27], p, &on, &|_| None);
                    [px.r, px.g, px.b]
                })
                .fold([0.0f32; 3], |m, x| [m[0].max(x[0]), m[1].max(x[1]), m[2].max(x[2])])
            };
            assert_eq!(light(&[]), [1.0, 0.0, 0.0]);
            assert_eq!(light(&["Dark"]), [0.0; 3]);
            assert_eq!(light(&["Low"]), [0.5, 0.0, 0.0]);
            assert_eq!(light(&["Blue"]), [0.0, 0.0, 1.0]);
            assert_eq!(light(&["Low", "Blue"]), [0.0, 0.0, 0.5], "a light in two of them goes by both");
        }
    }

    #[test]
    fn strip_layer_ripples_across_its_group() {
        use crate::strip::{StripClip, StripEffect, StripPixel};
        let mut c = Composition::new(4, 4, 1);
        let mut l = Layer::new("Strips", 1);
        l.blend = BlendMode::Normal;
        let mut sc = StripClip::new(StripEffect::Fill { color: Paint::Rgb([0.0, 1.0, 0.0]), beats: 4.0 });
        sc.stagger = 2.0;
        l.clips[0] = Some(Clip::new("Fill", Generator::Strip(sc)));
        l.target = Some("Panels".into());
        c.layers.push(l);
        c.trigger(0, 0);
        c.beat = 2.5;
        let st = c.strip_stage();
        let base = Rgba::rgb(1.0, 0.0, 0.0);
        let p = StripPixel { fixture: 7, fixtures: 9, index: 0, count: 10, x: 0.5, y: 0.0 };
        // Not in the group: untouched.
        assert_eq!(st.shade(base, p).r, 1.0);
        // First in the group: already filling; last in the group: waits for the ripple.
        assert!(st.shade_in(base, p, &[], &|_| Some((0, 2))).g > 0.5, "{:?}", st.shade_in(base, p, &[], &|_| Some((0, 2))));
        assert!(st.shade_in(base, p, &[], &|_| Some((1, 2))).g < 0.1);
    }

    #[test]
    fn looks_switch_with_the_section() {
        let mut c = Composition::demo();
        c.palettes.list.push(c.palettes.list[0].clone());
        let drop = Section::Drop.index();
        c.layers[2].looks[drop] = LayerLook::Play(1);
        c.layers[1].looks[drop] = LayerLook::Stop;
        c.looks.palette[drop] = Some(1);
        c.looks.level[drop] = 0.5;
        c.apply_look(Section::Drop);
        assert_eq!(c.layers[2].active, Some(1));
        assert_eq!(c.layers[1].active, None);
        assert_eq!(c.palettes.active, 1);
        assert_eq!(c.look_level, 0.5);
        let s = serde_json::to_string(&c).unwrap();
        let mut back: Composition = serde_json::from_str(&s).unwrap();
        assert_eq!(back.layers[2].looks[drop], LayerLook::Play(1));
        assert_eq!(back.look_level, 1.0);
        // A show just opened is as bright as it can be until a part comes.
        back.looks.auto = true;
        back.set_audio(AudioBands::default());
        assert_eq!(back.look_level, 1.0);
    }

    /// "Hold to build" and the drop after it. Auto went along, but the clips,
    /// colours and brightness for each part stayed with the part that is heard:
    /// a drop by hand out of a pause came at a tenth. (Found by `mixed`.)
    #[test]
    fn the_looks_for_each_part_go_with_a_build_and_a_drop_by_hand() {
        let mut c = Composition::demo();
        c.looks.auto = true;
        c.looks.level = [0.8, 0.6, 0.9, 0.1, 1.0];
        c.layers[2].looks[Section::Drop.index()] = LayerLook::Play(1);
        let run = |c: &mut Composition, beats: f64| {
            let end = c.beat + beats;
            while c.beat < end {
                c.tick(0.025);
                c.set_audio(AudioBands::default());
            }
            (c.sections.current(), c.look_level, c.layers[2].active)
        };
        let before = run(&mut c, 1.0);
        assert_eq!(before.1, 1.0, "nothing has changed yet");
        c.sections.force(Section::BuildUp, 64);
        assert_eq!(run(&mut c, 1.0), (Section::BuildUp, 0.9, before.2));
        c.sections.force(Section::Drop, 16);
        assert_eq!(run(&mut c, 1.0), (Section::Drop, 1.0, Some(1)));
        // Then it is what is heard again.
        let (part, level, _) = run(&mut c, 20.0);
        assert_eq!((part, level), (Section::Pause, 0.1));
    }

    #[test]
    fn replace_show_keeps_playback() {
        let mut c = Composition::demo();
        c.beat = 12.5;
        c.bpm = 128.0;
        c.layers[0].active = Some(1);
        let mut edited = c.clone();
        edited.layers[0].name = "Renamed".into();
        edited.layers[0].active = None;
        edited.bpm = 90.0;
        edited.beat = 0.0;
        c.replace_show(edited);
        assert_eq!(c.layers[0].name, "Renamed");
        assert_eq!(c.layers[0].active, Some(1));
        assert_eq!((c.beat, c.bpm), (12.5, 128.0));
        // A playing clip that no longer exists stops.
        let mut gone = c.clone();
        gone.layers[0].clips[1] = None;
        c.replace_show(gone);
        assert_eq!(c.layers[0].active, None);
    }

    #[test]
    fn empty_composition_is_black() {
        let c = Composition::new(4, 4, 2);
        assert!(c.render().pixels.iter().all(|p| p.r == 0.0 && p.g == 0.0 && p.b == 0.0));
    }

    #[test]
    fn trigger_and_master() {
        let mut c = Composition::new(2, 2, 2);
        let mut l = Layer::new("L", 2);
        l.blend = BlendMode::Normal;
        l.clips[1] = Some(Clip::new("w", Generator::Solid { color: Paint::Rgb([1.0, 1.0, 1.0]) }));
        c.layers.push(l);
        c.trigger(0, 0); // empty slot: ignored
        assert_eq!(c.layers[0].active, None);
        c.trigger(0, 1);
        assert_eq!(c.render().pixels[0].r, 1.0);
        c.master = 0.5;
        assert!((c.render().pixels[0].r - 0.5).abs() < 1e-6);
    }

    #[test]
    fn top_layer_wins_with_normal_blend() {
        let mut c = Composition::new(1, 1, 1);
        let mk = |col| {
            let mut l = Layer::new("L", 1);
            l.blend = BlendMode::Normal;
            l.clips[0] = Some(Clip::new("c", Generator::Solid { color: col }));
            l
        };
        c.layers.push(mk(Paint::Rgb([1.0, 0.0, 0.0]))); // top
        c.layers.push(mk(Paint::Rgb([0.0, 0.0, 1.0]))); // bottom
        c.trigger_column(0);
        let p = c.render().pixels[0];
        assert_eq!((p.r, p.b), (1.0, 0.0));
    }

    /// Only this one: the others are dark, and Auto under them too, until it
    /// is let go. It is for now, not for the show: one opened next week with
    /// every layer but one dark would be a riddle.
    #[test]
    fn a_soloed_layer_is_all_there_is_to_see() {
        let mut c = Composition::new(1, 1, 1);
        let mk = |col| {
            let mut l = Layer::new("L", 1);
            l.clips[0] = Some(Clip::new("c", Generator::Solid { color: Paint::Rgb(col) }));
            l.active = Some(0);
            l
        };
        c.layers = vec![mk([1.0, 0.0, 0.0]), mk([0.0, 1.0, 0.0]), mk([0.0, 0.0, 1.0])];
        c.auto = vec![mk([0.2, 0.2, 0.2])];
        c.director.on = true;
        c.director.mix = crate::director::AutoMix::Layered;
        let seen = |c: &Composition| c.render().pixels[0].to_u8();
        let all = seen(&c);
        assert_eq!(all, [255, 255, 255]);
        c.solo(1, false);
        assert_eq!(seen(&c), [0, 255, 0]);
        assert!(c.shows(&c.layers[1]) && !c.shows(&c.layers[0]));
        c.solo(2, false);
        assert_eq!(seen(&c), [0, 0, 255], "one takes over from another");
        c.solo(0, true);
        assert_eq!(seen(&c), [255, 0, 255], "or joins it");
        // Another copy of the show put in its place (undo): it is still what is looked at.
        c.replace_show(c.clone());
        assert!(c.layers[0].solo && c.layers[2].solo);
        let mut before = c.clone();
        before.layers.iter_mut().for_each(|l| l.solo = false);
        c.replace_show(before);
        assert!(c.layers[0].solo && c.layers[2].solo);
        assert!(!serde_json::to_string(&c).unwrap().contains("solo"));
        c.solo(0, true);
        c.solo(2, false);
        assert_eq!(seen(&c), all, "pressed again, it is let go");
        // With Auto alone your layers wait: a solo left on among them darkens nothing.
        c.solo(1, false);
        c.director.mix = crate::director::AutoMix::Alone;
        assert!(seen(&c)[0] > 0);
    }

    #[test]
    fn audio_opacity_link() {
        let mut c = Composition::new(1, 1, 1);
        let mut l = Layer::new("L", 1);
        l.blend = BlendMode::Normal;
        l.clips[0] = Some(Clip::new("w", Generator::Solid { color: Paint::Rgb([1.0, 1.0, 1.0]) }));
        l.audio_opacity = Some(AudioLink { band: AudioBand::Bass, amount: 1.0 });
        c.layers.push(l);
        c.trigger(0, 0);
        assert_eq!(c.render().pixels[0].r, 0.0); // silence
        let mut a = AudioBands::default();
        a.set(AudioBand::Bass, 1.0);
        c.set_audio(a);
        assert_eq!(c.render().pixels[0].r, 1.0);
    }

    #[test]
    fn advance_on_snare_skips_empty_and_wraps() {
        let mut c = Composition::new(1, 1, 4);
        let mut l = Layer::new("L", 4);
        l.clips[0] = Some(Clip::new("a", Generator::Solid { color: Paint::Rgb([1.0, 0.0, 0.0]) }));
        l.clips[2] = Some(Clip::new("b", Generator::Solid { color: Paint::Rgb([0.0, 1.0, 0.0]) }));
        l.advance_on = Some(AudioBand::Snare);
        c.layers.push(l);
        c.trigger(0, 0);
        let mut a = AudioBands::default();
        c.set_audio(a); // first sight: just records the counter
        assert_eq!(c.layers[0].active, Some(0));
        a.hits[1] += 1; // snare
        c.set_audio(a);
        assert_eq!(c.layers[0].active, Some(2));
        c.set_audio(a); // no new hit
        assert_eq!(c.layers[0].active, Some(2));
        a.hits[0] += 1; // kick: ignored by this layer
        c.set_audio(a);
        assert_eq!(c.layers[0].active, Some(2));
        a.hits[1] += 1;
        c.set_audio(a);
        assert_eq!(c.layers[0].active, Some(0)); // wrapped
    }

    #[test]
    fn beat_and_bar_from_clock() {
        let mut c = Composition::new(1, 1, 2);
        let mut l = Layer::new("L", 2);
        l.clips[0] = Some(Clip::new("a", Generator::Solid { color: Paint::Rgb([1.0, 0.0, 0.0]) }));
        l.clips[1] = Some(Clip::new("b", Generator::Solid { color: Paint::Rgb([0.0, 1.0, 0.0]) }));
        l.advance_on = Some(AudioBand::Bar);
        c.layers.push(l);
        c.trigger(0, 0);
        c.set_clock(0.01, 120.0);
        c.set_audio(AudioBands::default());
        assert!(c.audio.get(AudioBand::Beat) > 0.9); // right on the beat
        c.set_clock(0.5, 120.0);
        c.set_audio(AudioBands::default());
        assert!(c.audio.get(AudioBand::Beat) < 0.3); // half a beat later it has faded
        c.set_clock(3.9, 120.0);
        c.set_audio(AudioBands::default());
        assert_eq!(c.layers[0].active, Some(0)); // still in bar 0
        c.set_clock(4.02, 120.0);
        c.set_audio(AudioBands::default());
        assert_eq!(c.layers[0].active, Some(1)); // new bar -> next clip
        assert_eq!(c.audio.hits[3], 4);
    }

    #[test]
    fn clock_jump_keeps_clip_time() {
        let mut c = Composition::new(1, 1, 1);
        let mut l = Layer::new("L", 1);
        l.clips[0] = Some(Clip::new("a", Generator::Solid { color: Paint::Rgb([1.0, 0.0, 0.0]) }));
        c.layers.push(l);
        c.set_clock(10.0, 120.0);
        c.trigger(0, 0);
        c.set_clock(1000.0, 120.0); // peer joined with a very different timeline
        assert!((c.beat - c.layers[0].trigger_beat - 0.0).abs() < 1e-9);
    }

    #[test]
    fn json_roundtrip() {
        let c = Composition::demo();
        let s = serde_json::to_string(&c).unwrap();
        let back: Composition = serde_json::from_str(&s).unwrap();
        assert_eq!(back.layers.len(), c.layers.len());
        assert_eq!(back.layers[3].clips[0].as_ref().unwrap().name, "Rainbow");
        assert_eq!(back.layers[2].advance_on, Some(AudioBand::Snare));
        assert!(back.layers[0].clips[0].as_ref().unwrap().generator.is_strip());
    }

    #[test]
    fn auto_mode_lights_an_empty_show_and_is_not_saved() {
        let mut c = Composition::new(16, 8, 6);
        c.director.on = true;
        let mut a = AudioBands::default();
        a.set(AudioBand::Level, 0.8);
        // Music is playing (raw loudness), so this is a groove, not a pause.
        a.raw[AudioBand::Level.index()] = 0.8;
        a.raw[AudioBand::Bass.index()] = 0.6;
        for _ in 0..400 {
            c.tick(1.0 / 44.0);
            c.set_audio(a);
        }
        assert!(!c.auto.is_empty());
        let lit = c.render().pixels.iter().any(|p| p.r + p.g + p.b > 0.05);
        assert!(lit, "Auto produced nothing");
        // The layers Auto runs are not part of the show file.
        let json = serde_json::to_string(&c).unwrap();
        assert!(!json.contains("Auto Wash"), "auto layers leaked into the save");
        assert!(json.contains("\"director\""));
        // A show saved before Auto existed still opens, with Auto off.
        let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
        v.as_object_mut().unwrap().remove("director");
        let back: Composition = serde_json::from_value(v).unwrap();
        assert!(!back.director.on);
    }

    /// By ear in hard dance, full power arriving out of a groove is heard to
    /// land between beats (`SectionDetector::take_landed`): the lights hit
    /// then, before the beats have made it the drop.
    #[test]
    fn the_low_end_landing_by_ear_hits_the_lights_before_the_part_changes() {
        let mut c = Composition::new(16, 8, 6);
        c.director.on = true;
        c.director.genre = crate::director::Genre::HardDance;
        let heard = |low: f32| {
            let mut a = AudioBands::default();
            a.set(AudioBand::Level, 0.6);
            a.raw[AudioBand::Level.index()] = 0.6;
            a.raw[AudioBand::Sub.index()] = low * 0.4;
            a.raw[AudioBand::Bass.index()] = low * 0.6;
            a.raw[AudioBand::High.index()] = 0.5;
            a
        };
        let total = |c: &Composition| c.auto.iter().map(|l| l.opacity).sum::<f32>();
        // (120 BPM: 22 ticks a beat.)
        // (`kick`: how far the low end swings inside each beat, a kick going.)
        let play = |c: &mut Composition, beats: u32, low: f32, kick: f32| {
            let mut most = (0.0f32, Section::Pause);
            for k in 0..beats * 22 {
                c.tick(1.0 / 44.0);
                c.set_audio(heard(if k % 22 < 6 { low + kick } else { low - kick * 6.0 / 16.0 }));
                if total(c) > most.0 {
                    most = (total(c), c.sections.current());
                }
            }
            most
        };
        play(&mut c, 64, 1.0, 0.0);
        assert_eq!(c.sections.current(), Section::Drop);
        // A groove with the low end half in and its kick going, then a bar without it.
        play(&mut c, 32, 0.45, 0.4);
        assert_eq!(c.sections.current(), Section::Groove);
        play(&mut c, 4, 0.1, 0.0);
        let calm = total(&c);
        // Full power: within the beat the lights are up, the part still the one it was.
        let (lit, part) = play(&mut c, 1, 1.0, 0.0);
        assert_ne!(part, Section::Drop, "the hit comes before the part");
        assert!(lit > calm * 1.15, "hit {lit} against {calm}");
    }

    #[test]
    fn auto_alone_mutes_my_layers_and_layered_keeps_them() {
        use crate::director::AutoMix;
        let mut c = Composition::new(16, 8, 6);
        let mut mine = Layer::new("Mine", 1);
        mine.clips[0] = Some(Clip::new("Red", Generator::Solid { color: crate::palette::Paint::Rgb([1.0, 0.0, 0.0]) }));
        mine.active = Some(0);
        mine.target = Some("left".into());
        c.layers = vec![mine];
        // Auto off: my layer plays whatever the mix says.
        assert_eq!(c.targeted_groups(), vec!["left".to_string()]);
        c.director.on = true;
        // Auto only (the default): my layers go quiet and Auto doesn't duck for them.
        assert_eq!(c.director.mix, AutoMix::Alone);
        assert!(!c.targeted_groups().contains(&"left".to_string()), "my layer still plays under Auto-only");
        assert!(!c.user_playing(), "Auto must not duck for a muted layer");
        // With my layers: both play, and Auto lets down for mine.
        c.director.mix = AutoMix::Layered;
        assert!(c.targeted_groups().contains(&"left".to_string()));
        assert!(c.user_playing());
        // Switching Auto off brings my layers straight back.
        c.director.mix = AutoMix::Alone;
        c.director.on = false;
        assert!(c.targeted_groups().contains(&"left".to_string()));
    }

    #[test]
    fn replace_show_keeps_auto_running() {
        let mut c = Composition::new(16, 8, 6);
        c.director.on = true;
        let mut a = AudioBands::default();
        a.set(AudioBand::Level, 0.8);
        for _ in 0..100 {
            c.tick(1.0 / 44.0);
            c.set_audio(a);
        }
        let n = c.auto.len();
        let mut edited = c.clone();
        edited.master = 0.5;
        c.replace_show(edited);
        assert_eq!(c.auto.len(), n, "undo/redo must not restart Auto");
    }

    // ---- Clip speed, transport and fades

    fn white_layer(clip: Clip) -> Composition {
        let mut c = Composition::new(2, 2, 1);
        let mut l = Layer::new("L", 1);
        l.blend = BlendMode::Normal;
        l.clips[0] = Some(clip);
        c.layers.push(l);
        c
    }

    fn solid() -> Clip {
        Clip::new("w", Generator::Solid { color: Paint::Rgb([1.0, 1.0, 1.0]) })
    }

    fn level(c: &Composition) -> f32 {
        c.render().pixels[0].r
    }

    #[test]
    fn a_clip_speed_scales_its_own_beat_not_the_clock() {
        let mut clip = Clip::new("m", Generator::Strobe { color: Paint::Rgb([1.0, 1.0, 1.0]), per_beat: 1.0, duty: 0.5 });
        let mut c = white_layer(clip.clone());
        c.trigger(0, 0);
        c.set_clock(0.25, 120.0);
        let normal = level(&c);
        clip.speed = 2.0;
        let mut c2 = white_layer(clip);
        c2.trigger(0, 0);
        c2.set_clock(0.25, 120.0);
        // At 2x, a quarter beat of clock is half a beat of the clip: past the half-duty edge.
        assert!(normal > 0.0 && level(&c2) == 0.0, "{normal} vs {}", level(&c2));
        assert_eq!(c.layers[0].local_beat(c.beat), 0.25);
        assert_eq!(c2.layers[0].local_beat(c2.beat), 0.5);
    }

    #[test]
    fn a_loop_plays_on_and_a_one_shot_plays_once_then_goes_dark() {
        let mut one = solid();
        one.transport = Transport::OneShot;
        one.length_beats = 4.0;
        let mut c = white_layer(one);
        c.trigger(0, 0);
        c.set_clock(3.9, 120.0);
        assert_eq!(level(&c), 1.0);
        c.set_clock(4.1, 120.0);
        assert_eq!(level(&c), 0.0, "the one-shot is over");
        // Re-triggering plays it again.
        c.trigger(0, 0);
        c.set_clock(4.2, 120.0);
        assert_eq!(level(&c), 1.0);
        let mut c = white_layer(solid());
        c.trigger(0, 0);
        c.set_clock(500.0, 120.0);
        assert_eq!(level(&c), 1.0, "a loop never ends");
    }

    #[test]
    fn a_one_shot_length_follows_its_speed() {
        let mut one = solid();
        one.transport = Transport::OneShot;
        one.length_beats = 4.0;
        one.speed = 2.0;
        let mut c = white_layer(one);
        c.trigger(0, 0);
        c.set_clock(1.9, 120.0);
        assert_eq!(level(&c), 1.0);
        c.set_clock(2.1, 120.0);
        assert_eq!(level(&c), 0.0, "4 beats of clip at 2x is 2 beats of clock");
    }

    #[test]
    fn a_clip_fades_in_over_its_fade_time() {
        let mut clip = solid();
        clip.fade_in = 4.0;
        let mut c = white_layer(clip);
        c.set_clock(10.0, 120.0);
        c.trigger(0, 0);
        c.set_clock(12.0, 120.0);
        assert!((level(&c) - 0.5).abs() < 1e-5, "{}", level(&c));
        c.set_clock(14.0, 120.0);
        assert!((level(&c) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn a_one_shot_fades_out_over_its_last_beats() {
        let mut clip = solid();
        clip.transport = Transport::OneShot;
        clip.length_beats = 8.0;
        clip.fade_out = 2.0;
        let mut c = white_layer(clip);
        c.trigger(0, 0);
        c.set_clock(7.0, 120.0);
        assert!((level(&c) - 0.5).abs() < 1e-5);
    }

    #[test]
    fn stopping_a_clip_with_a_fade_out_lets_it_go_gently_then_stops() {
        let mut clip = solid();
        clip.fade_out = 4.0;
        let mut c = white_layer(clip);
        c.trigger(0, 0);
        c.set_clock(1.0, 120.0);
        c.stop(0);
        assert!(c.layers[0].active.is_some(), "still fading");
        c.set_clock(3.0, 120.0);
        assert!((level(&c) - 0.5).abs() < 1e-5, "{}", level(&c));
        c.set_clock(5.5, 120.0);
        assert_eq!(c.layers[0].active, None, "done");
        assert_eq!(level(&c), 0.0);
        // A clip with no fade-out stops at once, as before.
        let mut c = white_layer(solid());
        c.trigger(0, 0);
        c.stop(0);
        assert_eq!(c.layers[0].active, None);
    }

    #[test]
    fn clips_saved_before_speed_and_fades_still_open() {
        let mut v = serde_json::to_value(solid()).unwrap();
        for k in ["speed", "transport", "length_beats", "fade_in", "fade_out"] {
            v.as_object_mut().unwrap().remove(k);
        }
        let c: Clip = serde_json::from_value(v).unwrap();
        assert_eq!((c.speed, c.transport, c.length_beats, c.fade_in, c.fade_out), (1.0, Transport::Loop, 8.0, 0.0, 0.0));
    }

    // ---- A/B decks and the crossfader

    fn two_decks() -> Composition {
        let mut c = Composition::new(1, 1, 1);
        let mk = |col, deck| {
            let mut l = Layer::new("L", 1);
            l.blend = BlendMode::Add;
            l.deck = deck;
            l.clips[0] = Some(Clip::new("c", Generator::Solid { color: col }));
            l
        };
        c.layers.push(mk(Paint::Rgb([1.0, 0.0, 0.0]), Deck::A));
        c.layers.push(mk(Paint::Rgb([0.0, 0.0, 1.0]), Deck::B));
        c.trigger_column(0);
        c
    }

    #[test]
    fn the_crossfader_moves_between_deck_a_and_deck_b() {
        let mut c = two_decks();
        let px = |c: &Composition| {
            let p = c.render().pixels[0];
            (p.r, p.b)
        };
        c.crossfade = 0.0;
        assert_eq!(px(&c), (1.0, 0.0), "all A");
        c.crossfade = 1.0;
        assert_eq!(px(&c), (0.0, 1.0), "all B");
        c.crossfade = 0.5;
        assert_eq!(px(&c), (1.0, 1.0), "both at full in the middle, like a DJ mixer");
        c.crossfade = 0.25;
        let (r, b) = px(&c);
        assert!((r - 1.0).abs() < 1e-6 && (b - 0.5).abs() < 1e-6, "{r} {b}");
    }

    #[test]
    fn layers_not_on_a_deck_ignore_the_crossfader() {
        let mut c = two_decks();
        c.layers[0].deck = Deck::Both;
        c.crossfade = 1.0;
        assert_eq!(c.render().pixels[0].r, 1.0);
    }

    #[test]
    fn a_crossfader_in_the_middle_is_the_default_and_old_shows_open() {
        let c = Composition::new(1, 1, 1);
        assert_eq!(c.crossfade, 0.5);
        let mut v = serde_json::to_value(two_decks()).unwrap();
        v.as_object_mut().unwrap().remove("crossfade");
        for l in v["layers"].as_array_mut().unwrap() {
            l.as_object_mut().unwrap().remove("deck");
        }
        let back: Composition = serde_json::from_value(v).unwrap();
        assert_eq!(back.crossfade, 0.5);
        assert!(back.layers.iter().all(|l| l.deck == Deck::Both));
    }

    /// A mix from Mixxx's decks: `share` of what is heard is the other track.
    fn mixing(share: f32, leaving: bool, id: u64, beat: f64) -> OtherTrack {
        OtherTrack { id, leaving, share, beat, bar_pos: Some(beat.rem_euclid(4.0)), section: Section::Melodic, beats_in: 8, part_ahead: Some(8.0), drop_ahead: None, drop: None }
    }

    fn run(c: &mut Composition, seconds: f64, other: impl Fn(f64) -> Option<OtherTrack>) {
        for _ in 0..(seconds * 40.0) as usize {
            c.time_s += 0.025;
            c.tick(0.025);
            c.steady = true;
            c.other_track = other(c.time_s);
            c.sections.follow_map_in_every_style(true);
            c.sections.follow_map(Some(Section::Melodic));
            let mut a = AudioBands::default();
            a.set(AudioBand::Level, 0.7);
            c.set_audio(a);
        }
    }

    fn lit(layers: &[Layer]) -> f32 {
        layers.iter().map(|l| l.opacity).sum()
    }

    /// The lights changed over at one moment, wherever the crossfader was.
    /// The two looks now each have as much as their track is heard, and when
    /// the lights go over to the next track nothing jumps.
    #[test]
    fn two_tracks_looks_blend_with_the_crossfader() {
        let mut c = Composition::new(32, 18, 1);
        c.director.on = true;
        c.bpm = 150.0;
        c.track_id = Some(1);
        run(&mut c, 8.0, |_| None);
        let alone = lit(&c.auto);
        assert!(c.beside.is_none() && alone > 0.2, "{alone} {} {:?}", c.director_rt.look_name, c.sections.current());
        // The next track is at 160 BPM: its look keeps to its own beat.
        let next = |share: f32| move |t: f64| Some(mixing(share, false, 2, 100.0 + t * 160.0 / 60.0));
        run(&mut c, 3.0, next(0.25));
        let b = c.beside.as_ref().expect("its look is beside the first");
        assert!((b.share - 0.25).abs() < 0.01 && b.director.look_name.starts_with("melodic"), "{} {}", b.share, b.director.look_name);
        assert!((lit(&c.auto) / alone - 0.84).abs() < 0.1, "{} of {alone}", lit(&c.auto));
        let own = b.auto.iter().find_map(|l| l.own).unwrap();
        let theirs = 100.0 + c.time_s * 160.0 / 60.0;
        assert!((own.beat - theirs - (own.beat - theirs).round()).abs() < 1e-6, "on its beat");
        run(&mut c, 2.0, next(0.52));
        // Over it goes: what was beside is the show's, and what was the show's is beside.
        let (first, second) = (c.director_rt.look_name.clone(), c.beside.as_ref().unwrap().director.look_name.clone());
        let before = (lit(&c.auto), lit(&c.beside.as_ref().unwrap().auto));
        assert!(c.take_over(2));
        c.track_id = Some(2);
        let old = |share: f32| move |t: f64| Some(mixing(share, true, 1, 300.0 + t * 150.0 / 60.0));
        run(&mut c, 0.05, old(0.48));
        assert_eq!((&c.director_rt.look_name, &c.beside.as_ref().unwrap().director.look_name), (&second, &first));
        // ("First look" and "its bars were up", said the log: why it had come on beside the first.)
        assert_eq!(c.director_rt.why(), "the next track");
        let after = (lit(&c.beside.as_ref().unwrap().auto), lit(&c.auto));
        assert!((before.0 - after.0).abs() < 0.12 && (before.1 - after.1).abs() < 0.12, "{before:?} {after:?}");
        run(&mut c, 3.0, old(0.1));
        run(&mut c, 3.0, |_| None);
        assert!(c.beside.is_none(), "and the first is gone with its track");
        assert_eq!(c.director_rt.look_name, second);
    }

    /// Two looks chopped on the beat, in a mix. The limit was worked out from
    /// the tempo of the track that has the lights, and the look of a faster one
    /// went over it: 35 flashes in ten seconds. And two that each keep to it by
    /// their own beat flash by turns, on the same lights: twice as many.
    #[test]
    fn with_flash_safe_a_mix_never_flashes_more_than_three_times_a_second() {
        for (main, next) in [(150.0, 150.0), (150.0, 210.0), (180.0, 186.0), (210.0, 210.0), (210.0, 150.0), (90.0, 175.0)] {
            let mut c = Composition::new(32, 18, 1);
            c.director.on = true;
            assert!(c.director.flash_safe, "as it comes");
            let chop = crate::Modifiers { chop: 4, ..Default::default() };
            c.director.look_modifiers.extend(crate::playbook::looks_for(Section::Melodic).map(|l| (l.id.to_string(), chop)));
            (c.bpm, c.track_id) = (main, Some(1));
            run(&mut c, 8.0, |_| None);
            // (Not quite in time with the first, and brought up to its tempo by hand.)
            let pitch = |t: f64| 1.0 + 0.04 * (t * 0.5).sin();
            let other = |t: f64| Some(mixing(0.4, false, 2, 100.3 + t * next / 60.0 * pitch(t)));
            run(&mut c, 2.0, other);
            let mut lit = Vec::new();
            for _ in 0..400 {
                run(&mut c, 0.025, other);
                let on = |layers: &[Layer]| layers.iter().any(|l| l.active.is_some() && l.opacity > 0.01 && c.chopped(l) > 0.0) as u8;
                lit.push([on(&c.auto), on(&c.beside.as_ref().unwrap().auto)]);
            }
            let flashes = |of: &dyn Fn(&[u8; 2]) -> u8| lit.windows(2).filter(|w| of(&w[1]) > of(&w[0])).count();
            let (first, second, both) = (flashes(&|l| l[0]), flashes(&|l| l[1]), flashes(&|l| l[0] + l[1]));
            assert!(first >= 10 && second >= 10, "{main} and {next}: they do flash: {first}, {second}");
            assert!(first <= 30 && second <= 30 && both <= 30, "{main} and {next}: {first} and {second} in ten seconds, together {both}");
        }
    }

    /// Held, the look stays as it is, mix or not; without the decks nothing is any different.
    #[test]
    fn a_held_look_is_not_blended_away() {
        let mut c = Composition::new(32, 18, 1);
        c.director.on = true;
        c.track_id = Some(1);
        run(&mut c, 6.0, |_| None);
        let (look, light) = (c.director_rt.look_name.clone(), lit(&c.auto));
        c.director_rt.hold(true);
        run(&mut c, 4.0, |t| Some(mixing(0.8, false, 2, t * 2.0)));
        assert!(c.beside.is_none() && !c.take_over(2));
        assert!(c.director_rt.look_name == look && (lit(&c.auto) - light).abs() < 0.15);
    }

    /// The other track's look is drawn in its own colours.
    #[test]
    fn a_layer_of_another_track_has_its_own_beat_and_colours() {
        let mut c = white_layer(Clip::new("One", Generator::Solid { color: Paint::Slot(0) }));
        c.layers[0].own = Some(Own { beat: 3.0, colors: [[0.0, 1.0, 0.0]; 4] });
        c.trigger(0, 0);
        let p = c.render().pixels[0];
        assert!(p.g > 0.9 && p.r < 0.01, "{p:?}");
    }
}
