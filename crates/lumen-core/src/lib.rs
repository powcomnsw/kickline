//! Kickline core: frame buffers, generators, effects, blending and the
//! composition (layers x clips) that is rendered every tick.

pub mod anlz;
pub mod basscut;
pub mod audio;
pub mod blend;
pub mod choreography;
pub mod clock;
pub mod color;
pub mod composition;
pub mod controls;
pub mod effect;
pub mod frame;
pub mod fx;
pub mod generator;
pub mod kicks;
pub mod modifiers;
pub mod palette;
pub mod playbook;
pub mod recording;
pub mod roles;
pub mod director;
pub mod impact;
pub mod scenes;
pub mod set;
pub mod shape;
pub mod stage_look;
pub mod style;
pub mod tracklock;
pub mod trackparts;
pub mod sections;
pub mod strip;

pub use audio::{AudioBand, AudioBands, AudioLink};
pub use blend::BlendMode;
pub use composition::{Clip, Composition, Deck, Layer, OtherTrack, Transport};
pub use effect::Effect;
pub use frame::{Frame, Rgba};
pub use generator::Generator;
pub use modifiers::{Mirror, Modifiers};
pub use palette::{Paint, Palette, Palettes};
pub use strip::{StripClip, StripEffect, StripPixel};
pub use composition::{Drawn, StripPass, StripSource, StripStage};
pub use sections::{Ahead, GenreProfile, LayerLook, Looks, Section, SectionDetector, SectionTuning, TrackBar, MUSIC_LEVEL};
pub use roles::{RoleGains, RoleMap, StageRole};
pub use set::{Phrase, SetMemory};
pub use clock::{AudioClock, Clock, ClockOut, ClockSource, LinkClock, TrackClock};
pub use director::{AutoMix, Director, DirectorSettings, Genre};
