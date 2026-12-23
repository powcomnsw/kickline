//! Checks effect files before they go in the effects library, and writes the
//! library's list.
//!
//!     fxcheck <folder>                     check every .kickfx in it
//!     fxcheck <folder> --write-list        ...and write <folder>/list.json
//!     fxcheck <folder> --check-list        ...and fail if list.json is out of date
//!         --published <list.json>          the list people have now (else the one in the folder)
//!         --removing <id>                  yes, take this effect out of the library

use lumen_core::fx::{check, registry, EffectFile, Player};
use lumen_core::{Frame, Paint, StripPixel};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::Arc;

/// An effect may take this much of the time it is switched off for, on the
/// machine checking it, so slower Macs manage too.
const MOST_MS: f32 = registry::SLOW_MS * 0.6;

/// How long one picture on the usual canvas takes, or 2,000 lights on strips. The
/// best of many goes, so a busy machine doesn't count against it.
fn draw_ms(e: &Arc<EffectFile>) -> f32 {
    let one = |k: usize| {
        let beat = k as f64 * 0.37;
        let p = Player::new(e.clone(), &Default::default(), Paint::WHITE, beat, &check::sound(beat), &[[1.0; 3]; 4]);
        let t = std::time::Instant::now();
        if e.is_strip() {
            for i in 0..2000 {
                std::hint::black_box(p.shade(StripPixel { fixture: i / 200, fixtures: 10, index: i % 200, count: 200, x: (i % 200) as f32 / 199.0, y: 0.0 }));
            }
        } else {
            let mut f = Frame::transparent(64, 36);
            p.draw(&mut f);
            std::hint::black_box(&f);
        }
        t.elapsed().as_secs_f32() * 1000.0
    };
    (0..60).map(one).fold(f32::MAX, f32::min)
}

fn list(dir: &Path, published: &Value, removing: &[String], today: &str) -> Result<Value, Vec<String>> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| vec![format!("{}: {e}", dir.display())])?
        .filter_map(|f| Some(f.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "kickfx"))
        .collect();
    files.sort();
    if files.is_empty() {
        return Err(vec![format!("{}: no .kickfx files here", dir.display())]);
    }
    let none = Vec::new();
    let before = published["effects"].as_array().unwrap_or(&none);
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
        let mut wrong = check::problems(&text);
        if let (true, Ok(e)) = (wrong.is_empty() && !cfg!(debug_assertions), EffectFile::read(&text)) {
            let ms = draw_ms(&Arc::new(e));
            if ms > MOST_MS {
                wrong.push(format!("It takes {ms:.1} ms to draw, and {MOST_MS:.1} is the most: use fewer steps, or less noise"));
            }
        }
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
        let was = before.iter().find(|b| b["id"] == e.id.as_str());
        // People who have it only see an update when the version goes up.
        let want = match was {
            None => 1,
            Some(w) => w["version"].as_u64().unwrap_or(0) + u64::from(w["sha256"] != sha.as_str()),
        };
        if e.version as u64 != want {
            bad.push(format!("{name}: {}, so its version must be {want}", if was.is_some() { "it was changed" } else { "it is new" }));
            continue;
        }
        out.push(json!({
            "id": e.id, "name": e.name, "version": e.version, "file": name, "sha256": sha, "bytes": text.len(),
            "added": was.map_or(json!(today), |w| w["added"].clone()), "format": e.format,
        }));
    }
    for gone in before.iter().filter_map(|b| b["id"].as_str()).filter(|id| !files.iter().any(|f| f.file_stem().is_some_and(|s| s.to_string_lossy() == **id))) {
        if !removing.iter().any(|r| r == gone) {
            bad.push(format!("{gone}: it's in the library now, and shows that use it would go dark on Macs that haven't got it. If that's meant, add --removing {gone}"));
        }
    }
    if bad.is_empty() {
        Ok(json!({ "format": 1, "effects": out }))
    } else {
        Err(bad)
    }
}

fn stop(why: &[String]) -> ! {
    why.iter().for_each(|b| println!("✗ {b}"));
    std::process::exit(1)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(dir) = args.first().filter(|a| !a.starts_with("--")).map(Path::new) else {
        eprintln!("usage: fxcheck <folder> [--write-list | --check-list] [--published <list.json>] [--removing <id>]");
        std::process::exit(2);
    };
    let after = |flag: &str| args.windows(2).filter(|w| w[0] == flag).map(|w| w[1].clone()).collect::<Vec<_>>();
    let file = dir.join("list.json");
    let old = after("--published").first().map_or(file.clone(), |p| p.into());
    let published = match std::fs::read_to_string(&old) {
        Ok(t) => serde_json::from_str(&t).unwrap_or_else(|e| stop(&[format!("{}: {e}", old.display())])),
        Err(_) => {
            println!("• no {}: taking this as a brand new library", old.display());
            Value::Null
        }
    };
    let days = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) / 86_400;
    let mut list = list(dir, &published, &after("--removing"), &date(days as i64)).unwrap_or_else(|bad| stop(&bad));
    println!("✓ {} effects are good", list["effects"].as_array().map_or(0, Vec::len));
    let has = |a: &str| args.iter().any(|x| x == a);
    if has("--check-list") {
        let there: Value = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        // The day a new one was added is whatever its author's list says.
        for e in list["effects"].as_array_mut().into_iter().flatten() {
            if let Some(t) = there["effects"].as_array().and_then(|a| a.iter().find(|t| t["id"] == e["id"])) {
                e["added"] = t["added"].clone();
            }
        }
        if there != list {
            stop(&["list.json is out of date: run fxcheck with --write-list".into()]);
        }
        println!("✓ list.json is up to date");
    } else if has("--write-list") {
        if let Err(e) = std::fs::write(&file, serde_json::to_string_pretty(&list).unwrap_or_default() + "\n") {
            stop(&[format!("list.json: {e}")]);
        }
        println!("✓ wrote list.json");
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
    fn the_list_never_strands_anyone() {
        let dir = std::env::temp_dir().join(format!("fxcheck-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let text = include_str!("../../../../effects/ripples.kickfx");
        let save = |name: &str, t: &str| std::fs::write(dir.join(name), t).unwrap();
        let run = |published: &Value, removing: &[&str]| list(&dir, published, &removing.iter().map(|s| s.to_string()).collect::<Vec<_>>(), "2027-02-02");
        let why = |r: Result<Value, Vec<String>>| r.unwrap_err().join("; ");
        assert!(why(run(&Value::Null, &[])).contains("no .kickfx files"));
        save("ripples.kickfx", text);
        let mut l = run(&Value::Null, &[]).unwrap();
        l["effects"][0]["added"] = json!("2026-01-01");
        assert_eq!((l["effects"][0]["name"].as_str(), l["effects"][0]["format"].as_u64()), (Some("Ripples"), Some(1)));
        assert_eq!(run(&l, &[]).unwrap(), l, "nothing changed, so neither does the list");
        // A change needs exactly the next version.
        let changed = text.replace("Rings leave", "Circles leave");
        for (v, ok) in [(1, false), (3, false), (u32::MAX, false), (2, true)] {
            save("ripples.kickfx", &changed.replace("\"version\": 1", &format!("\"version\": {v}")));
            assert_eq!(run(&l, &[]).is_ok(), ok, "version {v}");
        }
        // Taking one away has to be meant.
        save("ripples.kickfx", text);
        l["effects"].as_array_mut().unwrap().push(json!({"id": "gone", "version": 1}));
        assert!(why(run(&l, &[])).contains("--removing gone"));
        assert!(run(&l, &["gone"]).is_ok());
        save("other.kickfx", text);
        assert!(why(run(&l, &["gone"])).contains("must be called ripples.kickfx"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
