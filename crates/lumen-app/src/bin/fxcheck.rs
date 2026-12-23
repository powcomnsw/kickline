//! Checks effect files before they go in the effects library, and writes the
//! library's list.
//!
//!     fxcheck <folder>                     check every .kickfx in it
//!     fxcheck <folder> --write-list        ...and write <folder>/list.json
//!     fxcheck <folder> --check-list        ...and fail if list.json is out of date

use lumen_core::fx::{check, file, EffectFile};
use sha2::{Digest, Sha256};
use std::path::Path;

fn list(dir: &Path, today: &str) -> Result<serde_json::Value, Vec<String>> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| vec![format!("{}: {e}", dir.display())])?
        .filter_map(|f| Some(f.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "kickfx"))
        .collect();
    files.sort();
    let old: serde_json::Value = std::fs::read_to_string(dir.join("list.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let before = |id: &str| old["effects"].as_array().and_then(|a| a.iter().find(|e| e["id"] == id)).cloned();
    let (mut out, mut bad) = (Vec::new(), Vec::new());
    for p in &files {
        let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
        let text = match std::fs::read_to_string(p) {
            Ok(t) => t,
            Err(e) => {
                bad.push(format!("{name}: {e}"));
                continue;
            }
        };
        let wrong = check::problems(&text);
        if !wrong.is_empty() {
            bad.extend(wrong.into_iter().map(|w| format!("{name}: {w}")));
            continue;
        }
        let Ok(e) = EffectFile::read(&text) else { continue };
        if name != format!("{}.kickfx", e.id) {
            bad.push(format!("{name}: must be called {}.kickfx", e.id));
            continue;
        }
        let sha: String = Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        let was = before(&e.id);
        if let Some(w) = &was {
            // People who have it only see an update when the version goes up.
            if w["sha256"] != sha.as_str() && w["version"].as_u64() >= Some(e.version as u64) {
                bad.push(format!("{name}: it changed, so its version must be above {}", w["version"]));
                continue;
            }
        }
        out.push(serde_json::json!({
            "id": e.id, "name": e.name, "version": e.version, "file": name, "sha256": sha, "bytes": text.len(),
            "added": was.as_ref().map_or(serde_json::json!(today), |w| w["added"].clone()), "format": file::FORMAT,
        }));
    }
    if bad.is_empty() {
        Ok(serde_json::json!({ "format": 1, "effects": out }))
    } else {
        Err(bad)
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(dir) = args.first().map(Path::new) else {
        eprintln!("usage: fxcheck <folder> [--write-list | --check-list]");
        std::process::exit(2);
    };
    let days = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86_400);
    let list = match list(dir, &date(days as i64)) {
        Ok(l) => l,
        Err(bad) => {
            bad.iter().for_each(|b| println!("✗ {b}"));
            std::process::exit(1);
        }
    };
    let n = list["effects"].as_array().map_or(0, Vec::len);
    println!("✓ {n} effects are good");
    let text = serde_json::to_string_pretty(&list).unwrap_or_default() + "\n";
    let file = dir.join("list.json");
    if args.iter().any(|a| a == "--write-list") {
        if let Err(e) = std::fs::write(&file, text) {
            println!("✗ list.json: {e}");
            std::process::exit(1);
        }
        println!("✓ wrote list.json");
    } else if args.iter().any(|a| a == "--check-list") && std::fs::read_to_string(&file).ok().as_deref() != Some(text.as_str()) {
        println!("✗ list.json is out of date: run fxcheck with --write-list");
        std::process::exit(1);
    }
}

/// The date so many days after 1 January 1970 (Howard Hinnant's civil-from-days).
fn date(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    format!("{}-{m:02}-{d:02}", yoe + era * 400 + i64::from(m <= 2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!((date(0), date(20_810)), ("1970-01-01".into(), "2026-12-23".into()));
    }

    #[test]
    fn the_list_keeps_dates_and_wants_a_new_version_for_a_change() {
        let dir = std::env::temp_dir().join(format!("fxcheck-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let text = include_str!("../../../../effects/ripples.kickfx");
        std::fs::write(dir.join("ripples.kickfx"), text).unwrap();
        let l = list(&dir, "2026-01-01").unwrap();
        assert_eq!((l["effects"][0]["name"].as_str(), l["effects"][0]["bytes"].as_u64()), (Some("Ripples"), Some(text.len() as u64)));
        std::fs::write(dir.join("list.json"), l.to_string()).unwrap();
        assert_eq!(list(&dir, "2027-02-02").unwrap(), l, "nothing changed, so neither does the list");
        std::fs::write(dir.join("ripples.kickfx"), text.replace("Rings leave", "Circles leave")).unwrap();
        assert!(list(&dir, "x").unwrap_err()[0].contains("version must be above 1"));
        std::fs::write(dir.join("other.kickfx"), text).unwrap();
        assert!(list(&dir, "x").unwrap_err().iter().any(|b| b.contains("must be called ripples.kickfx")));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
