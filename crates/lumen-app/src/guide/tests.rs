//! The guide, clicked through as someone would: by the words on its buttons,
//! in a window as small as Kickline's gets.

use super::plan::tests::{a_show_with_two, panel, par, strips};
use super::*;
use crate::table::{Glass, Kickline, Table, Words};
use crate::{Mode, Page};
use eframe::egui::{pos2, vec2, Event, Rect};
use lumen_output::{ArtNode, SeenNode};
use std::net::Ipv4Addr;
use std::time::Instant;

/// The guide on a table: a show, DMX and what is on the network.
struct Desk {
    glass: Glass,
    guide: Guide,
    show: AdvancedOutput,
    hand: ByHand,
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

impl Desk {
    fn with(show: AdvancedOutput) -> Desk {
        Desk { glass: Glass::smallest(), guide: Guide::starting(true), show, hand: ByHand::default(), library: Default::default(), plugged: Default::default(), found: Vec::new(), left: None }
    }

    /// Clicks its X. (That has no word: it is at the right end of the title.)
    fn shut(&mut self) {
        let y = self.place("Setup guide").center().y;
        let right = self.window().right();
        for in_from_the_edge in (4..40).step_by(4) {
            self.click_at(pos2(right - in_from_the_edge as f32, y));
            if !self.guide.is_open {
                return;
            }
        }
        panic!("no X");
    }

    fn window(&self) -> Rect {
        self.glass.ctx.memory(|m| m.area_rect(egui::Id::unique(ID))).expect("the guide's window")
    }

    /// Clicks "Test this light" beside the light of this name.
    fn test_light(&mut self, name: &str) {
        let y = self.place(name).center().y;
        let at = self.words().into_iter().filter(|w| w.0 == "Test this light").map(|w| w.1.center()).min_by(|a, b| (a.y - y).abs().total_cmp(&(b.y - y).abs()));
        self.click_at(at.expect("a light to test"));
    }
}

impl Table for Desk {
    fn glass(&self) -> &Glass {
        &self.glass
    }

    fn look(&mut self, events: Vec<Event>) -> Words {
        let Desk { glass, guide, show, hand, library, plugged, found, .. } = self;
        let mut todo = None;
        let words = glass.draw(events, |ui| {
            if guide.is_open {
                let mut app = App { show, name: "Face show".into(), selected: 0, found: found.clone(), plugged, library, hand };
                todo = window(guide, &mut app, ui.ctx()).or(todo.take());
            }
        });
        match todo {
            None => {}
            Some(Do::Add) => {
                self.guide.add(&mut self.show, None);
            }
            Some(Do::TakeBack) => {
                self.guide.take_back(&mut self.show, &mut self.hand);
                self.hand.stop_test();
            }
            Some(Do::Leave(to)) => {
                self.guide.close(&mut self.hand);
                self.hand.stop_test();
                self.left = Some(to);
            }
        }
        words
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
            let mut t = Desk::with(show.clone());
            for (i, word) in way[..steps].iter().enumerate() {
                t.click(word);
                if i == 2 {
                    t.write("like 2.0.0.10", "2.0.0.10");
                }
                assert_eq!(t.show, show, "after \"{word}\"");
                assert!(!t.hand.sending(), "after \"{word}\"");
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
            assert!(!t.hand.sending());
        }
    }
}

/// "Repeat on a two-controller show and add a strip to the second controller.
/// The first must stay untouched."
#[test]
fn new_lights_go_on_the_controller_that_was_chosen() {
    let mut t = Desk::with(a_show_with_two());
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
    let mut t = Desk::with(AdvancedOutput::demo());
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
    assert!(!t.hand.sending());
}

/// Someone who looked around first and changed nothing gets the same again.
/// (After opening a show at the first launch, "Set up my lights" would have
/// emptied that one.)
#[test]
fn a_show_with_lights_of_its_own_is_never_emptied() {
    let mut t = Desk::with(a_show_with_two());
    assert!(!t.sees("Set up my lights"));
    assert!(t.sees("Start a new show") && t.sees("Add lights to this show"));
    let mut t = Desk::with(AdvancedOutput::demo());
    assert!(t.sees("Set up my lights") && !t.sees("Add lights to this show"));
}

/// The address isn't made up any more, and one that can't be right goes no further.
#[test]
fn by_hand_there_is_no_way_on_without_an_address() {
    let mut t = Desk::with(a_show_with_two());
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
        let mut t = Desk::with(show);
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
    let mut t = Desk::with(a_show_with_two());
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
        let mut t = Desk::with(a_show_with_two());
        for word in ["Add lights to this show", "Next", "Add 4 strips", GO] {
            t.click(word);
        }
        assert_eq!(t.guide.step, Step::Test);
        assert!(!t.hand.sending(), "adding them sends nothing");
        assert!(t.sees("switches DMX on"), "and it says what will");
        t.click("Test this light");
        assert!(t.hand.sending());
        assert_eq!(t.hand.test().map(|x| x.fixture), Some(7), "the first of the new ones");
        assert!(!t.sees("switches DMX on"));
        t
    };
    let mut t = to_the_test();
    t.click("Back");
    assert!(!t.hand.sending() && t.hand.test().is_none() && t.show == a_show_with_two());
    let mut t = to_the_test();
    t.shut();
    assert!(!t.hand.sending() && t.hand.test().is_none() && !t.guide.is_open);
    assert_eq!(t.show.fixtures.len(), 11, "added is added: closing it doesn't take them out");
    // On before the guide: then it isn't the guide's to switch off.
    let mut t = Desk::with(a_show_with_two());
    t.hand.send(true);
    for word in ["Add lights to this show", "Next", "Add 4 strips", GO, "Test this light", "Back"] {
        t.click(word);
    }
    assert!(t.hand.sending());
}

/// Seen in the running app: the box with "It's right" was under the light it
/// was about, so it was somewhere else for each, and with the last test the
/// window got lower under the mouse. The next click was on the page behind it.
#[test]
fn one_light_after_the_other_is_right_without_moving_the_mouse() {
    let mut t = Desk::with(a_show_with_two());
    for word in ["Add lights to this show", "Next", "Add 4 strips", GO] {
        t.click(word);
    }
    let foot = t.place("Back");
    let at = t.place("Start the test").center();
    t.click_at(at);
    for n in 7..11 {
        assert_eq!(t.hand.test().map(|x| x.fixture), Some(n));
        assert!(t.sees(&format!("Strip {} · U{} 1-450", n - 6, n - 1)) && t.sees("It should be all RED"));
        assert_eq!(t.place("Back"), foot);
        t.click_at(at);
    }
    assert_eq!((t.hand.test().is_none(), t.guide.seen()), (true, (4, 4)));
    assert!(t.sees("All 4 lights are right"));
    assert_eq!(t.place("Back"), foot);
    t.click_at(at);
    assert!(t.hand.test().is_none(), "and one click too many does nothing");
}

/// Its title and X are in one place, whatever is on the page. (And for one
/// picture the light test was wider than the guide: that moved it to the left
/// for as long as it was open.)
#[test]
fn the_guide_grows_downwards_only() {
    let mut t = Desk::with(a_show_with_two());
    let title = t.place("Setup guide");
    for word in ["Add lights to this show", "Another controller", BY_HAND, "Left", "Next", "Add 4 strips", "Pars, bars, other lights", GO, "Start the test", "It's right", "Stop test", "Test this light", "Skip the other 3"] {
        t.click(word);
        assert_eq!(t.place("Setup guide"), title, "after \"{word}\"");
    }
}

/// From the review: "The setup guide's box changes height between steps, so
/// Next and Back move under the mouse."
#[test]
fn back_stays_put_from_step_to_step() {
    let mut t = Desk::with(a_show_with_two());
    let mut tops = Vec::new();
    for word in ["Add lights to this show", "Next", "Add 4 strips", GO, "Skip the test"] {
        t.click(word);
        (0..30).for_each(|_| drop(t.look(Vec::new())));
        let all = t.words();
        tops.push((word, all.iter().find(|w| w.0 == "Back" || w.0 == "Finish").map(|w| w.1.top())));
    }
    let at: Vec<f32> = tops.iter().filter_map(|t| t.1).collect();
    assert!(at.len() >= 4 && at.iter().all(|y| (y - at[0]).abs() < 12.0), "{tops:?}");
}

/// It said "You're ready to play. Your lights now show what the Stage preview
/// shows" with none of them tested.
#[test]
fn the_last_page_says_what_was_tested_and_what_was_not() {
    let mut t = Desk::with(a_show_with_two());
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
    assert_eq!(t.hand.test().map(|x| x.fixture), Some(8), "it goes on to the next one");
    t.click("It's right");
    t.click("Stop test");
    t.click("Skip the other 2");
    assert!(t.sees("4 lights added, 2 of them tested") && !t.sees("ready to play"));
    assert!(t.hand.test().is_none());
    assert!(t.hand.sending() && !t.sees("DMX is off"));
    t.click("Test the other 2");
    t.test_light("Strip 3");
    t.click("It's right");
    t.click("It's right");
    assert!(t.hand.test().is_none(), "that was the last");
    t.click("Next");
    assert!(t.sees("You're ready to play") && !t.sees("Test the"));
    assert_eq!(t.show.fixtures.len(), 11);
}

/// "Make Finish, Connect music and Arrange lights all dismiss the guide."
#[test]
fn whatever_leads_elsewhere_closes_the_guide() {
    for (word, to) in [("Connect music", To::Music), ("Arrange lights on the canvas", To::Arrange), ("Finish", To::Nowhere)] {
        let mut t = Desk::with(a_show_with_two());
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
    let mut t = Desk::with(a_show_with_two());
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
    let mut t = Desk::with(a_show_with_two());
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
    let mut t = Desk::with(a_show_with_two());
    t.glass.size = vec2(960.0, 598.0);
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
    let mut t = Desk::with(show.clone());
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
    let mut t = Desk::with(a_show_with_two());
    for word in ["Add lights to this show", "Right", "Next", "Add 4 strips", GO, "Test this light"] {
        t.click(word);
    }
    t.show.fixtures[8].name = "Over the bar".into();
    let now = t.show.clone();
    t.click("Back");
    assert_eq!(t.show, now);
    assert!(!t.hand.sending());
    assert!(t.guide.plan.lights.is_empty(), "they are in the show: not to be added a second time");
    assert_eq!(t.guide.plan.on, Some(On::Has(1)), "and more go beside them");
}

/// Undo takes the new lights out behind the guide's back.
#[test]
fn undone_while_testing_they_can_be_added_again() {
    let mut t = Desk::with(a_show_with_two());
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
    let mut t = Desk::with(show);
    t.glass.size = vec2(960.0, 598.0);
    t.found = (1..=6).map(|n| node(&format!("Node {n}"), [10, 0, 0, n], n as u16)).collect();
    let foot = |t: &mut Desk, words: &[&str], what: &str| {
        for _ in 0..30 {
            t.look(Vec::new()); // (What unfolds takes a moment.)
        }
        let all = t.words();
        let title = all.iter().find(|w| w.0 == "Setup guide").expect("the window").1;
        assert!(title.top() >= 0.0, "{what}: its title is cut off");
        for w in words {
            let r = all.iter().find(|x| x.0 == *w).unwrap_or_else(|| panic!("{what}: no {w}")).1;
            assert!(r.bottom() <= t.glass.size.y - 8.0, "{what}: {w} is at {r:?}");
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
    let wide = t.window().width();
    assert!(wide < 600.0, "no list makes it wider: {wide}");
    t.guide.plan.lights = vec![strips(40)];
    t.click(GO);
    t.click("Test this light");
    foot(&mut t, &["Skip the test", "Back", "It's right", "Stop test"], "testing one of many");
    t.click("Skip the test");
    foot(&mut t, &["Finish", "Connect music", "Test them now"], "the last page");
}

// The same in all of Kickline, where there are files and other pages.

/// As far as the list, with four strips on it.
fn to_the_list(k: &mut Kickline, first: &str) {
    k.app.guide.open();
    k.click(first);
    k.click(BY_HAND);
    k.write("like 2.0.0.10", "2.0.0.10");
    k.click("Next");
    k.click("Add 4 strips");
}

/// The show that was open is what counts: it stays in its file as it was, and
/// Back opens it again. The new one's file goes then, for nobody asked for it.
#[test]
fn a_new_show_is_made_when_its_lights_are_added_and_not_before() {
    let mut k = Kickline::with_the_face();
    let (mine, lights) = (k.app.session.path.clone(), k.engine().output.clone());
    to_the_list(&mut k, "Start a new show");
    assert_eq!((&k.app.session.path, &k.engine().output), (&mine, &lights));
    k.click(GO);
    let made = k.app.session.path.clone();
    assert_ne!(made, mine);
    assert_eq!((k.engine().output.fixtures.len(), made.exists()), (4, true));
    let saved = |p: &std::path::Path| serde_json::from_str::<project::Project>(&std::fs::read_to_string(p).unwrap()).unwrap().output;
    assert_eq!(saved(&mine), lights, "the show that was open is in its file");
    k.click("Back");
    assert_eq!((&k.app.session.path, &k.engine().output), (&mine, &lights));
    assert!(!made.exists(), "{} was never asked for", made.display());
    // Once something was done in it, it is somebody's, and stays.
    k.click(GO);
    let made = k.app.session.path.clone();
    k.engine().comp.director.energy = 0.9;
    k.click("Back");
    assert_eq!((&k.app.session.path, made.exists()), (&mine, true));
}

/// Found, picked, and where it says it is: the usual way.
#[test]
fn a_controller_that_answers_is_picked_by_itself_and_used_as_it_is() {
    let mut k = Kickline::with(project::Project { composition: lumen_core::Composition::demo(), output: AdvancedOutput::demo() });
    k.app.guide.open();
    k.click("Set up my lights");
    assert!(k.sees("Looking for Art-Net controllers"));
    let port = lumen_output::NetIface { name: "en7".into(), ip: [2, 0, 0, 100].into(), netmask: [255, 0, 0, 0].into(), broadcast: [2, 255, 255, 255].into(), index: None };
    k.app.nodes.record(node("Pixel controller", [2, 0, 0, 10], 4).node, &[port]);
    assert!(k.sees("Pixel controller") && k.sees("2.0.0.10 · universe 4"));
    for word in ["Next", "Add 4 strips", GO] {
        k.click(word);
    }
    let l = k.engine().output.lumiverses.clone();
    assert_eq!((l.len(), l[0].name.as_str(), l[0].target.as_str(), l[0].universe, l[0].interface.as_deref()), (1, "Pixel controller", "2.0.0.10", 4, Some("en7")));
}

/// "Connect music leaves the source selector accessible in one click." It
/// opened the Music page behind the guide.
#[test]
fn connect_music_opens_that_page_with_nothing_over_it() {
    let mut k = Kickline::with_the_face();
    k.app.guide.open();
    k.click("Add lights to this show");
    k.click("Next");
    k.click("Add 4 strips");
    for word in [GO, "Skip the test", "Connect music"] {
        k.click(word);
    }
    assert!(!k.app.guide.is_open && k.app.mode == Mode::Setup && k.app.page == Page::Music);
    assert!(k.sees("Where the music comes from") && !k.sees("Setup guide"));
}

/// The guide is about the show that was open when it was begun.
#[test]
fn opening_another_show_closes_the_guide() {
    let mut k = Kickline::with_the_face();
    to_the_list(&mut k, "Start a new show");
    k.click(GO);
    k.click("Start the test");
    let other = crate::paths::projects_dir().join("Another show.json");
    let engine = k.app.engine.clone();
    let mut e = engine.lock().unwrap();
    assert!(e.hand.sending() && e.hand.test().is_some());
    let mut v = View { e: &mut e, s: &mut k.app };
    project::new_show_from(&mut v, "Another show", crate::example_stages::dragon_show());
    assert!(!v.s.guide.is_open && v.e.hand.test().is_none() && !v.e.hand.sending());
    drop(e);
    let _ = std::fs::remove_file(other);
}
