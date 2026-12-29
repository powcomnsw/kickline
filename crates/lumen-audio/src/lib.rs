//! Audio analysis for lighting: splits the music into frequency bands and
//! detects kick / snare / hi-hat hits using a filter bank (no FFT), so the
//! response is immediate and follows the same low/mid/high split DJ
//! software uses for its coloured waveforms.

pub mod analyzer;
pub mod beat;
pub mod blend;
pub mod demo;
pub mod filter;
pub mod input;
pub mod mac_tap;
pub mod plain;
pub mod mark;
pub mod player;
pub mod pulse;
pub mod soundprint;
pub mod spectrum;
pub mod speeds;
pub mod trackfile;
pub mod trackmap;

pub use beat::{BeatTracker, Reading as BeatReading};
pub use analyzer::{Analyzer, KickResponse, Settings, Wake};
pub use demo::DemoBeat;
pub use spectrum::{spectrum_edges, SPECTRUM_BANDS, SPECTRUM_DB_STEP, SPECTRUM_FLOOR_DB, SPECTRUM_HZ, SPECTRUM_WINDOW};
pub use input::{default_input_name, host_name, list_devices, AudioFeed, AudioInput, DeviceInfo, FeedKind, StreamHealth};
pub use mac_tap::AppInfo;
