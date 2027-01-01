//! Which Kickline saved a show, and what this one would lose of it.
//!
//! A show holds more with every version. A Kickline that doesn't know a
//! setting reads past it, and the first autosave would then write the show
//! without it: nothing said, and the work gone. So each file says which
//! Kickline saved it, and one from a newer Kickline is looked through first.

use crate::version;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// (Files from before 0.15.7 don't have it. None of those is newer than this.)
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedBy {
    pub version: String,
    /// The number of the build (two test builds can have one version); 0 if not known.
    #[serde(default)]
    pub build: u32,
}

/// The first thing read of a show, and the only thing of one that can't be.
#[derive(Deserialize)]
struct Head {
    saved_by: Option<SavedBy>,
}

fn numbers(version: &str) -> Vec<u32> {
    version.split('.').map(|n| n.parse().unwrap_or(0)).collect()
}

impl SavedBy {
    pub fn this_one() -> SavedBy {
        SavedBy { version: env!("CARGO_PKG_VERSION").into(), build: version::BUILD.split(' ').next().and_then(|n| n.parse().ok()).unwrap_or(0) }
    }

    pub fn of(text: &str) -> Option<SavedBy> {
        serde_json::from_str::<Head>(text).ok()?.saved_by
    }

    pub fn is_newer_than(&self, other: &SavedBy) -> bool {
        match numbers(&self.version).cmp(&numbers(&other.version)) {
            // (Where one of the numbers isn't known, the version is all there is to go by.)
            std::cmp::Ordering::Equal => self.build > other.build && other.build > 0,
            o => o.is_gt(),
        }
    }

    /// "0.16.0", or "0.15.7, build 312" beside another build of the same version.
    pub fn beside(&self, other: &SavedBy) -> String {
        if self.version == other.version { format!("{}, build {}", self.version, self.build) } else { self.version.clone() }
    }
}

/// What is in `file` and not in `kept`, the same show as this Kickline would
/// save it: "composition.layers.0.wobble". Words count when they differ (a
/// kind of something that isn't known here is read as another); numbers don't,
/// as they may be rounded or kept within limits.
pub fn lost(file: &Value, kept: &Value) -> Vec<String> {
    let mut out = Vec::new();
    look("", file, kept, &mut out);
    out
}

fn look(at: &str, file: &Value, kept: &Value, out: &mut Vec<String>) {
    let under = |k: &str| if at.is_empty() { k.to_string() } else { format!("{at}.{k}") };
    match (file, kept) {
        (Value::Object(f), Value::Object(k)) => {
            for (name, v) in f {
                match k.get(name) {
                    Some(there) => look(&under(name), v, there, out),
                    // (Nothing set: nothing lost.)
                    None if v.is_null() => {}
                    None => out.push(under(name)),
                }
            }
        }
        (Value::Array(f), Value::Array(k)) => {
            for (n, v) in f.iter().enumerate() {
                match k.get(n) {
                    Some(there) => look(&under(&n.to_string()), v, there, out),
                    None => out.push(under(&n.to_string())),
                }
            }
        }
        (Value::String(f), Value::String(k)) if f == k => {}
        (Value::Number(_), Value::Number(_)) | (Value::Bool(_), Value::Bool(_)) | (Value::Null, _) => {}
        _ => out.push(at.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn by(version: &str, build: u32) -> SavedBy {
        SavedBy { version: version.into(), build }
    }

    #[test]
    fn the_later_version_is_the_newer_and_then_the_later_build() {
        assert!(by("0.16.0", 0).is_newer_than(&by("0.15.9", 900)));
        assert!(by("0.15.10", 1).is_newer_than(&by("0.15.9", 900)), "ten is more than nine");
        assert!(by("0.15.7", 312).is_newer_than(&by("0.15.7", 306)));
        assert!(!by("0.15.7", 306).is_newer_than(&by("0.15.7", 306)));
        assert!(!by("0.15.6", 999).is_newer_than(&by("0.15.7", 1)));
        // A build that doesn't know its own number.
        assert!(!by("0.15.7", 312).is_newer_than(&by("0.15.7", 0)));
        assert_eq!(by("0.16.0", 400).beside(&by("0.15.7", 306)), "0.16.0");
        assert_eq!(by("0.15.7", 312).beside(&by("0.15.7", 306)), "0.15.7, build 312");
    }

    #[test]
    fn what_this_one_does_not_know_is_named() {
        let file = json!({"layers": [{"name": "A", "wobble": 3, "kind": "spiral", "size": 0.5, "nothing": null}], "glow": true});
        let kept = json!({"layers": [{"name": "A", "kind": "other", "size": 0.50000001, "new": 1}]});
        assert_eq!(lost(&file, &kept), ["glow", "layers.0.kind", "layers.0.wobble"]);
        assert!(lost(&kept, &kept).is_empty());
    }
}
