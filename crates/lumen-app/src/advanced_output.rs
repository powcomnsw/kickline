//! Advanced Output window: lumiverses on the left, the composition with
//! fixtures drawn on it in the middle, the selected fixture's settings below.

use crate::engine::{ByHand, Engine};
use crate::layout::Layout;
use crate::node_status::{node_status, NodeStatus};
use crate::util::{paint_frame, to_canvas, to_color, to_screen};
use crate::places::{Go, Nav, Page};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use lumen_fixtures::{AdvancedOutput, Fixture, Lumiverse, Protocol};
use lumen_output::SeenNode;

#[derive(Default)]
pub struct State {
    pub selected: Option<usize>,
    pub lumiverse: usize,
    drag: Option<Drag>,
    add_type: usize,
    show_pixels: bool,
    array_open: bool,
    array: Option<ArrayForm>,
    /// Network ports, refreshed every few seconds.
    ports: Vec<lumen_output::NetIface>,
    ports_at: Option<std::time::Instant>,
    /// USB adapters, looked for while one of them is being set up.
    pub plugged: lumen_output::usb::Plugged,
    find_nodes: bool,
    /// How high all that is under the list of lights is.
    under_list: f32,
    /// The light that was last brought into sight in the list.
    in_sight: Option<usize>,
    sweep_count: u16,
    /// "Add a controller" form, when open.
    pub controller: Option<lumen_fixtures::ControllerSetup>,
    controller_error: Option<String>,
    /// Canvas zoom (0 means 1, the whole stage) and pan in screen points.
    zoom: f32,
    pan: Vec2,
}

impl State {
    /// The show is another than it was: what was picked may point past its end.
    pub fn keep_within(&mut self, o: &AdvancedOutput) {
        if self.selected.is_some_and(|i| i >= o.fixtures.len()) {
            self.selected = None;
        }
        if self.lumiverse >= o.lumiverses.len() {
            self.lumiverse = o.lumiverses.len().saturating_sub(1);
        }
    }

    fn zoom(&self) -> f32 {
        if self.zoom > 0.0 { self.zoom } else { 1.0 }
    }
}

/// The smallest and largest zoom on the stage canvas.
const ZOOM_RANGE: (f32, f32) = (0.5, 12.0);
/// Where the buttons for it stop.
const ZOOM_STOPS: [f32; 11] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0];

/// The next stop after `zoom`, which a pinch may have left between two.
fn zoom_stop(zoom: f32, larger: bool) -> Option<f32> {
    match larger {
        true => ZOOM_STOPS.into_iter().find(|z| *z > zoom * 1.005),
        false => ZOOM_STOPS.into_iter().rev().find(|z| *z < zoom * 0.995),
    }
}

/// The stage as drawn at `zoom` and `pan` inside `view` (the whole stage at
/// zoom 1). Everything on the canvas is placed and hit-tested through this.
pub(crate) fn zoomed(view: egui::Rect, zoom: f32, pan: Vec2) -> egui::Rect {
    egui::Rect::from_min_size(view.min + pan, view.size() * zoom)
}

/// Zoom by `factor` keeping the point under `at` still, and keep some of
/// the stage in view.
pub(crate) fn zoom_at(view: egui::Rect, zoom: f32, pan: Vec2, factor: f32, at: egui::Pos2) -> (f32, Vec2) {
    let z1 = (zoom * factor).clamp(ZOOM_RANGE.0, ZOOM_RANGE.1);
    let k = z1 / zoom;
    let rel = at - view.min;
    let pan = rel - (rel - pan) * k;
    (z1, clamp_pan(view, z1, pan))
}

/// The stage can't be pushed out of the view: at most its far edge reaches the
/// view's. One smaller than the view is in the middle of it.
pub(crate) fn clamp_pan(view: egui::Rect, zoom: f32, pan: Vec2) -> Vec2 {
    let extra = view.size() * (zoom - 1.0);
    if zoom <= 1.0 {
        return -extra / 2.0;
    }
    Vec2::new(pan.x.clamp(-extra.x, 0.0), pan.y.clamp(-extra.y, 0.0))
}

struct ArrayForm {
    count: usize,
    columns: bool,
    zigzag: bool,
    own_universe: bool,
    area: [f32; 4],
}

impl Default for ArrayForm {
    fn default() -> Self {
        ArrayForm { count: 8, columns: false, zigzag: true, own_universe: true, area: [0.05, 0.1, 0.95, 0.9] }
    }
}

#[derive(Clone, Copy)]
enum Drag {
    Move(usize),
    Resize(usize),
    Rotate(usize),
}

const HANDLE: f32 = 7.0;

fn handles(fx: &Fixture, aspect: f32, rect: Rect) -> (Pos2, Pos2) {
    let (u, v) = fx.to_canvas(aspect, 0.5, 0.5);
    let resize = to_screen(rect, u, v);
    let top = fx.to_canvas(aspect, 0.0, -0.5);
    let centre = to_screen(rect, fx.x, fx.y);
    let top = to_screen(rect, top.0, top.1);
    let dir = (top - centre).normalized();
    let rotate = top + dir * 18.0;
    (resize, rotate)
}

/// The "Find controllers" list: every node that answered, with one-click setup.
fn nodes_list(o: &mut AdvancedOutput, st: &mut State, nodes: &[SeenNode], watcher: &lumen_output::NodeWatcher, ui: &mut egui::Ui) {
    let t = crate::theme::current();
    egui::Frame::new().fill(t.panel).stroke(crate::theme::edge()).corner_radius(t.radius).inner_margin(8).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Nodes on the network").font(crate::theme::bold(t.text_size)));
            if ui.small_button("Search again").clicked() {
                watcher.poll_now();
            }
        });
        if let Some(e) = watcher.error() {
            ui.colored_label(t.warn, e);
        }
        if nodes.is_empty() {
            ui.weak("Listening for Art-Net nodes… If nothing appears: check the node is powered and cabled, and that this computer has an IP on the node's network (often 2.x.x.x or 192.168.x.x).");
        }
        let target_lv = st.lumiverse;
        let lv_name = o.lumiverses.get(target_lv).map(|l| l.name.clone()).unwrap_or_default();
        for n in nodes {
            ui.separator();
            ui.horizontal(|ui| {
                crate::util::dot(ui, if n.online() { t.ok } else { t.err });
                ui.label(egui::RichText::new(n.name()).font(crate::theme::bold(t.text_size)));
            });
            let unis = if n.node.universes.is_empty() { "no outputs reported".to_string() } else { format!("universe {}", n.node.universes.iter().map(|u| u.to_string()).collect::<Vec<_>>().join(", ")) };
            let port = n.port.as_deref().map(|p| format!(" · via {p}")).unwrap_or_default();
            let ago = if n.online() { String::new() } else { format!(" · last heard {} s ago", n.last_seen.elapsed().as_secs()) };
            ui.weak(format!("{} · {unis}{port}{ago}", n.node.ip));
            ui.horizontal(|ui| {
                let first = n.node.universes.first().copied();
                if ui.small_button(format!("Use for {lv_name}")).on_hover_text("Send straight to this controller, on its first universe and network port").clicked() {
                    if let Some(l) = o.lumiverses.get_mut(target_lv) {
                        l.protocol = Protocol::ArtNet;
                        l.target = n.node.ip.to_string();
                        if let Some(u) = first {
                            l.universe = u;
                        }
                        if n.port.is_some() {
                            l.interface = n.port.clone();
                        }
                    }
                }
                if ui.small_button("Add it as a new one").clicked() {
                    let mut l = Lumiverse::new(n.name(), first.unwrap_or(0));
                    l.target = n.node.ip.to_string();
                    l.interface = n.port.clone();
                    o.lumiverses.push(l);
                    st.lumiverse = o.lumiverses.len() - 1;
                }
            });
        }
    });
}

/// Art-Net's own way of writing a universe: Net : Sub-Net : Universe.
pub fn artnet_address(u: u16) -> String {
    format!("{}:{}:{}", u >> 8, (u >> 4) & 15, u & 15)
}

/// Blackout ends every test, and none starts while it is on: said where they
/// are started, with the way out beside it. True while it is on.
pub fn in_the_dark(hand: &mut ByHand, ui: &mut egui::Ui) -> bool {
    if hand.blackout() {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(crate::theme::current().warn, "Blackout is on, so nothing can be tested.");
            if ui.small_button("Lights back on").clicked() {
                hand.set_blackout(false);
            }
        });
    }
    hand.blackout()
}

/// Where a light's name goes on the canvas: over its first corner, else inside
/// it if it is large enough, under it, at its other end, or beside it: wherever all of it
/// is in `view` and on no other name. One with no room anywhere is left out
/// (the list has it), but for the one picked.
fn place_for_name(view: Rect, taken: &[Rect], corners: &[Pos2], size: Vec2, picked: bool) -> Option<Pos2> {
    let first = *corners.first()?;
    let low = corners.iter().fold(first.y, |y, p| y.max(p.y));
    let far = corners.iter().fold(first.x, |x, p| x.max(p.x));
    let above = first + Vec2::new(2.0, -size.y - 1.0);
    let inside = (far - first.x > size.x + 4.0 && low - first.y > size.y + 2.0).then_some(first + Vec2::new(3.0, 2.0));
    let others = [Pos2::new(first.x + 2.0, low + 2.0), Pos2::new(far - size.x, above.y), Pos2::new(far - size.x, low + 2.0), Pos2::new(far + 4.0, first.y), Pos2::new(first.x - size.x - 4.0, first.y)];
    let free = |at: &Pos2| {
        let name = Rect::from_min_size(*at, size);
        view.contains_rect(name) && taken.iter().all(|t| !t.intersects(name))
    };
    [above].into_iter().chain(inside).chain(others).find(free).or(picked.then_some(above))
}

/// "Test the wiring": light each universe in turn, no fixtures needed. (Of a
/// DDP controller 170 LEDs at a time, and of a USB adapter all it has.)
fn sweep_panel(o: &AdvancedOutput, lv: usize, hand: &mut ByHand, count: &mut u16, ui: &mut egui::Ui) {
    let t = crate::theme::current();
    let Some(l) = o.lumiverses.get(lv) else { return };
    if *count == 0 {
        *count = 4;
    }
    let (name, count_now) = match l.protocol {
        Protocol::Ddp => ("Test the wiring", (*count).max(o.universes_used(lv).last().map_or(0, |u| u + 1))),
        Protocol::Usb => ("Test the wiring", 1),
        _ => ("Test the wiring", *count),
    };
    let mine = hand.sweep().is_some_and(|s| s.lumiverse == lv);
    ui.add_space(4.0);
    if !mine {
        let dark = in_the_dark(hand, ui);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!dark, egui::Button::new(name))
                .on_hover_text("Check the cable, controller and lights before adding fixtures: a short chase runs across one universe at a time, moving on every 1.5 s. Whatever flickers is listening to that universe. Everything else on this controller is dark while it runs.")
                .clicked()
            {
                hand.start_sweep(crate::engine::Sweep::new(lv, count_now));
            }
            if l.protocol.has_universes() {
                ui.label("first");
                ui.add(egui::DragValue::new(count).range(1..=64));
                ui.label("universes");
            }
        });
        return;
    }
    let mut stop = false;
    let sw = hand.sweep_mut().expect("mine");
    let cur = sw.current();
    let u = l.first() + cur;
    let what = o.universe_name(lv, u);
    let (now, help) = match l.protocol {
        Protocol::Ddp => (format!("{what} are on now ({} of {})", cur + 1, sw.count), "Whatever lights up is on those LEDs. Nothing at all? Check the IP, the network port and that the controller takes DDP."),
        Protocol::Usb => ("All 512 channels are on now".into(), "Whatever lights up is listening. Nothing at all? Check the adapter, the DMX cable and that the lights are set to DMX."),
        _ => (
            format!("Universe {u} is on now ({} of {})", cur + 1, sw.count),
            "Whatever lights up is listening to this universe. Nothing at all? Check the IP, network port and that the controller is in Art-Net/sACN mode. Lights up one step late or early? The controller counts universes from 1: change Universe above.",
        ),
    };
    egui::Frame::new().fill(t.raised).corner_radius(t.radius).inner_margin(8).show(ui, |ui| {
        ui.label(egui::RichText::new(now).font(crate::theme::bold(t.text_size + 1.0)));
        if l.protocol.has_universes() {
            ui.weak(format!("Art-Net {} · sACN {}", artnet_address(u), u + 1));
        }
        ui.weak(help);
        ui.label(egui::RichText::new(if sw.all {
            "All channels are held on: moving heads and smart fixtures may move, strobe or react to control channels. Use the chase for those."
        } else {
            "A short chase runs across it: pixels show a running dot (and which way the data goes); moving heads may twitch."
        }).color(t.warn));
        ui.horizontal(|ui| {
            if sw.count > 1 {
                if ui.button("‹").clicked() {
                    sw.hold = Some((cur + sw.count - 1) % sw.count);
                }
                if ui.button("›").clicked() {
                    sw.hold = Some((cur + 1) % sw.count);
                }
            }
            if sw.count == 1 {
                // (There is nothing to move on to.)
            } else if sw.hold.is_some() {
                if ui.button("Auto").on_hover_text("Move on by itself every 1.5 s").clicked() {
                    sw.hold = None;
                    sw.started = std::time::Instant::now() - std::time::Duration::from_secs_f32(crate::engine::Sweep::STEP * cur as f32);
                }
            } else if ui.button("Hold").on_hover_text("Stay on this universe").clicked() {
                sw.hold = Some(cur);
            }
            ui.selectable_value(&mut sw.all, false, "Chase").on_hover_text("Safe for any fixture: no channel is held on");
            ui.selectable_value(&mut sw.all, true, "All channels").on_hover_text("Every channel at half: easiest to see on pixels and pars, but avoid with moving heads");
        });
        if ui.add(egui::Button::new(egui::RichText::new("Stop sweep").color(t.on_accent)).fill(t.accent)).clicked() {
            stop = true;
        }
    });
    if stop {
        hand.stop_sweep();
    }
}

#[allow(clippy::too_many_arguments)]
fn lumiverse_panel(
    o: &mut AdvancedOutput,
    st: &mut State,
    routes: &[lumen_output::RouteState],
    ears: &lumen_output::hear::Ears,
    nodes: &[SeenNode],
    watcher: &lumen_output::NodeWatcher,
    hand: &mut ByHand,
    ui: &mut egui::Ui,
    list: bool,
    settings: bool,
) {
    if st.ports_at.is_none_or(|t| t.elapsed().as_secs() >= 3) {
        st.ports = lumen_output::interfaces();
        st.ports_at = Some(std::time::Instant::now());
    }
    let t = crate::theme::current();
    let statuses: Vec<NodeStatus> = (0..o.lumiverses.len()).map(|i| node_status(o, i, nodes)).collect();
    let outer = ui;
    let page_top = outer.min_rect().top();
    let mut first = crate::theme::card_frame().begin(outer);
    if list {
    let ui = &mut first.content_ui;
    ui.set_width(ui.available_width());
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Light controllers").font(crate::theme::bold(t.text_size + 1.0))).on_hover_text("One output each: where the data goes (a controller's IP, a USB adapter), how (Art-Net, sACN, DDP or USB) and from which universe. Most rigs need one per controller.");
        if ui.add(egui::Button::new("Find controllers").selected(st.find_nodes)).on_hover_text("Lists the Art-Net controllers that answer on your network").clicked() {
            st.find_nodes = !st.find_nodes;
            watcher.poll_now();
        }
    });
    if st.find_nodes {
        nodes_list(o, st, nodes, watcher, ui);
        ui.add_space(4.0);
    }
    let mut remove = None;
    for (i, l) in o.lumiverses.iter().enumerate() {
        ui.horizontal(|ui| {
            let ns = &statuses[i];
            if *ns != NodeStatus::NotArtNet {
                crate::util::dot(ui, ns.color(&t)).on_hover_text(ns.describe());
            }
            let used = o.fixtures.iter().filter(|f| f.lumiverse == i).count();
            let text = crate::lumiverse_ui::in_the_list(l);
            if ui
                .selectable_label(st.lumiverse == i, text)
                .on_hover_text(format!("{used} fixture(s)"))
                .clicked()
            {
                st.lumiverse = i;
            }
            if o.lumiverses.len() > 1 && ui.small_button("×").clicked() {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        o.remove_lumiverse(i);
        st.lumiverse = st.lumiverse.min(o.lumiverses.len() - 1);
    }
    let (mut plain, mut pixel) = (false, false);
    ui.horizontal(|ui| {
        plain = ui.button("+ Controller").clicked();
        pixel = ui.button("+ Pixel…").on_hover_text("Pick your pixel controller and how many LEDs are on each output: Kickline sets up the universes and addresses to match").clicked();
    });
    if plain {
        let next = o
            .lumiverses
            .iter()
            .map(|l| l.universe + 1)
            .max()
            .unwrap_or(0);
        o.lumiverses.push(Lumiverse::new(
            &format!("Controller {}", o.lumiverses.len() + 1),
            next,
        ));
        st.lumiverse = o.lumiverses.len() - 1;
    }
    if pixel {
        // (These are the ones that go by universes.)
        let fits = |i: &usize| o.lumiverses.get(*i).is_some_and(|l| l.protocol.has_universes());
        let lv = Some(st.lumiverse).filter(fits).or_else(|| (0..o.lumiverses.len()).find(fits)).unwrap_or_else(|| {
            o.lumiverses.push(Lumiverse::new(&format!("Controller {}", o.lumiverses.len() + 1), 0));
            o.lumiverses.len() - 1
        });
        st.controller = Some(lumen_fixtures::ControllerSetup::new(0, lv));
        st.controller_error = None;
        st.selected = None;
    }
    }
    if list {
        first.end(outer);
        outer.add_space(8.0);
    }
    let ui = outer;
    if let Some(l) = o.lumiverses.get(st.lumiverse).filter(|_| settings) {
        let lv = st.lumiverse;
        let around = crate::lumiverse_ui::Around {
            ports: &st.ports,
            node: &statuses[lv],
            route: routes.get(lv),
            adapters: if l.protocol == Protocol::Usb { st.plugged.list() } else { None },
            heard: l.merge.then(|| crate::engine::heard_on(ears, o, lv)),
            on: hand.sending(),
        };
        crate::widgets::even_columns(ui, 2, 20.0, |cols| {
            crate::lumiverse_ui::settings(o, lv, &around, &mut cols[0]);
            sweep_panel(o, lv, hand, &mut st.sweep_count, &mut cols[1]);
            cols[1].add_space(8.0);
            cols[1].weak("Click a light on the stage or in the list to edit it.");
        });
    }
    if !list {
        return;
    }
    let outer = ui;
    let mut second = crate::theme::card_frame().begin(outer);
    let ui = &mut second.content_ui;
    ui.set_width(ui.available_width());
    ui.label(egui::RichText::new("Your lights").font(crate::theme::bold(t.text_size + 1.0)));
    let conflicts = o.conflicts();
    let past: Vec<usize> = (0..o.lumiverses.len()).flat_map(|lv| o.past_the_adapter(lv)).collect();
    // It takes the room there is, but for what is under it. (Counted from the
    // top of the panel, which can be scrolled.)
    let room = ui.clip_rect().height() - (ui.cursor().top() - page_top) - st.under_list.max(76.0) - 46.0;
    let picked = st.selected.filter(|_| st.selected != st.in_sight);
    st.in_sight = st.selected;
    let shown = egui::ScrollArea::vertical()
        .id_salt("fxlist")
        .max_height((room + 26.0).max(220.0))
        .show(ui, |ui| {
            for i in 0..o.fixtures.len() {
                let fx = &o.fixtures[i];
                let bad = conflicts.iter().any(|&(a, b)| a == i || b == i);
                let mut text = egui::RichText::new(format!("{}   {}", fx.name, o.range_label(fx)));
                if bad {
                    text = text.color(crate::theme::current().err);
                } else if past.contains(&i) {
                    text = text.color(crate::theme::current().warn);
                }
                let row = ui.selectable_label(st.selected == Some(i), text);
                if row.clicked() {
                    st.selected = Some(i);
                    st.lumiverse = fx.lumiverse;
                }
                if picked == Some(i) {
                    row.scroll_to_me(None);
                }
            }
        });
    if !conflicts.is_empty() {
        ui.colored_label(
            crate::theme::current().err,
            format!("{} overlapping address range(s)", conflicts.len()),
        );
    }
    ui.horizontal(|ui| {
        st.add_type = st.add_type.min(o.types.len().saturating_sub(1));
        let name = o
            .types
            .get(st.add_type)
            .map(|t| t.name.as_str())
            .unwrap_or("no types");
        egui::ComboBox::from_id_salt("addtype")
            .width(140.0)
            .selected_text(name)
            .show_ui(ui, |ui| {
                for (i, t) in o.types.iter().enumerate() {
                    ui.selectable_value(&mut st.add_type, i, &t.name);
                }
            });
        if ui
            .add_enabled(
                !o.types.is_empty() && !o.lumiverses.is_empty(),
                egui::Button::new("+ Add"),
            )
            .clicked()
        {
            let t = &o.types[st.add_type];
            let strip = t.rows <= 1 && t.columns > 1;
            let fx = Fixture {
                name: format!("{} {}", t.name, o.fixtures.len() + 1),
                type_id: st.add_type,
                lumiverse: st.lumiverse,
                address: o.next_free_slot(st.lumiverse).1,
                x: 0.5,
                y: 0.5,
                w: if strip { 0.6 } else { 0.15 },
                h: if strip { 0.04 } else { 0.2 },
                rotation: 0.0,
                snake: t.rows > 1,
                reverse: false,
                universe_offset: o.next_free_slot(st.lumiverse).0,
                path_order: 0,
                path_reverse: false,
                head: Default::default(),
                white: Default::default(),
                groups: Vec::new(),
            };
            o.fixtures.push(fx);
            st.selected = Some(o.fixtures.len() - 1);
        }
    });
    ui.horizontal(|ui| {
        let has = st.selected.is_some_and(|i| i < o.fixtures.len());
        if ui
            .add_enabled(has, egui::Button::new("Duplicate"))
            .clicked()
        {
            let mut f = o.fixtures[st.selected.unwrap()].clone();
            f.name.push_str(" copy");
            f.y = (f.y + 0.05).min(1.0);
            (f.universe_offset, f.address) = o.next_free_slot(f.lumiverse);
            o.fixtures.push(f);
            st.selected = Some(o.fixtures.len() - 1);
        }
        if ui.add_enabled(has, egui::Button::new("Delete")).clicked() {
            o.fixtures.remove(st.selected.unwrap());
            st.selected = None;
        }
        ui.toggle_value(&mut st.array_open, "Add array…").on_hover_text("Lay out many strips at once");
    });
    if st.array_open {
        array_form(o, st, ui);
    }
    st.under_list = ui.min_rect().bottom() - shown.inner_rect.bottom();
    second.end(outer);
}

/// Lay out N strips/bars at once, wired and addressed for you.
fn array_form(o: &mut AdvancedOutput, st: &mut State, ui: &mut egui::Ui) {
    let t = crate::theme::current();
    if o.types.is_empty() || o.lumiverses.is_empty() {
        ui.weak("Add a fixture type and a controller first.");
        return;
    }
    let universes = o.lumiverses[st.lumiverse.min(o.lumiverses.len() - 1)].protocol.has_universes();
    let f = st.array.get_or_insert_with(Default::default);
    egui::Frame::new().fill(t.raised).corner_radius(t.radius).inner_margin(8).show(ui, |ui| {
        ui.strong("Array");
        egui::Grid::new("arr").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
            ui.label("Type");
            ui.label(&o.types[st.add_type.min(o.types.len() - 1)].name);
            ui.end_row();
            ui.label("How many");
            ui.add(egui::DragValue::new(&mut f.count).range(1..=256));
            ui.end_row();
            ui.label("Layout");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut f.columns, false, "Rows");
                ui.selectable_value(&mut f.columns, true, "Columns");
            });
            ui.end_row();
            ui.label("Area");
            ui.horizontal(|ui| {
                for (i, l) in ["x", "y", "to x", "to y"].iter().enumerate() {
                    ui.add(egui::DragValue::new(&mut f.area[i]).range(0.0..=1.0).speed(0.005).max_decimals(2).prefix(format!("{l} ")));
                }
            });
            ui.end_row();
            ui.label("Wiring");
            ui.checkbox(&mut f.zigzag, "Zig-zag (every other one reversed)");
            ui.end_row();
            if universes {
                ui.label("Addressing");
                ui.vertical(|ui| {
                    ui.radio_value(&mut f.own_universe, true, "Each on its own universe");
                    ui.radio_value(&mut f.own_universe, false, "Continue on from the last one");
                });
                ui.end_row();
            }
        });
        let spec = lumen_fixtures::ArraySpec {
            name: o.types[st.add_type.min(o.types.len() - 1)].name.clone(),
            type_id: st.add_type.min(o.types.len() - 1),
            lumiverse: st.lumiverse.min(o.lumiverses.len() - 1),
            count: f.count,
            direction: if f.columns { lumen_fixtures::ArrayDirection::Columns } else { lumen_fixtures::ArrayDirection::Rows },
            area: (f.area[0].min(f.area[2]), f.area[1].min(f.area[3]), f.area[0].max(f.area[2]), f.area[1].max(f.area[3])),
            zigzag: f.zigzag,
            addressing: if f.own_universe {
                lumen_fixtures::Addressing::UniversePerFixture
            } else {
                lumen_fixtures::Addressing::Continue
            },
            thickness: 0.035,
        };
        // Preview by trying it on a copy.
        let mut trial = o.clone();
        let r = trial.add_array(&spec);
        let pixels: usize = trial.fixtures[r.clone()].iter().filter_map(|x| trial.types.get(x.type_id)).map(|t| t.pixel_count()).sum();
        let unis = match trial.universes_of(r.clone()) {
            Some((a, b)) if universes => if a == b { format!("universe {a}") } else { format!("universes {a}–{b}") },
            Some(_) => format!("the first at {}", trial.range_label(&trial.fixtures[r.start])),
            None => String::new(),
        };
        ui.label(format!("{} fixtures, {} pixels, {} on {}", f.count, pixels, unis, o.lumiverses[spec.lumiverse].name));
        let past = trial.past_the_adapter(spec.lumiverse).into_iter().filter(|i| r.contains(i)).count();
        if past > 0 {
            ui.colored_label(t.warn, format!("{past} of them past channel 512, where a USB adapter ends"));
        }
        // Tell the user about universes we stepped over.
        let taken = o.universes_taken_by_others(spec.lumiverse);
        if let Some((a, b)) = trial.universes_of(r.clone()) {
            let mut skipped: Vec<u16> = (a..=b).filter(|u| taken.contains(u)).collect();
            skipped.dedup();
            if !skipped.is_empty() {
                let list = skipped.iter().map(|u| format!("U{u}")).collect::<Vec<_>>().join(", ");
                ui.label(egui::RichText::new(format!("Skips {list}: another controller already gets that.")).color(crate::theme::current().weak));
            }
        }
        ui.horizontal(|ui| {
            if ui.button("Create").clicked() {
                let r = o.add_array(&spec);
                st.selected = Some(r.start);
                st.array_open = false;
            }
            if ui.button("Cancel").clicked() {
                st.array_open = false;
            }
        });
    });
}

/// The selected fixture's channels as they're being sent right now.
fn live_channels(o: &AdvancedOutput, dmx: &std::collections::BTreeMap<(usize, u16), [u8; lumen_fixtures::UNIVERSE_SIZE]>, out_on: bool, idx: usize, ui: &mut egui::Ui) {
    let t = crate::theme::current();
    let fx = &o.fixtures[idx];
    let map = o.channel_map(fx);
    if map.is_empty() {
        return;
    }
    egui::CollapsingHeader::new(egui::RichText::new(format!("Live channels ({})", map.len())).font(crate::theme::bold(t.text_size)))
        .id_salt("live_ch")
        .default_open(true)
        .show(ui, |ui| {
            if !out_on {
                ui.weak("DMX is off: a preview.");
            }
            const SHOW: usize = 48;
            let bar = (ui.available_width() - 200.0).clamp(12.0, 110.0);
            egui::ScrollArea::vertical().max_height(ui.available_height().max(120.0)).id_salt("live_ch_scroll").show(ui, |ui| {
                egui::Grid::new("live_ch_grid").num_columns(4).min_col_width(8.0).spacing([8.0, 2.0]).striped(true).show(ui, |ui| {
                    for ch in map.iter().take(SHOW) {
                        let v = dmx.get(&(fx.lumiverse, ch.universe)).map(|u| u[ch.address as usize - 1]).unwrap_or(0);
                        ui.monospace(o.channel_name(fx.lumiverse, ch.universe, ch.address));
                        ui.label(&ch.label);
                        let (r, _) = ui.allocate_exact_size(egui::vec2(bar, 10.0), Sense::hover());
                        ui.painter().rect_filled(r, 2.0, t.raised);
                        let col = match ch.func {
                            lumen_fixtures::ChannelFn::Red => Color32::from_rgb(230, 60, 60),
                            lumen_fixtures::ChannelFn::Green => Color32::from_rgb(60, 200, 90),
                            lumen_fixtures::ChannelFn::Blue => Color32::from_rgb(70, 120, 240),
                            lumen_fixtures::ChannelFn::White => Color32::from_gray(230),
                            lumen_fixtures::ChannelFn::Amber => Color32::from_rgb(255, 170, 40),
                            lumen_fixtures::ChannelFn::Fixed(_) => t.weak,
                            _ => t.accent,
                        };
                        ui.painter().rect_filled(egui::Rect::from_min_size(r.min, egui::vec2(r.width() * v as f32 / 255.0, r.height())), 2.0, col);
                        ui.monospace(format!("{v:>3}"));
                        ui.end_row();
                    }
                });
                if map.len() > SHOW {
                    ui.weak(format!("…and {} more channels. The DMX Monitor shows every universe in full.", map.len() - SHOW));
                }
            });
        });
}

/// "Test this light": solo one fixture and walk through colours and wiring.
pub fn test_row(hand: &mut ByHand, dark: bool, fixture: usize, ui: &mut egui::Ui) {
    let t = crate::theme::current();
    let Some(x) = hand.test().filter(|x| x.fixture == fixture) else {
        if ui
            .add_enabled(!dark, egui::Button::new("Test this light"))
            .on_hover_text("Lights only this fixture: red, green, blue, white, then a dot running from its first pixel. Everything else goes dark until you stop.")
            .clicked()
        {
            hand.test_light(fixture);
        }
        return;
    };
    egui::Frame::new().fill(t.raised).corner_radius(t.radius).inner_margin(8).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui.add(egui::Button::new(egui::RichText::new("Stop test").color(t.on_accent)).fill(t.accent)).clicked() {
                hand.stop_test();
            }
            ui.label(egui::RichText::new(format!("The light should be {}", x.step().expect())).font(crate::theme::bold(t.text_size)));
        });
        ui.weak(x.step().wrong());
    });
}

/// The selected fixture in the inspector: test and live values first, the
/// rest in folding sections. Returns true when "Edit type" was clicked.
fn fixture_inspector(
    o: &mut AdvancedOutput,
    idx: usize,
    hand: &mut ByHand,
    dmx: &std::collections::BTreeMap<(usize, u16), [u8; lumen_fixtures::UNIVERSE_SIZE]>,
    ui: &mut egui::Ui,
) -> bool {
    let dark = in_the_dark(hand, ui);
    let t = crate::theme::current();
    let mut edit = false;
    let range = o.range_label(&o.fixtures[idx]);
    let type_name = o.types.get(o.fixtures[idx].type_id).map(|t| t.name.clone()).unwrap_or_default();
    let all_groups = o.group_names();
    ui.horizontal(|ui| {
        let wide = ui.painter().layout_no_wrap(o.fixtures[idx].name.clone(), crate::theme::bold(t.text_size + 4.0), t.text).size().x;
        ui.add(egui::TextEdit::singleline(&mut o.fixtures[idx].name).font(crate::theme::bold(t.text_size + 4.0)).frame(egui::Frame::NONE).desired_width(wide + 12.0));
        // (The two buttons at the right keep their room.)
        let room = (ui.available_width() - 230.0).max(20.0);
        ui.allocate_ui(Vec2::new(room, 20.0), |ui| ui.add(egui::Label::new(egui::RichText::new(format!("{type_name} · {range}")).weak()).truncate()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Edit type").on_hover_text("Open this fixture's type in the Fixture library").clicked() {
                edit = true;
            }
            if hand.test().is_none_or(|x| x.fixture != idx) {
                test_row(hand, dark, idx, ui);
            }
        });
    });
    if hand.test().is_some_and(|x| x.fixture == idx) {
        test_row(hand, dark, idx, ui);
    }
    ui.add_space(4.0);
    // (From the top of what is scrolled: else scrolling down made it longer, and so on for ever.)
    let high = (ui.clip_rect().height() - (ui.cursor().top() - ui.min_rect().top()) - 4.0).max(120.0);
    // (In a small window two: the first has what else there is under the address.)
    let across = if ui.available_width() < 640.0 { 2 } else { 3 };
    crate::widgets::even_columns(ui, across, 20.0, |cols| {
        for c in cols.iter_mut() {
            c.set_max_height(high);
        }
        live_channels(o, dmx, hand.sending(), idx, &mut cols[1]);
        let ui = &mut cols[0];
        let (base, protocol) = o.lumiverses.get(o.fixtures[idx].lumiverse).map_or((0, Protocol::ArtNet), |l| (l.first(), l.protocol));
        let past = o.past_the_adapter(o.fixtures[idx].lumiverse).contains(&idx);
        let (had_led, mut first_led) = (o.first_led(&o.fixtures[idx]), o.first_led(&o.fixtures[idx]));
        let has_white = o.types.get(o.fixtures[idx].type_id).is_some_and(|t| {
            t.pixel.contains(&lumen_fixtures::ChannelFn::White) || t.slots.as_ref().is_some_and(|s| s.iter().any(|x| x.func == lumen_fixtures::ChannelFn::White))
        });
        let types: Vec<String> = o.types.iter().map(|t| t.name.clone()).collect();
        let lvs: Vec<String> = o.lumiverses.iter().map(|l| if l.protocol.has_universes() { format!("{} (U{})", l.name, l.universe) } else { format!("{} ({})", l.name, l.protocol.name()) }).collect();
        let fx = &mut o.fixtures[idx];
        egui::CollapsingHeader::new(egui::RichText::new("Address").font(crate::theme::bold(t.text_size)))
            .id_salt("insp_addr")
            .default_open(true)
            .show(ui, |ui| {
                egui::Grid::new("insp_addr_g").num_columns(2).spacing([10.0, 5.0]).show(ui, |ui| {
                    ui.label("Output").on_hover_text("Which output (controller) this light is connected to.");
                    egui::ComboBox::from_id_salt("fxlv").selected_text(lvs.get(fx.lumiverse).cloned().unwrap_or_default()).show_ui(ui, |ui| {
                        for (i, l) in lvs.iter().enumerate() {
                            ui.selectable_value(&mut fx.lumiverse, i, l);
                        }
                    });
                    ui.end_row();
                    if protocol == Protocol::Ddp {
                        ui.label("First LED").on_hover_text("Where on the controller this strip or panel starts, counted from 1. The LEDs of the one before it end just before that.");
                        ui.add(egui::DragValue::new(&mut first_led).range(1..=1_000_000));
                        ui.end_row();
                    } else {
                        if protocol.has_universes() {
                            ui.label("Universe").on_hover_text("A universe is 512 channels: about 170 RGB pixels, or one controller output. Kickline counts from 0; if your controller counts from 1, add one.");
                            let mut abs = base + fx.universe_offset;
                            if ui.add(egui::DragValue::new(&mut abs).range(base..=32767)).changed() {
                                fx.universe_offset = abs.saturating_sub(base);
                            }
                            ui.end_row();
                        }
                        ui.label("Address").on_hover_text("The DMX start channel (1–512) within the universe: the first channel this light listens to.");
                        if ui.add(egui::DragValue::new(&mut fx.address).range(1..=512)).changed() && protocol == Protocol::Usb {
                            fx.universe_offset = 0; // An adapter has only the one.
                        }
                        ui.end_row();
                    }
                    ui.label("Type");
                    egui::ComboBox::from_id_salt("fxtype").width((ui.available_width() - 4.0).clamp(60.0, 200.0)).truncate().selected_text(types.get(fx.type_id).cloned().unwrap_or_default()).show_ui(ui, |ui| {
                        for (i, t) in types.iter().enumerate() {
                            ui.selectable_value(&mut fx.type_id, i, t);
                        }
                    });
                    ui.end_row();
                });
                if past {
                    ui.colored_label(t.warn, "Past channel 512, where a USB adapter ends: it gets nothing there. Give it an address that is free.");
                }
            });
        let ui = if across == 3 { &mut cols[2] } else { &mut cols[0] };
        egui::CollapsingHeader::new(egui::RichText::new("Position & size").font(crate::theme::bold(t.text_size)))
            .id_salt("insp_pos")
            .show(ui, |ui| {
                egui::Grid::new("insp_pos_g").num_columns(4).spacing([8.0, 5.0]).show(ui, |ui| {
                    ui.label("X");
                    ui.add(egui::DragValue::new(&mut fx.x).speed(0.002).range(-0.5..=1.5).max_decimals(3));
                    ui.label("Y");
                    ui.add(egui::DragValue::new(&mut fx.y).speed(0.002).range(-0.5..=1.5).max_decimals(3));
                    ui.end_row();
                    ui.label("W");
                    ui.add(egui::DragValue::new(&mut fx.w).speed(0.002).range(0.005..=2.0).max_decimals(3));
                    ui.label("H");
                    ui.add(egui::DragValue::new(&mut fx.h).speed(0.002).range(0.005..=2.0).max_decimals(3));
                    ui.end_row();
                    ui.label("Rotation");
                    ui.add(egui::DragValue::new(&mut fx.rotation).speed(0.5).suffix("°"));
                    ui.end_row();
                });
            });
        egui::CollapsingHeader::new(egui::RichText::new("Wiring & colour").font(crate::theme::bold(t.text_size)))
            .id_salt("insp_wire")
            .show(ui, |ui| {
                ui.checkbox(&mut fx.snake, "Snake").on_hover_text("For panels wired back and forth: every other row runs the opposite way.");
                ui.checkbox(&mut fx.reverse, "Reverse").on_hover_text("The data enters at the other end. Tick it if effects run the wrong way along the strip.");
                if has_white {
                    ui.horizontal(|ui| {
                        ui.label("White").on_hover_text("For RGBW lights: how white and pale colours are made.");
                        egui::ComboBox::from_id_salt("fxwhite").selected_text(fx.white.name()).show_ui(ui, |ui| {
                            for m in lumen_fixtures::WhiteMode::ALL {
                                ui.selectable_value(&mut fx.white, m, m.name());
                            }
                        });
                    });
                }
            });
        egui::CollapsingHeader::new(egui::RichText::new(format!("Groups ({})", fx.groups.len())).font(crate::theme::bold(t.text_size)))
            .id_salt("insp_groups")
            .default_open(true)
            .show(ui, |ui| {
                if all_groups.is_empty() {
                    ui.weak("No groups yet. Make them under Design.");
                }
                ui.horizontal_wrapped(|ui| {
                    for g in &all_groups {
                        let mut on = fx.groups.contains(g);
                        if ui.toggle_value(&mut on, g).changed() {
                            if on {
                                fx.groups.push(g.clone());
                            } else {
                                fx.groups.retain(|x| x != g);
                            }
                        }
                    }
                });
            });
        if first_led != had_led {
            o.set_first_led(idx, first_led);
        }
    });
    edit
}

/// Pick a controller, say how many LEDs are on each output, and Kickline
/// adds one strip per output, addressed the way the controller counts.
fn controller_form(o: &mut AdvancedOutput, st: &mut State, ui: &mut egui::Ui) {
    use lumen_fixtures::{ControllerSetup, CONTROLLERS};
    let t = crate::theme::current();
    let Some(cs) = st.controller.as_mut() else { return };
    let mut close = false;
    // (The buttons at the top: under the form they were out of sight.)
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Add a controller").font(crate::theme::bold(t.text_size + 4.0)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Cancel").clicked() {
                close = true;
            }
            let any = cs.leds.iter().any(|&n| n > 0);
            if ui.add_enabled(any, egui::Button::new(egui::RichText::new("Add strips").color(t.on_accent)).fill(t.accent)).on_hover_text("Each output becomes one strip in a group named after the controller. Move and shape them on the stage afterwards.").clicked() {
                match o.add_controller(cs) {
                    Ok(r) => {
                        st.selected = Some(r.start);
                        st.lumiverse = cs.lumiverse;
                        close = true;
                    }
                    Err(e) => st.controller_error = Some(e),
                }
            }
        });
    });
    if let Some(e) = &st.controller_error {
        ui.colored_label(t.err, e);
    }
    ui.add_space(4.0);
    let across = if ui.available_width() < 640.0 { 2 } else { 3 };
    crate::widgets::even_columns(ui, across, 20.0, |cols| {
        let ui = &mut cols[0];
        let mut pick = None;
        egui::Grid::new("ctrl_g").num_columns(2).spacing([10.0, 7.0]).show(ui, |ui| {
            ui.label("Controller");
            egui::ComboBox::from_id_salt("ctrl_kind").selected_text(cs.controller().name).show_ui(ui, |ui| {
                for (i, c) in CONTROLLERS.iter().enumerate() {
                    if ui.selectable_label(cs.controller == i, c.name).clicked() {
                        pick = Some(i);
                    }
                }
            });
            ui.end_row();
            ui.label("Name");
            ui.text_edit_singleline(&mut cs.name);
            ui.end_row();
            ui.label("Sends on");
            egui::ComboBox::from_id_salt("ctrl_lv").selected_text(o.lumiverses.get(cs.lumiverse).map(|l| l.name.clone()).unwrap_or_default()).show_ui(ui, |ui| {
                for (i, l) in o.lumiverses.iter().enumerate().filter(|(_, l)| l.protocol.has_universes()) {
                    ui.selectable_value(&mut cs.lumiverse, i, &l.name);
                }
            });
            ui.end_row();
            if let Some(l) = o.lumiverses.get_mut(cs.lumiverse) {
                ui.label("Start universe").on_hover_text("The universe the controller's output 1 listens on (its \"start universe\").");
                ui.add(egui::DragValue::new(&mut l.universe).range(0..=32767));
                ui.end_row();
            }
            ui.label("LEDs");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut cs.rgbw, false, "RGB");
                ui.selectable_value(&mut cs.rgbw, true, "RGBW");
            });
            ui.end_row();
        });
        if let Some(i) = pick {
            let (name, lv) = (cs.name.clone(), cs.lumiverse);
            let old = cs.leds.clone();
            *cs = ControllerSetup::new(i, lv);
            for (k, n) in old.into_iter().enumerate().take(cs.leds.len()) {
                cs.leds[k] = n;
            }
            if !CONTROLLERS.iter().any(|c| c.name.starts_with(name.as_str())) {
                cs.name = name;
            }
        }
        ui.label(egui::RichText::new(cs.controller().note).color(t.weak).size(t.text_size - 2.0));
        let ui = &mut cols[1];
        ui.label(egui::RichText::new("LEDs on each output").font(crate::theme::bold(t.text_size)));
        egui::Grid::new("ctrl_leds").num_columns(4).spacing([10.0, 5.0]).show(ui, |ui| {
            for k in 0..cs.leds.len() {
                ui.label(format!("Out {}", k + 1));
                ui.add(egui::DragValue::new(&mut cs.leds[k]).range(0..=8192).speed(1.0));
                if k % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        ui.add_space(4.0);
        let suggested = cs.suggested_universes();
        if cs.universes_per_output < suggested {
            cs.universes_per_output = suggested;
        }
        let max_u = cs.max_universes().max(1);
        ui.horizontal(|ui| {
            ui.label("Universes per output");
            ui.add(egui::DragValue::new(&mut cs.universes_per_output).range(1..=max_u));
            if cs.universes_per_output != suggested && ui.small_button(format!("Fewest ({suggested})")).clicked() {
                cs.universes_per_output = suggested;
            }
        })
        .response
        .on_hover_text("Set the same number on the controller. Output 2 starts right after output 1's universes, and so on.");
        let ui = &mut cols[across - 1];
        if across == 2 {
            ui.add_space(8.0);
        }
        let plan = o.controller_plan(cs);
        egui::Grid::new("ctrl_plan").num_columns(3).striped(true).spacing([12.0, 4.0]).show(ui, |ui| {
            ui.label(egui::RichText::new("Output").color(t.weak));
            ui.label(egui::RichText::new("Universes").color(t.weak));
            ui.label(egui::RichText::new("").color(t.weak));
            ui.end_row();
            for r in plan.iter().filter(|r| r.leds > 0) {
                ui.label(format!("Out {} · {} LEDs", r.output, r.leds));
                ui.label(if r.universes.0 == r.universes.1 { format!("{}", r.universes.0) } else { format!("{} – {}", r.universes.0, r.universes.1) });
                if r.fits {
                    ui.colored_label(t.ok, "fits");
                } else {
                    ui.colored_label(t.err, "too long");
                }
                ui.end_row();
            }
        });
        if plan.iter().all(|r| r.leds == 0) {
            ui.weak("Enter the LED count for each output you use.");
        }
    });
    if close {
        st.controller = None;
    }
}

/// What a light shows, as it was sent. (None: a fixture put here just now has not been sent anything yet.)
/// The canvas alone hasn't the strip effects, nor the layers aimed at a group.
fn pixel_shown(lights: &[Vec<[u8; 3]>], fixture: usize, pixel: usize) -> Option<Color32> {
    lights.get(fixture)?.get(pixel).map(|c| Color32::from_rgb(c[0], c[1], c[2]))
}

pub fn ui(e: &mut Engine, st: &mut State, fe: &mut crate::fixture_editor::State, nodes: &lumen_output::NodeWatcher, layout: &mut Layout, nav: &mut Nav, ui: &mut egui::Ui) {
    crate::theme::tinted_picks(ui);
    let (output, frame, lights, routes, dmx) = (&mut e.output, &e.frame, &e.lights, &e.routes, &e.dmx);
    let ears = &e.ears;
    let hand = &mut e.hand;
    let watcher = nodes.clone();
    let nodes = watcher.nodes();
    let mut edit_type = None;
    let aspect = output.aspect;
    let r = egui::Panel::left("ao_left")
        .frame(crate::theme::ground())
        .show_separator_line(false)
        .default_size(layout.width("ao_left", 262.0))
        .resizable(true)
        .show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| lumiverse_panel(output, st, routes, ears, &nodes, &watcher, hand, ui, true, false));
        });
    layout.seen("ao_left", r.response.rect.width());

    // Inspector: the selected fixture, or the selected output's settings.
    egui::Panel::bottom("ao_under").frame(crate::theme::ground()).show_separator_line(false).default_size(268.0).min_size(160.0).resizable(true).show(ui, |ui| {
        crate::theme::card_frame().show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            egui::ScrollArea::vertical().id_salt("ao_insp").auto_shrink([false, false]).show(ui, |ui| match st.selected.filter(|&i| i < output.fixtures.len()) {
                _ if st.controller.is_some() => controller_form(output, st, ui),
                Some(i) => {
                    if fixture_inspector(output, i, hand, dmx, ui) {
                        edit_type = Some(output.fixtures[i].type_id);
                    }
                    if ui.small_button("Show this output's settings").clicked() {
                        st.lumiverse = output.fixtures[i].lumiverse;
                        st.selected = None;
                    }
                }
                None => {
                    let t = crate::theme::current();
                    if let Some(l) = output.lumiverses.get(st.lumiverse) {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(&l.name).font(crate::theme::bold(t.text_size + 4.0)));
                            ui.weak(crate::lumiverse_ui::under_its_name(l));
                        });
                    }
                    lumiverse_panel(output, st, routes, ears, &nodes, &watcher, hand, ui, false, true);
                }
            });
        });
    });

    egui::CentralPanel::default().frame(crate::theme::ground()).show(ui, |ui| crate::theme::card_frame().show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        let mut zoom_by = None;
        let mut fit = false;
        // (Before the words: when those were wider than the room, the stage was
        // drawn as wide as them, and its right side went under the panel there.)
        let room = ui.available_width();
        ui.horizontal(|ui| {
            ui.checkbox(&mut st.show_pixels, "Show pixel colours").on_hover_text("What each light gets right now: strip effects, groups, the light test and blackout included");
            ui.separator();
            let (out, larger) = (zoom_stop(st.zoom(), false), zoom_stop(st.zoom(), true));
            if ui.add_enabled(out.is_some(), egui::Button::new("−")).on_hover_text(format!("Zoom out (pinch, or {} and scroll)", crate::util::CMD)).clicked() {
                zoom_by = out.map(|z| z / st.zoom());
            }
            ui.label(format!("{:.0}%", st.zoom() * 100.0));
            if ui.add_enabled(larger.is_some(), egui::Button::new("+")).on_hover_text(format!("Zoom in (pinch, or {} and scroll)", crate::util::CMD)).clicked() {
                zoom_by = larger.map(|z| z / st.zoom());
            }
            if ui.add_enabled(st.zoom() != 1.0, egui::Button::new("Fit")).on_hover_text("The whole stage, as large as it fits").clicked() {
                fit = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // (In a small window it is cut short, not laid over the buttons.)
                let how = if st.zoom() <= 1.0 { "Drag to move · corner to resize · round handle to turn" } else { "Scroll, or drag with space held, to move around" };
                ui.add(egui::Label::new(egui::RichText::new(how).weak()).truncate()).on_hover_text(how);
            });
        });
        let avail = ui.available_size() - Vec2::new(0.0, 4.0);
        let w = room.min(avail.y.max(100.0) * aspect);
        ui.add_space(2.0);
        let (resp, painter) = ui.vertical_centered(|ui| ui.allocate_painter(Vec2::new(w, w / aspect), Sense::click_and_drag())).inner;
        let view = resp.rect;
        let painter = painter.with_clip_rect(view);
        // Zoom and pan.
        if fit {
            st.zoom = 1.0;
            st.pan = Vec2::ZERO;
        }
        if let Some(f) = zoom_by {
            (st.zoom, st.pan) = zoom_at(view, st.zoom(), st.pan, f, view.center());
        }
        if resp.hovered() {
            let (pinch, scroll, at, space, middle) = ui.input(|i| {
                (i.zoom_delta(), i.smooth_scroll_delta, i.pointer.hover_pos(), i.key_down(egui::Key::Space), i.pointer.middle_down())
            });
            if (pinch - 1.0).abs() > 1e-4 {
                (st.zoom, st.pan) = zoom_at(view, st.zoom(), st.pan, pinch, at.unwrap_or(view.center()));
            } else if st.zoom() > 1.0 && scroll != Vec2::ZERO {
                st.pan = clamp_pan(view, st.zoom(), st.pan + scroll);
            }
            if st.zoom() > 1.0 && (space || middle) {
                let d = ui.input(|i| i.pointer.delta());
                st.pan = clamp_pan(view, st.zoom(), st.pan + d);
            }
        }
        let panning = st.zoom() > 1.0 && ui.input(|i| i.key_down(egui::Key::Space) || i.pointer.middle_down());
        let rect = zoomed(view, st.zoom(), st.pan);
        // (Around a stage that is smaller than its room: darker than the page, and not the stage.)
        painter.rect_filled(view, 0.0, crate::theme::current().bg);
        paint_frame(&painter, rect, frame);
        painter.rect_filled(
            rect,
            0.0,
            Color32::from_black_alpha(if st.show_pixels { 160 } else { 60 }),
        );

        // --- interaction
        if let Some(pos) = resp.interact_pointer_pos().filter(|_| !panning) {
            if resp.drag_started() || resp.clicked() {
                // Hit-test where the button went down, not where the drag was
                // recognised: thin strips are easy to slip off otherwise.
                let pos = ui.input(|i| i.pointer.press_origin()).unwrap_or(pos);
                let (u, v) = to_canvas(rect, pos);
                st.drag = None;
                if let Some(i) = st.selected.filter(|&i| i < output.fixtures.len()) {
                    let (rs, rot) = handles(&output.fixtures[i], aspect, rect);
                    if rs.distance(pos) < HANDLE * 1.6 {
                        st.drag = Some(Drag::Resize(i));
                    } else if rot.distance(pos) < HANDLE * 1.6 {
                        st.drag = Some(Drag::Rotate(i));
                    }
                }
                if st.drag.is_none() {
                    let hit = (0..output.fixtures.len())
                        .rev()
                        .find(|&i| output.fixtures[i].contains(aspect, u, v));
                    st.selected = hit;
                    if let Some(i) = hit {
                        st.lumiverse = output.fixtures[i].lumiverse;
                        st.drag = Some(Drag::Move(i));
                    }
                }
            }
            if resp.dragged() {
                let (u, v) = to_canvas(rect, pos);
                match st.drag {
                    Some(Drag::Move(i)) => {
                        let d = resp.drag_delta();
                        let fx = &mut output.fixtures[i];
                        fx.x += d.x / rect.width();
                        fx.y += d.y / rect.height();
                    }
                    Some(Drag::Resize(i)) => {
                        let fx = &mut output.fixtures[i];
                        let a = fx.rotation.to_radians();
                        let (dx, dy) = ((u - fx.x) * aspect, v - fx.y);
                        let (rx, ry) = (dx * a.cos() + dy * a.sin(), -dx * a.sin() + dy * a.cos());
                        fx.w = (2.0 * rx.abs() / aspect).max(0.005);
                        fx.h = (2.0 * ry.abs()).max(0.005);
                    }
                    Some(Drag::Rotate(i)) => {
                        let fx = &mut output.fixtures[i];
                        let (dx, dy) = ((u - fx.x) * aspect, v - fx.y);
                        let mut deg = dx.atan2(-dy).to_degrees();
                        if ui.input(|i| i.modifiers.shift) {
                            deg = (deg / 15.0).round() * 15.0;
                        }
                        fx.rotation = deg;
                    }
                    None => {}
                }
            }
        }
        if resp.drag_stopped() {
            st.drag = None;
        }

        // --- drawing
        let conflicts = output.conflicts();
        // (No name lies on another, nor on a light as small as a moving head.)
        let mut names: Vec<Rect> = output
            .fixtures
            .iter()
            .map(|fx| Rect::from_points(&fx.corners(aspect).map(|(u, v)| to_screen(rect, u, v))))
            .filter(|b| b.width().max(b.height()) < 30.0)
            .collect();
        let mut written = Vec::new();
        for (i, fx) in output.fixtures.iter().enumerate() {
            let Some(t) = output.types.get(fx.type_id) else {
                continue;
            };
            let sel = st.selected == Some(i);
            let bad = conflicts.iter().any(|&(a, b)| a == i || b == i);
            let pts: Vec<Pos2> = fx
                .corners(aspect)
                .iter()
                .map(|&(u, v)| to_screen(rect, u, v))
                .collect();
            let col = if bad {
                crate::theme::current().err
            } else if sel {
                crate::theme::current().accent
            } else {
                Color32::from_white_alpha(170)
            };
            painter.add(egui::Shape::convex_polygon(
                pts.clone(),
                Color32::from_black_alpha(40),
                Stroke::NONE,
            ));
            painter.add(egui::Shape::closed_line(
                pts.clone(),
                Stroke::new(if sel { 2.0 } else { 1.0 }, col),
            ));
            let positions = fx.pixel_positions(aspect, t);
            let cell = (rect.width() * fx.w / t.columns.max(1) as f32)
                .min(rect.height() * fx.h / t.rows.max(1) as f32);
            let r = (cell * 0.35).clamp(1.2, 6.0);
            for (k, (lx, ly)) in fx.pixel_local(t).into_iter().enumerate() {
                let p = to_screen(rect, positions[k].0, positions[k].1);
                if st.show_pixels {
                    let c = pixel_shown(lights, i, k).unwrap_or_else(|| to_color(fx.sample_cell(aspect, t, frame, lx, ly)));
                    painter.circle_filled(p, r, c);
                } else {
                    painter.circle_stroke(p, r, Stroke::new(1.0, col.gamma_multiply(0.8)));
                }
            }
            // first pixel marker shows wiring start
            if let Some(&(u, v)) = positions.first() {
                painter.circle_filled(
                    to_screen(rect, u, v),
                    (r * 0.6).max(1.5),
                    crate::theme::current().accent,
                );
            }
            let name = painter.layout_no_wrap(fx.name.clone(), egui::FontId::proportional(11.0), col);
            if let Some(at) = place_for_name(view, &names, &pts, name.size(), sel) {
                let place = Rect::from_min_size(at, name.size());
                names.push(place);
                written.push((place, name, col));
            }
            if sel {
                let (rs, rot) = handles(fx, aspect, rect);
                painter.rect_filled(
                    Rect::from_center_size(rs, Vec2::splat(HANDLE * 1.6)),
                    2.0,
                    col,
                );
                let top = fx.to_canvas(aspect, 0.0, -0.5);
                painter.line_segment([to_screen(rect, top.0, top.1), rot], Stroke::new(1.0, col));
                painter.circle_filled(rot, HANDLE, col);
            }
        }
        // (Over all the lights, on something dark: a name among pixels couldn't be read.)
        for (place, name, col) in written {
            painter.rect_filled(place.expand2(Vec2::new(2.0, 0.0)), 2.0, Color32::from_black_alpha(190));
            painter.galley(place.min, name, col);
        }

    }));
    if let Some(t) = edit_type {
        nav.go(Go::To(Page::Library));
        fe.selected = t;
        fe.browsing = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::{Kickline, Table};

    /// The rows of the list that can be seen, each with its light's address.
    fn rows(k: &mut Kickline) -> Vec<String> {
        k.words().into_iter().map(|w| w.0).filter(|w| w.contains("   U")).collect()
    }

    /// From the audit: 6 of the face's 19 lights in the list, and an empty third
    /// of the page under it. "More than seven complete rows fit at 1280 × 800.
    /// Add, duplicate and conflict warnings remain accessible."
    #[test]
    fn the_list_of_lights_takes_the_room_there_is() {
        for (size, at_least) in [(Vec2::new(1060.0, 660.0), 8), (Vec2::new(1280.0, 800.0), 12), (Vec2::new(1920.0, 1080.0), 19)] {
            let mut k = Kickline::with_the_face();
            k.glass.size = size;
            k.click("Setup");
            let n = rows(&mut k).len();
            assert!(n >= at_least, "{size:?}: {n} rows");
            let under = ["+ Add", "Duplicate", "Delete", "Add array…"];
            for word in under {
                assert!(k.sees(word), "{size:?}: no {word}");
            }
            // Two on the same channels: said under the list, which makes room for it.
            let address = k.engine().output.fixtures[0].address;
            k.engine().output.fixtures[1].address = address;
            for word in under.into_iter().chain(["overlapping"]) {
                assert!(k.sees(word), "{size:?}, with a conflict: no {word}");
            }
            // A form under it: the list is as high as it was at least, and the page scrolls.
            k.click("Add array…");
            assert!(rows(&mut k).len() >= 6, "{size:?}, with the form open");
            k.scroll_down("Light controllers", "Create");
        }
    }

    /// "Selecting Mouth 4 reveals its row and address."
    #[test]
    fn the_light_picked_on_the_stage_comes_into_sight_in_the_list() {
        let mut k = Kickline::with_the_face();
        k.click("Setup");
        let row = |k: &mut Kickline, name: &str| rows(k).into_iter().find(|r| r.starts_with(&format!("{name}   ")));
        let of = |k: &Kickline, name: &str| k.engine().output.fixtures.iter().position(|f| f.name == name);
        assert_eq!(row(&mut k, "Mouth 4"), None, "it is further down");
        for name in ["Mouth 4", "Head 1", "Nose"] {
            k.app.ao.selected = of(&k, name); // (As a click on the stage does.)
            for _ in 0..60 {
                k.look(Vec::new()); // (It glides there.)
            }
            assert!(row(&mut k, name).is_some(), "{name}");
        }
        // Once it was shown the list is anyone's to scroll: it doesn't pull back.
        for _ in 0..40 {
            let first = rows(&mut k)[0].clone();
            if first.starts_with("Head 1 ") {
                for _ in 0..60 {
                    k.look(Vec::new());
                }
                assert!(rows(&mut k)[0].starts_with("Head 1 "), "and stays there");
                return;
            }
            let at = k.place(&first).center();
            let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: Vec2::new(0.0, 60.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Default::default() };
            k.look(vec![egui::Event::PointerMoved(at), wheel]);
        }
        panic!("still at {:?}, with Nose picked", rows(&mut k)[0]);
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer_still_and_the_stage_in_view() {
        let view = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), Vec2::new(800.0, 450.0));
        let at = egui::pos2(700.0, 200.0);
        let before = to_canvas(zoomed(view, 1.0, Vec2::ZERO), at);
        let (z, pan) = zoom_at(view, 1.0, Vec2::ZERO, 2.0, at);
        assert_eq!(z, 2.0);
        let after = to_canvas(zoomed(view, z, pan), at);
        assert!((before.0 - after.0).abs() < 1e-5 && (before.1 - after.1).abs() < 1e-5, "{before:?} {after:?}");
        // The whole stage fills the view; smaller, it stops at half, in the middle.
        assert_eq!(zoom_at(view, z, pan, 0.5, at), (1.0, Vec2::ZERO));
        let (z, pan) = zoom_at(view, z, pan, 0.1, at);
        assert_eq!((z, zoomed(view, z, pan).center(), zoomed(view, z, pan).size()), (0.5, view.center(), view.size() / 2.0));
        // Panning can't push the stage out of view.
        assert_eq!(clamp_pan(view, 2.0, Vec2::new(-5000.0, 300.0)), Vec2::new(-800.0, 0.0));
    }

    /// "Why can't I zoom to less than 100 %?" The handle that turns a light is
    /// above it: of his heads, at the top of the stage, it was out of the view.
    #[test]
    fn zoomed_out_a_light_at_the_edge_can_be_turned() {
        let view = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), Vec2::new(600.0, 337.0));
        let mut k = Kickline::with_the_face();
        let mut head = k.engine().output.fixtures[0].clone();
        (head.x, head.y, head.w, head.h, head.rotation) = (0.2, 0.03, 0.02, 0.035, 0.0);
        let turn = |z: f32| handles(&head, 600.0 / 337.0, zoomed(view, z, clamp_pan(view, z, Vec2::ZERO))).1;
        assert!(!view.contains(turn(1.0)) && view.contains(turn(0.75)));

        // "What's the logic behind the increments?" Round numbers, both ways, and Fit from both sides.
        k.glass.size = Vec2::new(1280.0, 800.0);
        k.click("Setup");
        let mut seen = Vec::new();
        for button in ["+", "+", "Fit", "−", "−", "−", "Fit"] {
            k.click(button);
            seen.push((k.app.ao.zoom() * 100.0).round() as i32);
        }
        assert_eq!(seen, [125, 150, 100, 75, 50, 50, 100]);
        // After a pinch, to the next round one; and nowhere past the ends.
        assert_eq!((zoom_stop(1.1, true), zoom_stop(1.1, false)), (Some(1.25), Some(1.0)));
        assert_eq!((zoom_stop(12.0, true), zoom_stop(0.5, false)), (None, None));
    }

    use lumen_output::ArtNode;
    use std::time::{Duration, Instant};

    /// A strip effect isn't on the canvas, and with one playing alone every
    /// pixel on this page was black while the real ones ran.
    #[test]
    fn a_strip_effect_shows_in_the_pixel_colours() {
        use lumen_core::{Clip, Composition, Generator, Layer, Paint, StripClip};
        let mut e = crate::engine::Engine::new(Composition::new(64, 36, 1), lumen_fixtures::AdvancedOutput::demo());
        let mut l = Layer::new("Strips", 1);
        l.clips[0] = Some(Clip::new("Fill", Generator::Strip(StripClip::new(lumen_core::strip::StripEffect::Fill { color: Paint::WHITE, beats: 4.0 }))));
        l.active = Some(0);
        e.comp.layers = vec![l];
        let mut lit = 0;
        for _ in 0..88 {
            e.step(1.0 / 44.0, false, Instant::now());
            let o = &e.output;
            for (i, fx) in o.fixtures.iter().enumerate() {
                let n = o.types[fx.type_id].pixel_count();
                assert!(pixel_shown(&e.lights, i, n - 1).is_some() && pixel_shown(&e.lights, i, n).is_none(), "one for each of its pixels");
                lit += (0..n).filter(|&k| pixel_shown(&e.lights, i, k) != Some(Color32::BLACK)).count();
            }
            assert!(e.frame.pixels.iter().all(|p| p.r + p.g + p.b == 0.0), "nothing on the canvas");
        }
        assert!(lit > 100, "{lit}");
        assert!(pixel_shown(&e.lights, 99, 0).is_none());
    }

    fn seen(ip: [u8; 4], unis: &[u16], ago: u64) -> SeenNode {
        SeenNode {
            node: ArtNode { ip: ip.into(), short_name: "Pix".into(), long_name: "PixLite".into(), universes: unis.to_vec(), mac: None },
            port: Some("en5".into()),
            last_seen: Instant::now() - Duration::from_secs(ago),
        }
    }

    #[test]
    fn node_status_rules() {
        let mut o = AdvancedOutput::demo();
        let lv = 0;
        o.lumiverses[lv].target = "2.0.0.50".into();
        let used = o.universes_used(lv);
        // Nobody answered yet.
        assert_eq!(node_status(&o, lv, &[]), NodeStatus::Waiting);
        // Right node, right universes.
        assert_eq!(node_status(&o, lv, &[seen([2, 0, 0, 50], &used, 0)]), NodeStatus::Online("PixLite".into()));
        // Node counts from 1: everything shifted.
        let shifted: Vec<u16> = used.iter().map(|u| u + 1).collect();
        assert!(matches!(node_status(&o, lv, &[seen([2, 0, 0, 50], &shifted, 0)]), NodeStatus::Missing { .. }));
        // Went quiet.
        assert!(matches!(node_status(&o, lv, &[seen([2, 0, 0, 50], &used, 30)]), NodeStatus::Lost { secs: 30, .. }));
        // Broadcast: matched by universe, not IP.
        o.lumiverses[lv].target = "255.255.255.255".into();
        assert_eq!(node_status(&o, lv, &[seen([2, 0, 0, 77], &used, 0)]), NodeStatus::Online("PixLite".into()));
        assert_eq!(node_status(&o, lv, &[seen([2, 0, 0, 77], &[99], 0)]), NodeStatus::Waiting);
        // sACN: not applicable.
        o.lumiverses[lv].protocol = Protocol::Sacn;
        assert_eq!(node_status(&o, lv, &[]), NodeStatus::NotArtNet);
    }

    /// From the review: "light names printed over each other on the Output
    /// canvas". On the Dragon stage "Head" lay under "Eye left".
    #[test]
    fn no_two_names_lie_on_each_other() {
        let size = Vec2::new(44.0, 13.0);
        let corners = |x: f32, y: f32| [Pos2::new(x, y), Pos2::new(x + 60.0, y), Pos2::new(x + 60.0, y + 40.0), Pos2::new(x, y + 40.0)];
        let mut taken: Vec<Rect> = Vec::new();
        for k in 0..12 {
            let at = place_for_name(Rect::EVERYTHING, &taken, &corners(100.0 + k as f32 * 3.0, 100.0 + k as f32), size, false);
            taken.extend(at.map(|at| Rect::from_min_size(at, size)));
        }
        assert!(taken.len() > 2, "more than the first finds a place: {}", taken.len());
        for (i, a) in taken.iter().enumerate() {
            assert!(taken[..i].iter().all(|b| !a.intersects(*b)));
        }
        assert!(place_for_name(Rect::EVERYTHING, &taken, &corners(103.0, 101.0), size, true).is_some(), "the one picked always has its name");
    }

    /// He saw it on the Dragon stage: the four heads hang at the top of it, and
    /// their names were cut off by its edge.
    #[test]
    fn a_light_at_the_edge_of_the_stage_has_its_whole_name() {
        for size in [None, Some(Vec2::new(1280.0, 800.0)), Some(Vec2::new(1590.0, 912.0))] {
            let mut k = Kickline::with_the_face();
            k.glass.size = size.unwrap_or(k.glass.size);
            {
                let mut e = k.engine();
                e.output.fixtures.truncate(4);
                // (As small as a head, in the corners.)
                for (f, (name, x, y)) in e.output.fixtures.iter_mut().zip([("Top left", 0.01, 0.02), ("Top right", 0.99, 0.02), ("Low left", 0.01, 0.98), ("Low right", 0.99, 0.98)]) {
                    (f.name, f.x, f.y, f.w, f.h, f.rotation) = (name.into(), x, y, 0.02, 0.035, 0.0);
                }
            }
            k.click("Setup");
            let words = k.words();
            for name in ["Top left", "Top right", "Low left", "Low right"] {
                assert!(words.iter().any(|(w, _)| w == name), "{size:?}: no {name}");
            }
        }
    }

    /// And in a smaller window the wing's name lay on the head beside it, which
    /// had none of its own then.
    #[test]
    fn a_small_light_beside_a_large_one_keeps_its_name_and_is_not_covered() {
        let mut k = Kickline::with_the_face();
        k.glass.size = Vec2::new(1280.0, 800.0);
        {
            let mut e = k.engine();
            e.output.fixtures.truncate(2);
            for (f, (name, x, y, w, h)) in e.output.fixtures.iter_mut().zip([("The wing", 0.8, 0.5, 0.2, 0.86), ("The head", 0.75, 0.03, 0.02, 0.035)]) {
                (f.name, f.x, f.y, f.w, f.h, f.rotation) = (name.into(), x, y, w, h, 0.0);
            }
        }
        k.click("Setup");
        let words = k.words();
        let at = |name: &str| words.iter().find(|(w, _)| w == name).unwrap_or_else(|| panic!("no {name}")).1;
        let (wing, head) = (at("The wing"), at("The head"));
        assert!(!wing.intersects(head));
        // (The head is above the wing: a name over the wing's corner would be on it.)
        assert!(wing.top() > head.top(), "{wing:?} {head:?}");
    }

    /// The form for a pixel controller was as long as the page was high. Under
    /// the stage there is less room, and "Add strips" was at its end.
    #[test]
    fn a_pixel_controller_is_added_without_scrolling() {
        for size in [None, Some(Vec2::new(1280.0, 800.0))] {
            let mut k = Kickline::with_the_face();
            k.glass.size = size.unwrap_or(k.glass.size);
            k.click("Setup");
            let lights = k.engine().output.fixtures.len();
            k.click("+ Pixel…");
            for word in ["Controller", "Name", "Start universe", "LEDs on each output", "Out 1", "Out 4", "Add strips", "Cancel"] {
                assert!(k.sees(word), "{size:?}: no {word}");
            }
            k.app.ao.controller.as_mut().unwrap().leds[0] = 100;
            // (In the smallest window the universes are a little further down.)
            assert!(size.is_none() || k.sees("Out 1 · 100 LEDs"));
            k.click("Add strips");
            assert_eq!(k.engine().output.fixtures.len(), lights + 1);
            assert!(!k.sees("Add a controller"));
        }
    }

    /// From the review: Setup's pages looked like an older tool; and testing a
    /// light made the panel at the right so wide that it covered the stage. The
    /// stage goes across now, and what a light is set to is under it.
    #[test]
    fn the_stage_has_the_width_and_nothing_goes_past_the_page() {
        for show in [crate::example_stages::dragon_show(), crate::example_stages::face_show()] {
            for size in [None, Some(Vec2::new(1280.0, 800.0)), Some(Vec2::new(1920.0, 1080.0))] {
                let mut k = Kickline::with(show.clone());
                k.glass.size = size.unwrap_or(k.glass.size);
                k.click("Setup");
                let first = k.engine().output.fixtures[0].name.clone();
                let whole = k.glass.rect();
                let named: Vec<String> = k.engine().output.fixtures.iter().map(|f| f.name.clone()).collect();
                let check = |k: &mut Kickline, what: &str| {
                    // (Names on the stage have a test of their own.)
                    let words: Vec<_> = k.words().into_iter().filter(|w| !named.contains(&w.0) && !w.0.trim().is_empty() && !w.0.contains("can't save") && !w.0.contains("back to what they were")).collect();
                    for (i, a) in words.iter().enumerate() {
                        for b in &words[..i] {
                            assert!(!a.1.shrink(3.0).intersect(b.1.shrink(3.0)).is_positive(), "{what}, {size:?}: \"{}\" on \"{}\"", a.0, b.0);
                        }
                    }
                    for (word, at) in k.words() {
                        assert!(whole.expand(1.0).contains_rect(at), "{what}, {size:?}: \"{word}\" at {at:?}");
                    }
                };
                check(&mut k, "nothing picked");
                assert!(k.sees("Protocol") && k.sees("Test the wiring"));
                for other in [Protocol::Sacn, Protocol::Ddp, Protocol::Usb] {
                    let was = k.engine().output.lumiverses[0].clone();
                    {
                        let mut e = k.engine();
                        let l = &mut e.output.lumiverses[0];
                        (l.protocol, l.merge) = (other, true);
                    }
                    check(&mut k, other.name());
                    assert!(k.sees("Protocol"));
                    k.engine().output.lumiverses[0] = was;
                }
                k.app.ao.selected = Some(0);
                check(&mut k, "a light picked");
                let words: Vec<String> = k.words().into_iter().map(|w| w.0).collect();
                assert!(k.sees("Address") && k.sees("Live channels") && k.sees(&first), "{size:?}: {words:?}");
                // (Its name on the stage and the list stay where they are.)
                let still = |k: &mut Kickline| k.place("Show pixel colours");
                let before = still(&mut k);
                k.click("Test this light");
                assert!(k.engine().hand.test().is_some());
                assert!(k.sees("The light should be"));
                check(&mut k, "testing it");
                assert_eq!(still(&mut k), before);
                k.click("Stop test");
                assert!(k.engine().hand.test().is_none());
            }
        }
    }
}
