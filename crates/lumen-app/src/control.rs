//! MIDI controllers and OSC: the ports, the learn page, and what a control
//! does to the show. The mapping itself is `lumen_core::controls`.

use crate::engine::Engine;
use crate::{theme};
use eframe::egui::{self, RichText};
use lumen_core::controls::{ControlMap, Event, Message, Target};
use lumen_core::Section;
use std::net::UdpSocket;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Open ports and the queue of what has arrived.
pub struct Io {
    tx: Sender<Message>,
    rx: Receiver<Message>,
    midi: Option<(String, midir::MidiInputConnection<()>)>,
    /// MIDI inputs seen at the last scan.
    pub ports: Vec<String>,
    scanned: Option<Instant>,
    /// How the system is asked for them (a test's own way).
    list: fn() -> Vec<String>,
    /// Where the thread asking the system for them leaves its answers.
    listed: Option<Arc<Mutex<Option<Vec<String>>>>>,
    osc_in: Option<(u16, UdpSocket)>,
    osc_out: Option<(String, UdpSocket)>,
    sent: Vec<(String, f32)>,
    sent_at: Option<Instant>,
    pub error: Option<String>,
    /// The last thing that arrived, for the page to show.
    pub last: Option<(String, Instant)>,
}

impl Default for Io {
    fn default() -> Self {
        let (tx, rx) = channel();
        Io { tx, rx, midi: None, ports: Vec::new(), scanned: None, list: crate::midi_ports::list, listed: None, osc_in: None, osc_out: None, sent: Vec::new(), sent_at: None, error: None, last: None }
    }
}

/// How often the system is asked which controllers are plugged in.
const SCAN_EVERY: Duration = Duration::from_millis(1500);

/// Ask for the controllers every so often on a thread of its own, for as long
/// as someone wants to know. (The system may take a second to answer.)
fn keep_listing(list: fn() -> Vec<String>) -> Arc<Mutex<Option<Vec<String>>>> {
    let listed = Arc::new(Mutex::new(None));
    let to = Arc::downgrade(&listed);
    let _ = std::thread::Builder::new().name("midi-ports".into()).spawn(move || {
        while to.strong_count() > 0 {
            let ports = list();
            if let Some(l) = to.upgrade() {
                if let Ok(mut l) = l.lock() {
                    *l = Some(ports);
                }
            }
            std::thread::sleep(SCAN_EVERY);
        }
    });
    listed
}

fn open_midi(name: &str, tx: Sender<Message>) -> Result<midir::MidiInputConnection<()>, String> {
    let input = midir::MidiInput::new("Kickline").map_err(|e| e.to_string())?;
    let port = input.ports().into_iter().find(|p| input.port_name(p).as_deref() == Ok(name)).ok_or_else(|| format!("{name} is not connected"))?;
    input
        .connect(
            &port,
            "kickline-in",
            move |_, bytes, _| {
                if let Some(m) = Message::from_midi(bytes) {
                    let _ = tx.send(m);
                }
            },
            (),
        )
        .map_err(|e| e.to_string())
}

/// The first argument of an OSC message as a number.
fn osc_value(args: &[rosc::OscType]) -> f32 {
    use rosc::OscType::*;
    match args.first() {
        Some(Float(f)) => *f,
        Some(Double(d)) => *d as f32,
        Some(Int(i)) => *i as f32,
        Some(Long(i)) => *i as f32,
        Some(Bool(b)) => *b as u8 as f32,
        _ => 1.0,
    }
}

fn flatten(p: rosc::OscPacket, out: &mut Vec<Message>) {
    match p {
        rosc::OscPacket::Message(m) => out.push(Message::Osc { value: osc_value(&m.args), address: m.addr }),
        rosc::OscPacket::Bundle(b) => b.content.into_iter().for_each(|p| flatten(p, out)),
    }
}

impl Io {
    /// Queue a message as if it had arrived (for tests).
    #[cfg(test)]
    pub fn inject(&self, m: Message) {
        let _ = self.tx.send(m);
    }

    /// Keep the ports in line with the settings and return what arrived.
    pub fn poll(&mut self, map: &ControlMap) -> Vec<Message> {
        let now = Instant::now();
        // MIDI: look for the chosen controller about once a second, so
        // unplugging and replugging it just works.
        let listed = self.listed.get_or_insert_with(|| keep_listing(self.list)).clone();
        let new = listed.lock().ok().and_then(|mut l| l.take());
        if let Some(ports) = new {
            self.ports = ports;
            match &map.midi_port {
                Some(want) if self.midi.as_ref().is_none_or(|(n, _)| n != want) => {
                    self.midi = None;
                    if self.ports.contains(want) {
                        match open_midi(want, self.tx.clone()) {
                            Ok(c) => {
                                self.midi = Some((want.clone(), c));
                                self.error = None;
                            }
                            Err(e) => self.error = Some(e),
                        }
                    }
                }
                None => self.midi = None,
                _ => {
                    if self.midi.is_some() && map.midi_port.as_ref().is_some_and(|w| !self.ports.contains(w)) {
                        self.midi = None;
                    }
                }
            }
        }
        if self.scanned.is_none_or(|t| now.duration_since(t) > SCAN_EVERY) {
            self.scanned = Some(now);
            // OSC in.
            if self.osc_in.as_ref().map(|(p, _)| *p) != map.osc_in {
                self.osc_in = None;
                if let Some(port) = map.osc_in {
                    match UdpSocket::bind(("0.0.0.0", port)).and_then(|s| s.set_nonblocking(true).map(|_| s)) {
                        Ok(s) => {
                            self.osc_in = Some((port, s));
                            self.error = None;
                        }
                        Err(e) => self.error = Some(format!("OSC port {port}: {e}")),
                    }
                }
            }
            // OSC out.
            if self.osc_out.as_ref().map(|(a, _)| a) != map.osc_out.as_ref() {
                self.osc_out = None;
                self.sent.clear();
                if let Some(addr) = &map.osc_out {
                    match UdpSocket::bind(("0.0.0.0", 0)).and_then(|s| s.connect(addr.as_str()).map(|_| s)) {
                        Ok(s) => self.osc_out = Some((addr.clone(), s)),
                        Err(e) => self.error = Some(format!("OSC out {addr}: {e}")),
                    }
                }
            }
        }
        let mut got: Vec<Message> = Vec::new();
        if let Some((_, sock)) = &self.osc_in {
            let mut buf = [0u8; 2048];
            while let Ok((n, _)) = sock.recv_from(&mut buf) {
                if let Ok((_, p)) = rosc::decoder::decode_udp(&buf[..n]) {
                    flatten(p, &mut got);
                }
            }
        }
        got.extend(self.rx.try_iter());
        if let Some(m) = got.last() {
            self.last = Some((format!("{m:?}"), now));
        }
        got
    }

    /// Tell a remote (TouchOSC and the like) where the faders are.
    pub fn send_state(&mut self, e: &Engine) {
        let Some((_, sock)) = &self.osc_out else { return };
        let now = Instant::now();
        if self.sent_at.is_some_and(|t| now.duration_since(t) < Duration::from_millis(100)) {
            return;
        }
        self.sent_at = Some(now);
        let state = state_of(e);
        for (addr, v) in state {
            if self.sent.iter().find(|(a, _)| *a == addr).is_some_and(|(_, old)| (old - v).abs() < 0.004) {
                continue;
            }
            let pkt = rosc::OscPacket::Message(rosc::OscMessage { addr: addr.clone(), args: vec![rosc::OscType::Float(v)] });
            if let Ok(bytes) = rosc::encoder::encode(&pkt) {
                let _ = sock.send(&bytes);
            }
            match self.sent.iter_mut().find(|(a, _)| *a == addr) {
                Some(s) => s.1 = v,
                None => self.sent.push((addr, v)),
            }
        }
    }
}

/// The values a remote shows: faders and switches, by OSC address.
pub fn state_of(e: &Engine) -> Vec<(String, f32)> {
    vec![
        (Target::Master.osc_address(), e.comp.master),
        (Target::Left.osc_address(), e.comp.gains.left),
        (Target::Centre.osc_address(), e.comp.gains.centre),
        (Target::Right.osc_address(), e.comp.gains.right),
        (Target::Crossfade.osc_address(), e.comp.crossfade),
        (Target::Blackout.osc_address(), e.hand.blackout() as u8 as f32),
        (Target::Auto.osc_address(), e.comp.director.on as u8 as f32),
        (Target::Hold.osc_address(), e.comp.director_rt.hold as u8 as f32),
        (Target::Energy.osc_address(), e.comp.director.energy),
        (Target::FlashSafe.osc_address(), e.comp.director.flash_safe as u8 as f32),
        (Target::Link.osc_address(), e.sync.link_enabled as u8 as f32),
    ]
}

impl crate::engine::Controls for Io {
    fn poll(&mut self, map: &ControlMap) -> Vec<Message> {
        Io::poll(self, map)
    }

    fn act(&mut self, e: &mut Engine, msgs: Vec<Message>) {
        let mut tap = false;
        for m in msgs {
            e.comp.knobs.heard(&m);
            for ev in e.comp.controls.handle(&m) {
                tap |= apply(e, ev);
            }
        }
        if tap {
            e.tap(false);
        }
        self.send_state(e);
    }
}

/// Do what a control asked. Returns true when it was the tap button (the
/// caller owns the tap timing).
pub fn apply(e: &mut Engine, ev: Event) -> bool {
    match ev {
        Event::Set(t, x) => {
            let x = x.clamp(0.0, 1.0);
            match t {
                Target::Master => e.comp.master = x,
                Target::Left => e.comp.gains.left = x,
                Target::Centre => e.comp.gains.centre = x,
                Target::Right => e.comp.gains.right = x,
                Target::Crossfade => e.comp.crossfade = x,
                Target::Link => e.sync.link_enabled = x > 0.5,
                Target::Energy => e.comp.director.energy = x,
                _ => {}
            }
        }
        Event::Press(t) => match t {
            Target::Blackout => e.hand.set_blackout(!e.hand.blackout()),
            Target::Auto => {
                e.set_auto(!e.comp.director.on);
            }
            Target::Drop => e.comp.sections.force(Section::BuildUp, 64),
            Target::Column(c) => e.comp.launch_column(c as usize),
            Target::NextCue => e.next_cue(),
            Target::Cue(c) => e.go_to_cue(c as usize),
            Target::Tap => return true,
            Target::Hold => e.set_hold(!e.comp.director_rt.hold && e.comp.director.on),
            Target::Skip => e.skip_look(),
            Target::NeverUse => crate::looks::never_use_live(e),
            Target::NextColours => e.next_colours(),
            Target::Colours(c) => e.pick_colours(c as usize),
            Target::FlashSafe => e.set_flash_safe(!e.comp.director.flash_safe),
            Target::Style(0) => e.comp.director.auto_style = true,
            Target::Style(i) => {
                if let Some(g) = lumen_core::Genre::ALL.get(i as usize - 1) {
                    e.comp.director.genre = *g;
                    e.comp.director.auto_style = false;
                }
            }
            _ => {}
        },
        Event::Release(Target::Drop) => e.comp.sections.force(Section::Drop, 16),
        Event::Release(_) => {}
    }
    false
}

/// Setup › Controllers.
pub fn page(engine: &mut Engine, io: &Mutex<Io>, ui: &mut egui::Ui) {
    let t = theme::current();
    use crate::widgets::section_box;
    crate::theme::tinted_picks(ui);
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        section_box(ui, "MIDI controller", |ui| {
            ui.label(RichText::new("Pads, knobs and faders. Pick yours, then press Learn beside a control and move the knob or hit the pad.").color(t.weak));
            ui.add_space(6.0);
            midi(engine, io, ui);
        });
        section_box(ui, "What they control", |ui| controls_list(engine, ui));
        section_box(ui, "Keys", crate::keys::list);
        crate::widgets::folded_box(ui, "Phone or tablet (OSC)", |ui| osc(engine, ui));
    });
}

fn midi(engine: &mut Engine, io: &Mutex<Io>, ui: &mut egui::Ui) {
    let t = theme::current();
    let ports = io.lock().map(|c| c.ports.clone()).unwrap_or_default();
    let current = engine.comp.controls.midi_port.clone();
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("midi_port")
            .width(260.0)
            .selected_text(current.clone().unwrap_or_else(|| "No controller".into()))
            .show_ui(ui, |ui| {
                if ui.selectable_label(current.is_none(), "No controller").clicked() {
                    engine.comp.controls.midi_port = None;
                }
                for p in &ports {
                    if ui.selectable_label(current.as_deref() == Some(p), p).clicked() {
                        engine.comp.controls.midi_port = Some(p.clone());
                    }
                }
            });
        let live = io.lock().is_ok_and(|c| c.midi.is_some());
        match (&current, live) {
            (Some(_), true) => ui.colored_label(t.ok, "connected"),
            (Some(_), false) => ui.colored_label(t.warn, "not found: plug it in and it will connect"),
            _ => ui.label(RichText::new("off").color(t.weak)),
        };
    });
    if ports.is_empty() {
        ui.label(RichText::new("No MIDI inputs found.").color(t.weak));
    }
    if let Some(e) = io.lock().ok().and_then(|c| c.error.clone()) {
        ui.colored_label(t.err, e);
    }
    // (Always a line: one that came and went would move what is under it while you press Learn.)
    let heard = io.lock().ok().and_then(|c| c.last.clone()).filter(|(_, at)| at.elapsed() < Duration::from_secs(4));
    let words = heard.map_or("What you move or press shows here.".to_string(), |(m, _)| format!("Heard: {m}"));
    ui.label(RichText::new(words).color(t.weak).size(t.text_size - 1.0));
}

fn osc(engine: &mut Engine, ui: &mut egui::Ui) {
    let t = theme::current();
    ui.horizontal(|ui| {
        let mut on = engine.comp.controls.osc_in.is_some();
        if ui.checkbox(&mut on, "Listen on port").changed() {
            engine.comp.controls.osc_in = on.then_some(9000);
        }
        if let Some(p) = &mut engine.comp.controls.osc_in {
            ui.add(egui::DragValue::new(p).range(1024..=65535));
        }
    });
    ui.horizontal(|ui| {
        let mut on = engine.comp.controls.osc_out.is_some();
        if ui.checkbox(&mut on, "Send fader positions to").on_hover_text("So a TouchOSC or similar app follows the show. Use host:port, like 192.168.1.20:9001").changed() {
            engine.comp.controls.osc_out = on.then(|| "127.0.0.1:9001".to_string());
        }
        if let Some(a) = &mut engine.comp.controls.osc_out {
            ui.add(egui::TextEdit::singleline(a).desired_width(180.0));
        }
    });
    ui.label(RichText::new("Addresses that work with no setup: /kickline/master, /left, /centre, /right, /crossfade, /blackout, /drop, /tap, /auto, /hold, /skip, /never, /energy, /flash-safe, /colours/next, /colours/1…, /column/1…, /cue/next, /cue/1…").color(t.weak).size(t.text_size - 1.0));
}

/// The controls by what they are for, and which.
type Kind = (&'static str, fn(&Target) -> bool);
const KINDS: [Kind; 5] = [
    ("Lights", |t| matches!(t, Target::Master | Target::Left | Target::Centre | Target::Right | Target::Crossfade | Target::Blackout)),
    ("Auto", |t| matches!(t, Target::Auto | Target::Hold | Target::Skip | Target::NeverUse | Target::Drop | Target::Energy | Target::FlashSafe)),
    ("Colours", |t| matches!(t, Target::NextColours | Target::Colours(_))),
    ("Columns and cues", |t| matches!(t, Target::Column(_) | Target::NextCue | Target::Cue(_))),
    ("Tempo and style", |t| matches!(t, Target::Tap | Target::Link | Target::Style(_))),
];

fn controls_list(engine: &mut Engine, ui: &mut egui::Ui) {
    let t = theme::current();
    let all = Target::all(engine.comp.columns, engine.comp.cues.len());
    let wide = ui.available_width();
    let across = ((wide / 330.0) as usize).clamp(1, 3);
    crate::widgets::even_columns(ui, across, 28.0, |cols| {
        for (k, (title, is)) in KINDS.iter().enumerate() {
            let ui = &mut cols[[0, 1, 2, 0, 1][k] % across];
            ui.add_space(4.0);
            ui.label(RichText::new(*title).color(t.weak));
            for tg in all.iter().copied().filter(|t| is(t)) {
                control_row(engine, ui, tg);
            }
            ui.add_space(8.0);
        }
    });
}

fn control_row(engine: &mut Engine, ui: &mut egui::Ui, tg: Target) {
    let t = theme::current();
    let named = match tg {
        Target::Cue(c) => engine.comp.cues.get(c as usize).map(|c| format!(": {}", c.name)),
        Target::Colours(c) => engine.comp.palettes.list.get(c as usize).map(|p| format!(": {}", p.name)),
        _ => None,
    };
    let map = &mut engine.comp.controls;
    let learning = map.learn == Some(tg);
    let (row, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.0), egui::Sense::hover());
    let part = |rect: egui::Rect, layout| egui::UiBuilder::new().max_rect(rect).layout(layout);
    // (What it is set to first: the name has what is left.)
    let mut right = ui.new_child(part(row, egui::Layout::right_to_left(egui::Align::Center)));
    if right.add(egui::Button::new(if learning { "Waiting…" } else { "Learn" }).selected(learning).min_size(egui::vec2(64.0, 24.0))).clicked() {
        map.learn = if learning { None } else { Some(tg) };
    }
    if let Some(s) = map.source_of(tg).cloned() {
        if right.small_button("×").on_hover_text("Forget it").clicked() {
            map.clear(tg);
        }
        right.label(RichText::new(s.short()).color(t.ok).size(t.text_size - 2.0)).on_hover_text(s.describe());
    }
    let room = row.with_max_x(right.min_rect().left() - 6.0);
    let name = tg.name() + named.as_deref().unwrap_or_default();
    ui.new_child(part(room, egui::Layout::left_to_right(egui::Align::Center))).add(egui::Label::new(name).truncate());
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumen_core::controls::Source;

    fn engine() -> Engine {
        let p = crate::stage::example_show();
        Engine::new(p.composition, p.output)
    }

    /// The list of controllers is asked of the system every second and a half,
    /// and on Windows that can take as long as it likes. It was asked by the
    /// thread that sends to the lights.
    #[test]
    fn a_slow_list_of_controllers_does_not_hold_the_lights_up() {
        let mut io = Io::default();
        io.list = || {
            std::thread::sleep(Duration::from_millis(400));
            vec!["Pads".into()]
        };
        let map = ControlMap::default();
        let t = Instant::now();
        io.poll(&map);
        io.poll(&map);
        assert!(t.elapsed() < Duration::from_millis(200), "{:?}", t.elapsed());
        while io.ports.is_empty() && t.elapsed() < Duration::from_secs(5) {
            io.poll(&map);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(io.ports, ["Pads"], "and they are known once it has answered");
    }

    #[test]
    fn faders_buttons_and_columns_drive_the_show() {
        let mut e = engine();
        let mut map = ControlMap::default();
        map.bind(Source::Cc { channel: 0, number: 1 }, Target::Master);
        map.bind(Source::Cc { channel: 0, number: 2 }, Target::Left);
        map.bind(Source::Note { channel: 0, number: 36 }, Target::Blackout);
        map.bind(Source::Note { channel: 0, number: 37 }, Target::Drop);
        let send = |e: &mut Engine, map: &mut ControlMap, m: Message| {
            for ev in map.handle(&m) {
                apply(e, ev);
            }
        };
        send(&mut e, &mut map, Message::Cc { channel: 0, number: 1, value: 0 });
        assert_eq!(e.comp.master, 0.0);
        send(&mut e, &mut map, Message::Cc { channel: 0, number: 2, value: 127 });
        assert_eq!(e.comp.gains.left, 1.0);
        send(&mut e, &mut map, Message::NoteOn { channel: 0, number: 36, velocity: 100 });
        assert!(e.hand.blackout());
        send(&mut e, &mut map, Message::NoteOff { channel: 0, number: 36 });
        assert!(e.hand.blackout(), "releasing a toggle does nothing");
        send(&mut e, &mut map, Message::NoteOn { channel: 0, number: 37, velocity: 100 });
        assert_eq!(e.comp.sections.current(), Section::BuildUp);
        send(&mut e, &mut map, Message::NoteOff { channel: 0, number: 37 });
        assert_eq!(e.comp.sections.current(), Section::Drop);
        // OSC needs no setup.
        send(&mut e, &mut map, Message::Osc { address: "/kickline/crossfade".into(), value: 0.9 });
        assert!((e.comp.crossfade - 0.9).abs() < 1e-6);
        send(&mut e, &mut map, Message::Osc { address: "/kickline/auto".into(), value: 1.0 });
        assert!(e.comp.director.on);
        assert!(apply(&mut e, Event::Press(Target::Tap)), "tap is handed back to the caller");
    }

    #[test]
    fn a_pad_goes_through_the_cues() {
        let mut e = engine();
        for master in [0.2, 0.5, 0.9] {
            e.comp.master = master;
            e.comp.save_cue();
        }
        let mut after = |t: Target| {
            apply(&mut e, Event::Press(t));
            apply(&mut e, Event::Release(t));
            e.comp.master
        };
        assert_eq!([Target::NextCue, Target::NextCue, Target::Cue(2), Target::Cue(9), Target::NextCue].map(&mut after), [0.2, 0.5, 0.9, 0.9, 0.2]);
    }

    /// In the dark, with no mouse at hand: on to another look, or this one
    /// never again. A pad that is hit twice by accident counts once: the second
    /// hit would switch off the look that has only just come.
    #[test]
    fn a_pad_skips_a_look_or_switches_it_off_for_good() {
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        e.start_demo_audio();
        let t0 = Instant::now();
        let run = |e: &mut Engine, secs: f64| (0..(44.0 * secs) as usize).for_each(|_| e.step(1.0 / 44.0, false, t0));
        let playing = |e: &Engine| e.comp.director_rt.look_name.clone();
        e.comp.director.off_looks.clear();
        e.comp.director.on = false;
        apply(&mut e, Event::Press(Target::NeverUse));
        e.comp.director.on = true;
        run(&mut e, 3.0);
        let first = playing(&e);
        assert!(!first.is_empty() && e.switched_off.is_none());
        // Held, it stays.
        apply(&mut e, Event::Press(Target::Hold));
        apply(&mut e, Event::Press(Target::Skip));
        run(&mut e, 0.2);
        apply(&mut e, Event::Press(Target::Hold));
        run(&mut e, 0.2);
        assert_eq!(playing(&e), first);
        apply(&mut e, Event::Press(Target::Skip));
        run(&mut e, 0.2);
        let second = playing(&e);
        assert_ne!(second, first);
        assert!(e.comp.director.off_looks.is_empty());
        apply(&mut e, Event::Press(Target::NeverUse));
        run(&mut e, 0.2);
        apply(&mut e, Event::Press(Target::NeverUse));
        run(&mut e, 0.2);
        let third = playing(&e);
        assert_ne!(third, second);
        assert_eq!(e.comp.director.off_looks, [second.clone()]);
        assert_eq!(e.switched_off.as_ref().map(|s| s.0.clone()), Some(format!("look:{second}")), "and Live offers to bring it back");
        run(&mut e, 1.5);
        apply(&mut e, Event::Press(Target::NeverUse));
        assert_eq!(e.comp.director.off_looks.len(), 2);
        crate::looks::undo_never(&mut e);
        assert_eq!((e.comp.director.off_looks.clone(), e.switched_off.is_none()), (vec![second], true));
    }

    #[test]
    fn osc_packets_are_read_including_bundles() {
        let msg = |a: &str, args| rosc::OscPacket::Message(rosc::OscMessage { addr: a.into(), args });
        let bundle = rosc::OscPacket::Bundle(rosc::OscBundle {
            timetag: (0, 1).into(),
            content: vec![msg("/kickline/master", vec![rosc::OscType::Float(0.5)]), msg("/kickline/tap", vec![])],
        });
        let bytes = rosc::encoder::encode(&bundle).unwrap();
        let (_, p) = rosc::decoder::decode_udp(&bytes).unwrap();
        let mut out = Vec::new();
        flatten(p, &mut out);
        assert_eq!(out, vec![Message::Osc { address: "/kickline/master".into(), value: 0.5 }, Message::Osc { address: "/kickline/tap".into(), value: 1.0 }]);
    }

    #[test]
    fn the_state_a_remote_sees_follows_the_faders() {
        let mut e = engine();
        e.comp.gains.centre = 0.25;
        e.hand.set_blackout(true);
        let s = state_of(&e);
        assert!(s.contains(&("/kickline/centre".to_string(), 0.25)));
        assert!(s.contains(&("/kickline/blackout".to_string(), 1.0)));
    }

    #[test]
    fn osc_arrives_over_a_real_socket_and_the_state_goes_back_out() {
        // Listen on a free port, send a packet to it, read it through Io.
        let free = UdpSocket::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();
        let mut io = Io::default();
        let mut map = ControlMap::default();
        map.osc_in = Some(free);
        assert!(io.poll(&map).is_empty());
        let tx = UdpSocket::bind(("127.0.0.1", 0)).unwrap();
        let pkt = rosc::OscPacket::Message(rosc::OscMessage { addr: "/kickline/left".into(), args: vec![rosc::OscType::Float(0.3)] });
        tx.send_to(&rosc::encoder::encode(&pkt).unwrap(), ("127.0.0.1", free)).unwrap();
        let mut got = Vec::new();
        for _ in 0..50 {
            got = io.poll(&map);
            if !got.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(got, vec![Message::Osc { address: "/kickline/left".into(), value: 0.3 }]);

        // Out: a listener receives the master fader.
        let rx = UdpSocket::bind(("127.0.0.1", 0)).unwrap();
        rx.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        map.osc_out = Some(rx.local_addr().unwrap().to_string());
        io.scanned = None;
        io.poll(&map);
        let mut e = engine();
        e.comp.master = 0.6;
        io.send_state(&e);
        let mut buf = [0u8; 512];
        let n = rx.recv(&mut buf).unwrap();
        let (_, p) = rosc::decoder::decode_udp(&buf[..n]).unwrap();
        let mut seen = Vec::new();
        flatten(p, &mut seen);
        assert!(matches!(&seen[0], Message::Osc { address, .. } if address.starts_with("/kickline/")));
    }

    /// A helper watching the set (Claude, a script) can switch Link, hold Auto
    /// and set the style, and the status file says how.
    #[test]
    fn hold_link_and_style_do_what_they_say() {
        use lumen_core::Genre;
        let p = crate::stage::example_show();
        let mut e = Engine::new(p.composition, p.output);
        e.sync.link_enabled = true;
        apply(&mut e, Event::Set(Target::Link, 0.0));
        assert!(!e.sync.link_enabled);
        apply(&mut e, Event::Set(Target::Link, 1.0));
        assert!(e.sync.link_enabled);
        let hard = Genre::ALL.iter().position(|g| *g == Genre::HardDance).unwrap() as u8 + 1;
        e.comp.director.auto_style = true;
        apply(&mut e, Event::Press(Target::Style(hard)));
        assert_eq!((e.comp.director.genre, e.comp.director.auto_style), (Genre::HardDance, false));
        apply(&mut e, Event::Press(Target::Style(0)));
        assert!(e.comp.director.auto_style);
        e.comp.director.on = true;
        apply(&mut e, Event::Press(Target::Hold));
        assert!(e.comp.director_rt.hold);
        apply(&mut e, Event::Press(Target::Hold));
        assert!(!e.comp.director_rt.hold);
        let d = crate::engine::describe_control(Some(9000));
        assert_eq!(d["osc_in_port"], 9000);
        let list = d["addresses"].as_array().unwrap();
        for a in ["/kickline/link", "/kickline/hold", "/kickline/style/auto", "/kickline/style/hard-dance", "/kickline/blackout"] {
            assert!(list.iter().any(|x| x["address"] == a), "{a} missing");
        }
        assert!(crate::engine::describe_control(None)["osc_in_port"].is_null());
    }

    /// Setup › Controllers lists them by kind now: none may be left out, or be there twice.
    #[test]
    fn every_control_is_of_one_kind() {
        for tg in Target::all(6, 3) {
            let of: Vec<&str> = KINDS.iter().filter(|k| k.1(&tg)).map(|k| k.0).collect();
            assert_eq!(of.len(), 1, "{tg:?}: {of:?}");
        }
    }

    #[test]
    fn a_pad_is_learnt_on_the_page_and_says_which_it_is() {
        use crate::table::{Kickline, Table};
        let mut k = Kickline::with_the_face();
        k.click("Setup");
        k.click("Controllers");
        k.click("Master");
        let row = k.place("Master").center().y;
        let learn = k.words().into_iter().filter(|w| w.0 == "Learn").min_by(|a, b| (a.1.center().y - row).abs().total_cmp(&(b.1.center().y - row).abs())).expect("a button beside it").1;
        k.click_at(learn.center());
        assert!(k.sees("Waiting…"));
        let _ = k.engine().comp.controls.handle(&Message::Cc { channel: 1, number: 7, value: 64 });
        assert!(k.sees("Knob 7, ch 2") && !k.sees("Waiting…"));
    }
}
