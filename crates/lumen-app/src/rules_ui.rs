//! The Rules button beside a group's role on the Design page, and the panel it
//! opens: what Auto may do on that group of lights (`lumen_core::GroupRules`).

use crate::theme::section_color;
use crate::theme;
use eframe::egui::{self, Color32, Pos2, RectAlign, RichText, Sense, Vec2};
use lumen_core::roles::RoleMap;
use lumen_core::{DirectorSettings, GroupRules, Section};

const PANEL_W: f32 = 340.0;
const LABEL_W: f32 = 76.0;
/// The panel, its edges included.
const HIGH: f32 = 384.0;

/// The stage it is about.
pub struct Stage<'a> {
    pub groups: &'a [String],
    pub roles: &'a RoleMap,
    pub palettes: &'a [String],
}

/// The button for one group, and its panel while that is open, to the right of `right_of`.
pub fn button(ui: &mut egui::Ui, d: &mut DirectorSettings, s: &Stage, group: &str, right_of: f32) {
    let t = theme::current();
    let mut rules = d.rules(group);
    let n = rules.count();
    ui.push_id(("rules", group), |ui| {
        let (rect, r) = ui.allocate_exact_size(Vec2::new(74.0, 26.0), Sense::click());
        let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&r));
        let words = if n == 0 { "Rules".to_string() } else { format!("Rules · {n}") };
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{words}, {group}")));
        ui.painter().rect_filled(rect, t.radius, if open { t.accent } else if r.hovered() { t.hover } else { t.raised });
        let font = if n == 0 { egui::FontId::proportional(t.text_size - 3.0) } else { theme::bold(t.text_size - 3.0) };
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, &words, font, if open { t.on_accent } else { t.text });
        let r = r.on_hover_text("What Auto may do on this group");
        let bottom = ui.ctx().content_rect().bottom();
        let top = Pos2::new(right_of + 8.0, (rect.top() - 14.0).min(bottom - HIGH - 10.0).max(10.0));
        let frame = egui::Frame::popup(ui.style()).fill(t.panel).stroke(theme::edge()).corner_radius(t.radius + 2).inner_margin(egui::Margin::same(14));
        egui::Popup::from_toggle_button_response(&r).at_position(top).align(RectAlign::BOTTOM_START).align_alternatives(&[]).gap(0.0).width(PANEL_W).frame(frame).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.set_width(PANEL_W);
            let was = rules.clone();
            let copy = panel(ui, s, group, &mut rules);
            if rules != was {
                d.set_rules(group, rules.clone());
            }
            if let Some(to) = copy {
                d.set_rules(&to, rules);
            }
        });
    });
}

fn row<T>(ui: &mut egui::Ui, name: &str, add: impl FnOnce(&mut egui::Ui) -> T) -> T {
    let t = theme::current();
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(LABEL_W, 26.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(LABEL_W);
            ui.label(RichText::new(name).color(t.weak).size(t.text_size - 1.5));
        });
        ui.push_id(name, add).inner
    })
    .inner
}

/// The one other group that goes with this one: with the same role, or the other half of a pair.
fn partner<'a>(s: &Stage<'a>, group: &str) -> Option<&'a String> {
    let role = s.roles.get(group)?;
    let mut with = s.groups.iter().filter(|g| *g != group && s.roles.get(g).is_some_and(|r| r == role || role.mirror() == Some(r)));
    with.next().filter(|_| with.next().is_none())
}

/// What is in the panel. The group to give the same rules to, when that is asked for.
fn panel(ui: &mut egui::Ui, s: &Stage, group: &str, r: &mut GroupRules) -> Option<String> {
    let t = theme::current();
    let small = t.text_size - 2.0;
    ui.spacing_mut().item_spacing.y = 8.0;
    ui.horizontal(|ui| {
        ui.label(RichText::new(group).font(theme::bold(t.text_size + 1.0)));
        ui.label(RichText::new("what Auto may do here").color(t.weak).size(small));
    });
    row(ui, "Plays", |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.checkbox(&mut r.wash, "Washes").on_hover_text("Colour that lies over the whole stage");
            ui.checkbox(&mut r.motion, "Movement").on_hover_text("What runs, turns, waves and chases");
            ui.checkbox(&mut r.accent, "Hits on the drums").on_hover_text("Flashes, bursts and sparkle on the kick, the snare and the hats");
        });
    });
    row(ui, "In", |ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(6.0);
        ui.horizontal_wrapped(|ui| {
            for (sec, on) in Section::ALL.iter().zip(&mut r.parts) {
                let text = RichText::new(sec.name()).font(theme::bold(small)).color(if *on { Color32::BLACK } else { t.weak });
                let b = egui::Button::new(text).fill(if *on { section_color(*sec) } else { t.raised }).min_size(Vec2::new(66.0, 28.0));
                if ui.add(b).on_hover_text(if *on { "It plays in this part. Click to leave it out." } else { "Dark in this part. Click to have it play." }).clicked() {
                    *on = !*on;
                }
            }
        });
    });
    row(ui, "Colours", |ui| {
        const LOOKS: &str = "As the look has it";
        egui::ComboBox::from_id_salt("colours").width(170.0).selected_text(r.palette.as_deref().unwrap_or(LOOKS)).show_ui(ui, |ui| {
            ui.selectable_value(&mut r.palette, None, LOOKS);
            for p in s.palettes {
                ui.selectable_value(&mut r.palette, Some(p.clone()), p);
            }
        });
    });
    row(ui, "Brightest", |ui| {
        ui.spacing_mut().slider_width = 160.0;
        let mut p = (r.brightest * 100.0).round();
        if ui.add(egui::Slider::new(&mut p, 0.0..=100.0).integer().suffix("%")).changed() {
            r.brightest = p / 100.0;
        }
    });
    ui.separator();
    ui.label(RichText::new("With nothing left to do in a part, these lights stay dark. A look you made for this stage plays as you made it.").color(t.weak).size(small - 1.0));
    let mut copy = None;
    ui.horizontal(|ui| {
        if ui.add_enabled(r.count() > 0, egui::Button::new("Do as the others")).on_hover_text("No rules for this group").clicked() {
            *r = GroupRules::default();
        }
        let others: Vec<&String> = s.groups.iter().filter(|g| *g != group).collect();
        if let Some(g) = partner(s, group).or_else(|| others.first().copied().filter(|_| others.len() == 1)) {
            if ui.button(format!("Copy to {g}")).on_hover_text("The same rules for that group").clicked() {
                copy = Some(g.clone());
            }
        } else if !others.is_empty() {
            ui.menu_button("Copy to…", |ui| {
                for g in others {
                    if ui.button(g).clicked() {
                        copy = Some(g.clone());
                        ui.close();
                    }
                }
            });
        }
    });
    copy
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumen_core::StageRole::*;

    /// "Copy to Eye right" is one click where it is plain which group goes with this one.
    #[test]
    fn a_group_has_a_partner_when_one_other_goes_with_it() {
        let groups = ["Head", "Eye left", "Eye right", "Wing left", "Wing right", "Star 1", "Star 2", "Star 3"].map(String::from);
        let mut roles = RoleMap::default();
        for (g, r) in groups.iter().zip([None, Some(Eyes), Some(Eyes), Some(Left), Some(Right), Some(Fill), Some(Fill), Some(Fill)]) {
            roles.set(g, r);
        }
        let s = Stage { groups: &groups, roles: &roles, palettes: &[] };
        let of = |g: &str| partner(&s, g).map(String::as_str);
        assert_eq!([of("Eye left"), of("Eye right"), of("Wing left"), of("Wing right")], [Some("Eye right"), Some("Eye left"), Some("Wing right"), Some("Wing left")]);
        assert_eq!([of("Head"), of("Star 1")], [None, None], "no role, or more than one of them");
    }
}
