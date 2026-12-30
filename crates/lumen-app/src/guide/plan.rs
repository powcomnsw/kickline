//! What the setup guide is to do with the show, kept apart from the show:
//! nothing in that changes before "Add these and test them" is pressed.

use lumen_fixtures::{Addressing, AdvancedOutput, ArrayDirection, ArraySpec, Fixture, FixtureType, Lumiverse, Protocol, UNIVERSE_SIZE};
use std::ops::Range;

/// What the guide is for, this time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Goal {
    /// The first lights of all: the demo's (or none) make way for them.
    #[default]
    First,
    /// More lights for the show that is open.
    More,
    /// A show of their own. The open one stays as it is, in its own file.
    NewShow,
}

/// The show has no lights of one's own yet: none, or the demo's as they came.
pub fn nothing_of_ones_own(show: &AdvancedOutput) -> bool {
    if show.fixtures.is_empty() {
        return true;
    }
    let demo = AdvancedOutput::demo();
    show.fixtures == demo.fixtures && show.lumiverses == demo.lumiverses
}

/// The output that the new lights go on.
#[derive(Clone, Debug, PartialEq)]
pub enum On {
    /// One that the show has, by its place. Its settings are left alone.
    Has(usize),
    /// Another controller.
    Another(Lumiverse),
}

/// Two that are one and the same: typed in again, or found again.
fn the_same(a: &Lumiverse, b: &Lumiverse) -> bool {
    a.protocol == b.protocol
        && match a.protocol {
            Protocol::ArtNet => a.target.trim() == b.target.trim() && a.universe == b.universe,
            Protocol::Ddp => a.target.trim() == b.target.trim(),
            Protocol::Sacn => a.universe == b.universe,
            Protocol::Usb => a.adapter.as_ref().map(|x| &x.id) == b.adapter.as_ref().map(|x| &x.id),
        }
}

/// Lights of one kind.
#[derive(Clone, Debug, PartialEq)]
pub enum Lights {
    Strips { count: usize, leds: usize, order: &'static str, columns: bool, zigzag: bool, own_universe: bool },
    Panel { across: usize, down: usize, order: &'static str, snake: bool },
    /// From the library: pars, bars, moving heads.
    Made { what: FixtureType, count: usize },
}

impl Lights {
    /// "4 strips of 150 LEDs (GRB)".
    pub fn words(&self) -> String {
        match self {
            Lights::Strips { count: 1, leds, order, .. } => format!("1 strip of {leds} LEDs ({order})"),
            Lights::Strips { count, leds, order, .. } => format!("{count} strips of {leds} LEDs ({order})"),
            Lights::Panel { across, down, order, .. } => format!("A {across}×{down} panel ({order})"),
            Lights::Made { what, count: 1 } => what.name.clone(),
            Lights::Made { what, count } => format!("{count} × {}", what.name),
        }
    }

    /// Can they be on an output like this? (WLED and its kind take DDP, and
    /// have only strips and panels.)
    pub fn can_be_on(&self, protocol: Protocol) -> bool {
        protocol != Protocol::Ddp || !matches!(self, Lights::Made { .. })
    }

    /// Puts them on the stage and on the wire, after everything that is there.
    fn put(&self, o: &mut AdvancedOutput, output: usize) -> Range<usize> {
        // Clear of what is there already.
        let top = if o.fixtures.is_empty() { 0.1 } else { 0.55 };
        let spec = |name: &str, type_id: usize, count: usize| ArraySpec {
            name: name.into(),
            type_id,
            lumiverse: output,
            count,
            direction: ArrayDirection::Rows,
            area: (0.05, top, 0.95, 0.95),
            zigzag: false,
            addressing: Addressing::Continue,
            thickness: 0.03,
        };
        match self {
            Lights::Strips { count, leds, order, columns, zigzag, own_universe } => {
                let kind = kind_of(o, FixtureType::new(&format!("Strip {leds} {order}"), *leds, 1, order));
                let mut s = ArraySpec { zigzag: *zigzag, ..spec("Strip", kind, *count) };
                if *columns {
                    (s.direction, s.area) = (ArrayDirection::Columns, (0.05, 0.05, 0.95, 0.95));
                }
                if *own_universe {
                    s.addressing = Addressing::UniversePerFixture;
                }
                let new = o.add_array(&s);
                number_on(o, new.clone(), "Strip");
                new
            }
            Lights::Panel { across, down, order, snake } => {
                let kind = kind_of(o, FixtureType::new(&format!("Panel {across}x{down} {order}"), *across, *down, order));
                let new = o.add_array(&spec("Panel", kind, 1));
                let h = 0.8;
                let w = (h * *across as f32 / (*down).max(1) as f32 / o.aspect.max(0.01)).min(0.9);
                for f in &mut o.fixtures[new.clone()] {
                    *f = Fixture { x: 0.5, y: 0.5, w, h, snake: *snake, ..f.clone() };
                }
                number_on(o, new.clone(), "Panel");
                new
            }
            Lights::Made { what, count } => {
                // They are plugged into each other. (Not into the last of the strips: after those they are a line of their own.)
                let last = o.fixtures.iter().rev().find(|f| f.lumiverse == output);
                let on_a_line = last.is_none_or(|f| o.types.get(f.type_id).is_some_and(|t| t.slots.is_some()));
                let kind = kind_of(o, what.clone());
                let (w, h): (f32, f32) = if what.rows <= 1 && what.columns > 1 { (0.5, 0.05) } else { (0.12, 0.16) };
                // Where the fewest are.
                let near = |y: f32| o.fixtures.iter().filter(|f| (f.y - y).abs() < (f.h + h) / 2.0).count();
                let y = [0.5, 0.2, 0.8, 0.35, 0.65].into_iter().min_by_key(|y| near(*y)).unwrap_or(0.5);
                let new = o.add_array(&ArraySpec { addressing: if on_a_line { Addressing::Continue } else { Addressing::NewLine }, ..spec(&what.name, kind, *count) });
                // A row across the stage.
                let pitch = 0.9 / new.len() as f32;
                for (i, f) in o.fixtures[new.clone()].iter_mut().enumerate() {
                    *f = Fixture { x: 0.05 + pitch * (i as f32 + 0.5), y, w: w.min(pitch * 0.85), h, ..f.clone() };
                }
                number_on(o, new.clone(), &what.name);
                new
            }
        }
    }
}

/// The show's kind of light like `kind`, made when it has none.
fn kind_of(o: &mut AdvancedOutput, kind: FixtureType) -> usize {
    o.types.iter().position(|t| *t == kind).unwrap_or_else(|| {
        o.types.push(kind);
        o.types.len() - 1
    })
}

/// Names for new lights that go on from the ones there: "Strip 5" after "Strip 4".
fn number_on(o: &mut AdvancedOutput, new: Range<usize>, what: &str) {
    let last = o.fixtures[..new.start].iter().filter_map(|f| f.name.strip_prefix(what)?.trim().parse::<usize>().ok()).max().unwrap_or(0);
    for (i, f) in o.fixtures[new].iter_mut().enumerate() {
        f.name = format!("{what} {}", last + i + 1);
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub goal: Goal,
    pub on: Option<On>,
    pub lights: Vec<Lights>,
}

/// The show as it is with the plan carried out.
#[derive(Clone, Debug, PartialEq)]
pub struct Planned {
    pub show: AdvancedOutput,
    /// The output that the new lights are on.
    pub output: usize,
    /// The new lights: a run of them for each kind in the plan.
    pub runs: Vec<Range<usize>>,
}

impl Plan {
    /// The show with the plan carried out; `show` itself isn't touched. None:
    /// there is no output to put the lights on.
    pub fn with(&self, show: &AdvancedOutput) -> Option<Planned> {
        let mut o = show.clone();
        if self.goal != Goal::More {
            // (The kinds of light stay, for "Add" in Setup to offer.)
            o.fixtures.clear();
            o.lumiverses.clear();
        }
        let output = match self.on.as_ref()? {
            On::Has(i) => *i,
            On::Another(l) => o.lumiverses.iter().position(|x| the_same(x, l)).unwrap_or_else(|| {
                o.lumiverses.push(l.clone());
                o.lumiverses.len() - 1
            }),
        };
        if output >= o.lumiverses.len() {
            return None;
        }
        let runs = self.lights.iter().map(|l| l.put(&mut o, output)).collect();
        Some(Planned { show: o, output, runs })
    }
}

impl Planned {
    /// Every new light.
    pub fn new_lights(&self) -> Range<usize> {
        self.runs.first().map_or(0, |r| r.start)..self.runs.last().map_or(0, |r| r.end)
    }

    /// Where one run of them is on the wire: "universes 5 to 8".
    pub fn places(&self, run: usize) -> String {
        let o = &self.show;
        let Some(r) = self.runs.get(run).filter(|r| !r.is_empty()).cloned() else { return String::new() };
        let (lights, first, last) = (&o.fixtures[r.clone()], &o.fixtures[r.start], &o.fixtures[r.end - 1]);
        let to = |one: &str, a: usize, b: usize| if a == b { format!("{one} {a}") } else { format!("{one}s {a} to {b}") };
        let protocol = o.lumiverses[self.output].protocol;
        let universes = o.universes_of(r).filter(|_| protocol.has_universes());
        // Pars and their like have to be told where they start.
        if lights.iter().all(|f| o.types[f.type_id].slots.is_some()) {
            let starts: Vec<(u16, String)> = lights.iter().filter_map(|f| o.layout(f).first().map(|s| (s.universe_offset, (s.start + 1).to_string()))).collect();
            let set = match &starts[..] {
                s if s.iter().any(|x| x.0 != s[0].0) => "each set to the first of its channels".to_string(),
                [] => String::new(),
                [one] => format!("set to address {}", one.1),
                [a, b, c, .., z] if starts.len() > 5 => format!("set to address {}, {}, {} … {}", a.1, b.1, c.1, z.1),
                [some @ .., z] => format!("set to address {} and {}", some.iter().map(|s| s.1.as_str()).collect::<Vec<_>>().join(", "), z.1),
            };
            return match universes {
                Some((a, b)) => format!("{}, {set}", to("universe", a as usize, b as usize)),
                None => set,
            };
        }
        match universes {
            Some((a, b)) => to("universe", a as usize, b as usize),
            None if protocol == Protocol::Ddp => to("LED", o.first_led(first), o.first_led(last) + o.types[last.type_id].pixel_count() - 1),
            None => {
                let channel = |s: &lumen_fixtures::Segment| s.universe_offset as usize * UNIVERSE_SIZE + s.start;
                let (a, b) = (o.layout(first).first().map_or(0, channel), o.layout(last).last().map_or(0, |s| channel(s) + s.len));
                to("channel", a + 1, b)
            }
        }
    }

    /// How many of them are past channel 512, where a USB adapter ends.
    pub fn past_the_adapter(&self) -> usize {
        let new = self.new_lights();
        self.show.past_the_adapter(self.output).into_iter().filter(|i| new.contains(i)).count()
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use lumen_fixtures::{ChannelFn, Slot, UsbAdapter};

    pub fn at(protocol: Protocol, target: &str, universe: u16) -> Lumiverse {
        Lumiverse { protocol, target: target.into(), ..Lumiverse::new("Controller", universe) }
    }

    /// Two controllers, set up with care: a name, a port and a limit of its own each.
    pub fn a_show_with_two() -> AdvancedOutput {
        let mut o = AdvancedOutput::demo();
        o.lumiverses[0] = Lumiverse { name: "Left".into(), interface: Some("en5".into()), max_hz: Some(30), ..at(Protocol::ArtNet, "192.0.2.10", 5) };
        o.lumiverses[1] = Lumiverse { name: "Right".into(), sync: false, ..at(Protocol::ArtNet, "192.0.2.11", 9) };
        o
    }

    pub fn strips(count: usize) -> Lights {
        Lights::Strips { count, leds: 150, order: "GRB", columns: false, zigzag: true, own_universe: true }
    }

    pub fn panel() -> Lights {
        Lights::Panel { across: 16, down: 16, order: "GRB", snake: true }
    }

    /// As the library makes them.
    pub fn par(channels: usize) -> FixtureType {
        let funcs = [ChannelFn::Dimmer, ChannelFn::Red, ChannelFn::Green, ChannelFn::Blue];
        let slots = (0..channels).map(|i| Slot {
            name: format!("Channel {}", i + 1),
            func: funcs.get(i).copied().unwrap_or(ChannelFn::Fixed(0)),
            pixel: (i < 4).then_some(0),
            fine: false,
            axis: None,
            closed: None,
            places: None,
        });
        FixtureType { slots: Some(slots.collect()), pixel: Vec::new(), ..FixtureType::new(&format!("Acme Par 56 ({channels} channel)"), 1, 1, "RGB") }
    }

    fn pars(count: usize) -> Lights {
        Lights::Made { what: par(7), count }
    }

    fn more(on: On, lights: Vec<Lights>) -> Plan {
        Plan { goal: Goal::More, on: Some(on), lights }
    }

    fn names(p: &Planned) -> Vec<&str> {
        p.show.fixtures[p.new_lights()].iter().map(|f| f.name.as_str()).collect()
    }

    /// From the audit of the guide: "Add lights to this show", three clicks,
    /// and the first controller was sent to 2.0.0.10 instead of 192.0.2.10.
    #[test]
    fn more_lights_change_nothing_of_what_the_show_has() {
        let show = a_show_with_two();
        for (on, output) in [(On::Has(0), 0), (On::Has(1), 1), (On::Another(at(Protocol::ArtNet, "2.0.0.10", 0)), 2)] {
            let p = more(on.clone(), vec![strips(4), panel()]).with(&show).unwrap();
            assert_eq!(p.output, output);
            assert_eq!(p.show.lumiverses[..2], show.lumiverses[..], "{on:?}: its outputs are as they were");
            assert_eq!(p.show.fixtures[..7], show.fixtures[..], "{on:?}: its lights are as they were");
            assert_eq!(p.new_lights(), 7..12);
            assert_eq!(p.runs, [7..11, 11..12]);
            assert!(p.show.fixtures[7..].iter().all(|f| f.lumiverse == output), "{on:?}: the new ones are on the one that was chosen");
            assert!(p.show.conflicts().is_empty(), "{on:?}");
        }
        let another = more(On::Another(at(Protocol::ArtNet, "2.0.0.10", 0)), vec![strips(1)]).with(&show).unwrap();
        assert_eq!(another.show.lumiverses.len(), 3);
        assert_eq!(another.show.lumiverses[2].target, "2.0.0.10");
    }

    /// Typed in by hand, though it is one of the show's: once is enough.
    #[test]
    fn a_controller_the_show_has_is_not_added_again() {
        let mut show = a_show_with_two();
        let on = |l: Lumiverse, show: &AdvancedOutput| {
            let p = more(On::Another(l), vec![strips(1)]).with(show).unwrap();
            (p.output, p.show.lumiverses.len())
        };
        assert_eq!(on(at(Protocol::ArtNet, " 192.0.2.11 ", 9), &show), (1, 2));
        assert_eq!(on(at(Protocol::ArtNet, "192.0.2.11", 20), &show), (2, 3), "other universes of it");
        assert_eq!(on(at(Protocol::Ddp, "192.0.2.11", 0), &show), (2, 3), "another way to reach it");
        show.lumiverses[0].protocol = Protocol::Sacn;
        assert_eq!(on(at(Protocol::Sacn, "255.255.255.255", 5), &show), (0, 2), "sACN goes by its universe");
        assert_eq!(on(at(Protocol::Sacn, "255.255.255.255", 6), &show), (2, 3));
        let usb = |id: &str| Lumiverse { adapter: Some(UsbAdapter { id: id.into(), name: "DMX".into() }), ..at(Protocol::Usb, "", 0) };
        show.lumiverses[1] = usb("A1");
        assert_eq!(on(usb("A1"), &show), (1, 2));
        assert_eq!(on(usb("B2"), &show), (2, 3));
    }

    /// The demo's seven lights are there to look at. One's own come instead of them.
    #[test]
    fn the_first_lights_take_the_place_of_the_demos() {
        let demo = AdvancedOutput::demo();
        for goal in [Goal::First, Goal::NewShow] {
            let p = Plan { goal, on: Some(On::Another(at(Protocol::ArtNet, "2.0.0.10", 0))), lights: vec![strips(4)] }.with(&demo).unwrap();
            assert_eq!((p.output, p.show.lumiverses.len()), (0, 1), "its outputs have gone too");
            assert_eq!(p.show.fixtures.len(), 4);
            assert_eq!(p.new_lights(), 0..4);
            assert_eq!(p.show.types[..3], demo.types[..], "Setup still has something to offer under Add");
            assert_eq!(names(&p), ["Strip 1", "Strip 2", "Strip 3", "Strip 4"]);
        }
        assert_eq!(demo, AdvancedOutput::demo(), "and the show it was asked about is as it was");
    }

    #[test]
    fn without_an_output_there_is_nothing_to_carry_out() {
        let show = a_show_with_two();
        assert!(Plan { goal: Goal::More, on: None, lights: vec![strips(1)] }.with(&show).is_none());
        assert!(more(On::Has(2), vec![strips(1)]).with(&show).is_none(), "taken out in Setup in the meantime");
        assert!(Plan { goal: Goal::First, on: Some(On::Has(0)), lights: vec![strips(1)] }.with(&show).is_none(), "the show's outputs make way too");
    }

    /// Before, "Add 4 strips" twice gave two lights called "Strip 1".
    #[test]
    fn no_two_lights_have_the_same_name() {
        let show = more(On::Has(0), vec![strips(2), panel(), pars(2)]).with(&a_show_with_two()).unwrap().show;
        let p = more(On::Has(1), vec![strips(2), panel(), strips(1), pars(1)]).with(&show).unwrap();
        assert_eq!(names(&p), ["Strip 3", "Strip 4", "Panel 2", "Strip 5", "Acme Par 56 (7 channel) 3"]);
        let mut all: Vec<&str> = p.show.fixtures.iter().map(|f| f.name.as_str()).collect();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), p.show.fixtures.len());
        assert_eq!(p.show.types.len(), show.types.len(), "and a kind of light that is there is not made again");
    }

    /// Four pars, plugged into each other: they need their start addresses.
    #[test]
    fn pars_follow_on_from_each_other_on_a_line_of_their_own() {
        let show = a_show_with_two();
        let labels = |p: &Planned, run: usize| p.show.fixtures[p.runs[run].clone()].iter().map(|f| p.show.range_label(f)).collect::<Vec<_>>();
        let p = more(On::Another(at(Protocol::ArtNet, "2.0.0.10", 0)), vec![strips(2), pars(3), pars(1)]).with(&show).unwrap();
        assert_eq!(labels(&p, 1), ["U2 1-7", "U2 8-14", "U2 15-21"], "not behind the last strip");
        assert_eq!(labels(&p, 2), ["U2 22-28"], "more pars go on the line that has pars");
        // They stand beside each other, and all of them can be seen.
        let xs: Vec<f32> = p.show.fixtures[p.runs[1].clone()].iter().map(|f| f.x).collect();
        assert!(xs.is_sorted() && xs[0] < 0.3 && xs[2] > 0.7, "{xs:?}");
        for f in &p.show.fixtures[p.new_lights()] {
            assert!(f.x - f.w / 2.0 >= 0.0 && f.x + f.w / 2.0 <= 1.0 && f.y - f.h / 2.0 >= 0.0 && f.y + f.h / 2.0 <= 1.0, "{f:?}");
        }
        assert!(p.show.fixtures[p.runs[1].start].y != p.show.fixtures[p.runs[2].start].y, "and the next kind isn't on top of them");
    }

    /// Whatever is added, in whatever order, to whatever: no two lights share a channel.
    #[test]
    fn no_new_light_lands_on_the_channels_of_another() {
        let usb = Lumiverse { adapter: Some(UsbAdapter { id: "A1".into(), name: "DMX".into() }), ..at(Protocol::Usb, "", 0) };
        let small = Lights::Strips { count: 3, leds: 20, order: "RGB", columns: true, zigzag: false, own_universe: false };
        let kinds = [strips(3), small, panel(), pars(5)];
        let ons = [On::Has(0), On::Has(1), On::Another(at(Protocol::ArtNet, "255.255.255.255", 0)), On::Another(at(Protocol::ArtNet, "192.0.2.10", 6)), On::Another(at(Protocol::Sacn, "", 1)), On::Another(at(Protocol::Ddp, "192.0.2.40", 0)), On::Another(usb)];
        let mut tried = 0;
        for on in &ons {
            for a in &kinds {
                for b in &kinds {
                    for c in &kinds {
                        if matches!(on, On::Another(l) if [a, b, c].iter().any(|k| !k.can_be_on(l.protocol))) {
                            continue;
                        }
                        let p = more(on.clone(), vec![a.clone(), b.clone(), c.clone()]).with(&a_show_with_two()).unwrap();
                        assert!(p.show.conflicts().is_empty(), "{on:?} {a:?} {b:?} {c:?}: {:?}", p.show.conflicts());
                        tried += 1;
                    }
                }
            }
        }
        assert_eq!(tried, 6 * 64 + 27, "all but pars on a WLED controller");
    }

    #[test]
    fn a_wled_controller_takes_strips_and_panels_only() {
        for (kind, over_ddp) in [(strips(1), true), (panel(), true), (pars(1), false)] {
            assert_eq!(kind.can_be_on(Protocol::Ddp), over_ddp);
            assert!([Protocol::ArtNet, Protocol::Sacn, Protocol::Usb].iter().all(|p| kind.can_be_on(*p)));
        }
    }

    #[test]
    fn it_says_what_and_where_in_plain_words() {
        assert_eq!(strips(4).words(), "4 strips of 150 LEDs (GRB)");
        assert_eq!(strips(1).words(), "1 strip of 150 LEDs (GRB)");
        assert_eq!(panel().words(), "A 16×16 panel (GRB)");
        assert_eq!(pars(4).words(), "4 × Acme Par 56 (7 channel)");
        assert_eq!(pars(1).words(), "Acme Par 56 (7 channel)");
        let places = |on: Lumiverse, lights: Vec<Lights>| {
            let p = Plan { goal: Goal::First, on: Some(On::Another(on)), lights }.with(&AdvancedOutput::demo()).unwrap();
            (0..p.runs.len()).map(|i| p.places(i)).collect::<Vec<_>>()
        };
        let net = at(Protocol::ArtNet, "2.0.0.10", 5);
        assert_eq!(places(net.clone(), vec![strips(4), strips(1), pars(4), pars(1)]), ["universes 5 to 8", "universe 9", "universe 10, set to address 1, 8, 15 and 22", "universe 10, set to address 29"]);
        assert_eq!(places(net.clone(), vec![pars(12)]), ["universe 5, set to address 1, 8, 15 … 78"]);
        assert_eq!(places(net, vec![pars(80)]), ["universes 5 to 6, each set to the first of its channels"]);
        assert_eq!(places(at(Protocol::Ddp, "192.0.2.40", 0), vec![strips(4), panel()]), ["LEDs 1 to 600", "LEDs 601 to 856"], "DDP has no universes");
        let usb = Lumiverse { adapter: Some(UsbAdapter { id: "A1".into(), name: "DMX".into() }), ..at(Protocol::Usb, "", 0) };
        assert_eq!(places(usb, vec![pars(2)]), ["set to address 1 and 8"], "and a USB adapter has only the one");
    }

    /// A USB adapter ends at channel 512. The guide never said so.
    #[test]
    fn lights_past_the_end_of_a_usb_adapter_are_counted() {
        let usb = Lumiverse { adapter: Some(UsbAdapter { id: "A1".into(), name: "DMX".into() }), ..at(Protocol::Usb, "", 0) };
        let past = |on: &Lumiverse, lights| Plan { goal: Goal::First, on: Some(On::Another(on.clone())), lights }.with(&AdvancedOutput::demo()).unwrap().past_the_adapter();
        assert_eq!(past(&usb, vec![strips(1)]), 0);
        assert_eq!(past(&usb, vec![strips(4)]), 3, "150 LEDs are 450 channels: the second runs over the end");
        assert_eq!(past(&at(Protocol::ArtNet, "2.0.0.10", 0), vec![strips(4)]), 0);
    }

    /// Someone who looked around first is offered the same as at the first
    /// launch; someone who changed anything keeps what they have.
    #[test]
    fn the_demo_as_it_came_is_nothing_of_ones_own() {
        let demo = AdvancedOutput::demo();
        assert!(nothing_of_ones_own(&demo));
        let saved: AdvancedOutput = serde_json::from_str(&serde_json::to_string(&demo).unwrap()).unwrap();
        assert!(nothing_of_ones_own(&saved), "as it comes back out of its file");
        assert!(nothing_of_ones_own(&AdvancedOutput { fixtures: Vec::new(), ..a_show_with_two() }), "a new show");
        let mut moved = demo.clone();
        moved.fixtures[3].x += 0.1;
        assert!(!nothing_of_ones_own(&moved));
        let mut pointed = demo;
        pointed.lumiverses[0].target = "192.0.2.10".into();
        assert!(!nothing_of_ones_own(&pointed));
        assert!(!nothing_of_ones_own(&a_show_with_two()));
        for show in [crate::example_stages::dragon_show(), crate::example_stages::face_show()] {
            assert!(!nothing_of_ones_own(&show.output));
        }
    }
}
