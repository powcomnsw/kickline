//! What a look is called, wherever it is said: on the pages, in the log, in the set history.

use lumen_core::fx::registry;
use lumen_core::{playbook, stage_look, Composition};

pub const SLOW_BREATHE: &str = "Slow breathe";

/// "groove-bass-wash" as "Bass wash".
pub fn look_title(id: &str) -> String {
    let rest = id.split_once('-').map_or(id, |(_, r)| r).replace('-', " ");
    let mut c = rest.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

/// "Groove · Sweep": several parts have a Radar, a Bloom and a Bounce.
pub fn look_name(l: &playbook::Look) -> String {
    format!("{} · {}", l.section.name(), look_title(l.id))
}

/// A look's name in full, from what the engine calls it.
pub fn named(c: &Composition, name: &str) -> Option<String> {
    if name == playbook::IDLE.id {
        return Some(SLOW_BREATHE.to_string());
    }
    if let Some(l) = playbook::find(name) {
        return Some(look_name(l));
    }
    if let Some(own) = name.strip_prefix(stage_look::PREFIX) {
        return Some(c.director.stage_looks.iter().find(|l| l.id == own).map_or("New look".to_string(), |l| format!("{} · {}", l.section.name(), l.name)));
    }
    let file = name.strip_prefix("fx:")?;
    Some(registry::all().iter().find(|e| e.id == file).map_or(file.to_string(), |e| e.name.clone()))
}

/// What the engine calls a card's look or effect.
pub fn engine_id(id: &str) -> &str {
    id.strip_prefix("look:").unwrap_or(id)
}

/// "Now playing: X  ·  1:23" as the track and the time apart; the words
/// before the track ("rekordbox shows", "Now playing") are dropped.
pub fn track_and_time(line: &str) -> (String, String) {
    let line = line.strip_prefix("Now playing: ").unwrap_or(line);
    match line.rsplit_once("  ·  ") {
        Some((track, time)) if time.contains(':') && time.chars().all(|c| c.is_ascii_digit() || c == ':') => (track.to_string(), time.to_string()),
        _ => (line.to_string(), String::new()),
    }
}
