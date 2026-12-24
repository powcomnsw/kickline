//! "Auto's effects": one page to choose everything Auto may play.
//!
//! Suggested place: crates/lumen-app/src/auto_effects.rs (egui 0.37).
//! This file only draws the page. It never touches the project: it returns
//! `Action`s, and the caller applies them (see the brief for the mapping).

use std::collections::HashSet;

use eframe::egui::{self,
    Align2, Button, Color32, CornerRadius, FontId, Painter, Rect, RichText, Role, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
};

pub const PARTS: [&str; 5] = ["Groove", "Melodic", "Build-up", "Pause", "Drop"];

const ON: Color32 = Color32::from_rgb(60, 200, 110);
const LIVE: Color32 = Color32::from_rgb(255, 176, 32);
const WARN: Color32 = Color32::from_rgb(255, 120, 90);
const CARD: Vec2 = Vec2::new(168.0, 128.0);

/// One card: a built-in look, or a library / own effect.
#[derive(Clone, Debug)]
pub struct Item {
    /// Must be unique across looks and library effects.
    pub id: String,
    pub title: String,
    /// Library or own effect, rather than a built-in look.
    pub yours: bool,
    /// Same order as `PARTS`.
    pub suits: [bool; 5],
    pub strobes: bool,
    /// Auto may play it.
    pub on: bool,
}

/// What Auto is playing right now.
#[derive(Clone, Debug, Default)]
pub struct Live {
    pub auto_on: bool,
    pub held: bool,
    /// Index into `PARTS`.
    pub part: Option<usize>,
    /// (layer name, item id), e.g. ("Wash", "groove-sweep").
    pub playing: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Allow or disallow these items in Auto.
    Allow { ids: Vec<String>, on: bool },
    /// Play this item on the lights now.
    Try(String),
    Hold(bool),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Show {
    #[default]
    All,
    On,
    Yours,
}

/// UI-only state. Keep it in the app struct; it need not be saved.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub part: Option<usize>,
    pub show: Show,
    pub search: String,
    /// Live effects the user pressed Keep on, so they aren't asked again.
    pub kept: HashSet<String>,
}

/// Can Auto really play it? `on`, and not blocked by Flash-safe.
fn usable(item: &Item, flash_safe: bool) -> bool {
    item.on && !(flash_safe && item.strobes)
}

/// Song parts where Auto has nothing it may play.
pub fn empty_parts(items: &[Item], flash_safe: bool) -> Vec<usize> {
    (0..PARTS.len())
        .filter(|&p| !items.iter().any(|i| i.suits[p] && usable(i, flash_safe)))
        .collect()
}

fn matches(state: &State, item: &Item) -> bool {
    let search = state.search.trim().to_lowercase();
    state.part.is_none_or(|p| item.suits[p])
        && match state.show {
            Show::All => true,
            Show::On => item.on,
            Show::Yours => item.yours,
        }
        && (search.is_empty() || item.title.to_lowercase().contains(&search))
}

/// Draws the page. `preview` paints an item's moving preview into the rect.
pub fn page(
    ui: &mut Ui,
    state: &mut State,
    items: &[Item],
    live: &Live,
    flash_safe: bool,
    preview: &mut dyn FnMut(&Painter, Rect, &Item),
) -> Vec<Action> {
    let mut actions = Vec::new();

    ui.heading("Auto's effects");
    ui.label("Auto only plays what is ON. Click an effect to switch it. Right-click to try it on your lights.");
    ui.add_space(6.0);
    live_bar(ui, state, items, live, &mut actions);
    ui.add_space(6.0);

    let missing = empty_parts(items, flash_safe);
    if !missing.is_empty() {
        let names: Vec<_> = missing.iter().map(|&p| PARTS[p]).collect();
        ui.colored_label(
            WARN,
            format!("Nothing is on for: {}. Switch on at least one effect for each.", names.join(", ")),
        );
        ui.add_space(4.0);
    }

    ui.horizontal_wrapped(|ui| {
        ui.label("Part of the song:");
        ui.selectable_value(&mut state.part, None, "Any");
        for (p, name) in PARTS.iter().enumerate() {
            let n = items.iter().filter(|i| i.suits[p] && usable(i, flash_safe)).count();
            ui.selectable_value(&mut state.part, Some(p), format!("{name} ({n})"));
        }
    });
    let mut bulk = None;
    ui.horizontal_wrapped(|ui| {
        ui.label("Show:");
        ui.selectable_value(&mut state.show, Show::All, "All");
        ui.selectable_value(&mut state.show, Show::On, "Only ON");
        ui.selectable_value(&mut state.show, Show::Yours, "Library and yours");
        ui.add(egui::TextEdit::singleline(&mut state.search).hint_text("Search").desired_width(120.0));
        ui.separator();
        if ui.button("Turn shown on").clicked() {
            bulk = Some(true);
        }
        if ui.button("Turn shown off").clicked() {
            bulk = Some(false);
        }
    });
    ui.add_space(6.0);

    let shown: Vec<&Item> = items.iter().filter(|i| matches(state, i)).collect();
    if let Some(on) = bulk {
        let ids: Vec<_> = shown.iter().filter(|i| i.on != on).map(|i| i.id.clone()).collect();
        if !ids.is_empty() {
            actions.push(Action::Allow { ids, on });
        }
    }

    if shown.is_empty() {
        ui.label("Nothing matches. Clear the search or the filters.");
    }
    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            for item in shown {
                card(ui, item, live, flash_safe, preview, &mut actions);
            }
        });
    });
    actions
}

fn live_bar(ui: &mut Ui, state: &mut State, items: &[Item], live: &Live, actions: &mut Vec<Action>) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new("LIVE NOW").strong().color(LIVE));
            if let Some(name) = live.part.and_then(|p| PARTS.get(p)) {
                ui.label(*name);
            }
            let text = if live.held { "Release hold" } else { "Hold this" };
            if ui.add_enabled(live.auto_on, Button::new(text)).clicked() {
                actions.push(Action::Hold(!live.held));
            }
        });
        if !live.auto_on {
            ui.label("Auto is off. Press A to turn it on.");
        } else if live.playing.is_empty() {
            ui.label("Waiting for music.");
        }
        if !live.auto_on {
            return;
        }
        for (n, (layer, id)) in live.playing.iter().enumerate() {
            let Some(item) = items.iter().find(|i| &i.id == id) else { continue };
            ui.push_id((n, id), |ui| {
                ui.horizontal(|ui| {
                    ui.label(format!("{layer}:"));
                    ui.label(RichText::new(&item.title).strong());
                    if !item.on {
                        ui.label("Off. Auto won't pick it again.");
                        if ui.button("Undo").clicked() {
                            actions.push(Action::Allow { ids: vec![id.clone()], on: true });
                        }
                        return;
                    }
                    if state.kept.contains(id) {
                        ui.colored_label(ON, "Kept");
                    } else if ui.button("Keep").clicked() {
                        state.kept.insert(id.clone());
                    }
                    if ui.button("Remove").clicked() {
                        state.kept.remove(id);
                        actions.push(Action::Allow { ids: vec![id.clone()], on: false });
                    }
                });
            });
        }
    });
}

fn card(
    ui: &mut Ui,
    item: &Item,
    live: &Live,
    flash_safe: bool,
    preview: &mut dyn FnMut(&Painter, Rect, &Item),
    actions: &mut Vec<Action>,
) {
    let (rect, response) = ui.allocate_exact_size(CARD, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, item.on, &item.title));
    if response.clicked() {
        actions.push(Action::Allow { ids: vec![item.id.clone()], on: !item.on });
    }
    if response.secondary_clicked() {
        actions.push(Action::Try(item.id.clone()));
    }
    if !ui.is_rect_visible(rect) {
        return;
    }

    let playing = live.auto_on && live.playing.iter().any(|(_, id)| id == &item.id);
    let blocked = flash_safe && item.strobes;
    let visuals = ui.visuals();
    let edge = if playing {
        Stroke::new(3.0, LIVE)
    } else if response.hovered() || response.has_focus() {
        Stroke::new(2.0, visuals.strong_text_color())
    } else if item.on {
        Stroke::new(2.0, ON)
    } else {
        Stroke::new(1.0, visuals.weak_text_color())
    };
    let painter = ui.painter().with_clip_rect(rect.expand(2.0).intersect(ui.clip_rect()));
    painter.rect(rect, CornerRadius::same(6), visuals.faint_bg_color, edge, StrokeKind::Inside);

    let picture = Rect::from_min_size(rect.min + Vec2::splat(6.0), Vec2::new(CARD.x - 12.0, 62.0));
    preview(&painter.with_clip_rect(picture.intersect(painter.clip_rect())), picture, item);
    if !item.on || blocked {
        painter.rect_filled(picture, CornerRadius::same(3), Color32::from_black_alpha(150));
    }

    let strong = visuals.strong_text_color();
    let weak = visuals.text_color();
    let left = rect.left() + 8.0;
    let title = painter.layout_no_wrap(item.title.clone(), FontId::proportional(14.0), strong);
    painter.galley(egui::pos2(left, picture.bottom() + 5.0), title, strong);

    let (text, colour) = match (item.on, blocked) {
        (true, true) => ("ON, but Flash-safe blocks it", WARN),
        (true, false) => ("ON", ON),
        (false, _) => ("OFF", weak),
    };
    painter.text(egui::pos2(left, rect.bottom() - 24.0), Align2::LEFT_CENTER, text, FontId::proportional(12.0), colour);
    if playing {
        let tag = Rect::from_min_size(picture.right_top() + Vec2::new(-40.0, 4.0), Vec2::new(36.0, 17.0));
        painter.rect_filled(tag, CornerRadius::same(3), LIVE);
        painter.text(tag.center(), Align2::CENTER_CENTER, "LIVE", FontId::proportional(12.0), Color32::BLACK);
    }
    let parts: Vec<_> = PARTS.iter().zip(item.suits).filter(|(_, s)| *s).map(|(n, _)| *n).collect();
    let parts = parts.join(", ");
    painter.text(egui::pos2(left, rect.bottom() - 10.0), Align2::LEFT_CENTER, &parts, FontId::proportional(11.0), weak);

    response.on_hover_text(format!(
        "{}\n{}\nSuits: {}\nClick: on / off. Right-click: try it on your lights.",
        item.title,
        if item.yours { "Library or your own effect" } else { "Built-in look" },
        parts,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, part: usize, on: bool, strobes: bool) -> Item {
        let mut suits = [false; 5];
        suits[part] = true;
        Item { id: id.into(), title: id.into(), yours: false, suits, strobes, on }
    }

    #[test]
    fn off_and_flash_safe_items_leave_a_part_empty() {
        let items = [item("a", 0, true, false), item("b", 1, false, false), item("c", 4, true, true)];
        assert_eq!(empty_parts(&items, false), vec![1, 2, 3]);
        assert_eq!(empty_parts(&items, true), vec![1, 2, 3, 4]);
    }

    #[test]
    fn filters_combine() {
        let state = State { part: Some(0), show: Show::On, search: " A ".into(), ..Default::default() };
        assert!(matches(&state, &item("a", 0, true, false)));
        assert!(!matches(&state, &item("a", 0, false, false)));
        assert!(!matches(&state, &item("a", 1, true, false)));
        assert!(!matches(&state, &item("b", 0, true, false)));
    }
}
