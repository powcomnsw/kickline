//! One output's settings, in the column on the right of Setup › Output: how
//! its data travels, and what that way of travelling needs to know.

use crate::advanced_output::{is_broadcast, NodeStatus};
use crate::engine::OtherDesks;
use crate::theme;
use eframe::egui::{self, Color32};
use lumen_fixtures::{AdvancedOutput, Lumiverse, Protocol, Speaks, UsbAdapter};
use lumen_output::{usb, NetIface, RouteState};
use std::net::Ipv4Addr;

/// "Pixels · U0 · Art-Net", "Pixels · 192.168.1.60 · DDP", "Front pars · USB".
pub fn in_the_list(l: &Lumiverse) -> String {
    match l.protocol {
        Protocol::ArtNet | Protocol::Sacn => format!("{}  ·  U{}  ·  {}", l.name, l.universe, l.protocol.name()),
        Protocol::Ddp => format!("{}  ·  {}  ·  DDP", l.name, l.target),
        Protocol::Usb => format!("{}  ·  USB", l.name),
    }
}

/// The line under its name, over its settings.
pub fn under_its_name(l: &Lumiverse) -> String {
    match l.protocol {
        Protocol::ArtNet => format!("Art-Net · universe {} · {}", l.universe, l.target),
        Protocol::Sacn => format!("sACN · universe {}", l.universe),
        Protocol::Ddp => format!("DDP · {}", l.target),
        Protocol::Usb => format!("USB · {}", l.adapter.as_ref().map_or("no adapter chosen", |a| a.name.as_str())),
    }
}

/// What the settings need to know of the world outside.
pub struct Around<'a> {
    pub ports: &'a [NetIface],
    pub node: &'a NodeStatus,
    pub route: Option<&'a RouteState>,
    /// None: they haven't been looked for yet.
    pub adapters: Option<Vec<usb::Adapter>>,
    /// Other desks, when they are merged in.
    pub heard: Option<OtherDesks>,
    /// DMX is on.
    pub on: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tone {
    Good,
    Warn,
    Weak,
}

fn say(ui: &mut egui::Ui, (tone, words): (Tone, String)) {
    let t = theme::current();
    let colour: Color32 = match tone {
        Tone::Good => t.ok,
        Tone::Warn => t.warn,
        Tone::Weak => t.weak,
    };
    ui.colored_label(colour, words);
}

/// What another desk on the same universes means for the lights. `ours`: our priority.
fn desk_words(h: &OtherDesks, ours: u8) -> (Tone, String) {
    if let Some(e) = &h.trouble {
        return (Tone::Warn, format!("Can't listen for a desk: {e}"));
    }
    let Some((name, priority)) = h.desks.first() else {
        return match h.kickline {
            true => (Tone::Warn, "Another Kickline sends these universes too. It isn't merged in: the two would hand each other's light back and forth.".into()),
            false => (Tone::Weak, "No desk heard yet.".into()),
        };
    };
    if *priority > ours {
        return (Tone::Warn, format!("{name} has taken over: its priority is {priority}."));
    }
    let all: Vec<String> = h.desks.iter().map(|(name, priority)| format!("{name}, priority {priority}")).collect();
    (Tone::Good, format!("Heard: {}", all.join("; ")))
}

/// What to do when no adapter shows up.
pub const NOT_FOUND: &str = "Plug it in. If it still doesn't show here, this computer needs its driver (FTDI's, for most of them).";

/// How it goes with the adapter. `lights`: it has some.
fn adapter_words(l: &Lumiverse, around: &Around<'_>, lights: bool) -> (Tone, String) {
    let Some(a) = &l.adapter else {
        let none_found = around.adapters.as_ref().is_some_and(Vec::is_empty);
        return (Tone::Warn, if none_found { format!("No USB adapter found. {NOT_FOUND}") } else { "Choose the adapter these lights are on.".into() });
    };
    let name = &a.name;
    if !around.on {
        return (Tone::Weak, "DMX is off: nothing is sent to it.".into());
    }
    match around.route {
        Some(RouteState::Usb(usb::State::Sending(speaks))) => {
            let found = match (l.speaks, speaks) {
                (Speaks::Auto, usb::Speaks::Open) => ", as Open DMX",
                (Speaks::Auto, _) if !name.to_lowercase().contains("pro") => ", as DMX USB Pro",
                _ => "",
            };
            (Tone::Good, format!("Sending to {name}{found}."))
        }
        Some(RouteState::Usb(usb::State::NotThere)) => (Tone::Warn, format!("{name} isn't plugged in.")),
        Some(RouteState::Usb(usb::State::Refused(why))) => (Tone::Warn, format!("{name}: {why}.")),
        _ if !lights => (Tone::Weak, "No lights on it yet, so nothing is sent.".into()),
        _ => (Tone::Weak, format!("Opening {name}…")),
    }
}

/// "A, B and 3 more".
fn names(all: &[&str]) -> String {
    match all {
        [] => String::new(),
        [a] => (*a).into(),
        [a, b] => format!("{a} and {b}"),
        [a, b, rest @ ..] => format!("{a}, {b} and {} more", rest.len()),
    }
}

/// As it is called where it is chosen.
pub fn protocol_name(p: Protocol) -> &'static str {
    match p {
        Protocol::Usb => "USB DMX adapter",
        p => p.name(),
    }
}

pub fn settings(o: &mut AdvancedOutput, lv: usize, around: &Around<'_>, ui: &mut egui::Ui) {
    let t = theme::current();
    let Some(l) = o.lumiverses.get_mut(lv) else { return };
    ui.add_space(4.0);
    egui::Grid::new("lv").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| rows(l, around, ui));
    let l = &o.lumiverses[lv];
    if !matches!(around.node, NodeStatus::NotArtNet | NodeStatus::Waiting) {
        ui.colored_label(around.node.color(&t), around.node.describe());
    } else if *around.node == NodeStatus::Waiting {
        ui.weak(around.node.describe());
    }
    match around.route {
        Some(RouteState::Up(i)) => {
            ui.colored_label(t.ok, format!("Sending through {} ({})", i.name, i.ip));
        }
        Some(RouteState::Waiting(n)) => {
            ui.colored_label(t.warn, format!("{n} isn't connected. Kickline keeps trying and resumes by itself."));
        }
        _ => {}
    }
    if let (true, Some(n), Ok(ip)) = (l.protocol.has_target(), &l.interface, l.target.trim().parse::<Ipv4Addr>()) {
        if let Some(p) = around.ports.iter().find(|p| &p.name == n) {
            if ip == Ipv4Addr::BROADCAST {
                ui.weak(format!("Broadcast goes to {} on this port.", p.broadcast));
            } else if !p.contains(ip) {
                ui.colored_label(t.warn, format!("{ip} isn't on {}'s network ({}/{}).", p.name, p.ip, p.prefix()));
            }
        }
    }
    match l.protocol {
        Protocol::ArtNet => {}
        Protocol::Sacn => {
            ui.weak(format!("Multicast to {}", lumen_output::sacn_group(l.universe + 1)));
            if let Some(h) = around.heard.as_ref().filter(|_| l.merge) {
                ui.weak("The brighter of the two wins, light by light. A desk with a higher priority takes over.");
                say(ui, desk_words(h, l.priority));
            }
        }
        Protocol::Ddp => {
            ui.weak("For WLED, Falcon and other pixel controllers. All the LEDs in one go, with no universes to set.");
            if is_broadcast(&l.target) {
                ui.colored_label(t.warn, "This goes to every controller on the network. Type the one's own IP address: its web page shows it.");
            }
            if o.led_size(lv).is_none() {
                ui.colored_label(t.warn, "DDP takes one kind of LED for the whole controller. Give RGB and RGBW strips an output each, and send lights that aren't strips or panels another way.");
            }
        }
        Protocol::Usb => {
            say(ui, adapter_words(l, around, o.fixtures.iter().any(|f| f.lumiverse == lv)));
            ui.weak("One universe, 512 channels: lights addressed past that get nothing. Unplugged, Kickline keeps trying and carries on by itself.");
            let past = o.past_the_adapter(lv);
            if !past.is_empty() {
                let past: Vec<&str> = past.iter().map(|&i| o.fixtures[i].name.as_str()).collect();
                ui.colored_label(t.warn, format!("Past channel 512: {}.", names(&past)));
            }
        }
    }
}

fn remember(a: &usb::Adapter) -> UsbAdapter {
    UsbAdapter { id: a.id.clone(), name: a.name.clone() }
}

/// The one to choose without asking: the only one that says it is for DMX.
/// (Other things are USB serial devices too, and may not take kindly to it.)
fn the_dmx_one(found: &[usb::Adapter]) -> Option<&usb::Adapter> {
    let mut dmx = found.iter().filter(|a| a.name.to_lowercase().contains("dmx"));
    dmx.next().filter(|_| dmx.next().is_none())
}

/// Choose a USB adapter. `found`: the ones plugged in (none: not looked yet).
pub fn pick_adapter(chosen: &mut Option<UsbAdapter>, found: Option<&[usb::Adapter]>, ui: &mut egui::Ui) {
    let there = |a: &UsbAdapter| found.is_none_or(|v| v.iter().any(|x| usb::same(&x.id, &a.id)));
    let words = match chosen {
        Some(a) if there(a) => a.name.clone(),
        Some(a) => format!("{} (not plugged in)", a.name),
        None if found.is_some_and(<[_]>::is_empty) => "None found".into(),
        None => "Choose…".into(),
    };
    egui::ComboBox::from_id_salt("lvusb").width(190.0).truncate().selected_text(words).show_ui(ui, |ui| match found {
        None => {
            ui.weak("Looking…");
        }
        Some([]) => {
            ui.weak("No USB adapter found");
        }
        Some(found) => {
            for a in found {
                let on = chosen.as_ref().is_some_and(|c| usb::same(&c.id, &a.id));
                if ui.selectable_label(on, &a.name).on_hover_text(&a.port).clicked() {
                    *chosen = Some(remember(a));
                }
            }
        }
    });
}

fn rows(l: &mut Lumiverse, around: &Around<'_>, ui: &mut egui::Ui) {
    ui.label("Name");
    ui.text_edit_singleline(&mut l.name);
    ui.end_row();

    ui.label("Protocol").on_hover_text("How the data travels. Art-Net is the most common for LED controllers; sACN (E1.31) is common on consoles and some controllers; DDP is for WLED and other pixel controllers; a USB DMX adapter needs no network. Use what your controller is set to.");
    egui::ComboBox::from_id_salt("lvproto").selected_text(protocol_name(l.protocol)).show_ui(ui, |ui| {
        for p in [Protocol::ArtNet, Protocol::Sacn, Protocol::Ddp, Protocol::Usb] {
            ui.selectable_value(&mut l.protocol, p, protocol_name(p));
        }
    });
    ui.end_row();
    let adapters = around.adapters.as_deref();
    if l.protocol == Protocol::Usb && l.adapter.is_none() {
        l.adapter = adapters.and_then(the_dmx_one).map(remember);
    }

    if l.protocol.has_universes() {
        ui.label("Universe").on_hover_text("A universe is 512 channels: about 170 RGB pixels, or one controller output. Kickline counts from 0; if your controller counts from 1, add one.");
        ui.add(egui::DragValue::new(&mut l.universe).range(0..=32767));
        ui.end_row();
    }
    if l.protocol.has_target() {
        ui.label("Target IP").on_hover_text(match l.protocol {
            Protocol::Ddp => "The controller's network address: its web page shows it.",
            _ => "The controller's network address. 255.255.255.255 sends to everything on the network (easy, but busier); the controller's own IP is better. Find nodes fills this in.",
        });
        ui.add(egui::TextEdit::singleline(&mut l.target).desired_width(130.0));
        ui.end_row();
    }
    if l.protocol == Protocol::Sacn {
        ui.label("Priority").on_hover_text("0 to 200. When two desks send the same universe, the lights listen to the one with the higher number. Desks usually send at 100: go above that to come first, below it to be the spare.");
        ui.add(egui::DragValue::new(&mut l.priority).range(0..=200));
        ui.end_row();
        ui.label("A desk too").on_hover_text("Another lighting desk sends these universes as well, over sACN. Kickline listens to it, takes its levels into its own and sends the two as one.");
        ui.checkbox(&mut l.merge, "Merge it in");
        ui.end_row();
    }

    if l.protocol == Protocol::Usb {
        ui.label("Adapter").on_hover_text("The USB adapter these lights are on. It is remembered by its number, so it can go in any USB socket.");
        pick_adapter(&mut l.adapter, adapters, ui);
        ui.end_row();
        ui.label("Speaks").on_hover_text("DMX USB Pro: adapters with a processor inside, from ENTTEC, DMXking and others that work the same way. Open DMX: plain USB-to-DMX cables. Automatic asks the adapter which it is.");
        egui::ComboBox::from_id_salt("lvspeaks").selected_text(l.speaks.name()).show_ui(ui, |ui| {
            for s in Speaks::ALL {
                ui.selectable_value(&mut l.speaks, s, s.name());
            }
        });
        ui.end_row();
    } else {
        ui.label("Network port").on_hover_text("Which of this computer's network connections to send through, e.g. a USB Ethernet adapter. Automatic lets the computer choose.");
        let label = match &l.interface {
            None => "Automatic".to_string(),
            Some(n) => around.ports.iter().find(|p| &p.name == n).map(|p| p.label()).unwrap_or_else(|| format!("{n} (not connected)")),
        };
        egui::ComboBox::from_id_salt("lvport").width(170.0).selected_text(label).show_ui(ui, |ui| {
            ui.selectable_value(&mut l.interface, None, "Automatic").on_hover_text("Let the computer choose");
            for p in around.ports {
                ui.selectable_value(&mut l.interface, Some(p.name.clone()), p.label());
            }
        });
        ui.end_row();
    }
    if l.protocol == Protocol::ArtNet {
        let bcast = is_broadcast(&l.target);
        ui.label("Frame sync").on_hover_text("ArtSync: after each frame, tells the controller to show all its universes at the same instant, so long runs of pixels don't tear. Controllers that don't support it just ignore it.");
        ui.add_enabled(!bcast, egui::Checkbox::new(&mut l.sync, if bcast { "needs the controller's IP" } else { "ArtSync" }))
            .on_disabled_hover_text("Frame sync only works when sending straight to a controller, not to 255.255.255.255.");
        ui.end_row();
    }

    ui.label("Refresh").on_hover_text("Some cheap pixel controllers glitch or flicker when sent frames too fast. If yours does, cap it here (30 Hz is a safe start).");
    let usb = l.protocol == Protocol::Usb;
    let name = |h: Option<u16>| match h {
        // (As fast as a DMX cable goes with all 512 channels.)
        None if usb => format!("At most {} Hz", usb::FASTEST),
        None => "As fast as Kickline runs".to_string(),
        Some(h) => format!("At most {h} Hz"),
    };
    egui::ComboBox::from_id_salt("lvhz").selected_text(name(l.max_hz)).show_ui(ui, |ui| {
        for h in [None, Some(40), Some(30), Some(25), Some(20)].into_iter().filter(|h| !usb || *h != Some(usb::FASTEST)) {
            ui.selectable_value(&mut l.max_hz, h, name(h));
        }
    });
    ui.end_row();
    ui.label("Enabled");
    ui.checkbox(&mut l.enabled, "");
    ui.end_row();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usb_output() -> Lumiverse {
        let mut l = Lumiverse::new("Front pars", 3);
        (l.protocol, l.adapter) = (Protocol::Usb, Some(UsbAdapter { id: "0403:6001:EN1".into(), name: "DMX USB PRO EN1".into() }));
        l
    }

    /// The list on the left and the line under the name say where an output
    /// goes. DDP and USB have no universe: a "U3" there would only puzzle.
    #[test]
    fn an_output_is_told_apart_by_where_it_goes() {
        let mut l = Lumiverse::new("Pixels", 3);
        l.target = "192.168.1.60".into();
        assert_eq!((in_the_list(&l), under_its_name(&l)), ("Pixels  ·  U3  ·  Art-Net".into(), "Art-Net · universe 3 · 192.168.1.60".into()));
        l.protocol = Protocol::Sacn;
        assert_eq!((in_the_list(&l), under_its_name(&l)), ("Pixels  ·  U3  ·  sACN".into(), "sACN · universe 3".into()));
        l.protocol = Protocol::Ddp;
        assert_eq!((in_the_list(&l), under_its_name(&l)), ("Pixels  ·  192.168.1.60  ·  DDP".into(), "DDP · 192.168.1.60".into()));
        assert_eq!((in_the_list(&usb_output()), under_its_name(&usb_output())), ("Front pars  ·  USB".into(), "USB · DMX USB PRO EN1".into()));
        assert_eq!(under_its_name(&Lumiverse { adapter: None, ..usb_output() }), "USB · no adapter chosen");
    }

    #[test]
    fn what_a_desk_means_for_the_lights_is_said() {
        let heard = |desks: &[(&str, u8)]| OtherDesks { desks: desks.iter().map(|d| (d.0.to_string(), d.1)).collect(), ..Default::default() };
        assert_eq!(desk_words(&heard(&[]), 100), (Tone::Weak, "No desk heard yet.".into()));
        assert_eq!(desk_words(&heard(&[("grandMA3", 90)]), 100), (Tone::Good, "Heard: grandMA3, priority 90".into()));
        assert_eq!(desk_words(&heard(&[("grandMA3", 100), ("Eos", 90)]), 100), (Tone::Good, "Heard: grandMA3, priority 100; Eos, priority 90".into()));
        assert_eq!(desk_words(&heard(&[("grandMA3", 120), ("Eos", 90)]), 100), (Tone::Warn, "grandMA3 has taken over: its priority is 120.".into()));
        let (tone, words) = desk_words(&OtherDesks { kickline: true, ..Default::default() }, 100);
        assert!(tone == Tone::Warn && words.starts_with("Another Kickline"), "{words}");
        let (tone, words) = desk_words(&OtherDesks { trouble: Some("Address in use".into()), ..Default::default() }, 100);
        assert_eq!((tone, words.as_str()), (Tone::Warn, "Can't listen for a desk: Address in use"));
    }

    #[test]
    fn how_it_goes_with_an_adapter_is_said() {
        let words = |l: &Lumiverse, route: Option<usb::State>, on: bool, adapters: Option<Vec<usb::Adapter>>, lights: bool| {
            let route = route.map(RouteState::Usb);
            adapter_words(l, &Around { ports: &[], node: &NodeStatus::NotArtNet, route: route.as_ref(), adapters, heard: None, on }, lights)
        };
        let l = usb_output();
        let say = |s: usb::State| words(&l, Some(s), true, None, true);
        assert_eq!(say(usb::State::Sending(usb::Speaks::Open)), (Tone::Good, "Sending to DMX USB PRO EN1, as Open DMX.".into()));
        assert_eq!(say(usb::State::Sending(usb::Speaks::Pro)).1, "Sending to DMX USB PRO EN1.", "it says so itself");
        assert_eq!(say(usb::State::NotThere), (Tone::Warn, "DMX USB PRO EN1 isn't plugged in.".into()));
        assert_eq!(say(usb::State::Refused("another program is using it".into())), (Tone::Warn, "DMX USB PRO EN1: another program is using it.".into()));
        assert_eq!(words(&l, None, false, None, true), (Tone::Weak, "DMX is off: nothing is sent to it.".into()));
        assert_eq!(words(&l, None, true, None, false), (Tone::Weak, "No lights on it yet, so nothing is sent.".into()));
        let set = Lumiverse { speaks: Speaks::Open, ..usb_output() };
        assert_eq!(words(&set, Some(usb::State::Sending(usb::Speaks::Open)), true, None, true).1, "Sending to DMX USB PRO EN1.", "that was set by hand: nothing to tell");
        let none = Lumiverse { adapter: None, ..usb_output() };
        assert_eq!(words(&none, None, true, None, true), (Tone::Warn, "Choose the adapter these lights are on.".into()));
        assert_eq!(words(&none, None, true, Some(vec![]), true), (Tone::Warn, format!("No USB adapter found. {NOT_FOUND}")));
    }

    /// With one DMX adapter plugged in there is nothing to choose. But DMX is
    /// not sent into just any USB device: an Arduino or a 3D printer is one too.
    #[test]
    fn the_only_dmx_adapter_is_chosen() {
        let one = |name: &str| usb::Adapter { id: name.into(), name: name.into(), port: "COM5".into() };
        let (pro, micro, printer) = (one("DMX USB PRO EN1"), one("ultraDMX Micro 61"), one("USB Serial Port (COM3) A50285BI"));
        assert_eq!(the_dmx_one(&[printer.clone(), pro.clone()]), Some(&pro));
        assert_eq!(the_dmx_one(&[pro, micro]), None, "which of the two?");
        assert_eq!(the_dmx_one(&[printer]), None);
    }

    #[test]
    fn a_long_list_of_lights_is_cut_short() {
        assert_eq!(names(&["A", "B"]), "A and B");
        assert_eq!(names(&["A"]), "A");
        assert_eq!(names(&["A", "B", "C", "D", "E"]), "A, B and 3 more");
    }
}
