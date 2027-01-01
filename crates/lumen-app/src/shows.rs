//! Another show, or this one as it was: the file and the engine are `project`'s,
//! and what the pages had open or picked is put right here. Part of the window,
//! as it is about all of them.

use crate::guide::{App, Do, To};
use crate::places::{Example, Mode, Page};
use crate::{example_stages, guide, project, stage, View};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};
use std::path::PathBuf;

/// It is open: nothing meant for the last one carries over.
fn another(v: &mut View) {
    v.s.ao = Default::default();
    v.s.fe = Default::default();
    v.s.play = Default::default();
    v.s.maker.another_show();
}

/// The guide was about the show that was open.
fn close_guide(v: &mut View) {
    guide::close(&mut v.s.guide, v.e);
}

pub fn new(v: &mut View) {
    project::new_show(v.e, &mut v.s.session);
    another(v);
}

pub fn example(v: &mut View, which: Example) {
    let (name, show) = match which {
        Example::Booth => ("DJ stage", stage::example_show()),
        Example::Face => ("Face stage", example_stages::face_show()),
        Example::Dragon => ("Dragon stage", example_stages::dragon_show()),
    };
    close_guide(v);
    project::new_show_from(v.e, &mut v.s.session, name, show);
    another(v);
}

/// Opens this one, or one still to be picked.
pub fn open(v: &mut View, path: Option<PathBuf>) {
    let Some(path) = path.or_else(project::ask_which) else { return };
    if project::open_path(v.e, &mut v.s.session, path) {
        close_guide(v);
        another(v);
    }
}

/// `new`, for the guide, which may go back on it.
pub fn new_and_the_way_back(v: &mut View) -> project::Left {
    let left = project::new_show_and_the_way_back(v.e, &mut v.s.session);
    another(v);
    left
}

pub fn go_back(v: &mut View, left: project::Left) {
    project::go_back(v.e, &mut v.s.session, left);
    another(v);
}

pub fn undo(v: &mut View) {
    project::undo_step(v.e, &mut v.s.session);
    v.s.ao.keep_within(&v.e.output);
}

pub fn redo(v: &mut View) {
    project::redo_step(v.e, &mut v.s.session);
    v.s.ao.keep_within(&v.e.output);
}

/// Undo, redo and save, by key.
pub fn keys(v: &mut View, ctx: &egui::Context) {
    if ctx.egui_wants_keyboard_input() {
        return;
    }
    let pressed = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k)));
    // Check the longer shortcut first: Cmd+Shift+Z also matches Cmd+Z.
    let forth = pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || pressed(Modifiers::COMMAND, Key::Y);
    let back = !forth && pressed(Modifiers::COMMAND, Key::Z);
    match &mut v.s.maker.open {
        // In the effect maker it takes back a choice made there, never one in the show.
        Some(m) if v.s.nav.mode == Mode::Play => {
            if back {
                m.undo();
            }
        }
        _ if forth => redo(v),
        _ if back => undo(v),
        _ => {}
    }
    if pressed(Modifiers::COMMAND, Key::S) {
        project::save_now(v.e, &mut v.s.session);
    }
}

/// The setup guide, when it is open, and what it asks for.
pub fn guide(v: &mut View, ctx: &egui::Context) {
    if !v.s.guide.is_open {
        return;
    }
    let (e, s) = (&mut *v.e, &mut *v.s);
    let mut app = App { show: &e.output, name: s.session.name(), selected: s.ao.lumiverse, found: s.nodes.nodes(), plugged: &s.ao.plugged, library: &mut s.fe, hand: &mut e.hand };
    match guide::ui(&mut s.guide, &mut app, ctx) {
        None => {}
        Some(Do::Add) => {
            // (The show that is open is saved first, and the new one gets a file of its own.)
            let left = v.s.guide.for_a_new_show().then(|| new_and_the_way_back(v));
            let output = v.s.guide.add(&mut v.e.output, left);
            another_patch(v, output.unwrap_or(0));
        }
        Some(Do::TakeBack) => {
            if let Some(left) = v.s.guide.take_back(&mut v.e.output, &mut v.e.hand) {
                go_back(v, left);
            }
            another_patch(v, 0);
        }
        Some(Do::Leave(to)) => {
            let first = v.s.guide.first_added();
            close_guide(v);
            match to {
                To::Nowhere => {}
                To::Music => v.s.nav.setup(Page::Music),
                To::Arrange => {
                    v.s.nav.setup(Page::Output);
                    v.s.ao.selected = first;
                }
            }
        }
    }
}

/// What was selected or tested in Setup may be another light now, or none.
fn another_patch(v: &mut View, output: usize) {
    (v.s.ao.selected, v.s.ao.lumiverse) = (None, output);
    v.e.hand.stop_test();
    v.e.hand.stop_sweep();
}

/// After a fault: everything that was open is closed, and the window shows Live.
pub fn back_to_live(v: &mut View, now: std::time::Instant) {
    crate::log::error("app", format!("A page hit an error ({:?} / {:?}); the lights carry on.", v.s.nav.mode, v.s.nav.page));
    v.s.mishaps.failed(now);
    // (Whatever was being read when it happened would count as broken for good.)
    if let Ok(rb) = v.s.rekordbox.lock().or_else(|p| Ok::<_, ()>(p.into_inner())) {
        rb.library.clear_poison();
    }
    v.s.rekordbox.clear_poison();
    v.s.control.clear_poison();
    v.s.maker.put_aside();
    v.s.parts = None;
    v.s.play.inspect = None;
    close_guide(v);
    v.s.nav.mode = Mode::Play;
}
