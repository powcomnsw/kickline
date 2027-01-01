//! Which module leans on which, read from the code itself, so that none leans
//! back where it shouldn't. (52 of the 58 leaned on each other in one ring:
//! the engine asked the Looks page what a look is called.)
//!
//! What a page and the engine both need goes in a module of its own under
//! them, as `names` and `shown` did.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

type Leans = BTreeMap<String, BTreeSet<String>>;

/// Rings there are for a reason, but for the pages': finding the track that
/// plays, and the small files that say in the log when they can't be kept.
const TOGETHER: [&[&str]; 2] = [&["decks", "library", "mixxx", "rekordbox", "under"], &["log", "paths", "settings"]];

/// Code without its notes, and without its tests (which come last).
fn plain(text: &str) -> String {
    let code: Vec<&str> = text.lines().collect();
    let tests = code.windows(2).position(|w| w[0].starts_with("#[cfg(test)]") && w[1].contains("mod ") && w[1].ends_with('{')).unwrap_or(code.len());
    code[..tests].iter().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("\n")
}

fn read(dir: &Path, module: Option<&str>, all: &mut BTreeMap<String, String>) {
    for f in std::fs::read_dir(dir).unwrap().flatten() {
        let (path, name) = (f.path(), f.file_name().into_string().unwrap());
        let own = name.trim_end_matches(".rs");
        if name == "bin" || own.contains("tests") || matches!(own, "table" | "rings") || own.ends_with("_study") {
            continue;
        }
        let of = module.unwrap_or(own);
        if path.is_dir() {
            read(&path, Some(of), all);
        } else if name.ends_with(".rs") {
            *all.entry(of.to_string()).or_default() += &plain(&std::fs::read_to_string(path).unwrap());
        }
    }
}

/// `word` begins in this text, and isn't the end of a longer one.
fn has(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(i, _)| !text[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_'))
}

fn whole(text: &str, word: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(word).any(|(i, _)| !text[..i].ends_with(part) && !text[i + word.len()..].starts_with(part))
}

fn leans(all: &BTreeMap<String, String>) -> Leans {
    // (`View` and `LumenApp` are the window's: whoever has one has all the pages.)
    let on = |text: &str, m: &str| if m == "main" { whole(text, "View") || whole(text, "LumenApp") } else { has(text, &format!("{m}::")) };
    all.iter().map(|(n, text)| (n.clone(), all.keys().filter(|m| *m != n && on(text, m)).cloned().collect())).collect()
}

fn reach(g: &Leans, from: &str) -> BTreeSet<String> {
    let (mut seen, mut next) = (BTreeSet::new(), vec![from.to_string()]);
    while let Some(n) = next.pop() {
        for m in g.get(&n).into_iter().flatten() {
            if g.contains_key(m) && seen.insert(m.clone()) {
                next.push(m.clone());
            }
        }
    }
    seen
}

/// Every ring, each once.
fn rings(g: &Leans) -> BTreeSet<Vec<String>> {
    let all: BTreeMap<&String, BTreeSet<String>> = g.keys().map(|n| (n, reach(g, n))).collect();
    g.keys().filter(|n| all[n].contains(*n)).map(|n| g.keys().filter(|m| all[n].contains(*m) && all[m].contains(n)).cloned().collect()).collect()
}

fn ours() -> Leans {
    let mut all = BTreeMap::new();
    read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), None, &mut all);
    leans(&all)
}

/// Of the window itself, in files of their own.
const WINDOW: [&str; 3] = ["main", "ask", "shows"];

/// Every page was given the whole window, with all the other pages in it, so
/// any of them could change anything. Now each names what it needs, and asks
/// the window (`places::Nav`) for another page.
#[test]
fn no_page_has_the_whole_window() {
    let g = ours();
    let has: Vec<_> = g.iter().filter(|(m, on)| on.contains("main") && !WINDOW.contains(&m.as_str())).map(|(m, _)| m).collect();
    assert!(has.is_empty(), "these take `View` or `LumenApp`, where they should name what they need: {has:?}");
    let leans: Vec<_> = g.iter().filter(|(m, on)| !WINDOW.contains(&m.as_str()) && on.iter().any(|o| WINDOW.contains(&o.as_str()))).map(|(m, _)| m).collect();
    assert!(leans.is_empty(), "these lean on the window: {leans:?}");
}

#[test]
fn nothing_under_the_pages_leans_on_them() {
    let g = ours();
    assert!(g.len() > 50 && g["looks"].contains("engine"), "the code was read: {g:?}");
    for under in ["engine", "rekordbox", "decks", "library", "heads", "log", "settings", "paths", "theme", "util", "widgets", "names", "shown", "metrics", "layout", "chrome", "updates", "fx_library", "monitor", "places", "record_ui", "project"] {
        assert!(g.contains_key(under), "{under} has another name now: say so here");
        assert!(!reach(&g, under).contains("main"), "{under} leans on the pages, by way of {:?}", g[under].iter().filter(|m| *m == "main" || reach(&g, m).contains("main")).collect::<Vec<_>>());
    }
}

#[test]
fn no_two_pages_lean_on_each_other() {
    let mut g = ours();
    g.remove("main");
    let new: Vec<_> = rings(&g).into_iter().filter(|r| !TOGETHER.iter().any(|t| r.iter().map(String::as_str).eq(t.iter().copied()))).collect();
    assert!(new.is_empty(), "these lean on each other in a ring: {new:?}");
}

/// The two above are only as good as this.
#[test]
fn a_ring_is_seen() {
    let of = |v: &[(&str, &str)]| leans(&v.iter().map(|(n, t)| (n.to_string(), plain(t))).collect());
    let a = of(&[("engine", "let n = crate::looks::named(c);"), ("looks", "use crate::engine::Engine;"), ("theme", "")]);
    assert_eq!(rings(&a), [vec!["engine".to_string(), "looks".into()]].into());
    let b = of(&[("engine", "// as crate::looks::named does\n#[cfg(test)]\nmod tests {\n    use crate::looks::named;\n}"), ("looks", "use crate::engine::{self, Engine};")]);
    assert!(rings(&b).is_empty(), "neither a note nor a test counts: {b:?}");
    let c = of(&[("main", "mod wave; wave::strip()"), ("wave", "use crate::{theme, View};"), ("waves", "PREVIEW")]);
    assert_eq!(rings(&c).len(), 1, "{c:?}");
}
