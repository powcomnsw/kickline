//! Lighting effects that come as small files instead of being built into the
//! app. A file holds numbers and formulas only: it can work out a colour for
//! a light, and nothing else. No files are read here; the app hands over text.

pub mod check;
pub mod clip;
pub mod file;
pub mod formula;
pub mod maker;
pub mod registry;

pub use clip::{LibraryClip, Player, Trial};
pub use file::{Colour, EffectFile, Kind, Setting};
pub use registry::State;
