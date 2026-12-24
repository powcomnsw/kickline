//! Throwaway preview: feeds the "Auto's effects" page from the real show and
//! applies what it asks for. The page itself is in `auto_effects`, as sent.

use crate::auto_effects::{self, Action, Item, Live};
use crate::{auto, clips, View};
use eframe::egui::{self, Color32};
use lumen_core::fx::registry;
use lumen_core::{playbook, Paint, Section};
use std::collections::{BTreeMap, HashMap};

/// Is this look allowed: neither it nor any effect in it is switched off.
fn look_on(v: &View, l: &playbook::Look) -> bool {
    let d = &v.e.comp.director;
    !d.off_looks.iter().any(|o| o == l.id) && !l.moves().any(|m| d.off_effects.iter().any(|o| o == m.effect))
}

fn items(v: &View) -> Vec<Item> {
    let looks = playbook::LOOKS.iter().map(|l| Item {
        id: format!("look:{}", l.id),
        title: auto::look_title(l.id),
        yours: false,
        suits: Section::ALL.map(|s| s == l.section),
        strobes: l.strobe(),
        on: look_on(v, l),
    });
    let files = registry::all();
    let files = files.iter().map(|e| Item {
        id: format!("fx:{}", e.id),
        title: e.name.clone(),
        yours: true,
        suits: Section::ALL.map(|s| e.tags.suits(s)),
        strobes: e.tags.strobe,
        on: v.e.comp.director.library_effects.contains(&e.id),
    });
    looks.chain(files).collect()
}

/// A built-in look is a wash, a motion and an accent switched on or off as
/// one, so it gets one line; an effect file standing in for one of the three
/// gets a line of its own.
fn live(v: &View) -> Live {
    let d = &v.e.comp.director_rt;
    let secs = &v.e.comp.sections;
    let mut playing = Vec::new();
    if let Some(l) = playbook::find(&d.look_name) {
        playing.push(("Look".to_string(), format!("look:{}", l.id)));
        for (what, name) in &d.now {
            if l.moves().any(|m| m.effect == name) {
                continue;
            }
            if let Some(e) = registry::all().iter().find(|e| e.name == *name) {
                let id = format!("fx:{}", e.id);
                if !playing.iter().any(|(_, i)| *i == id) {
                    playing.push((what.clone(), id));
                }
            }
        }
    }
    Live {
        auto_on: v.e.comp.director.on,
        held: d.hold,
        part: secs.listening().then(|| secs.current().index()),
        playing,
    }
}

/// Only the clicked look comes on: the others that shared a switched-off
/// effect type are switched off by name instead (step 5 of the brief).
fn allow_look(v: &mut View, id: &str, on: bool) {
    let Some(look) = playbook::find(id) else { return };
    let d = &mut v.e.comp.director;
    if !on {
        if !d.off_looks.iter().any(|o| o == id) {
            d.off_looks.push(id.to_string());
        }
        return;
    }
    for m in look.moves().filter(|m| d.off_effects.iter().any(|o| o == m.effect)).collect::<Vec<_>>() {
        for l in playbook::LOOKS.iter().filter(|l| l.uses(m.effect)) {
            if !d.off_looks.iter().any(|o| o == l.id) {
                d.off_looks.push(l.id.to_string());
            }
        }
        d.off_effects.retain(|o| o != m.effect);
    }
    d.off_looks.retain(|o| o != id);
}

fn apply(v: &mut View, a: Action) {
    match a {
        Action::Allow { ids, on } => {
            for id in ids {
                if let Some(id) = id.strip_prefix("look:") {
                    allow_look(v, id, on);
                } else if let Some(id) = id.strip_prefix("fx:") {
                    let l = &mut v.e.comp.director.library_effects;
                    l.retain(|x| x != id);
                    if on {
                        l.push(id.to_string());
                    }
                }
            }
        }
        // As today's look picker does it. Effect files have no such call yet.
        Action::Try(id) => {
            if let Some(l) = id.strip_prefix("look:").and_then(playbook::find) {
                if !v.e.comp.director.on {
                    auto::toggle_auto(v);
                }
                v.e.comp.director_rt.preview = Some(l.id);
            }
        }
        Action::Hold(on) => v.e.comp.director_rt.hold = on,
    }
}

pub fn ui(v: &mut View, ui: &mut egui::Ui) {
    let began = std::time::Instant::now();
    let items = items(v);
    let live = live(v);
    let flash_safe = v.e.comp.director.flash_safe;
    let (beat, audio) = (v.e.comp.beat, v.e.bands);
    let pal = v.e.comp.palettes.current(beat);
    let files: HashMap<String, _> = registry::all().into_iter().map(|e| (e.id.clone(), e)).collect();
    let mut drawn = 0;
    let actions = auto_effects::page(ui, &mut v.s.auto_effects, &items, &live, flash_safe, &mut |p, rect, item| {
        drawn += 1;
        p.rect_filled(rect, 0.0, Color32::BLACK);
        let f = if let Some(l) = item.id.strip_prefix("look:").and_then(playbook::find) {
            auto::look_frame(l, beat, &audio, &pal)
        } else if let Some(e) = item.id.strip_prefix("fx:").and_then(|id| files.get(id)) {
            clips::thumb_effect(e, &BTreeMap::new(), Paint::Slot(1), beat, &audio, &pal)
        } else {
            return;
        };
        clips::paint_thumb(p, rect, &f);
    });
    for a in actions {
        eprintln!("auto-effects: {a:?}");
        apply(v, a);
    }
    if std::env::var_os("FX_TIMING").is_some() {
        eprintln!("auto-effects page: {} items, {drawn} previews, {:.1} ms, frame {:.1} ms", items.len(), began.elapsed().as_secs_f32() * 1000.0, ui.input(|i| i.unstable_dt) * 1000.0);
    }
}
