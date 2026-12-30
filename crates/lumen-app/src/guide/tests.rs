//! The guide, clicked through as someone would: by the words on its buttons,
//! in a window as small as Kickline's gets.

use super::plan::tests::{a_show_with_two, panel, par, strips};
use super::*;
use crate::theme;
use eframe::egui::{pos2, vec2, Event, Modifiers, PointerButton, Rect, Shape};
use lumen_output::{ArtNode, SeenNode};
use std::net::Ipv4Addr;
use std::time::Instant;

/// The guide on a table: a show, DMX and what is on the network.
struct Table {
    ctx: egui::Context,
    size: egui::Vec2,
    guide: Guide,
    show: AdvancedOutput,
    dmx: bool,
    blackout: bool,
    test: Option<FixtureTest>,
    library: fixture_editor::State,
    plugged: lumen_output::usb::Plugged,
    found: Vec<SeenNode>,
    /// Where it was left for, once it was.
    left: Option<To>,
}

fn node(name: &str, ip: [u8; 4], universe: u16) -> SeenNode {
    let node = ArtNode { ip: Ipv4Addr::from(ip), short_name: name.into(), long_name: String::new(), universes: vec![universe], mac: None };
    SeenNode { node, port: Some("en7".into()), last_seen: Instant::now() }
}

fn words_in(shape: &Shape, out: &mut Vec<(String, Rect)>) {
    match shape {
        Shape::Text(t) => out.push((t.galley.text().to_string(), t.visual_bounding_rect())),
        Shape::Vec(v) => v.iter().for_each(|s| words_in(s, out)),
        _ => {}
    }
}

impl Table {
    fn with(show: AdvancedOutput) -> Table {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        theme::apply(&ctx);
        Table { ctx, size: vec2(1060.0, 660.0), guide: Guide::starting(true), show, dmx: false, blackout: false, test: None, library: Default::default(), plugged: Default::default(), found: Vec::new(), left: None }
    }

    /// One picture of it, after `events`: every word that can be seen, and where.
    fn look(&mut self, events: Vec<Event>) -> Vec<(String, Rect)> {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), self.size)), events, ..Default::default() };
        let ctx = self.ctx.clone();
        let mut todo = None;
        let mut out = ctx.run_ui(input, |ui| {
            if self.guide.is_open {
                let mut app = App { show: &self.show, name: "Face show".into(), selected: 0, found: self.found.clone(), plugged: &self.plugged, library: &mut self.library, test: &mut self.test, dmx: &mut self.dmx, blackout: &mut self.blackout };
                todo = window(&mut self.guide, &mut app, ui.ctx()).or(todo.take());
            }
        });
        out.textures_delta.clear();
        match todo {
            None => {}
            Some(Do::Add) => {
                self.guide.add(&mut self.show, None);
            }
            Some(Do::TakeBack) => {
                self.guide.take_back(&mut self.show, &mut self.dmx);
                self.test = None;
            }
            Some(Do::Leave(to)) => {
                self.guide.close(&mut self.dmx);
                self.test = None;
                self.left = Some(to);
            }
        }
        let mut words = Vec::new();
        for s in &out.shapes {
            let mut here = Vec::new();
            words_in(&s.shape, &mut here);
            words.extend(here.into_iter().filter(|(_, r)| s.clip_rect.intersects(*r)));
        }
        words
    }

    /// What it shows once it has settled.
    fn words(&mut self) -> Vec<(String, Rect)> {
        for _ in 0..3 {
            self.look(Vec::new());
        }
        self.look(Vec::new())
    }

    fn sees(&mut self, word: &str) -> bool {
        self.words().iter().any(|(w, _)| w.contains(word))
    }

    fn place(&mut self, word: &str) -> Rect {
        let words = self.words();
        let exact = words.iter().find(|(w, _)| w == word).or_else(|| words.iter().find(|(w, _)| w.contains(word)));
        exact.unwrap_or_else(|| panic!("\"{word}\" isn't there. There is: {:?}", words.iter().map(|w| w.0.as_str()).collect::<Vec<_>>())).1
    }

    fn click(&mut self, word: &str) {
        let at = self.place(word).center();
        assert!(Rect::from_min_size(pos2(0.0, 0.0), self.size).contains(at), "\"{word}\" is off the screen: {at:?}");
        self.click_at(at);
    }

    fn write(&mut self, into: &str, text: &str) {
        self.click(into);
        self.look(vec![Event::Text(text.into())]);
    }

    fn click_at(&mut self, at: egui::Pos2) {
        let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        self.look(vec![Event::PointerMoved(at)]);
        self.look(vec![button(true)]);
        self.look(vec![button(false)]);
    }

    /// Clicks its X. (That has no word: it is at the right end of the title.)
    fn shut(&mut self) {
        let y = self.place("Setup guide").center().y;
        let right = self.ctx.memory(|m| m.area_rect(egui::Id::unique(ID))).expect("the window").right();
        for in_from_the_edge in (4..40).step_by(4) {
            self.click_at(pos2(right - in_from_the_edge as f32, y));
            if !self.guide.is_open {
                return;
            }
        }
        panic!("no X");
    }

    /// Turns the wheel over this word, until another one can be seen.
    fn scroll_down(&mut self, over: &str, until: &str) {
        let at = self.place(over).center();
        for _ in 0..40 {
            if self.sees(until) {
                return;
            }
            let wheel = Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -40.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Modifiers::NONE };
            self.look(vec![Event::PointerMoved(at), wheel]);
        }
        panic!("\"{until}\" doesn't come into sight");
    }

    /// Clicks "Test this light" beside the light of this name.
    fn test_light(&mut self, name: &str) {
        let y = self.place(name).center().y;
        let at = self.words().into_iter().filter(|w| w.0 == "Test this light").map(|w| w.1.center()).min_by(|a, b| (a.y - y).abs().total_cmp(&(b.y - y).abs()));
        self.click_at(at.expect("a light to test"));
    }
}

const BY_HAND: &str = "My controller isn't listed, or it's a USB adapter: set it up by hand";
const GO: &str = "Add these and test them";

/// From the audit: "Add lights to this show", a controller by hand, Next: the
/// first controller was sent elsewhere and DMX was on. Back changed neither.
#[test]
fn until_the_lights_are_added_the_show_and_dmx_are_as_they_were() {
    let show = a_show_with_two();
    let way = ["Add lights to this show", "Another controller", BY_HAND, "Next", "Add 4 strips"];
    for steps in 0..=way.len() {
        for out in ["X", "Back"] {
            let mut t = Table::with(show.clone());
            for (i, word) in way[..steps].iter().enumerate() {
                t.click(word);
                if i == 2 {
                    t.write("like 2.0.0.10", "2.0.0.10");
                }
                assert_eq!(t.show, show, "after \"{word}\"");
                assert!(!t.dmx, "after \"{word}\"");
            }
            if out == "Back" {
                while t.sees("Back") {
                    t.click("Back");
                }
                t.click("Just look around");
            } else {
                t.shut();
            }
            assert!(!t.guide.is_open, "{steps} steps in, by {out}");
            assert_eq!(t.show, show);
            assert!(!t.dmx);
        }
    }
}

/// "Repeat on a two-controller show and add a strip to the second controller.
/// The first must stay untouched."
#[test]
fn new_lights_go_on_the_controller_that_was_chosen() {
    let mut t = Table::with(a_show_with_two());
    t.click("Add lights to this show");
    assert_eq!(t.guide.way, Way::Has(0), "one of the show's own to begin with");
    assert!(t.sees("192.0.2.10") && t.sees("192.0.2.11"), "both are there to choose from");
    assert!(!t.sees("answering"));
    t.found = vec![node("The right one", [192, 0, 2, 11], 9)];
    assert!(t.sees("answering"), "and which of them is plugged in");
    t.click("Right");
    t.click("Next");
    assert!(t.sees("192.0.2.11"), "where they go is said before they do");
    t.click("Add 4 strips");
    assert!(t.sees("stay as they are"));
    t.click(GO);
    assert_eq!(t.show.lumiverses, a_show_with_two().lumiverses);
    assert_eq!(t.show.fixtures[..7], a_show_with_two().fixtures[..]);
    assert_eq!(t.show.fixtures[7..].iter().map(|f| f.lumiverse).collect::<Vec<_>>(), [1; 4]);
}

/// "Looking around directly and returning via Back both open the same working
/// seven-fixture preview. Cancelling after adding strips also restores the demo."
#[test]
fn backing_out_at_the_first_launch_leaves_the_demo_as_it_came() {
    let mut t = Table::with(AdvancedOutput::demo());
    t.found = vec![node("Dig-Quad", [2, 0, 0, 10], 0)];
    t.click("Set up my lights");
    t.click("Next");
    t.click("Add 4 strips");
    assert_eq!(t.show, AdvancedOutput::demo());
    assert!(t.sees("the demo's 7 lights"), "it says that they make way");
    t.click(GO);
    assert_eq!((t.show.fixtures.len(), t.show.lumiverses.len()), (4, 1));
    let l = &t.show.lumiverses[0];
    assert_eq!((l.name.as_str(), l.target.as_str(), l.universe, l.interface.as_deref()), ("Dig-Quad", "2.0.0.10", 0, Some("en7")));
    // All the way back again.
    t.click("Back");
    assert_eq!(t.show, AdvancedOutput::demo(), "Back, from the light test");
    assert!(t.sees("4 strips of 150 LEDs (GRB)"), "what was to be added is still there to be added");
    t.click("Back");
    t.click("Back");
    t.click("Just look around");
    assert_eq!(t.show, AdvancedOutput::demo());
    assert!(!t.dmx);
}

/// Someone who looked around first and changed nothing gets the same again.
/// (After opening a show at the first launch, "Set up my lights" would have
/// emptied that one.)
#[test]
fn a_show_with_lights_of_its_own_is_never_emptied() {
    let mut t = Table::with(a_show_with_two());
    assert!(!t.sees("Set up my lights"));
    assert!(t.sees("Start a new show") && t.sees("Add lights to this show"));
    let mut t = Table::with(AdvancedOutput::demo());
    assert!(t.sees("Set up my lights") && !t.sees("Add lights to this show"));
}

/// The address isn't made up any more, and one that can't be right goes no further.
#[test]
fn by_hand_there_is_no_way_on_without_an_address() {
    let mut t = Table::with(a_show_with_two());
    t.click("Add lights to this show");
    t.click("Another controller");
    t.click("Next");
    assert_eq!(t.guide.step, Step::Controller, "nothing is chosen yet");
    t.click(BY_HAND);
    t.click("Next");
    assert_eq!(t.guide.step, Step::Controller, "no address yet");
    t.write("like 2.0.0.10", "2.0.0.1o");
    t.click("Next");
    assert_eq!(t.guide.step, Step::Controller);
    assert!(t.sees("four numbers"), "it says what is wrong with it");
    t.guide.hand.ip = "2.0.0.10".into();
    assert!(!t.sees("four numbers"));
    t.click("Next");
    assert_eq!(t.guide.step, Step::Lights);
    assert_eq!(t.show, a_show_with_two());
    for (ip, right) in [("", false), (" 10.0.0.4 ", true), ("0.0.0.0", false), ("255.255.255.255", true), ("10.0.0", false), ("wled.local", false)] {
        let hand = Hand { ip: ip.into(), ..Hand::default() };
        assert_eq!(hand.output(1).is_some(), right, "{ip}");
    }
    // What has no address needs none.
    assert!(Hand { protocol: Protocol::Sacn, ..Hand::default() }.output(1).is_some());
    assert!(Hand { protocol: Protocol::Usb, ..Hand::default() }.output(1).is_none(), "but which adapter?");
}

/// "An idle discovery timeout leaves Next and Back in the same positions." So
/// does a controller that answers just as Next is about to be clicked.
#[test]
fn next_and_back_stay_where_they_are_while_it_looks_for_controllers() {
    for show in [AdvancedOutput::demo(), a_show_with_two()] {
        let mut t = Table::with(show);
        if t.sees("Set up my lights") {
            t.click("Set up my lights");
        } else {
            t.click("Add lights to this show");
            t.click("Another controller");
        }
        let at = (t.place("Next"), t.place("Back"));
        for n in 1..=6 {
            t.found.push(node(&format!("Node {n}"), [10, 0, 0, n], n as u16));
            assert_eq!((t.place("Next"), t.place("Back")), at, "with {n} found");
        }
        assert!(t.sees("Node 1"));
    }
}

/// One that the show has already is among its own, not "another".
#[test]
fn a_controller_the_show_has_is_not_offered_as_another() {
    let mut t = Table::with(a_show_with_two());
    t.found = vec![node("The left one", [192, 0, 2, 10], 5), node("New one", [192, 0, 2, 40], 3)];
    t.click("Add lights to this show");
    t.click("Another controller");
    assert!(t.sees("New one") && !t.sees("The left one"));
    assert_eq!(t.guide.way, Way::Found(Some(Ipv4Addr::new(192, 0, 2, 40))), "the only one there is");
    t.click("Next");
    t.click("Add 4 strips");
    t.click(GO);
    assert_eq!(t.show.lumiverses.len(), 3);
    assert_eq!((t.show.lumiverses[2].target.as_str(), t.show.lumiverses[2].universe), ("192.0.2.40", 3));
    assert_eq!(t.show.lumiverses[..2], a_show_with_two().lumiverses[..]);
}

/// "Require an explicit action to start output": the first light test is one.
#[test]
fn dmx_goes_on_with_the_first_test_and_off_again_when_it_is_left() {
    let to_the_test = || {
        let mut t = Table::with(a_show_with_two());
        for word in ["Add lights to this show", "Next", "Add 4 strips", GO] {
            t.click(word);
        }
        assert_eq!(t.guide.step, Step::Test);
        assert!(!t.dmx, "adding them sends nothing");
        assert!(t.sees("switches DMX on"), "and it says what will");
        t.click("Test this light");
        assert!(t.dmx);
        assert_eq!(t.test.map(|x| x.fixture), Some(7), "the first of the new ones");
        assert!(!t.sees("switches DMX on"));
        t
    };
    let mut t = to_the_test();
    t.click("Back");
    assert!(!t.dmx && t.test.is_none() && t.show == a_show_with_two());
    let mut t = to_the_test();
    t.shut();
    assert!(!t.dmx && t.test.is_none() && !t.guide.is_open);
    assert_eq!(t.show.fixtures.len(), 11, "added is added: closing it doesn't take them out");
    // On before the guide: then it isn't the guide's to switch off.
    let mut t = Table::with(a_show_with_two());
    t.dmx = true;
    for word in ["Add lights to this show", "Next", "Add 4 strips", GO, "Test this light", "Back"] {
        t.click(word);
    }
    assert!(t.dmx);
}

/// Seen in the running app: the box with "It's right" was under the light it
/// was about, so it was somewhere else for each, and with the last test the
/// window got lower under the mouse. The next click was on the page behind it.
#[test]
fn one_light_after_the_other_is_right_without_moving_the_mouse() {
    let mut t = Table::with(a_show_with_two());
    for word in ["Add lights to this show", "Next", "Add 4 strips", GO] {
        t.click(word);
    }
    let foot = t.place("Back");
    let at = t.place("Start the test").center();
    t.click_at(at);
    for n in 7..11 {
        assert_eq!(t.test.map(|x| x.fixture), Some(n));
        assert!(t.sees(&format!("Strip {} · U{} 1-450", n - 6, n - 1)) && t.sees("It should be all RED"));
        assert_eq!(t.place("Back"), foot);
        t.click_at(at);
    }
    assert_eq!((t.test.is_none(), t.guide.seen()), (true, (4, 4)));
    assert!(t.sees("All 4 lights are right"));
    assert_eq!(t.place("Back"), foot);
    t.click_at(at);
    assert!(t.test.is_none(), "and one click too many does nothing");
}

/// Its title and X are in one place, whatever is on the page. (And for one
/// picture the light test was wider than the guide: that moved it to the left
/// for as long as it was open.)
#[test]
fn the_guide_grows_downwards_only() {
    let mut t = Table::with(a_show_with_two());
    let title = t.place("Setup guide");
    for word in ["Add lights to this show", "Another controller", BY_HAND, "Left", "Next", "Add 4 strips", "Pars, bars, other lights", GO, "Start the test", "It's right", "Stop test", "Test this light", "Skip the other 3"] {
        t.click(word);
        assert_eq!(t.place("Setup guide"), title, "after \"{word}\"");
    }
}

/// It said "You're ready to play. Your lights now show what the Stage preview
/// shows" with none of them tested.
#[test]
fn the_last_page_says_what_was_tested_and_what_was_not() {
    let mut t = Table::with(a_show_with_two());
    for word in ["Add lights to this show", "Next", "Add 4 strips", GO] {
        t.click(word);
    }
    t.click("Skip the test");
    assert!(t.sees("4 lights added, none tested yet") && !t.sees("ready to play"));
    assert!(t.sees("DMX is off"), "no test has switched it on");
    // The way back to it.
    t.click("Test them now");
    assert_eq!(t.guide.step, Step::Test);
    t.click("Test this light");
    t.click("It's right");
    assert_eq!(t.test.map(|x| x.fixture), Some(8), "it goes on to the next one");
    t.click("It's right");
    t.click("Stop test");
    t.click("Skip the other 2");
    assert!(t.sees("4 lights added, 2 of them tested") && !t.sees("ready to play"));
    assert!(t.test.is_none());
    assert!(t.dmx && !t.sees("DMX is off"));
    t.click("Test the other 2");
    t.test_light("Strip 3");
    t.click("It's right");
    t.click("It's right");
    assert!(t.test.is_none(), "that was the last");
    t.click("Next");
    assert!(t.sees("You're ready to play") && !t.sees("Test the"));
    assert_eq!(t.show.fixtures.len(), 11);
}

/// "Make Finish, Connect music and Arrange lights all dismiss the guide."
#[test]
fn whatever_leads_elsewhere_closes_the_guide() {
    for (word, to) in [("Connect music", To::Music), ("Arrange lights on the canvas", To::Arrange), ("Finish", To::Nowhere)] {
        let mut t = Table::with(a_show_with_two());
        for w in ["Add lights to this show", "Next", "Add 4 strips", GO, "Skip the test", word] {
            t.click(w);
        }
        assert!(!t.guide.is_open, "{word}");
        assert_eq!(t.left, Some(to));
        assert_eq!(t.show.fixtures.len(), 11);
    }
}

/// The guide lay over the library's own list, and couldn't be moved.
#[test]
fn pars_are_picked_in_the_guide_itself() {
    let mut t = Table::with(a_show_with_two());
    for word in ["Add lights to this show", "Next", "Pars, bars, other lights"] {
        t.click(word);
    }
    t.write("Search ", "slimpar 56");
    t.click("SlimPAR 56");
    t.guide.form.pars = 4;
    t.click("Add 4");
    assert!(t.sees("4 × ") && t.sees("set to address 1, "), "with what each has to be set to");
    assert_eq!(t.show, a_show_with_two());
    t.click(GO);
    assert_eq!(t.show.fixtures.len(), 11);
    assert!(t.show.fixtures[7].name.contains("SlimPAR 56"), "{}", t.show.fixtures[7].name);
    assert!(t.show.conflicts().is_empty());
}

/// They can be left out again before they are added.
#[test]
fn what_is_on_the_list_can_be_taken_off_it() {
    let mut t = Table::with(a_show_with_two());
    for word in ["Add lights to this show", "Next", "Add 4 strips", "Pixel panel / matrix", "Add panel"] {
        t.click(word);
    }
    assert_eq!(t.guide.plan.lights, [strips(4), panel()]);
    t.click("×");
    assert_eq!(t.guide.plan.lights, [panel()]);
    t.click("×");
    t.click(GO);
    assert_eq!(t.guide.step, Step::Lights, "with none there is nothing to add");
}

/// In a small window the list goes on out of sight. What was just put on it is shown.
#[test]
fn what_was_just_added_can_be_seen_on_the_list() {
    let mut t = Table::with(a_show_with_two());
    t.size = vec2(960.0, 598.0);
    for word in ["Add lights to this show", "Next"] {
        t.click(word);
    }
    t.guide.plan.lights = vec![panel(); 6];
    t.click("Add 4 strips");
    for _ in 0..60 {
        t.look(Vec::new()); // (It glides there.)
    }
    let (row, foot) = (t.place("4 strips of 150 LEDs (GRB)"), t.place(GO));
    assert!(row.bottom() < foot.top(), "{row:?} is under the buttons at {foot:?}");
}

/// A controller chosen again after pars were put on the list.
#[test]
fn pars_never_get_onto_a_wled_controller() {
    let mut show = a_show_with_two();
    show.lumiverses[1].protocol = Protocol::Ddp;
    let mut t = Table::with(show.clone());
    t.click("Add lights to this show");
    t.click("Next");
    t.guide.plan.lights = vec![Lights::Made { what: par(7), count: 2 }, strips(1)];
    t.click("Back");
    t.click("Right");
    t.click("Next");
    assert!(t.sees("strips and panels only"));
    t.click(GO);
    assert_eq!(t.show, show, "they have to come off the list first");
    t.click("×");
    t.click(GO);
    assert_eq!(t.show.fixtures.len(), 8);
}

/// Setup can be used while the guide is open. What was done there is kept.
#[test]
fn back_does_not_take_out_what_was_changed_by_hand_since() {
    let mut t = Table::with(a_show_with_two());
    for word in ["Add lights to this show", "Right", "Next", "Add 4 strips", GO, "Test this light"] {
        t.click(word);
    }
    t.show.fixtures[8].name = "Over the bar".into();
    let now = t.show.clone();
    t.click("Back");
    assert_eq!(t.show, now);
    assert!(!t.dmx);
    assert!(t.guide.plan.lights.is_empty(), "they are in the show: not to be added a second time");
    assert_eq!(t.guide.plan.on, Some(On::Has(1)), "and more go beside them");
}

/// Undo takes the new lights out behind the guide's back.
#[test]
fn undone_while_testing_they_can_be_added_again() {
    let mut t = Table::with(a_show_with_two());
    for word in ["Add lights to this show", "Next", "Add 4 strips", GO] {
        t.click(word);
    }
    t.show = a_show_with_two();
    assert!(t.sees(GO) && t.sees("4 strips of 150 LEDs (GRB)"));
    t.click(GO);
    assert_eq!(t.show.fixtures.len(), 11);
}

/// Whatever is unfolded: the buttons at the foot are there. (The screen is
/// smaller still than the smallest window by as much as the look with the
/// biggest text is bigger than this one.)
#[test]
fn the_buttons_are_in_reach_in_the_smallest_window() {
    let mut show = a_show_with_two();
    for n in 0..6 {
        show.lumiverses.push(Lumiverse::new(&format!("Spare {n}"), 40 + n));
    }
    let mut t = Table::with(show);
    t.size = vec2(960.0, 598.0);
    t.found = (1..=6).map(|n| node(&format!("Node {n}"), [10, 0, 0, n], n as u16)).collect();
    let foot = |t: &mut Table, words: &[&str], what: &str| {
        for _ in 0..30 {
            t.look(Vec::new()); // (What unfolds takes a moment.)
        }
        let all = t.words();
        let title = all.iter().find(|w| w.0 == "Setup guide").expect("the window").1;
        assert!(title.top() >= 0.0, "{what}: its title is cut off");
        for w in words {
            let r = all.iter().find(|x| x.0 == *w).unwrap_or_else(|| panic!("{what}: no {w}")).1;
            assert!(r.bottom() <= t.size.y - 8.0, "{what}: {w} is at {r:?}");
        }
    };
    foot(&mut t, &["Start a new show", "Just look around"], "the first page");
    t.click("Add lights to this show");
    foot(&mut t, &["Next", "Back"], "the show's own controllers");
    t.click("Another controller");
    foot(&mut t, &["Next", "Back"], "with another one to find");
    t.guide.way = Way::ByHand;
    t.scroll_down("Another controller", "Not showing up?");
    t.click("Not showing up?");
    foot(&mut t, &["Next", "Back"], "by hand, with the help unfolded");
    t.guide.hand.ip = "2.0.0.10".into();
    t.click("Next");
    t.guide.plan.lights = vec![strips(4), panel(), Lights::Made { what: par(7), count: 12 }, strips(1), panel()];
    foot(&mut t, &[GO, "Back"], "strips");
    t.guide.form.kind = Kind::Other;
    t.library.query = "slimpar".into();
    t.library.library();
    t.library.select_entry(0);
    foot(&mut t, &[GO, "Back"], "the library");
    let wide = t.ctx.memory(|m| m.area_rect(egui::Id::unique(ID))).expect("the window").width();
    assert!(wide < 600.0, "no list makes it wider: {wide}");
    t.guide.plan.lights = vec![strips(40)];
    t.click(GO);
    t.click("Test this light");
    foot(&mut t, &["Skip the test", "Back", "It's right", "Stop test"], "testing one of many");
    t.click("Skip the test");
    foot(&mut t, &["Finish", "Connect music", "Test them now"], "the last page");
}
