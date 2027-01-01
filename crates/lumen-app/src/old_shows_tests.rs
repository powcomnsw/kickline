//! Real shows, each saved by the Kickline of its time (`tests/shows/<version>/`),
//! opened by this one. What a show holds changes with every version, and the
//! tests beside each change only know the change they were written for.
//!
//! At a release, this one's are added:
//! `KEEP_SHOWS=1 cargo test -p lumen-app keep_this_versions_shows -- --ignored`

use crate::project::{from_text, key, lost_of, to_text};
use crate::saved_by::SavedBy;
use crate::show::Project;
use serde_json::Value;
use std::path::PathBuf;

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/shows")
}

/// "0.15.0/booth", and its text.
fn all() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for of in std::fs::read_dir(folder()).unwrap().flatten() {
        for f in std::fs::read_dir(of.path()).unwrap().flatten() {
            let name = format!("{}/{}", of.file_name().to_string_lossy(), f.path().file_stem().unwrap().to_string_lossy());
            out.push((name, std::fs::read_to_string(f.path()).unwrap()));
        }
    }
    out.sort();
    out
}

fn names(list: &Value) -> Vec<String> {
    list.as_array().into_iter().flatten().map(|l| l["name"].as_str().unwrap_or("").to_string()).collect()
}

/// What shows once held and no longer do, on purpose.
const LEFT_OUT: [&str; 0] = [];

#[test]
fn shows_from_every_version_open_with_all_that_is_in_them() {
    let all = all();
    assert!(all.len() > 15, "they were found: {}", all.len());
    let mut wrong = Vec::new();
    for (name, text) in &all {
        let p: Project = match from_text(text) {
            Ok(p) => p,
            Err(e) => {
                wrong.push(format!("{name} doesn't open: {e}"));
                continue;
            }
        };
        let file: Value = serde_json::from_str(text).unwrap();
        let (layers, lights) = (names(&file["composition"]["layers"]), names(&file["output"]["fixtures"]));
        // (The face and the dragon have no layers: Auto plays them.)
        if lights.is_empty() {
            wrong.push(format!("{name} has nothing in it to look for"));
        }
        if layers != p.composition.layers.iter().map(|l| l.name.clone()).collect::<Vec<_>>() {
            wrong.push(format!("{name}: other layers"));
        }
        if lights != p.output.fixtures.iter().map(|l| l.name.clone()).collect::<Vec<_>>() {
            wrong.push(format!("{name}: other lights"));
        }
        let lost: Vec<String> = lost_of(text, &p).into_iter().filter(|l| !LEFT_OUT.iter().any(|o| l.ends_with(o))).collect();
        if !lost.is_empty() {
            wrong.push(format!("{name} loses {lost:?}"));
        }
        // Saved by this one and opened again, it is the same show.
        let again = from_text(&to_text(&p, SavedBy::this_one()).unwrap()).unwrap();
        if key(&again) != key(&p) {
            wrong.push(format!("{name} isn't the same after it was saved"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// So that it isn't forgotten at a release.
#[test]
fn each_release_has_its_shows_here() {
    for n in crate::updates::news().iter().filter(|n| !n.day.is_empty() && !crate::updates::is_newer("0.15.6", &n.version)) {
        assert!(folder().join(&n.version).is_dir(), "{} has none: see the top of this file", n.version);
    }
}

#[test]
#[ignore]
fn keep_this_versions_shows() {
    if std::env::var_os("KEEP_SHOWS").is_none() {
        return;
    }
    let to = folder().join(env!("CARGO_PKG_VERSION"));
    std::fs::create_dir_all(&to).unwrap();
    let demo = Project { composition: lumen_core::Composition::demo(), output: lumen_fixtures::AdvancedOutput::demo() };
    let shows = [("demo", demo), ("booth", crate::stage::example_show()), ("face", crate::example_stages::face_show()), ("dragon", crate::example_stages::dragon_show())];
    for (name, show) in shows {
        std::fs::write(to.join(format!("{name}.json")), to_text(&show, SavedBy::this_one()).unwrap()).unwrap();
    }
}
