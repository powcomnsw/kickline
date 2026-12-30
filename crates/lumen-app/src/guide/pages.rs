//! The guide's pages. What is pressed on them changes the guide and nothing
//! else; what the show is to do about it goes back to `super::ui`.

use super::plan::{nothing_of_ones_own, Planned};
use super::{App, Do, Goal, Guide, Kind, Lights, Step, To, Way};
use crate::engine::TestStep;
use crate::advanced_output;
use crate::node_status::NodeStatus;
use crate::{fixture_editor, lumiverse_ui, theme, util};
use eframe::egui::{self, vec2, RichText};
use lumen_fixtures::{Protocol, COLOR_ORDERS};

pub(super) const WIDE: f32 = 560.0;

pub(super) fn page(g: &mut Guide, app: &mut App, ui: &mut egui::Ui) -> Option<Do> {
    match g.step {
        Step::Welcome => welcome(g, app, ui),
        Step::Controller => controller(g, app, ui),
        Step::Lights => lights(g, app, ui),
        Step::Test => test(g, app, ui),
        Step::Done => done(g, app, ui),
    }
}

fn heading(ui: &mut egui::Ui, step: usize, title: &str) {
    let t = theme::current();
    if step > 0 {
        ui.label(RichText::new(format!("Step {step} of 4")).color(t.weak));
    }
    ui.label(RichText::new(title).font(theme::bold(t.text_size + 7.0)));
    ui.add_space(6.0);
}

fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).font(theme::bold(theme::current().text_size))
}

/// The button to go for has the accent's colour, and there is one at a time.
fn button(text: &str, to_go_for: bool) -> egui::Button<'static> {
    let t = theme::current();
    let b = if to_go_for { egui::Button::new(strong(text).color(t.on_accent)).fill(t.accent) } else { egui::Button::new(strong(text)) };
    b.min_size(vec2(120.0, 30.0))
}

/// How far from the top the guide is: where its usual page is in the middle.
/// It grows downwards only, so what is pressed on it stays under the mouse.
pub(super) fn top(ctx: &egui::Context) -> f32 {
    ((ctx.content_rect().height() - 560.0) / 2.0).max(12.0)
}

/// The least that is over the buttons.
const LOW: f32 = 410.0;

/// What is on a page. In a low window that scrolls; the buttons under it stay.
/// `under`: how high whatever comes between it and them is.
fn body<R>(ui: &mut egui::Ui, under: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    // (With the buttons, the window's edge and some air under that.)
    let high = (ui.ctx().content_rect().bottom() - ui.cursor().top() - under - 72.0).max(120.0);
    // (When there is a bar it is beside what is on the page, not over it.)
    ui.spacing_mut().scroll.floating_allocated_width = 10.0;
    let top = ui.cursor().top();
    let done = egui::ScrollArea::vertical().id_salt("guide_body").max_height(high).auto_shrink([false, true]).show(ui, add).inner;
    // (As high on every page, where there is room: Next and Back stay put.)
    ui.add_space(((LOW - under).min(high) - (ui.cursor().top() - top)).max(0.0));
    done
}

#[derive(PartialEq)]
enum Foot {
    Next,
    Back,
}

/// The buttons under a page. `wide`: the first of them at least, for its word may change.
fn foot(ui: &mut egui::Ui, next: &str, wide: f32, ready: bool, to_go_for: bool) -> Option<Foot> {
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        let next = ui.add_enabled(ready, button(next, to_go_for).min_size(vec2(wide, 30.0))).clicked();
        let back = ui.button("Back").clicked();
        if next { Some(Foot::Next) } else { back.then_some(Foot::Back) }
    })
    .inner
}

fn welcome(g: &mut Guide, app: &App, ui: &mut egui::Ui) -> Option<Do> {
    heading(ui, 0, "Let's get your lights going");
    ui.label("Four short steps: find your controller, tell Kickline what lights you have, check each one lights up the right way, then play. About five minutes.");
    ui.add_space(4.0);
    ui.weak("You'll need: your controller or USB DMX adapter plugged into this computer and powered on, with the lights connected to it.");
    ui.add_space(12.0);
    let first = nothing_of_ones_own(app.show);
    ui.horizontal(|ui| {
        if ui.add(button(if first { "Set up my lights" } else { "Start a new show" }, true)).clicked() {
            g.begin(if first { Goal::First } else { Goal::NewShow }, None);
        }
        if !first && ui.button("Add lights to this show").clicked() {
            g.begin(Goal::More, app.output());
        }
        let around = ui.button("Just look around").on_hover_text("Close the guide and play with the demo. Reopen it from the show menu (top right).");
        around.clicked().then_some(Do::Leave(To::Nowhere))
    })
    .inner
}

/// How to give this computer an address on the controller's network, and let Kickline use it.
const SAME_NETWORK: [&str; 2] = if cfg!(target_os = "macos") {
    [
        "System Settings › Network › your adapter › Details › TCP/IP › Configure IPv4: Manually › IP address 2.0.0.100, Subnet mask 255.0.0.0.",
        "Also allow Kickline in System Settings › Privacy & Security › Local Network.",
    ]
} else {
    [
        "Settings › Network & internet › your adapter › IP assignment › Edit › Manual › IPv4 on › IP address 2.0.0.100, Subnet mask 255.0.0.0.",
        "Also allow Kickline when Windows Firewall asks, on private and public networks.",
    ]
};

fn controller(g: &mut Guide, app: &App, ui: &mut egui::Ui) -> Option<Do> {
    let more = g.plan.goal == Goal::More;
    heading(ui, 1, if more { "Which controller are they on?" } else { "Find your controller" });
    body(ui, 0.0, |ui| {
        if !more {
            return find(g, app, ui);
        }
        the_shows_own(g, app, ui);
        let another = !matches!(g.way, Way::Has(_));
        if ui.radio(another, strong("Another controller")).clicked() && !another {
            g.way = Way::Found(None);
        }
        if another {
            ui.indent("another", |ui| find(g, app, ui));
        }
    });
    let on = g.chosen(app.show, &app.found);
    match foot(ui, "Next", 120.0, on.is_some(), true) {
        Some(Foot::Next) => (g.plan.on, g.step) = (on, Step::Lights),
        Some(Foot::Back) => g.step = Step::Welcome,
        None => {}
    }
    None
}

/// The outputs that the show has already.
fn the_shows_own(g: &mut Guide, app: &App, ui: &mut egui::Ui) {
    let t = theme::current();
    egui::ScrollArea::vertical().id_salt("guide_own").max_height(170.0).auto_shrink([false, true]).show(ui, |ui| {
        for (i, l) in app.show.lumiverses.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.radio(g.way == Way::Has(i), strong(&l.name)).clicked() {
                    g.way = Way::Has(i);
                }
                let n = app.show.fixtures.iter().filter(|f| f.lumiverse == i).count();
                ui.weak(format!("{} · {}", lumiverse_ui::under_its_name(l), lights_in_words(n)));
                match crate::node_status::node_status(app.show, i, &app.found) {
                    _ if !l.enabled => ui.colored_label(t.warn, "switched off in Setup"),
                    NodeStatus::Online(_) | NodeStatus::Missing { .. } => ui.colored_label(t.ok, "answering"),
                    NodeStatus::Lost { .. } => ui.colored_label(t.err, "stopped answering"),
                    NodeStatus::Waiting | NodeStatus::NotArtNet => return,
                };
            });
        }
    });
}

fn lights_in_words(n: usize) -> String {
    match n {
        0 => "no lights".into(),
        1 => "1 light".into(),
        n => format!("{n} lights"),
    }
}

/// A controller that Kickline finds, or that is set up by hand.
fn find(g: &mut Guide, app: &App, ui: &mut egui::Ui) {
    let t = theme::current();
    ui.label("Plug the controller into this computer (an Ethernet port or a USB Ethernet adapter) and switch it on. Kickline is listening for it.");
    ui.add_space(6.0);
    let others = g.others(app.show, &app.found);
    if let ([only], Way::Found(None)) = (&others[..], g.way) {
        g.way = Way::Found(Some(only.node.ip));
    }
    // (As high with none as with three: what is under it stays where it is.)
    egui::Frame::new().fill(t.raised).corner_radius(t.radius).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
        let high = 3.0 * (ui.spacing().interact_size.y + ui.spacing().item_spacing.y);
        egui::ScrollArea::vertical().id_salt("guide_found").max_height(high).min_scrolled_height(high).auto_shrink([false, false]).show(ui, |ui| {
            if others.is_empty() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Looking for Art-Net controllers…");
                });
            }
            for n in others {
                let list = n.node.universes.iter().map(|u| u.to_string()).collect::<Vec<_>>().join(", ");
                let universes = match n.node.universes.len() {
                    0 => "no universes reported".to_string(),
                    1 => format!("universe {list}"),
                    _ => format!("universes {list}"),
                };
                ui.horizontal(|ui| {
                    if ui.radio(g.way == Way::Found(Some(n.node.ip)), strong(n.name())).clicked() {
                        g.way = Way::Found(Some(n.node.ip));
                    }
                    ui.weak(format!("{} · {universes}", n.node.ip));
                    if !n.online() {
                        ui.colored_label(t.err, "stopped answering");
                    }
                });
            }
        });
    });
    ui.add_space(6.0);
    if ui.radio(g.way == Way::ByHand, "My controller isn't listed, or it's a USB adapter: set it up by hand").clicked() {
        g.way = Way::ByHand;
    }
    if g.way == Way::ByHand {
        ui.indent("by_hand", |ui| by_hand(g, app, ui));
    }
    ui.add_space(2.0);
    egui::CollapsingHeader::new("Not showing up?").id_salt("guide_help").show(ui, |ui| {
        let ports = lumen_output::interfaces();
        if ports.is_empty() {
            ui.label("This computer has no network connection right now. Check the cable or adapter.");
        } else {
            ui.label("This computer's network addresses:");
            for p in &ports {
                let none_given = p.ip.octets()[..2] == [169, 254];
                let hint = if none_given { "  (no address given: the controller probably has a fixed one, see below)" } else { "" };
                ui.monospace(format!("  {}{hint}", p.label()));
            }
        }
        ui.add_space(4.0);
        ui.label("The computer and the controller must be on the same network. Controllers often come set to 2.x.x.x or 192.168.x.x (check its label or manual). To match a controller at 2.0.0.10:");
        for step in SAME_NETWORK {
            ui.weak(step);
        }
    });
}

fn by_hand(g: &mut Guide, app: &App, ui: &mut egui::Ui) {
    let (t, h) = (theme::current(), &mut g.hand);
    ui.horizontal(|ui| {
        for (p, name) in [(Protocol::ArtNet, "Art-Net"), (Protocol::Sacn, "sACN (E1.31)"), (Protocol::Ddp, "DDP (WLED)"), (Protocol::Usb, "USB DMX adapter")] {
            ui.selectable_value(&mut h.protocol, p, name);
        }
    });
    if h.protocol == Protocol::Usb {
        let found = app.plugged.list();
        ui.horizontal(|ui| {
            ui.label("Adapter");
            lumiverse_ui::pick_adapter(&mut h.adapter, found.as_deref(), ui);
        });
        if found.is_some_and(|f| f.is_empty()) {
            ui.weak(lumiverse_ui::NOT_FOUND);
        }
    }
    if h.protocol.has_target() {
        ui.horizontal(|ui| {
            ui.label("IP address");
            let r = ui.add(egui::TextEdit::singleline(&mut h.ip).hint_text("like 2.0.0.10").desired_width(130.0)).on_hover_text("Printed on the controller or shown on its web page. 255.255.255.255 sends to every device.");
            // (Not while it is being typed.)
            if !r.has_focus() && !h.ip.trim().is_empty() && h.address().is_none() {
                ui.colored_label(t.warn, "That should be four numbers, like 2.0.0.10.");
            }
        });
    }
    if h.protocol.has_universes() {
        ui.horizontal(|ui| {
            ui.label("First universe");
            ui.add(egui::DragValue::new(&mut h.universe).range(0..=32767)).on_hover_text("A universe is one cable's worth of data (170 RGB pixels). Kickline counts from 0; if your controller's first output says universe 1, try 1 here.");
        });
    }
}

/// The colour order to begin with. WLED and its kind are told what tape they
/// have, and swap the colours themselves; most tape is GRB.
fn usual_order(p: Protocol) -> &'static str {
    if p == Protocol::Ddp { "RGB" } else { "GRB" }
}

fn lights(g: &mut Guide, app: &mut App, ui: &mut egui::Ui) -> Option<Do> {
    let Some(planned) = g.plan.with(app.show) else {
        // (The output that was chosen was taken out in Setup.)
        g.step = Step::Controller;
        return None;
    };
    heading(ui, 2, "What lights do you have?");
    let on = &planned.show.lumiverses[planned.output];
    ui.horizontal_wrapped(|ui| {
        ui.label("They go on");
        ui.label(strong(&on.name));
        ui.weak(lumiverse_ui::under_its_name(on));
    });
    ui.add_space(4.0);
    let mut new = None;
    body(ui, 0.0, |ui| {
        let f = &mut g.form;
        ui.horizontal(|ui| {
            ui.selectable_value(&mut f.kind, Kind::Strips, "LED strips / pixel tape");
            ui.selectable_value(&mut f.kind, Kind::Matrix, "Pixel panel / matrix");
            ui.selectable_value(&mut f.kind, Kind::Other, "Pars, bars, other lights");
        });
        ui.add_space(6.0);
        new = match f.kind {
            Kind::Strips => strips(g, on.protocol, ui),
            Kind::Matrix => panel(g, on.protocol, ui),
            Kind::Other => from_the_library(g, on.protocol, app.library, ui),
        };
        the_list(g, app, &planned, ui);
    });
    if let Some(new) = new {
        g.plan.lights.push(new);
        g.form.just_added = true;
    }
    let ready = !g.plan.lights.is_empty() && g.plan.lights.iter().all(|l| l.can_be_on(on.protocol));
    match foot(ui, "Add these and test them", 120.0, ready, true) {
        Some(Foot::Next) => return Some(Do::Add),
        Some(Foot::Back) => g.step = Step::Controller,
        None => {}
    }
    None
}

fn order_box(picked: &mut Option<&'static str>, protocol: Protocol, ui: &mut egui::Ui) {
    let now = picked.unwrap_or(usual_order(protocol));
    egui::ComboBox::from_id_salt("guide_order").selected_text(now).show_ui(ui, |ui| {
        for o in COLOR_ORDERS {
            if ui.selectable_label(o == now, o).clicked() {
                *picked = Some(o);
            }
        }
    });
}

/// "Add 4 strips": what to go for while there is nothing on the list.
fn add(g: &Guide, words: String, ui: &mut egui::Ui) -> bool {
    ui.add(button(&words, g.plan.lights.is_empty())).clicked()
}

/// The same in a row of its own. (There its word is in the middle, like the others'.)
fn add_row(g: &Guide, words: String, ui: &mut egui::Ui) -> bool {
    ui.add_space(4.0);
    ui.horizontal(|ui| add(g, words, ui)).inner
}

fn strips(g: &mut Guide, protocol: Protocol, ui: &mut egui::Ui) -> Option<Lights> {
    let f = &mut g.form;
    egui::Grid::new("strips").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        ui.label("How many strips");
        ui.add(egui::DragValue::new(&mut f.count).range(1..=128));
        ui.end_row();
        ui.label("LEDs per strip").on_hover_text("Count the pixels on one strip. 5 m of 30/m tape is 150.");
        ui.add(egui::DragValue::new(&mut f.leds).range(1..=2000));
        ui.end_row();
        ui.label("Colour order").on_hover_text("The order your tape expects colours in. Most WS2812/WS2811 tape is GRB. Not sure? Leave it: the test step will tell you.");
        order_box(&mut f.order, protocol, ui);
        ui.end_row();
        ui.label("Laid out");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut f.columns, false, "Side by side, across");
            ui.selectable_value(&mut f.columns, true, "Standing up");
        });
        ui.end_row();
        ui.label("Wiring");
        ui.checkbox(&mut f.zigzag, "Zig-zag (each strip runs back the other way)");
        ui.end_row();
        if protocol.has_universes() {
            ui.label("Universes");
            ui.checkbox(&mut f.own_universe, "Each strip starts on its own universe")
                .on_hover_text("Usual when each strip is plugged into its own controller output. Untick if the strips are chained on one output.");
            ui.end_row();
        }
    });
    let new = Lights::Strips { count: f.count, leds: f.leds, order: f.order.unwrap_or(usual_order(protocol)), columns: f.columns, zigzag: f.zigzag, own_universe: f.own_universe };
    let words = if f.count == 1 { "Add 1 strip".into() } else { format!("Add {} strips", f.count) };
    add_row(g, words, ui).then_some(new)
}

fn panel(g: &mut Guide, protocol: Protocol, ui: &mut egui::Ui) -> Option<Lights> {
    let f = &mut g.form;
    egui::Grid::new("matrix").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        ui.label("Pixels across");
        ui.add(egui::DragValue::new(&mut f.across).range(1..=512));
        ui.end_row();
        ui.label("Pixels down");
        ui.add(egui::DragValue::new(&mut f.down).range(1..=512));
        ui.end_row();
        ui.label("Colour order");
        order_box(&mut f.order, protocol, ui);
        ui.end_row();
        ui.label("Wiring");
        ui.checkbox(&mut f.snake, "Snake (rows go back and forth)");
        ui.end_row();
    });
    let new = Lights::Panel { across: f.across, down: f.down, order: f.order.unwrap_or(usual_order(protocol)), snake: f.snake };
    add_row(g, "Add panel".into(), ui).then_some(new)
}

const NOT_ON_DDP: &str = "WLED and other DDP controllers have strips and panels only. Pars and bars need Art-Net, sACN or a USB adapter.";

fn from_the_library(g: &mut Guide, protocol: Protocol, library: &mut fixture_editor::State, ui: &mut egui::Ui) -> Option<Lights> {
    if protocol == Protocol::Ddp {
        ui.label(NOT_ON_DDP);
        return None;
    }
    let what = fixture_editor::pick(library, ui, 190.0)?;
    ui.horizontal(|ui| {
        ui.set_min_height(30.0);
        let n = &mut g.form.pars;
        ui.label("How many");
        ui.add(egui::DragValue::new(n).range(1..=64));
        let count = *n;
        let words = if count == 1 { "Add 1 light".into() } else { format!("Add {count} lights") };
        add(g, words, ui).then_some(Lights::Made { what, count })
    })
    .inner
}

/// What is to be added, and what happens to the lights that are there.
fn the_list(g: &mut Guide, app: &App, planned: &Planned, ui: &mut egui::Ui) {
    if g.plan.lights.is_empty() {
        return;
    }
    let t = theme::current();
    let protocol = planned.show.lumiverses[planned.output].protocol;
    ui.add_space(8.0);
    ui.label(strong("New lights, not in your show yet"));
    let mut out = None;
    for (i, l) in g.plan.lights.iter().enumerate() {
        ui.horizontal_wrapped(|ui| {
            if ui.small_button("×").on_hover_text("Leave these out").clicked() {
                out = Some(i);
            }
            ui.label(l.words());
            if l.can_be_on(protocol) {
                ui.weak(planned.places(i));
            }
        });
    }
    if g.plan.lights.iter().any(|l| !l.can_be_on(protocol)) {
        ui.colored_label(t.warn, NOT_ON_DDP);
    }
    let past = planned.past_the_adapter();
    if past > 0 {
        ui.colored_label(t.warn, format!("{} past channel 512, where a USB adapter ends: {} nothing.", if past == 1 { "1 of them is".into() } else { format!("{past} of them are") }, if past == 1 { "it gets" } else { "they get" }));
    }
    let has = app.show.fixtures.len();
    match g.plan.goal {
        Goal::First if has > 0 => ui.weak(format!("They take the place of the demo's {has} lights.")),
        Goal::First => ui.weak("You can drag them around later in Setup › Output."),
        Goal::More if has == 1 => ui.weak(format!("The light in {} stays as it is.", app.name)),
        Goal::More => ui.weak(format!("The {has} lights in {} stay as they are.", app.name)),
        Goal::NewShow => ui.weak(format!("They go in a show of their own. {} stays as it is.", app.name)),
    };
    if std::mem::take(&mut g.form.just_added) {
        ui.scroll_to_cursor(None);
    }
    if let Some(i) = out {
        g.plan.lights.remove(i);
    }
}

fn test(g: &mut Guide, app: &mut App, ui: &mut egui::Ui) -> Option<Do> {
    let t = theme::current();
    heading(ui, 3, "Check each light");
    let Some(a) = &mut g.added else {
        g.step = Step::Lights;
        return None;
    };
    // (Switched off by hand in the meantime: then it isn't the guide's to switch off.)
    a.switched_on &= app.hand.sending();
    let was_on = app.hand.sending();
    let dark = advanced_output::in_the_dark(app.hand, ui);
    let which = |i: usize| app.show.fixtures.get(i).map_or(String::new(), |f| format!("{} · {}", f.name, app.show.range_label(f)));
    let running = app.hand.test().filter(|x| a.lights.contains(&x.fixture));
    let to_do = a.lights.clone().zip(&a.right).find(|(_, right)| !**right).map(|(i, _)| i);
    // (Both are for the end of the page: what is drawn under the box goes by the test there was.)
    let (mut said_right, mut start) = (None, None);
    // One box for all of them, always as high: "It's right" is in one place for every light.
    egui::Frame::new().fill(t.raised).corner_radius(t.radius).inner_margin(10).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let line = ui.text_style_height(&egui::TextStyle::Body);
        let (over, title, under) = match (running, to_do) {
            (Some(x), _) => {
                let library = app.show.fixtures.get(x.fixture).and_then(|f| app.show.types.get(f.type_id)).is_some_and(|k| k.slots.is_some());
                (which(x.fixture), format!("It should be {}", x.step().expect()), if_not(x.step(), library).to_string())
            }
            (None, Some(i)) => {
                let on = if was_on { "" } else { " DMX is off: this switches DMX on." };
                (format!("Next: {}", which(i)), "Test each light and look at the real thing".into(), format!("Everything else goes dark while you do.{on}"))
            }
            (None, None) => (String::new(), if a.right.len() == 1 { "The light is right".into() } else { format!("All {} lights are right", a.right.len()) }, String::new()),
        };
        ui.add(egui::Label::new(RichText::new(over).color(t.weak)).truncate());
        ui.label(strong(title));
        ui.allocate_ui(vec2(ui.available_width(), 2.0 * line + 2.0), |ui| {
            ui.set_min_height(2.0 * line + 2.0);
            ui.weak(under);
        });
        ui.horizontal(|ui| {
            ui.set_min_height(30.0);
            if let Some(x) = running {
                if ui.add(button("It's right", true)).clicked() {
                    said_right = Some(x.fixture);
                }
                if ui.button("Stop test").clicked() {
                    app.hand.stop_test();
                }
            } else if let Some(i) = to_do {
                if ui.add_enabled(!dark, button("Start the test", true)).clicked() {
                    start = Some(i);
                }
            }
        });
    });
    ui.add_space(6.0);
    body(ui, 50.0, |ui| {
        for (i, right) in a.lights.clone().zip(&a.right) {
            let Some(f) = app.show.fixtures.get(i) else { break };
            let row = ui.horizontal(|ui| {
                ui.set_min_height(30.0);
                ui.label(strong(&f.name));
                ui.weak(app.show.range_label(f));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if running.is_some_and(|x| x.fixture == i) {
                        ui.colored_label(t.accent, "Testing");
                    } else {
                        advanced_output::test_row(app.hand, dark, i, ui);
                    }
                    if *right {
                        let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), egui::Sense::hover());
                        util::tick(ui.painter(), r.center(), 12.0, t.ok);
                        ui.colored_label(t.ok, "Right");
                    }
                });
            });
            // (The next one can be out of sight.)
            if running.is_some_and(|x| x.fixture == i && x.started.elapsed().as_millis() < 300) {
                ui.scroll_to_rect(row.response.rect, None);
            }
        }
    });
    ui.add_space(6.0);
    ui.weak("Nothing lights up? Go back and look at the controller's address and universe. Setup › Diagnostics looks for trouble with the network.");
    if let Some(i) = start {
        app.hand.test_light(i);
    }
    a.switched_on |= app.hand.sending() && !was_on;
    if let Some(i) = said_right {
        app.hand.go_on_to(g.right(i));
    }
    let (right, all) = g.seen();
    let next = match (right, all - right) {
        (_, 0) => "Next".to_string(),
        (0, _) => "Skip the test".into(),
        (_, n) => format!("Skip the other {n}"),
    };
    match foot(ui, &next, 172.0, true, right == all) {
        Some(Foot::Next) => {
            app.hand.stop_test();
            g.step = Step::Done;
        }
        Some(Foot::Back) => return Some(Do::TakeBack),
        None => {}
    }
    None
}

/// What it can be if the light does something else. `library`: it came from there.
fn if_not(step: TestStep, library: bool) -> &'static str {
    match step {
        _ if library => "Something else? See that it is set to this address, and to the mode you picked.",
        TestStep::Red | TestStep::Green | TestStep::Blue => "Another colour? Go back and give it another colour order.",
        TestStep::White => "Pinkish or bluish? Go back and give it another colour order.",
        TestStep::Run => "The dot runs the other way? Tick Reverse in Setup › Output. Starts in the middle? See the address.",
    }
}

fn done(g: &mut Guide, app: &mut App, ui: &mut egui::Ui) -> Option<Do> {
    let (right, all) = g.seen();
    let lights = if all == 1 { "1 light added".to_string() } else { format!("{all} lights added") };
    let title = match right {
        r if r == all => "You're ready to play".to_string(),
        0 => format!("{lights}, none tested yet"),
        r => format!("{lights}, {r} of them tested"),
    };
    heading(ui, 4, &title);
    let mut todo = None;
    body(ui, 0.0, |ui| {
        if !app.hand.sending() {
            ui.horizontal(|ui| {
                ui.label("DMX is off: nothing goes to your lights yet.");
                if ui.button("Switch DMX on").clicked() {
                    app.hand.send(true);
                    // (This time it was asked for.)
                    if let Some(a) = &mut g.added {
                        a.switched_on = false;
                    }
                }
            });
        } else if right == all {
            ui.label("Your lights now show what the Stage preview shows.");
        }
        if right < all {
            ui.label("Kickline can't see your lights, so look at each of them before you play. Setup › Output has the same test, any time.");
            let words = if right == 0 { "Test them now".to_string() } else { format!("Test the other {}", all - right) };
            if ui.button(words).clicked() {
                g.step = Step::Test;
            }
        }
        ui.add_space(6.0);
        ui.label("A few things to try:");
        ui.label("•  Click a clip to launch it. Each row is a layer; layers mix on top of each other.");
        ui.label("•  Click a palette under the clips to recolour everything.");
        ui.label("•  Feed it music so the lights react to the kick, snare and bass.");
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Connect music").clicked() {
                todo = Some(Do::Leave(To::Music));
            }
            if ui.button("Arrange lights on the canvas").clicked() {
                todo = Some(Do::Leave(To::Arrange));
            }
        });
        ui.add_space(10.0);
        ui.weak(format!("Your show saves automatically. {}+Z undoes anything.", util::CMD));
    });
    ui.add_space(6.0);
    if ui.horizontal(|ui| ui.add(button("Finish", true)).clicked()).inner {
        todo = Some(Do::Leave(To::Nowhere));
    }
    todo
}
