//! Hardware and remote control: what a MIDI knob, a pad or an OSC message
//! does. Pure mapping and learn; the ports themselves live in the app.

use serde::{Deserialize, Serialize};

/// Something on the Play screen a controller can drive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Target {
    Master,
    Left,
    Centre,
    Right,
    Crossfade,
    Blackout,
    /// Hold to build, release to drop.
    Drop,
    Tap,
    Auto,
    /// Play a column (0-based).
    Column(u8),
    /// Freeze Auto's look (press again to let go).
    Hold,
    /// Ableton Link on (1) or off (0).
    Link,
    /// The style of music: 0 is Auto-detect, then `Genre::ALL` from 1.
    Style(u8),
    /// Go to the next cue, or to this one (0-based).
    NextCue,
    Cue(u8),
    /// Auto: another look now, or this one never again.
    Skip,
    NeverUse,
    /// The next colours, or these (0-based).
    NextColours,
    Colours(u8),
    /// How energetic Auto is.
    Energy,
    /// Flash-safe on or off.
    FlashSafe,
}

/// A style's name in an address: "Hard dance" is "hard-dance", "Drum & Bass" "drum-and-bass".
/// Only the first part of a name with a slash ("EDM / Festival" is "edm").
fn slug(name: &str) -> String {
    let first = name.split(" / ").next().unwrap_or(name).to_lowercase().replace(" & ", " and ");
    let mut out = String::new();
    for c in first.chars() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

impl Target {
    /// Everything that can be bound, in the order the list shows it.
    pub fn all(columns: usize, cues: usize) -> Vec<Target> {
        let mut v = vec![Target::Master, Target::Left, Target::Centre, Target::Right, Target::Crossfade, Target::Blackout, Target::Drop, Target::Tap, Target::Auto, Target::Hold, Target::Skip, Target::NeverUse, Target::Energy, Target::FlashSafe, Target::NextColours];
        v.extend((0..8).map(Target::Colours));
        v.push(Target::Link);
        v.extend((0..columns.min(16)).map(|c| Target::Column(c as u8)));
        v.push(Target::NextCue);
        v.extend((0..cues.min(16)).map(|c| Target::Cue(c as u8)));
        v.extend((0..=crate::director::Genre::ALL.len() as u8).map(Target::Style));
        v
    }

    /// A fader or knob (a value) rather than a button.
    pub fn is_continuous(self) -> bool {
        matches!(self, Target::Master | Target::Left | Target::Centre | Target::Right | Target::Crossfade | Target::Link | Target::Energy)
    }

    pub fn name(self) -> String {
        match self {
            Target::Master => "Master".into(),
            Target::Left => "Left fader".into(),
            Target::Centre => "Centre fader".into(),
            Target::Right => "Right fader".into(),
            Target::Crossfade => "Crossfader A / B".into(),
            Target::Blackout => "Blackout".into(),
            Target::Drop => "Hold to drop".into(),
            Target::Tap => "Tap tempo".into(),
            Target::Auto => "Auto on/off".into(),
            Target::Column(c) => format!("Play column {}", c + 1),
            Target::NextCue => "Go to the next cue".into(),
            Target::Cue(c) => format!("Go to cue {}", c + 1),
            Target::Hold => "Hold Auto's look".into(),
            Target::Skip => "Skip to another look".into(),
            Target::NeverUse => "Never use this look".into(),
            Target::NextColours => "Next colours".into(),
            Target::Colours(c) => format!("Colours {}", c + 1),
            Target::Energy => "Energy".into(),
            Target::FlashSafe => "Flash-safe on/off".into(),
            Target::Link => "Link on/off".into(),
            Target::Style(0) => "Style: Auto-detect".into(),
            Target::Style(i) => format!("Style: {}", crate::director::Genre::ALL.get(i as usize - 1).map_or("?", |g| g.name())),
        }
    }

    /// The OSC address Kickline answers on without any setup.
    pub fn osc_address(self) -> String {
        match self {
            Target::Master => "/kickline/master".into(),
            Target::Left => "/kickline/left".into(),
            Target::Centre => "/kickline/centre".into(),
            Target::Right => "/kickline/right".into(),
            Target::Crossfade => "/kickline/crossfade".into(),
            Target::Blackout => "/kickline/blackout".into(),
            Target::Drop => "/kickline/drop".into(),
            Target::Tap => "/kickline/tap".into(),
            Target::Auto => "/kickline/auto".into(),
            Target::Column(c) => format!("/kickline/column/{}", c + 1),
            Target::NextCue => "/kickline/cue/next".into(),
            Target::Cue(c) => format!("/kickline/cue/{}", c + 1),
            Target::Hold => "/kickline/hold".into(),
            Target::Skip => "/kickline/skip".into(),
            Target::NeverUse => "/kickline/never".into(),
            Target::NextColours => "/kickline/colours/next".into(),
            Target::Colours(c) => format!("/kickline/colours/{}", c + 1),
            Target::Energy => "/kickline/energy".into(),
            Target::FlashSafe => "/kickline/flash-safe".into(),
            Target::Link => "/kickline/link".into(),
            Target::Style(0) => "/kickline/style/auto".into(),
            Target::Style(i) => format!("/kickline/style/{}", crate::director::Genre::ALL.get(i as usize - 1).map_or("unknown".to_string(), |g| slug(g.name()))),
        }
    }
}

/// Where a control comes from. MIDI channels and numbers are 0-based.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    Cc { channel: u8, number: u8 },
    Note { channel: u8, number: u8 },
    Osc(String),
}

impl Source {
    /// The same in as few words as there is room for beside its name.
    pub fn short(&self) -> String {
        match self {
            Source::Cc { channel, number } => format!("Knob {number}, ch {}", channel + 1),
            Source::Note { channel, number } => format!("Pad {number}, ch {}", channel + 1),
            Source::Osc(a) => a.clone(),
        }
    }

    pub fn describe(&self) -> String {
        match self {
            Source::Cc { channel, number } => format!("MIDI knob/fader {number}, channel {}", channel + 1),
            Source::Note { channel, number } => format!("MIDI pad/key {number}, channel {}", channel + 1),
            Source::Osc(a) => format!("OSC {a}"),
        }
    }
}

/// One thing that arrived.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    Cc { channel: u8, number: u8, value: u8 },
    NoteOn { channel: u8, number: u8, velocity: u8 },
    NoteOff { channel: u8, number: u8 },
    /// An OSC message with its first argument as a number (a bool or an int
    /// becomes 0 or 1; no argument is a press).
    Osc { address: String, value: f32 },
}

impl Message {
    /// Read a raw MIDI message (status byte first).
    pub fn from_midi(bytes: &[u8]) -> Option<Message> {
        let (&status, rest) = bytes.split_first()?;
        let channel = status & 0x0F;
        match (status & 0xF0, rest) {
            (0xB0, [n, v, ..]) => Some(Message::Cc { channel, number: *n, value: *v }),
            (0x90, [n, 0, ..]) => Some(Message::NoteOff { channel, number: *n }),
            (0x90, [n, v, ..]) => Some(Message::NoteOn { channel, number: *n, velocity: *v }),
            (0x80, [n, ..]) => Some(Message::NoteOff { channel, number: *n }),
            _ => None,
        }
    }

    pub fn source(&self) -> Source {
        match self {
            Message::Cc { channel, number, .. } => Source::Cc { channel: *channel, number: *number },
            Message::NoteOn { channel, number, .. } | Message::NoteOff { channel, number } => Source::Note { channel: *channel, number: *number },
            Message::Osc { address, .. } => Source::Osc(address.clone()),
        }
    }

    /// 0..1: how far a knob is turned, how hard a pad is hit, or off.
    pub fn level(&self) -> f32 {
        match self {
            Message::Cc { value, .. } => *value as f32 / 127.0,
            Message::NoteOn { velocity, .. } => *velocity as f32 / 127.0,
            Message::NoteOff { .. } => 0.0,
            Message::Osc { value, .. } => value.clamp(0.0, 1.0),
        }
    }
}

/// What a message asks the show to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// A fader or knob moved to this value (0..1).
    Set(Target, f32),
    /// A button went down.
    Press(Target),
    /// A button came up.
    Release(Target),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Binding {
    pub source: Source,
    pub target: Target,
}

/// The controller setup that is saved with the show.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ControlMap {
    pub bindings: Vec<Binding>,
    /// The MIDI input to listen to (by name).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi_port: Option<String>,
    /// UDP port to receive OSC on (off when none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub osc_in: Option<u16>,
    /// Where to send the faders' state to, as "host:port" (off when none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub osc_out: Option<String>,
    /// The next control that arrives gets bound to this.
    #[serde(skip)]
    pub learn: Option<Target>,
    /// Say which control moves next, for a setting that it is to move (see `drive`).
    #[serde(skip)]
    pub catch: bool,
    #[serde(skip)]
    pub caught: Option<Source>,
}

impl ControlMap {
    pub fn source_of(&self, t: Target) -> Option<&Source> {
        self.bindings.iter().find(|b| b.target == t).map(|b| &b.source)
    }

    pub fn clear(&mut self, t: Target) {
        self.bindings.retain(|b| b.target != t);
    }

    /// Bind a source to a target, replacing the target's old control and
    /// anything else that used the same control.
    pub fn bind(&mut self, source: Source, target: Target) {
        self.bindings.retain(|b| b.target != target && b.source != source);
        self.bindings.push(Binding { source, target });
    }

    /// Handle what arrived: in learn mode it makes a binding (a knob has to
    /// move, a pad has to go down), otherwise it is turned into events.
    pub fn handle(&mut self, m: &Message) -> Vec<Event> {
        if let Some(t) = self.learn {
            let counts = !matches!(m, Message::NoteOff { .. }) && !matches!(m, Message::Osc { value, .. } if *value == 0.0 && !t.is_continuous());
            if counts {
                self.bind(m.source(), t);
                self.learn = None;
            }
            return Vec::new();
        }
        let src = m.source();
        let level = m.level();
        if self.catch {
            if !matches!(m, Message::NoteOff { .. }) {
                self.caught = Some(src);
                self.catch = false;
            }
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut act = |t: Target| {
            if t.is_continuous() {
                out.push(Event::Set(t, level));
            } else if level > 0.0 {
                out.push(Event::Press(t));
            } else {
                out.push(Event::Release(t));
            }
        };
        let mut hit = false;
        for b in self.bindings.iter().filter(|b| b.source == src) {
            act(b.target);
            hit = true;
        }
        // OSC answers its own addresses with no setup.
        if !hit {
            if let Message::Osc { address, .. } = m {
                if let Some(t) = Target::all(16, 16).into_iter().find(|t| t.osc_address() == *address) {
                    act(t);
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cc(n: u8, v: u8) -> Message {
        Message::Cc { channel: 0, number: n, value: v }
    }

    #[test]
    fn midi_bytes_become_messages() {
        assert_eq!(Message::from_midi(&[0xB1, 7, 100]), Some(Message::Cc { channel: 1, number: 7, value: 100 }));
        assert_eq!(Message::from_midi(&[0x90, 36, 90]), Some(Message::NoteOn { channel: 0, number: 36, velocity: 90 }));
        assert_eq!(Message::from_midi(&[0x90, 36, 0]), Some(Message::NoteOff { channel: 0, number: 36 }));
        assert_eq!(Message::from_midi(&[0x80, 36, 64]), Some(Message::NoteOff { channel: 0, number: 36 }));
        assert_eq!(Message::from_midi(&[0xF8]), None, "clock ticks are ignored");
        assert_eq!(Message::from_midi(&[]), None);
    }

    #[test]
    fn learn_binds_the_next_control_to_the_chosen_target() {
        let mut m = ControlMap::default();
        m.learn = Some(Target::Master);
        assert!(m.handle(&cc(7, 64)).is_empty(), "the learning message does nothing else");
        assert_eq!(m.learn, None);
        assert_eq!(m.source_of(Target::Master), Some(&Source::Cc { channel: 0, number: 7 }));
        let ev = m.handle(&cc(7, 127));
        assert_eq!(ev, vec![Event::Set(Target::Master, 1.0)]);
    }

    #[test]
    fn a_pad_has_to_go_down_to_learn_and_up_releases() {
        let mut m = ControlMap::default();
        m.learn = Some(Target::Drop);
        m.handle(&Message::NoteOff { channel: 0, number: 40 });
        assert_eq!(m.learn, Some(Target::Drop), "a note off is not a press");
        m.handle(&Message::NoteOn { channel: 0, number: 40, velocity: 100 });
        assert_eq!(m.learn, None);
        assert_eq!(m.handle(&Message::NoteOn { channel: 0, number: 40, velocity: 100 }), vec![Event::Press(Target::Drop)]);
        assert_eq!(m.handle(&Message::NoteOff { channel: 0, number: 40 }), vec![Event::Release(Target::Drop)]);
    }

    /// A knob chosen for a slider does nothing else while it is being chosen.
    #[test]
    fn the_next_control_can_be_caught_for_a_setting() {
        let mut m = ControlMap::default();
        m.bind(Source::Cc { channel: 0, number: 7 }, Target::Master);
        m.catch = true;
        assert!(m.handle(&Message::NoteOff { channel: 0, number: 40 }).is_empty() && m.catch);
        assert!(m.handle(&cc(7, 64)).is_empty());
        assert_eq!((m.catch, m.caught.take()), (false, Some(Source::Cc { channel: 0, number: 7 })));
        assert_eq!(m.handle(&cc(7, 127)), vec![Event::Set(Target::Master, 1.0)]);
    }

    #[test]
    fn binding_again_replaces_the_old_control_and_clear_removes_it() {
        let mut m = ControlMap::default();
        m.bind(Source::Cc { channel: 0, number: 1 }, Target::Left);
        m.bind(Source::Cc { channel: 0, number: 2 }, Target::Left);
        assert_eq!(m.bindings.len(), 1);
        m.bind(Source::Cc { channel: 0, number: 2 }, Target::Right);
        assert_eq!(m.bindings.len(), 1, "a control drives one thing");
        assert_eq!(m.source_of(Target::Right), Some(&Source::Cc { channel: 0, number: 2 }));
        m.clear(Target::Right);
        assert!(m.bindings.is_empty());
    }

    #[test]
    fn unbound_controls_do_nothing_and_osc_works_with_no_setup() {
        let mut m = ControlMap::default();
        assert!(m.handle(&cc(9, 9)).is_empty());
        let e = m.handle(&Message::Osc { address: "/kickline/centre".into(), value: 0.25 });
        assert_eq!(e, vec![Event::Set(Target::Centre, 0.25)]);
        let e = m.handle(&Message::Osc { address: "/kickline/column/3".into(), value: 1.0 });
        assert_eq!(e, vec![Event::Press(Target::Column(2))]);
        assert!(m.handle(&Message::Osc { address: "/other".into(), value: 1.0 }).is_empty());
        let osc = |a: &str| Message::Osc { address: a.into(), value: 1.0 };
        assert_eq!(m.handle(&osc("/kickline/cue/next")), vec![Event::Press(Target::NextCue)]);
        assert_eq!(m.handle(&osc("/kickline/cue/2")), vec![Event::Press(Target::Cue(1))]);
    }

    #[test]
    fn the_setup_is_saved_without_the_learn_state_and_old_shows_open() {
        let mut m = ControlMap::default();
        m.bind(Source::Osc("/fader1".into()), Target::Master);
        m.midi_port = Some("APC mini".into());
        m.learn = Some(Target::Left);
        let json = serde_json::to_string(&m).unwrap();
        let back: ControlMap = serde_json::from_str(&json).unwrap();
        assert_eq!(back.learn, None);
        assert_eq!(back.bindings, m.bindings);
        assert_eq!(back.midi_port.as_deref(), Some("APC mini"));
        let old: ControlMap = serde_json::from_str("{\"bindings\":[]}").unwrap();
        assert_eq!(old, ControlMap::default());
    }

    /// What a helper on the same computer (Claude watching a set, a script)
    /// can change by OSC with no setup: hold Auto, Link on or off, the style.
    #[test]
    fn hold_link_and_style_answer_their_own_addresses() {
        let mut m = ControlMap::default();
        let osc = |a: &str, v: f32| Message::Osc { address: a.into(), value: v };
        assert_eq!(m.handle(&osc("/kickline/hold", 1.0)), vec![Event::Press(Target::Hold)]);
        assert_eq!(m.handle(&osc("/kickline/skip", 1.0)), vec![Event::Press(Target::Skip)]);
        assert_eq!(m.handle(&osc("/kickline/never", 1.0)), vec![Event::Press(Target::NeverUse)]);
        assert_eq!(m.handle(&osc("/kickline/link", 0.0)), vec![Event::Set(Target::Link, 0.0)]);
        assert_eq!(m.handle(&osc("/kickline/link", 1.0)), vec![Event::Set(Target::Link, 1.0)]);
        assert_eq!(m.handle(&osc("/kickline/style/auto", 1.0)), vec![Event::Press(Target::Style(0))]);
        let hard = crate::director::Genre::ALL.iter().position(|g| *g == crate::director::Genre::HardDance).unwrap() as u8 + 1;
        assert_eq!(m.handle(&osc("/kickline/style/hard-dance", 1.0)), vec![Event::Press(Target::Style(hard))]);
        assert_eq!(Target::Style(hard).name(), "Style: Hard dance");
        let dnb = crate::director::Genre::ALL.iter().position(|g| *g == crate::director::Genre::DrumAndBass).unwrap() as u8 + 1;
        assert_eq!(Target::Style(dnb).osc_address(), "/kickline/style/drum-and-bass");
        assert!(Target::all(4, 0).contains(&Target::Style(0)) && Target::all(4, 0).contains(&Target::Link));
        let all: Vec<String> = (1..=crate::director::Genre::ALL.len() as u8).map(|i| Target::Style(i).osc_address()).collect();
        for want in ["house", "techno", "edm", "trance", "drum-and-bass", "hip-hop", "hard-dance"] {
            assert!(all.contains(&format!("/kickline/style/{want}")), "{want} not in {all:?}");
        }
    }
}
