//! The small moving pictures on the scene tiles, as last worked out.

use std::collections::BTreeMap;

/// The small moving pictures on the scene tiles: each look on this show's own
/// lights, and when it was last worked out.
#[derive(Default)]
pub struct Tiles {
    pub(crate) lights: BTreeMap<String, (f64, Vec<Vec<[u8; 3]>>)>,
}

impl Tiles {
    /// A tile's picture as last worked out: each fixture's lights.
    pub fn picture(&self, id: &str) -> &[Vec<[u8; 3]>] {
        self.lights.get(id).map_or(&[][..], |x| &x.1)
    }
}
