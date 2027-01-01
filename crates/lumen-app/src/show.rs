//! What a show is, and what its file holds.

use lumen_core::Composition;
use lumen_fixtures::AdvancedOutput;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct Project {
    pub composition: Composition,
    pub output: AdvancedOutput,
}
