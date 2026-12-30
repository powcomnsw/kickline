//! The setup guide: controller, lights, test, play. It opens by itself the
//! first time Kickline runs, and from the show's menu.
//!
//! It works on a plan: until "Add these and test them" is pressed nothing in
//! the show changes and nothing is sent, so whoever backs out or closes it has
//! what they had. Back from the light test takes the new lights out again.

mod pages;
mod plan;
#[cfg(test)]
mod tests;

use crate::engine::FixtureTest;
use crate::{fixture_editor, project, View};
use eframe::egui;
use lumen_fixtures::{AdvancedOutput, Lumiverse, Protocol, UsbAdapter};
use lumen_output::SeenNode;
use plan::{Goal, Lights, On, Plan};
use std::net::Ipv4Addr;
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Step {
    #[default]
    Welcome,
    Controller,
    Lights,
    Test,
    Done,
}

/// How the controller is chosen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Way {
    /// One of the show's own outputs.
    Has(usize),
    /// One that answers on the network. (None: none picked yet.)
    Found(Option<Ipv4Addr>),
    /// Set up by hand.
    ByHand,
}

/// A controller set up by hand.
struct Hand {
    protocol: Protocol,
    ip: String,
    universe: u16,
    adapter: Option<UsbAdapter>,
}

impl Default for Hand {
    fn default() -> Self {
        Hand { protocol: Protocol::ArtNet, ip: String::new(), universe: 0, adapter: None }
    }
}

impl Hand {
    fn address(&self) -> Option<Ipv4Addr> {
        self.ip.trim().parse().ok().filter(|ip: &Ipv4Addr| !ip.is_unspecified())
    }

    /// The output it makes, as the show's `nth`. None: something is missing still.
    fn output(&self, nth: usize) -> Option<Lumiverse> {
        let mut l = Lumiverse { protocol: self.protocol, ..Lumiverse::new(&format!("Lumiverse {nth}"), 0) };
        match self.protocol {
            Protocol::Usb => l.adapter = Some(self.adapter.clone()?),
            p if p.has_target() => l.target = self.address()?.to_string(),
            _ => {}
        }
        if self.protocol.has_universes() {
            l.universe = self.universe;
        }
        Some(l)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Kind {
    #[default]
    Strips,
    Matrix,
    Other,
}

/// The boxes to fill in for the lights.
struct Form {
    kind: Kind,
    count: usize,
    leds: usize,
    /// The colour order that was picked; None: the usual one.
    order: Option<&'static str>,
    columns: bool,
    zigzag: bool,
    own_universe: bool,
    across: usize,
    down: usize,
    snake: bool,
    pars: usize,
    /// Something was put on the list just now: it is to be seen there.
    just_added: bool,
}

impl Default for Form {
    fn default() -> Self {
        Form { kind: Kind::Strips, count: 4, leds: 150, order: None, columns: false, zigzag: true, own_universe: true, across: 16, down: 16, snake: true, pars: 1, just_added: false }
    }
}

/// What "Add these and test them" did, so that Back can take it back.
struct Added {
    before: AdvancedOutput,
    after: AdvancedOutput,
    output: usize,
    lights: Range<usize>,
    /// Which of them were said to be right.
    right: Vec<bool>,
    /// DMX was off, and the light test switched it on.
    switched_on: bool,
    /// The show that was left for a new one.
    left: Option<project::Left>,
}

pub struct Guide {
    pub is_open: bool,
    step: Step,
    plan: Plan,
    /// Which of the first page's buttons it went on from.
    begun: Option<Goal>,
    way: Way,
    hand: Hand,
    form: Form,
    added: Option<Added>,
}

impl Default for Guide {
    fn default() -> Self {
        Guide { is_open: false, step: Step::Welcome, plan: Plan::default(), begun: None, way: Way::Found(None), hand: Hand::default(), form: Form::default(), added: None }
    }
}

impl Guide {
    pub fn starting(open: bool) -> Self {
        Guide { is_open: open, ..Guide::default() }
    }

    pub fn open(&mut self) {
        *self = Guide::starting(true);
    }

    /// Controllers are looked for while the page that lists them can be reached.
    pub fn wants_nodes(&self) -> bool {
        self.is_open && matches!(self.step, Step::Welcome | Step::Controller)
    }

    /// On from the first page. `output`: the one selected in Setup.
    fn begin(&mut self, goal: Goal, output: Option<usize>) {
        if self.begun != Some(goal) {
            self.begun = Some(goal);
            self.plan.goal = goal;
            self.way = match output {
                Some(i) if goal == Goal::More => Way::Has(i),
                _ => Way::Found(None),
            };
        }
        self.step = Step::Controller;
    }

    /// The controllers found that can be picked: not those the show has, for
    /// they are among its own.
    fn others<'a>(&self, show: &AdvancedOutput, found: &'a [SeenNode]) -> Vec<&'a SeenNode> {
        let has = |n: &SeenNode| self.plan.goal == Goal::More && show.lumiverses.iter().any(|l| l.protocol == Protocol::ArtNet && l.target.trim() == n.node.ip.to_string());
        found.iter().filter(|n| !has(n)).collect()
    }

    /// The output that is chosen. None: there is something still to choose.
    fn chosen(&self, show: &AdvancedOutput, found: &[SeenNode]) -> Option<On> {
        let nth = if self.plan.goal == Goal::More { show.lumiverses.len() + 1 } else { 1 };
        match self.way {
            Way::Has(i) => (i < show.lumiverses.len()).then_some(On::Has(i)),
            Way::ByHand => self.hand.output(nth).map(On::Another),
            Way::Found(ip) => {
                let n = self.others(show, found).into_iter().find(|n| Some(n.node.ip) == ip)?;
                let l = Lumiverse::new(n.name(), n.node.universes.first().copied().unwrap_or(0));
                Some(On::Another(Lumiverse { target: n.node.ip.to_string(), interface: n.port.clone(), ..l }))
            }
        }
    }

    /// "Add these and test them". `left`: the show that made way for this one.
    fn add(&mut self, show: &mut AdvancedOutput, left: Option<project::Left>) -> Option<usize> {
        let p = self.plan.with(show)?;
        let (lights, output) = (p.new_lights(), p.output);
        let before = std::mem::replace(show, p.show.clone());
        self.added = Some(Added { before, after: p.show, output, right: vec![false; lights.len()], lights, switched_on: false, left });
        self.step = Step::Test;
        Some(output)
    }

    /// Back from the light test: the show and DMX as they were, and the list
    /// of what was to be added. Hands back the show that was left for a new one.
    fn take_back(&mut self, show: &mut AdvancedOutput, dmx: &mut bool) -> Option<project::Left> {
        let a = self.added.take()?;
        self.step = Step::Lights;
        if a.switched_on {
            *dmx = false;
        }
        if *show != a.after {
            // Something was changed by hand since. Then they stay in, and what is added next goes beside them.
            self.plan = Plan { goal: Goal::More, on: Some(On::Has(a.output)), lights: Vec::new() };
            (self.begun, self.way) = (Some(Goal::More), Way::Has(a.output));
            return None;
        }
        *show = a.before;
        a.left
    }

    /// Undo has taken the new lights out: back to the list of them.
    fn look_after(&mut self, show: &AdvancedOutput) {
        if let Some(a) = self.added.take_if(|a| show.fixtures.len() < a.lights.end) {
            self.step = Step::Lights;
            if a.left.is_some() {
                // (The new show is there already.)
                (self.plan.goal, self.begun) = (Goal::First, Some(Goal::First));
            }
        }
    }

    /// "It's right", and which to look at next: the first after it that wasn't
    /// said that of yet.
    fn right(&mut self, fixture: usize) -> Option<usize> {
        let a = self.added.as_mut()?;
        let i = fixture.checked_sub(a.lights.start).filter(|i| *i < a.right.len())?;
        a.right[i] = true;
        let n = a.right.len();
        (1..n).map(|k| (i + k) % n).find(|k| !a.right[*k]).map(|k| a.lights.start + k)
    }

    /// How many of the new lights were said to be right, and how many there are.
    fn seen(&self) -> (usize, usize) {
        self.added.as_ref().map_or((0, 0), |a| (a.right.iter().filter(|r| **r).count(), a.right.len()))
    }

    /// Closed. What was added stays in the show; the light test doesn't stay
    /// on, nor does DMX if it was only on for that.
    fn close(&mut self, dmx: &mut bool) {
        if self.step == Step::Test && self.added.as_ref().is_some_and(|a| a.switched_on) {
            *dmx = false;
        }
        *self = Guide::default();
    }
}

/// The app around the guide.
struct App<'a> {
    show: &'a AdvancedOutput,
    /// What the show is called.
    name: String,
    /// The output that is selected in Setup.
    selected: usize,
    /// The controllers that answer on the network.
    found: Vec<SeenNode>,
    plugged: &'a lumen_output::usb::Plugged,
    library: &'a mut fixture_editor::State,
    test: &'a mut Option<FixtureTest>,
    dmx: &'a mut bool,
    blackout: &'a mut bool,
}

impl App<'_> {
    /// The output to begin with, of those the show has.
    fn output(&self) -> Option<usize> {
        self.show.lumiverses.len().checked_sub(1).map(|last| self.selected.min(last))
    }
}

/// Where the guide is left for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum To {
    Nowhere,
    Music,
    Arrange,
}

/// What was pressed that is more than turning a page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Do {
    Add,
    TakeBack,
    Leave(To),
}

const ID: &str = "setup_guide";

fn window(g: &mut Guide, app: &mut App, ctx: &egui::Context) -> Option<Do> {
    g.look_after(app.show);
    let (mut open, mut todo) = (true, None);
    egui::Window::new("Setup guide")
        .id(egui::Id::unique(ID))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(pages::WIDE)
        .anchor(egui::Align2::CENTER_TOP, [0.0, pages::top(ctx)])
        .show(ctx, |ui| {
            ui.set_width(pages::WIDE);
            todo = pages::page(g, app, ui);
        });
    if open { todo } else { Some(Do::Leave(To::Nowhere)) }
}

pub fn ui(v: &mut View, ctx: &egui::Context) {
    if !v.s.guide.is_open {
        return;
    }
    let (e, s) = (&mut *v.e, &mut *v.s);
    let mut app = App { show: &e.output, name: s.session.name(), selected: s.ao.lumiverse, found: s.nodes.nodes(), plugged: &s.ao.plugged, library: &mut s.fe, test: &mut e.test, dmx: &mut e.output_enabled, blackout: &mut e.blackout };
    match window(&mut s.guide, &mut app, ctx) {
        None => {}
        Some(Do::Add) => {
            // (The show that is open is saved first, and the new one gets a file of its own.)
            let left = (v.s.guide.plan.goal == Goal::NewShow).then(|| project::new_show_and_the_way_back(v));
            let output = v.s.guide.add(&mut v.e.output, left);
            another_patch(v, output.unwrap_or(0));
        }
        Some(Do::TakeBack) => {
            if let Some(left) = v.s.guide.take_back(&mut v.e.output, &mut v.e.output_enabled) {
                project::go_back(v, left);
            }
            another_patch(v, 0);
        }
        Some(Do::Leave(to)) => {
            let new = v.s.guide.added.as_ref().map(|a| a.lights.start);
            close(v);
            match to {
                To::Nowhere => {}
                To::Music => v.s.windows.audio = true,
                To::Arrange => {
                    v.s.windows.advanced_output = true;
                    v.s.ao.selected = new;
                }
            }
        }
    }
}

/// Closes it, if it is open.
pub fn close(v: &mut View) {
    if v.s.guide.is_open {
        v.s.guide.close(&mut v.e.output_enabled);
        v.e.test = None;
    }
}

/// What was selected or tested in Setup may be another light now, or none.
fn another_patch(v: &mut View, output: usize) {
    (v.s.ao.selected, v.s.ao.lumiverse) = (None, output);
    (v.e.test, v.e.sweep) = (None, None);
}
