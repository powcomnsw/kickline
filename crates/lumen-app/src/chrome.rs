//! The window's own frame on Windows: minimise, maximise and close in
//! Kickline's top bar, instead of a title bar in Windows' colours above it.
//! The rest of what a title bar does is here too: the window is moved by the
//! top bar, made as large as the screen with a double click on it, and
//! resized by its edges.

use crate::theme;
use eframe::egui::{self, Color32, CursorIcon, Id, Pos2, Rect, ResizeDirection, Sense, Stroke, Vec2, ViewportCommand};

/// Kickline draws the frame itself. (`KICKLINE_FRAME=1`: to try it on another system.)
pub fn own() -> bool {
    static OWN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OWN.get_or_init(|| cfg!(target_os = "windows") || std::env::var_os("KICKLINE_FRAME").is_some())
}

/// As high as the bar, so that they are in line with what is on it.
const BUTTON: Vec2 = Vec2::new(44.0, 52.0);
/// What the three buttons take of the top bar, with a gap before them. (They
/// go to the corner of the window, past the bar's margin.)
pub const BUTTONS_W: f32 = 3.0 * 44.0 - crate::places::PAGE_MARGIN as f32 + 8.0;

fn is(ctx: &egui::Context, what: fn(&egui::ViewportInfo) -> Option<bool>) -> bool {
    ctx.input(|i| what(i.viewport())).unwrap_or(false)
}

/// The top bar as a title bar. Called before anything is on it: whatever
/// comes after is above it, and has its clicks.
pub fn bar(ui: &mut egui::Ui) {
    if !own() {
        return;
    }
    let ctx = ui.ctx().clone();
    let all = ctx.content_rect();
    let maximised = is(&ctx, |v| v.maximized);
    let bar = Rect::from_min_max(all.min, Pos2::new(all.right(), ui.max_rect().top() + 52.0));
    let r = ui.interact(bar, Id::unique("title-bar"), Sense::click_and_drag());
    if r.double_clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximised));
    } else if r.drag_started_by(egui::PointerButton::Primary) {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }
    let t = theme::current();
    let words = ["Close", if maximised { "Restore" } else { "Maximise" }, "Minimise"];
    for (i, name) in words.into_iter().enumerate() {
        let at = Rect::from_min_size(Pos2::new(all.right() - BUTTON.x * (i + 1) as f32, all.top()), BUTTON);
        let r = ui.interact(at, Id::unique(("window-button", i)), Sense::click());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
        // (Drawn over the bar's margin, so not cut off at it.)
        let p = ui.painter().with_clip_rect(all);
        let over = r.hovered();
        if over {
            p.rect_filled(at, 0.0, if i == 0 { t.err } else { t.raised });
        }
        let line = Stroke::new(1.0, if over { if i == 0 { Color32::WHITE } else { t.text } } else { t.weak });
        let c = at.center().round();
        match i {
            0 => {
                p.line_segment([c - Vec2::splat(5.0), c + Vec2::splat(5.0)], line);
                p.line_segment([c + Vec2::new(-5.0, 5.0), c + Vec2::new(5.0, -5.0)], line);
            }
            1 if maximised => {
                p.rect_stroke(Rect::from_min_size(c + Vec2::new(-5.0, -2.0), Vec2::splat(7.0)), 0.0, line, egui::StrokeKind::Middle);
                p.line_segment([c + Vec2::new(-2.0, -5.0), c + Vec2::new(5.0, -5.0)], line);
                p.line_segment([c + Vec2::new(5.0, -5.0), c + Vec2::new(5.0, 2.0)], line);
            }
            1 => {
                p.rect_stroke(Rect::from_center_size(c, Vec2::splat(10.0)), 0.0, line, egui::StrokeKind::Middle);
            }
            _ => {
                p.line_segment([c - Vec2::new(5.0, 0.0), c + Vec2::new(5.0, 0.0)], line);
            }
        }
        if r.clicked() {
            ctx.send_viewport_cmd(match i {
                0 => ViewportCommand::Close,
                1 => ViewportCommand::Maximized(!maximised),
                _ => ViewportCommand::Minimized(true),
            });
        }
    }
}

/// How near the edge the window is taken by it, and how near a corner by that.
const EDGE: f32 = 5.0;
const CORNER: f32 = 12.0;

/// Which edge or corner of `all` this place takes hold of.
fn edge_at(all: Rect, p: Pos2) -> Option<ResizeDirection> {
    use ResizeDirection::*;
    if !all.contains(p) {
        return None;
    }
    let (l, r, t, b) = (p.x - all.left(), all.right() - p.x, p.y - all.top(), all.bottom() - p.y);
    if l.min(r).min(t).min(b) >= EDGE {
        return None;
    }
    Some(match (l < CORNER, r < CORNER, t < CORNER, b < CORNER) {
        (true, _, true, _) => NorthWest,
        (_, true, true, _) => NorthEast,
        (true, _, _, true) => SouthWest,
        (_, true, _, true) => SouthEast,
        _ if l < EDGE => West,
        _ if r < EDGE => East,
        _ if t < EDGE => North,
        _ => South,
    })
}

/// The window's edges, over everything else: called last.
pub fn edges(ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    if !own() || is(&ctx, |v| v.maximized) || is(&ctx, |v| v.fullscreen) {
        return;
    }
    let all = ctx.content_rect();
    let t = theme::current();
    // A line round it: a black window on a black one has no edge to see.
    ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::unique("window-line"))).rect_stroke(all, 0.0, Stroke::new(1.0, t.line), egui::StrokeKind::Inside);
    let Some(way) = ctx.input(|i| i.pointer.hover_pos()).and_then(|p| edge_at(all, p)) else { return };
    use ResizeDirection::*;
    ctx.set_cursor_icon(match way {
        North | South => CursorIcon::ResizeVertical,
        East | West => CursorIcon::ResizeHorizontal,
        NorthWest | SouthEast => CursorIcon::ResizeNwSe,
        NorthEast | SouthWest => CursorIcon::ResizeNeSw,
    });
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(way));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_is_taken_by_its_edges_and_corners_and_nowhere_else() {
        let all = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0));
        let at = |x: f32, y: f32| edge_at(all, Pos2::new(x, y));
        use ResizeDirection::*;
        assert_eq!([at(1.0, 400.0), at(1279.0, 400.0), at(600.0, 1.0), at(600.0, 799.0)], [Some(West), Some(East), Some(North), Some(South)]);
        assert_eq!([at(2.0, 9.0), at(1278.0, 1.0), at(8.0, 798.0), at(1271.0, 798.0)], [Some(NorthWest), Some(NorthEast), Some(SouthWest), Some(SouthEast)]);
        assert_eq!([at(20.0, 20.0), at(9.0, 9.0), at(1300.0, 400.0)], [None; 3], "the logo and the buttons keep their clicks");
    }
}
